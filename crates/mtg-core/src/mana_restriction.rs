use crate::game::*;
use crate::mana_pool::ManaPool;
use crate::object::{GroupId, ObjectKind, ObjectState, PlayerId};
use crate::qty::Qty;
use mtg_ir::mana::{Color, ManaCost};
use mtg_ir::mana_production::ManaRestriction;

impl Game {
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

    pub(crate) fn pending_cast_spell_state(&self, pending: &PendingCast) -> Option<ObjectState> {
        if pending.activation.is_some() || pending.action.is_some() {
            return None;
        }
        let mut state = self.pending_spell_state(pending.seat, pending.spell_group_id)?;
        if let ObjectKind::Card(card_id) = state.kind.clone() {
            self.set_cast_form(&mut state, pending, &card_id);
        }
        Some(state)
    }

    pub(crate) fn set_cast_form(
        &self,
        state: &mut ObjectState,
        pending: &PendingCast,
        card_id: &str,
    ) {
        state.current_face = pending.face_index.unwrap_or(0);
        state.is_fused = pending.is_fused;
        state.half_chosen = !pending.is_fused;
        state.cast_prototyped = pending.is_prototyped;
        state.bestowed = pending
            .keyword_cast
            .as_ref()
            .is_some_and(|cast| cast.keyword == mtg_ir::KeywordId::Bestow);
        state.face_down = pending.face_down;
        if pending.face_index == Some(1)
            && self
                .catalog
                .peek(card_id)
                .is_some_and(|def| def.layout == mtg_ir::CardLayout::Adventure)
        {
            state.cast_as_adventure = true;
        }
    }

    pub(crate) fn restriction_allows(
        &self,
        seat: usize,
        restriction: &ManaRestriction,
        spell: Option<&ObjectState>,
    ) -> bool {
        match (restriction, spell) {
            (ManaRestriction::CastSpells { filter }, Some(state)) => {
                self.state_matches_filter(state, filter, None, seat)
            }
            (ManaRestriction::NotCastSpells { filter }, Some(state)) => {
                !self.state_matches_filter(state, filter, None, seat)
            }
            (ManaRestriction::NotCastSpells { .. }, None) => true,
            (ManaRestriction::CastSpells { .. }, None) => false,
        }
    }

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

    pub(crate) fn spendable_pool(&self, seat: usize, spell: Option<&ObjectState>) -> ManaPool {
        let accepted = self.accepted_restrictions(seat, spell);
        self.players[seat]
            .mana_pool
            .spendable(&|r| accepted.contains(r))
    }

    pub(crate) fn card_spell_state(seat: usize, card_id: &str) -> ObjectState {
        ObjectState::new_card(card_id, PlayerId(seat))
    }

    pub(crate) fn pay_pool_with_life_for(
        &mut self,
        seat: usize,
        cost: &ManaCost,
        spell: Option<&ObjectState>,
    ) -> Option<u32> {
        let accepted = self.accepted_restrictions(seat, spell);
        let before: Vec<Qty> = Color::ALL.map(|c| self.colored_mana(seat, c)).to_vec();
        let life = self.players[seat]
            .mana_pool
            .pay_with_life_for(cost, &|r| accepted.contains(r))?;
        let spent: Vec<Color> = Color::ALL
            .into_iter()
            .zip(before)
            .filter(|(color, had)| self.colored_mana(seat, *color) < *had)
            .map(|(color, _)| color)
            .collect();
        if let Some(pending) = self.pending_cast.as_mut() {
            pending.colors_spent.extend(spent);
        }
        Some(life)
    }

    fn colored_mana(&self, seat: usize, color: Color) -> Qty {
        self.players[seat].mana_pool.get(color.into()).clone()
    }
}
