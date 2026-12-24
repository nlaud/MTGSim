use crate::alternative_casts::costs_of_card;
use crate::card_abilities::KeywordCast;
use crate::decision::{CastBlock, DecisionError, PriorityAction, SpecialActionKind};
use crate::game::{Game, LogEvent};
use crate::mana_by_hand::Payment;
use crate::object::{Group, GroupId, ObjectKind};
use crate::priority::OutsideHandCast;
use crate::qty::Qty;
use crate::replacement::PendingEvent;
use crate::resolution::ResolutionContext;
use crate::zone::ZoneId;
use mtg_ir::Ability;
use mtg_ir::card_face::CardFace;
use mtg_ir::continuous::ContinuousModification;
use mtg_ir::cost::Cost;
use mtg_ir::effect::Affected;
use mtg_ir::keyword::KeywordId;
use mtg_ir::mana::ManaCost;

impl Game {
    pub(crate) fn plot_costs(&self, card: &Group, seat: usize) -> Vec<Vec<Cost>> {
        let Some(def) = self.get_card_def(&card.state.kind) else {
            return Vec::new();
        };
        let face = def.active_face(&card.state);
        let on_library_top = self.is_library_top(seat, card.id);
        if on_library_top && (face.is_land() || !self.may_plot_from_library_top(seat)) {
            return Vec::new();
        }
        let granted = (on_library_top
            && self.has_library_top_ability(seat, &ContinuousModification::PlotOnLibraryTop))
        .then(|| face.mana_cost.clone().map(|mana| vec![Cost::Mana(mana)]))
        .flatten();
        face.abilities
            .iter()
            .filter_map(|ability| match ability {
                Ability::KeywordWith(keyword) if keyword.kind == KeywordId::Plot => {
                    costs_of_card(&keyword.cost, face)
                }
                _ => None,
            })
            .chain(granted)
            .map(|costs| {
                costs
                    .into_iter()
                    .map(|cost| match cost {
                        Cost::Mana(mana) if !on_library_top => {
                            Cost::Mana(self.keyword_mana(seat, KeywordId::Plot, mana))
                        }
                        cost => cost,
                    })
                    .collect()
            })
            .collect()
    }

    fn is_library_top(&self, seat: usize, card: GroupId) -> bool {
        self.players[seat]
            .library
            .top()
            .is_some_and(|top| top.id == card)
    }

    fn may_plot_from_library_top(&self, seat: usize) -> bool {
        self.has_library_top_ability(seat, &ContinuousModification::MayPlotFromLibraryTop)
    }

    pub(crate) fn plottable_card(&self, seat: usize, card: GroupId) -> Option<(&Group, ZoneId)> {
        let player = &self.players[seat];
        player
            .hand
            .find(card)
            .map(|held| (held, ZoneId::Hand(seat)))
            .or_else(|| {
                let top = player.library.top().filter(|top| top.id == card)?;
                Some((top, ZoneId::Library(seat)))
            })
    }

    pub(crate) fn plot_actions(&self, seat: usize, card: &Group) -> Vec<PriorityAction> {
        if !self.has_sorcery_timing(seat) {
            return Vec::new();
        }
        self.plot_costs(card, seat)
            .iter()
            .enumerate()
            .filter(|(_, costs)| self.can_pay_special_costs(seat, card.id, costs, 0))
            .map(|(option, _)| PriorityAction::Special {
                group_id: card.id,
                action: SpecialActionKind::Plot { option },
            })
            .collect()
    }

    pub(crate) fn plot_card(
        &mut self,
        seat: usize,
        card: GroupId,
        option: usize,
    ) -> Result<Payment, DecisionError> {
        let missing = || DecisionError::ObjectNotFound(card.0);
        let (held, from) = self.plottable_card(seat, card).ok_or_else(missing)?;
        let costs = self
            .plot_costs(held, seat)
            .into_iter()
            .nth(option)
            .ok_or_else(missing)?;
        let name = self.public_object_name(&held.state);
        let special = SpecialActionKind::Plot { option };
        if self.pay_special_costs(seat, card, special, &costs)? == Payment::ByHand {
            return Ok(Payment::ByHand);
        }
        self.apply_and_execute_event(PendingEvent::ZoneChange {
            under: None,
            object: card,
            from,
            to: ZoneId::Exile,
            qty: Qty::ONE,
        });
        if let Some((ZoneId::Exile, exiled)) = self.lki.moved_to(card) {
            self.make_plotted(exiled, &Qty::ONE);
        }
        self.log_events
            .push(LogEvent::Note(format!("Seat {} plots {name}", seat + 1)));
        Ok(Payment::Paid)
    }

    fn make_plotted(&mut self, card: GroupId, qty: &Qty) {
        let turn = self.turn_number;
        self.modify_exiled_state(card, qty, |state| state.plotted = Some(turn));
    }

    pub(crate) fn become_plotted(&mut self, target: &Affected, context: &ResolutionContext) {
        for (card, qty) in self.exiled_cards(target, context) {
            self.make_plotted(card, &qty);
        }
    }

    pub(crate) fn may_cast_plotted(&self, seat: usize, card: &Group) -> bool {
        card.state.owner.0 == seat
            && card
                .state
                .plotted
                .is_some_and(|turn| turn < self.turn_number)
            && self.exile.find(card.id).is_some()
    }

    pub(crate) fn plotted_casts(
        &self,
        seat: usize,
        card: &Group,
        face: &CardFace,
    ) -> Vec<KeywordCast> {
        if face.is_land() || !self.may_cast_plotted(seat, card) || !self.has_sorcery_timing(seat) {
            return Vec::new();
        }
        vec![KeywordCast {
            keyword: KeywordId::Plot,
            cost: vec![Cost::Mana(ManaCost::default())],
            sacrifice: None,
        }]
    }

    pub(crate) fn plotted_spells(&self, seat: usize) -> Vec<OutsideHandCast> {
        let mut cards = Vec::new();
        for card in &self.exile.groups {
            if card.state.plotted.is_none() || card.state.owner.0 != seat {
                continue;
            }
            let ObjectKind::Card(card_id) = &card.state.kind else {
                continue;
            };
            let Some(def) = self.catalog.peek(card_id) else {
                continue;
            };
            for face in crate::keywords::aftermath::halves(def)
                .into_iter()
                .filter(|face| !face.is_land())
            {
                cards.push(OutsideHandCast {
                    group_id: card.id,
                    card_id: card_id.clone(),
                    face: face.clone(),
                    costs: vec![ManaCost::default()],
                });
            }
        }
        cards
    }

    pub(crate) fn plotted_card_waits(&self, seat: usize, card: GroupId) -> Option<CastBlock> {
        let card = self.exile.find(card)?;
        card.state
            .plotted
            .filter(|_| card.state.may_cast_by != Some(seat))?;
        if !self.may_cast_plotted(seat, card) {
            Some(CastBlock::PlottedThisTurn)
        } else if !self.has_sorcery_timing(seat) {
            Some(CastBlock::WrongTiming)
        } else {
            None
        }
    }
}
