//! An Aura that enters the battlefield without being cast as an Aura spell (rule 303.4f).
//!
//! The player who controls it chooses what it enchants as it enters, among the objects its
//! enchant ability allows. With one legal choice there is nothing to choose, and with none
//! the Aura is put into its owner's graveyard by the state-based action check.

use crate::decision::{Decision, DecisionError, DecisionRequest};
use crate::events::{GameEvent, GameEventKind};
use crate::game::Game;
use crate::object::GroupId;
use crate::qty::Qty;

impl Game {
    /// The first Aura on the battlefield that is attached to nothing, with the seat that
    /// chooses and the permanents it may enchant.
    fn unattached_aura(&self) -> Option<(GroupId, usize, Vec<GroupId>)> {
        for group in &self.battlefield.groups {
            if group.state.attached_to.is_some() {
                continue;
            }
            let Some(def) = self.get_card_def(&group.state.kind) else {
                continue;
            };
            let face = def.active_face(&group.state);
            let Some(filter) = face.enchant_filter.as_ref() else {
                continue;
            };
            let controller = self.effective_controller(group);
            let options: Vec<GroupId> = self
                .battlefield
                .groups
                .iter()
                .filter(|g| g.id != group.id)
                .filter(|g| self.matches_filter_static(g, filter, controller))
                .map(|g| g.id)
                .collect();
            if !options.is_empty() {
                return Some((group.id, controller, options));
            }
        }
        None
    }

    /// Attaches an Aura that entered unattached: asks its controller what it enchants when
    /// there is a choice. Returns true when something changed or a request is pending.
    pub(crate) fn settle_unattached_aura(&mut self) -> bool {
        let Some((aura, seat, options)) = self.unattached_aura() else {
            return false;
        };
        if let [only] = options[..] {
            self.attach_entering_aura(aura, only);
            return true;
        }
        self.pending_request = Some(DecisionRequest::ChooseAttachment {
            seat,
            attachment: aura,
            options,
        });
        true
    }

    fn attach_entering_aura(&mut self, aura: GroupId, target: GroupId) {
        let pin = self.gen_group_id();
        let actual = self.battlefield.pin(target, pin).unwrap_or(target);
        self.modify_battlefield_state(aura, &Qty::ONE, |s| s.attached_to = Some(actual));
        self.bump_characteristics_generation();
        self.game_events.push(GameEvent {
            kind: GameEventKind::Attached {
                attachment: aura,
                target: Some(actual),
            },
            qty: Qty::ONE,
        });
    }

    pub(crate) fn apply_choose_attachment(&mut self, target: GroupId) -> Result<(), DecisionError> {
        let Some(DecisionRequest::ChooseAttachment {
            attachment,
            options,
            ..
        }) = self.pending_request.clone()
        else {
            return Err(DecisionError::InvalidDecision(
                "Not choosing what an Aura enchants".to_string(),
            ));
        };
        if !options.contains(&target) {
            return Err(DecisionError::InvalidDecision(
                "That permanent is not one of the choices".to_string(),
            ));
        }
        self.pending_request = None;
        self.attach_entering_aura(attachment, target);
        self.decision_log
            .push(Decision::ChooseAttachment { target });
        Ok(())
    }

    /// Attempts to attach a permanent that just entered the battlefield via an effect to `target_gid`
    /// (rules 301.5e, 303.4h). If the permanent is not an Aura, Equipment, or Fortification, or
    /// cannot legally attach to that target, it remains on the battlefield unattached.
    pub(crate) fn try_attach_entering_permanent(&mut self, perm_gid: GroupId, target_gid: GroupId) {
        let Some(perm_group) = self.battlefield.find(perm_gid) else {
            return;
        };
        if perm_gid == target_gid {
            return;
        }
        let perm_chars = self.compute_characteristics(perm_group);
        let perm_ctrl = perm_chars.controller;
        let enchant_filter = self
            .get_card_def(&perm_group.state.kind)
            .and_then(|d| d.active_face(&perm_group.state).enchant_filter.clone());
        let is_aura = perm_chars
            .subtypes
            .iter()
            .any(|s| s.eq_ignore_ascii_case("Aura"))
            || enchant_filter.is_some();
        let is_equipment = perm_chars
            .subtypes
            .iter()
            .any(|s| s.eq_ignore_ascii_case("Equipment"));
        let is_fortification = perm_chars
            .subtypes
            .iter()
            .any(|s| s.eq_ignore_ascii_case("Fortification"));
        let is_creature = perm_chars
            .card_types
            .contains(&mtg_ir::card_type::CardType::Creature);

        let Some(target_group) = self.battlefield.find(target_gid) else {
            return;
        };
        let target_chars = self.compute_characteristics(target_group);

        let can_attach = if is_aura {
            !is_creature
                && enchant_filter
                    .as_ref()
                    .is_some_and(|f| self.matches_filter_static(target_group, f, perm_ctrl))
        } else if is_equipment {
            !is_creature
                && target_chars
                    .card_types
                    .contains(&mtg_ir::card_type::CardType::Creature)
        } else if is_fortification {
            target_chars
                .card_types
                .contains(&mtg_ir::card_type::CardType::Land)
        } else {
            false
        };

        if can_attach {
            let pin = self.gen_group_id();
            let actual = self.battlefield.pin(target_gid, pin).unwrap_or(target_gid);
            self.modify_battlefield_state(perm_gid, &Qty::ONE, |s| s.attached_to = Some(actual));
            self.bump_characteristics_generation();
            self.game_events.push(GameEvent {
                kind: GameEventKind::Attached {
                    attachment: perm_gid,
                    target: Some(actual),
                },
                qty: Qty::ONE,
            });
        }
    }

    pub(crate) fn execute_attach_entering(
        &mut self,
        object: &mtg_ir::obj_ref::ObjRef,
        context: &crate::resolution::ResolutionContext,
    ) {
        let Some(crate::object::TargetChoice::Object(target_gid)) =
            context.current_targets.first().copied()
        else {
            return;
        };
        let items: Vec<GroupId> = match object {
            mtg_ir::obj_ref::ObjRef::Result(step) => context
                .steps
                .get(*step)
                .map(|res| res.objects.iter().map(|i| i.group_id).collect())
                .unwrap_or_default(),
            _ => Vec::new(),
        };
        for raw_gid in items {
            let perm_gid = self
                .lki
                .moved_to(raw_gid)
                .and_then(|(z, id)| (z == crate::zone::ZoneId::Battlefield).then_some(id))
                .unwrap_or(raw_gid);
            self.try_attach_entering_permanent(perm_gid, target_gid);
        }
    }
}
