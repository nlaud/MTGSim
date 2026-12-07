//! Preparation cards (rule 723): the prepared designation and the copy of the prepare spell
//! that waits in exile while its permanent is prepared.

use crate::game::Game;
use crate::object::{ObjectKind, ObjectState, PlayerId};
use crate::qty::Qty;
use crate::resolution::ResolutionContext;
use mtg_ir::effect::Effect;
use std::collections::HashMap;

impl Game {
    /// Whether this card has a prepare spell (rule 723.2a).
    pub(crate) fn has_prepare_spell(&self, kind: &ObjectKind) -> bool {
        self.get_card_def(kind)
            .is_some_and(|d| d.layout == mtg_ir::CardLayout::Prepare && d.faces.len() > 1)
    }

    /// "Becomes prepared" and "becomes unprepared" (rules 723.3a and 723.3b). A permanent
    /// without a prepare spell cannot become prepared, and one that is prepared already stays
    /// as it is.
    pub(crate) fn action_set_prepared(
        &mut self,
        eff: &Effect,
        controller: usize,
        context: &mut ResolutionContext,
        prepared: bool,
    ) {
        let Effect::SetPrepared { target, .. } = eff else {
            return;
        };
        for (gid, qty, _) in self.get_affected_groups(target, controller, context) {
            let Some(group) = self.battlefield.find(gid) else {
                continue;
            };
            if group.state.prepared == prepared
                || (prepared && !self.has_prepare_spell(&group.state.kind))
            {
                continue;
            }
            self.modify_battlefield_state(gid, &qty, |s| s.prepared = prepared);
        }
        self.bump_characteristics_generation();
    }

    /// Keeps one copy of the prepare spell in exile for every prepared permanent, under the
    /// control of its controller, and removes the copies of permanents that left the
    /// battlefield or are not prepared any more (rule 723.3c). Returns whether anything changed.
    pub(crate) fn sync_prepare_copies(&mut self) -> bool {
        let mut wanted: HashMap<(usize, String), i64> = HashMap::new();
        for group in &self.battlefield.groups {
            if group.state.prepared
                && let ObjectKind::Card(ref card_id) = group.state.kind
            {
                let seat = self.effective_controller(group);
                *wanted.entry((seat, card_id.clone())).or_insert(0) +=
                    group.qty.to_i64().unwrap_or(1);
            }
        }
        let mut existing: HashMap<(usize, String), i64> = HashMap::new();
        for group in &self.exile.groups {
            if group.state.prepare_copy
                && let ObjectKind::Card(ref card_id) = group.state.kind
            {
                *existing
                    .entry((group.state.owner.0, card_id.clone()))
                    .or_insert(0) += group.qty.to_i64().unwrap_or(1);
            }
        }
        let mut changed = false;
        for ((seat, card_id), need) in &wanted {
            let have = existing
                .get(&(*seat, card_id.clone()))
                .copied()
                .unwrap_or(0);
            if have < *need {
                let mut state = ObjectState::new_card(card_id.clone(), PlayerId(*seat));
                state.is_copy = true;
                state.prepare_copy = true;
                state.current_face = 1;
                let gid = self.gen_group_id();
                self.exile
                    .insert(state, Qty::Small(need - have), false, gid);
                changed = true;
            }
        }
        let stale: Vec<(crate::object::GroupId, Qty)> = self
            .exile
            .groups
            .iter()
            .filter(|g| g.state.prepare_copy)
            .filter_map(|g| {
                let ObjectKind::Card(ref card_id) = g.state.kind else {
                    return None;
                };
                let key = (g.state.owner.0, card_id.clone());
                let need = wanted.get(&key).copied().unwrap_or(0);
                let have = existing.get(&key).copied().unwrap_or(0);
                (have > need).then(|| (g.id, g.qty.clone()))
            })
            .collect();
        for (gid, qty) in stale {
            let key = match self.exile.find(gid) {
                Some(g) => match g.state.kind {
                    ObjectKind::Card(ref c) => (g.state.owner.0, c.clone()),
                    _ => continue,
                },
                None => continue,
            };
            let need = wanted.get(&key).copied().unwrap_or(0);
            let have = existing.get(&key).copied().unwrap_or(0);
            let drop = (have - need).min(qty.to_i64().unwrap_or(1));
            if drop <= 0 {
                continue;
            }
            let new_id = self.gen_group_id();
            let _ = self.exile.split_off(gid, &Qty::Small(drop), new_id);
            *existing.entry(key).or_insert(0) -= drop;
            changed = true;
        }
        changed
    }

    /// Casting the copy of a prepare spell removes the prepared designation from one of the
    /// permanents it came from (rule 723.3c).
    pub(crate) fn unprepare_for_cast(&mut self, seat: usize, card_id: &str) {
        let found = self.battlefield.groups.iter().find_map(|g| {
            (g.state.prepared
                && self.effective_controller(g) == seat
                && matches!(&g.state.kind, ObjectKind::Card(c) if c == card_id))
            .then_some(g.id)
        });
        if let Some(gid) = found {
            self.modify_battlefield_state(gid, &Qty::ONE, |s| s.prepared = false);
            self.bump_characteristics_generation();
        }
    }
}
