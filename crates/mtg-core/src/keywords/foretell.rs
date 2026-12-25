use crate::alternative_casts::costs_of_card;
use crate::card_abilities::KeywordCast;
use crate::decision::{DecisionError, PriorityAction, SpecialActionKind};
use crate::events::{GameEvent, GameEventKind};
use crate::game::{Game, LogEvent};
use crate::mana_by_hand::Payment;
use crate::object::{Group, GroupId, ObjectState};
use crate::qty::Qty;
use crate::replacement::PendingEvent;
use crate::resolution::ResolutionContext;
use crate::zone::ZoneId;
use mtg_ir::Ability;
use mtg_ir::card_face::CardFace;
use mtg_ir::cost::Cost;
use mtg_ir::effect::Affected;
use mtg_ir::keyword::{KeywordAbility, KeywordId};
use mtg_ir::mana::ManaCost;
use mtg_ir::obj_ref::Value;
use serde::{Deserialize, Serialize};

const TO_FORETELL: u32 = 2;

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Foretold {
    pub turn: u32,
    pub abilities: Vec<KeywordAbility>,
}

fn foretell_cost(ability: &KeywordAbility, face: &CardFace) -> Option<Vec<Cost>> {
    let less = match &ability.value {
        Some(Value::Fixed(less)) => less.to_i64().and_then(|less| u32::try_from(less).ok())?,
        _ => 0,
    };
    let costs = costs_of_card(&ability.cost, face)?;
    Some(
        costs
            .into_iter()
            .map(|cost| match cost {
                Cost::Mana(mana) => Cost::Mana(ManaCost {
                    generic: mana.generic.saturating_sub(less),
                    ..mana
                }),
                cost => cost,
            })
            .collect(),
    )
}

impl Game {
    fn foretell_abilities(&self, card: &Group, zone: ZoneId) -> Vec<KeywordAbility> {
        let mut different = Vec::new();
        for ability in self.abilities_in_zone(card, zone) {
            if let Ability::KeywordWith(keyword) = ability.as_ref()
                && keyword.kind == KeywordId::Foretell
                && !different.contains(keyword)
            {
                different.push(keyword.clone());
            }
        }
        different
    }

    fn cost_to_foretell() -> ManaCost {
        ManaCost {
            generic: TO_FORETELL,
            ..ManaCost::default()
        }
    }

    pub(crate) fn foretell_action(&self, seat: usize, card: &Group) -> Option<PriorityAction> {
        let may = seat == self.active_player
            && !self.foretell_abilities(card, ZoneId::Hand(seat)).is_empty()
            && self.can_afford(seat, &Self::cost_to_foretell());
        may.then_some(PriorityAction::Special {
            group_id: card.id,
            action: SpecialActionKind::Foretell,
        })
    }

    pub(crate) fn foretell_card(
        &mut self,
        seat: usize,
        card: GroupId,
    ) -> Result<Payment, DecisionError> {
        let held = self.players[seat]
            .hand
            .find(card)
            .ok_or(DecisionError::ObjectNotFound(card.0))?;
        let abilities = self.foretell_abilities(held, ZoneId::Hand(seat));
        let cost = Self::cost_to_foretell();
        if self.pay_for_special(seat, &cost, card, SpecialActionKind::Foretell)? == Payment::ByHand
        {
            return Ok(Payment::ByHand);
        }
        self.apply_and_execute_event(PendingEvent::ZoneChange {
            under: None,
            object: card,
            from: ZoneId::Hand(seat),
            to: ZoneId::Exile,
            qty: Qty::ONE,
        });
        if let Some((ZoneId::Exile, exiled)) = self.lki.moved_to(card) {
            self.make_foretold(exiled, &Qty::ONE, abilities);
        }
        self.game_events.push(GameEvent {
            kind: GameEventKind::Foretells { player: seat },
            qty: Qty::ONE,
        });
        self.log_events.push(LogEvent::Note(format!(
            "Seat {} foretells a card",
            seat + 1
        )));
        Ok(Payment::Paid)
    }

    fn make_foretold(&mut self, card: GroupId, qty: &Qty, abilities: Vec<KeywordAbility>) {
        let turn = self.turn_number;
        self.modify_exiled_state(card, qty, |state| {
            state.face_down = true;
            super::hideaway::add_viewer(state, state.owner.0);
            state.foretold = Some(Foretold { turn, abilities });
        });
    }

    pub(crate) fn become_foretold(
        &mut self,
        target: &Affected,
        ability: Option<&KeywordAbility>,
        context: &ResolutionContext,
    ) {
        for (card, qty) in self.exiled_cards(target, context) {
            let Some(exiled) = self.exile.find(card) else {
                continue;
            };
            let mut abilities = self.printed_foretell(&exiled.state);
            abilities.extend(ability.cloned());
            self.make_foretold(card, &qty, abilities);
        }
    }

    fn printed_foretell(&self, state: &ObjectState) -> Vec<KeywordAbility> {
        self.get_card_def(&state.kind)
            .map(|def| {
                def.active_face(state)
                    .abilities
                    .iter()
                    .filter_map(|ability| match ability {
                        Ability::KeywordWith(keyword) if keyword.kind == KeywordId::Foretell => {
                            Some(keyword.clone())
                        }
                        _ => None,
                    })
                    .collect()
            })
            .unwrap_or_default()
    }

    pub(crate) fn may_cast_foretold(&self, seat: usize, card: &Group) -> bool {
        card.state.owner.0 == seat
            && card
                .state
                .foretold
                .as_ref()
                .is_some_and(|foretold| foretold.turn < self.turn_number)
            && self.exile.find(card.id).is_some()
    }

    pub(crate) fn foretold_casts(
        &self,
        seat: usize,
        card: &Group,
        face: &CardFace,
    ) -> Vec<KeywordCast> {
        if face.is_land() || !self.may_cast_foretold(seat, card) {
            return Vec::new();
        }
        let mut casts = Vec::new();
        for ability in card.state.foretold.iter().flat_map(|f| &f.abilities) {
            let cast = foretell_cost(ability, face).map(|cost| KeywordCast {
                keyword: KeywordId::Foretell,
                cost,
                sacrifice: None,
            });
            if let Some(cast) = cast.filter(|cast| !casts.contains(cast)) {
                casts.push(cast);
            }
        }
        casts
    }
}
