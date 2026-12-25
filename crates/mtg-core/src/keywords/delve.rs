use crate::ability_text::Asker;
use crate::decision::{DecisionRequest, GraveyardCardsPurpose};
use crate::game::{Game, PendingCast};
use crate::mana_by_hand::SpellToPay;
use crate::object::{GroupId, ObjectKind};
use mtg_ir::keyword::KeywordId;
use mtg_ir::mana::ManaCost;

fn less_generic(cost: &ManaCost, cards: usize) -> ManaCost {
    let mut cost = cost.clone();
    cost.generic = cost
        .generic
        .saturating_sub(u32::try_from(cards).unwrap_or(u32::MAX));
    cost
}

pub(crate) fn less_the_delve(pending: &PendingCast, cost: ManaCost) -> ManaCost {
    match &pending.delved {
        Some(cards) => less_generic(&cost, cards.len()),
        None => cost,
    }
}

impl Game {
    fn cards_to_delve(&self, seat: usize, spell: GroupId) -> Vec<(GroupId, usize)> {
        let taken: Vec<GroupId> = self
            .pending_cast
            .iter()
            .filter(|pending| pending.spell_group_id == spell)
            .flat_map(|pending| pending.exile_cost.iter().flatten().copied())
            .chain([spell])
            .collect();
        self.players[seat]
            .graveyard
            .iter_top_to_bottom()
            .filter(|group| matches!(group.state.kind, ObjectKind::Card(_)))
            .filter_map(|group| {
                let taken = taken.iter().filter(|id| **id == group.id).count();
                let left = group
                    .qty
                    .to_usize()
                    .unwrap_or(usize::MAX)
                    .saturating_sub(taken);
                (left > 0).then_some((group.id, left))
            })
            .collect()
    }

    fn most_to_delve(&self, seat: usize, spell: GroupId, cost: &ManaCost) -> usize {
        self.cards_to_delve(seat, spell)
            .iter()
            .fold(0usize, |sum, (_, copies)| sum.saturating_add(*copies))
            .min(cost.generic as usize)
    }

    pub(crate) fn cost_after_delve(
        &self,
        seat: usize,
        cost: &ManaCost,
        spell: Option<SpellToPay>,
    ) -> ManaCost {
        let delves = spell.filter(|spell| {
            cost.generic > 0
                && !self.pending_cast.as_ref().is_some_and(|pending| {
                    pending.spell_group_id == spell.card && pending.delved.is_some()
                })
                && self.spell_being_cast_has(seat, spell.state, KeywordId::Delve)
        });
        match delves {
            Some(spell) => less_generic(cost, self.most_to_delve(seat, spell.card, cost)),
            None => cost.clone(),
        }
    }

    pub(crate) fn delve_request(
        &mut self,
        seat: usize,
        asker: Asker,
        cancellable: bool,
    ) -> Option<DecisionRequest> {
        let pending = self
            .pending_cast
            .clone()
            .filter(|pending| pending.delved.is_none())?;
        let spell = self.pending_cast_spell_state(&pending)?;
        if !self.spell_being_cast_has(seat, &spell, KeywordId::Delve) {
            return None;
        }
        let object = pending.spell_group_id;
        let most = self.most_to_delve(seat, object, &pending.cost);
        if most == 0 {
            return None;
        }
        let options = self
            .cards_to_delve(seat, object)
            .into_iter()
            .map(|(id, _)| id)
            .collect();
        if let Some(asked) = self.pending_cast.as_mut() {
            asked.delved = Some(Vec::new());
        }
        let least = (0..=most)
            .find(|cards| self.can_afford_pending(&pending, &less_generic(&pending.cost, *cards)))
            .unwrap_or(most);
        if let Some(asked) = self.pending_cast.as_mut() {
            asked.delved = None;
        }
        Some(DecisionRequest::ChooseGraveyardCards {
            seat,
            object,
            options,
            max: u32::try_from(most).ok(),
            min_mana_value: 0,
            min_cards: u32::try_from(least).unwrap_or(u32::MAX),
            cost: true,
            purpose: GraveyardCardsPurpose::Delve,
            cancellable,
            source_name: asker.source_name,
            text: String::new(),
        })
    }
}
