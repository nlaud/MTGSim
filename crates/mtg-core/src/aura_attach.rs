//! Attaching permanents (rule 701.3), and an Aura that enters the battlefield without being cast as an Aura spell (rule 303.4f).
//!
//! The player who controls it chooses what it enchants as it enters, among the objects its
//! enchant ability allows. With one legal choice there is nothing to choose, and with none
//! the Aura is put into its owner's graveyard by the state-based action check.

use crate::decision::{Decision, DecisionError, DecisionRequest};
use crate::events::{GameEvent, GameEventKind};
use crate::game::Game;
use crate::object::{Group, GroupId};
use crate::qty::Qty;
use crate::zone::ZoneId;
use mtg_ir::Filter;

impl Game {
    /// The enchant ability a permanent has now. A face-down permanent has none (rule 708.2a).
    pub(crate) fn enchant_filter_of(&self, group: &Group) -> Option<Filter> {
        self.with_characteristics(group, |c| c.enchant.as_deref().cloned())
    }

    /// Attaches `qty` permanents of a pile to one permanent, or unattaches them (rule 701.3).
    /// Attaching to what they are already attached to does nothing (rule 701.3b).
    pub(crate) fn set_attachment(&mut self, attachment: GroupId, qty: &Qty, to: Option<GroupId>) {
        let to = to.map(|to| self.pin(ZoneId::Battlefield, to).unwrap_or(to));
        let Some(from) = self
            .battlefield
            .find(attachment)
            .map(|g| g.state.attached_to)
        else {
            return;
        };
        if from == to {
            return;
        }
        let Some(attachment) = self.modify_battlefield_state(attachment, qty, |state| {
            state.attached_to = to;
            state.awaiting_attachment = false;
            if to.is_some() {
                // It gets a new place in the timestamp order (rule 613.7e).
                state.timestamp = crate::object::Stamp(0);
            }
        }) else {
            return;
        };
        let left = from.map(|from| GameEventKind::Unattached { attachment, from });
        let joined = to.map(|_| GameEventKind::Attached {
            attachment,
            target: to,
        });
        for kind in left.into_iter().chain(joined) {
            self.game_events.push(GameEvent {
                kind,
                qty: qty.clone(),
            });
        }
    }

    /// Notes a permanent that entered as an Aura attached to nothing, so that its controller
    /// is asked what it enchants (rule 303.4f).
    pub(crate) fn note_entering_aura(&mut self, gid: GroupId) {
        let unattached_aura = self
            .battlefield
            .find(gid)
            .is_some_and(|g| g.state.attached_to.is_none() && self.enchant_filter_of(g).is_some());
        if unattached_aura && let Some(group) = self.battlefield.find_mut(gid) {
            group.state.awaiting_attachment = true;
        }
    }

    /// The permanents `aura` could enchant under its enchant ability.
    fn enchant_options(&self, aura: GroupId, filter: &Filter) -> Vec<GroupId> {
        let Some(group) = self.battlefield.find(aura) else {
            return Vec::new();
        };
        let controller = self.effective_controller(group);
        self.battlefield
            .groups
            .iter()
            .filter(|g| g.id != aura)
            .filter(|g| self.matches_filter_static(g, filter, controller))
            .map(|g| g.id)
            .collect()
    }

    /// Attaches an Aura that entered unattached: asks its controller what it enchants when
    /// there is a choice. Returns true when something changed or a request is pending. With
    /// nothing to enchant, the state-based action check puts it into its owner's graveyard.
    pub(crate) fn settle_unattached_aura(&mut self) -> bool {
        while let Some(aura) = self
            .battlefield
            .groups
            .iter()
            .find(|g| g.state.awaiting_attachment)
            .map(|g| g.id)
        {
            let Some(group) = self.battlefield.find(aura) else {
                break;
            };
            let seat = self.effective_controller(group);
            let options = match self.enchant_filter_of(group) {
                Some(filter) if group.state.attached_to.is_none() => {
                    self.enchant_options(aura, &filter)
                }
                _ => Vec::new(),
            };
            match options[..] {
                [] => {
                    if let Some(group) = self.battlefield.find_mut(aura) {
                        group.state.awaiting_attachment = false;
                    }
                }
                [only] => {
                    self.set_attachment(aura, &Qty::ONE, Some(only));
                    return true;
                }
                _ => {
                    self.pending_request = Some(DecisionRequest::ChooseAttachment {
                        seat,
                        attachment: aura,
                        options,
                        optional: false,
                    });
                    return true;
                }
            }
        }
        false
    }

    pub(crate) fn apply_choose_attachment(
        &mut self,
        target: Option<GroupId>,
    ) -> Result<(), DecisionError> {
        let Some(DecisionRequest::ChooseAttachment {
            attachment,
            options,
            optional,
            ..
        }) = self.pending_request.clone()
        else {
            return Err(DecisionError::InvalidDecision(
                "Not choosing what an Aura enchants".to_string(),
            ));
        };
        match target {
            Some(target) if options.contains(&target) => {
                self.pending_request = None;
                self.set_attachment(attachment, &Qty::ONE, Some(target));
            }
            None if optional => self.pending_request = None,
            _ => {
                return Err(DecisionError::InvalidDecision(
                    "That permanent is not one of the choices".to_string(),
                ));
            }
        }
        self.decision_log
            .push(Decision::ChooseAttachment { target });
        if self.pending_resolution.is_some() {
            self.continue_resolution();
            self.release_pins();
        }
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
        let enchant_filter = self.enchant_filter_of(perm_group);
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
            self.set_attachment(perm_gid, &Qty::ONE, Some(target_gid));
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
