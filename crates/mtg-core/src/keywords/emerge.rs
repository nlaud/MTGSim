use crate::ability_text::Asker;
use crate::decision::{DecisionRequest, PermanentPickPurpose};
use crate::events::{GameEvent, GameEventKind};
use crate::game::{Game, PendingCast};
use crate::object::GroupId;
use crate::qty::Qty;
use mtg_ir::card_face::CardFace;
use mtg_ir::card_type::CardType;
use mtg_ir::filter::Filter;
use mtg_ir::keyword::{KeywordAbility, KeywordId, KeywordQuality};
use mtg_ir::mana::ManaCost;

pub(crate) fn sacrificed(ability: &KeywordAbility) -> Filter {
    match &ability.quality {
        Some(KeywordQuality::Filter(filter)) => filter.clone(),
        _ => Filter::HasType(CardType::Creature),
    }
}

impl PendingCast {
    fn sacrifice_to_emerge(&self) -> Option<&Filter> {
        self.keyword_cast.as_ref()?.sacrifice.as_ref()
    }

    pub(crate) fn must_sacrifice_to_emerge(&self) -> bool {
        self.sacrifice_to_emerge().is_some() && self.emerged_from.is_none()
    }
}

impl Game {
    pub(crate) fn permanents_to_emerge_from(&self, pending: &PendingCast) -> Vec<GroupId> {
        let Some(filter) = pending.sacrifice_to_emerge() else {
            return Vec::new();
        };
        self.sacrifice_options(pending.seat, pending.spell_group_id, filter)
            .into_iter()
            .map(|(id, _)| id)
            .filter(|id| {
                let form = PendingCast {
                    emerged_from: Some(*id),
                    ..pending.clone()
                };
                self.pending_spell_cost(&form, 0)
                    .is_some_and(|cost| self.can_afford_pending(&form, &cost))
            })
            .collect()
    }

    pub(crate) fn can_emerge(
        &self,
        seat: usize,
        card: GroupId,
        card_id: &str,
        face: &CardFace,
    ) -> bool {
        self.alternative_casts(seat, card_id, face)
            .into_iter()
            .filter(|cast| cast.sacrifice.is_some())
            .any(|cast| {
                let form = PendingCast {
                    from_graveyard: self.players[seat].graveyard.find(card).is_some(),
                    keyword_cast: Some(cast),
                    ..PendingCast::new(seat, card)
                };
                !self.permanents_to_emerge_from(&form).is_empty()
            })
    }

    pub(crate) fn less_the_emerged(&self, pending: &PendingCast, cost: ManaCost) -> ManaCost {
        let mana_value = pending
            .emerged_from
            .and_then(|permanent| self.battlefield.find(permanent))
            .map_or(0, |group| {
                self.with_characteristics(group, |c| c.mana_value)
            });
        cost.reduce(&ManaCost {
            generic: mana_value,
            ..ManaCost::default()
        })
    }

    pub(crate) fn emerge_request(
        &self,
        pending: &PendingCast,
        asker: Asker,
        cancellable: bool,
    ) -> Option<DecisionRequest> {
        pending
            .must_sacrifice_to_emerge()
            .then(|| DecisionRequest::ChoosePermanent {
                seat: pending.seat,
                purpose: PermanentPickPurpose::Emerge,
                options: self.permanents_to_emerge_from(pending),
                cancellable,
                source_name: asker.source_name,
                text: asker.text,
            })
    }

    pub(crate) fn sacrifice_to_emerge(&mut self) {
        let Some(sacrificed) = self
            .pending_cast
            .as_ref()
            .and_then(|cast| cast.emerged_from)
        else {
            return;
        };
        self.sacrifice_permanent(sacrificed, &Qty::ONE);
        self.game_events.push(GameEvent {
            kind: GameEventKind::KeywordDone {
                keyword: KeywordId::Emerge,
                object: sacrificed,
                other: None,
            },
            qty: Qty::ONE,
        });
    }
}
