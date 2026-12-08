//! Mana that can only be spent in some ways (rule 106.6).

use crate::game::*;
use crate::mana_pool::ManaPool;
use crate::object::{GroupId, ObjectState, PlayerId};
use mtg_ir::mana::ManaCost;
use mtg_ir::mana_production::ManaRestriction;

impl Game {
    /// The state of the card a pending spell comes from, wherever it waits to be cast.
    pub(crate) fn pending_spell_state(&self, seat: usize, gid: GroupId) -> Option<ObjectState> {
        let player = &self.players[seat];
        player
            .hand
            .find(gid)
            .or_else(|| player.graveyard.find(gid))
            .or_else(|| self.exile.find(gid))
            .or_else(|| self.command.find(gid))
            .map(|g| g.state.clone())
    }

    /// The state of the spell a pending cast pays for, none for an ability.
    pub(crate) fn pending_cast_spell_state(&self, pending: &PendingCast) -> Option<ObjectState> {
        if pending.activation.is_some() {
            return None;
        }
        self.pending_spell_state(pending.seat, pending.spell_group_id)
    }

    /// Whether mana with this limit can pay for `spell`, or for an ability when there is none.
    pub(crate) fn restriction_allows(
        &self,
        seat: usize,
        restriction: &ManaRestriction,
        spell: Option<&ObjectState>,
    ) -> bool {
        match (restriction, spell) {
            (ManaRestriction::CastSpells { filter }, Some(state)) => {
                self.state_matches_filter(state, filter, seat)
            }
            (ManaRestriction::NotCastSpells { filter }, Some(state)) => {
                !self.state_matches_filter(state, filter, seat)
            }
            (ManaRestriction::NotCastSpells { .. }, None) => true,
            (ManaRestriction::CastSpells { .. }, None) => false,
        }
    }

    /// The restrictions of the mana in the seat's pool that allow paying for `spell`.
    /// With no spell, nothing is allowed, as when paying for an ability.
    pub(crate) fn accepted_restrictions(
        &self,
        seat: usize,
        spell: Option<&ObjectState>,
    ) -> Vec<ManaRestriction> {
        self.players[seat]
            .mana_pool
            .restricted
            .iter()
            .map(|e| &e.restriction)
            .filter(|r| self.restriction_allows(seat, r, spell))
            .cloned()
            .collect()
    }

    /// The pool of the seat as a payment for `spell` sees it.
    pub(crate) fn spendable_pool(&self, seat: usize, spell: Option<&ObjectState>) -> ManaPool {
        let accepted = self.accepted_restrictions(seat, spell);
        self.players[seat]
            .mana_pool
            .spendable(&|r| accepted.contains(r))
    }

    /// A card that is not yet anywhere: the state a spell of this card would have.
    pub(crate) fn card_spell_state(seat: usize, card_id: &str) -> ObjectState {
        ObjectState::new_card(card_id, PlayerId(seat))
    }

    /// Pays `cost` from the seat's pool for `spell`. Returns the life that Phyrexian symbols cost.
    pub(crate) fn pay_pool_for(
        &mut self,
        seat: usize,
        cost: &ManaCost,
        spell: Option<&ObjectState>,
    ) -> Option<u32> {
        let accepted = self.accepted_restrictions(seat, spell);
        self.players[seat]
            .mana_pool
            .pay_with_life_for(cost, &|r| accepted.contains(r))
    }
}
