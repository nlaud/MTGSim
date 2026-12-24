use crate::combat::{AttackDeclaration, AttackTarget};
use crate::decision::{Decision, DecisionError, DecisionRequest};
use crate::game::{Game, LogEvent};
use crate::mana_by_hand::Payment;
use crate::object::GroupId;
use crate::qty::Qty;
use crate::resolution::ResolutionContext;
use crate::turn::Step;
use mtg_ir::card_type::CardType;
use mtg_ir::effect::{Affected, CombatEntry, DefenderSpec};
use mtg_ir::obj_ref::{ObjRef, PlayerRef};

const MOST_ASKED_ONE_BY_ONE: u32 = 10;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PendingCombat {
    Attack { fixed: Option<AttackTarget> },
    AttackSeat(usize),
    Reselect,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PendingCombatEntry {
    pub group: GroupId,
    pub qty: Qty,
    pub kind: PendingCombat,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CombatEntrySettling {
    Unchanged,
    Changed,
    Asked,
}

impl Game {
    pub(crate) fn combat_in_progress(&self) -> bool {
        matches!(
            self.step,
            Step::DeclareAttackers
                | Step::DeclareBlockers
                | Step::FirstStrikeCombatDamage
                | Step::CombatDamage
                | Step::EndOfCombat
        )
    }

    pub(crate) fn can_join_combat(&self, gid: GroupId) -> bool {
        let Some(group) = self.battlefield.find(gid) else {
            return false;
        };
        let chars = self.compute_characteristics(group);
        chars.card_types.contains(&CardType::Creature)
            && !chars.card_types.contains(&CardType::Battle)
    }

    pub(crate) fn defender_seat_of(&self, target: AttackTarget) -> Option<usize> {
        match target {
            AttackTarget::Player(seat) => Some(seat),
            AttackTarget::Planeswalker(gid) => self
                .battlefield
                .find(gid)
                .map(|g| self.effective_controller(g)),
            AttackTarget::Battle(gid) => self.battlefield.find(gid).and_then(|g| g.state.protector),
        }
    }

    pub(crate) fn defending_player_of(
        &self,
        obj: &ObjRef,
        context: &ResolutionContext,
    ) -> Option<usize> {
        let of_state = |state: &crate::object::ObjectState| state.last_defender;
        let from_source = || {
            context
                .source_snapshot
                .as_ref()
                .map(|snap| of_state(&snap.state))
                .or_else(|| {
                    self.battlefield
                        .find(context.source)
                        .map(|g| of_state(&g.state))
                })
                .flatten()
        };
        match obj {
            ObjRef::Source => from_source(),
            ObjRef::AttachedTo => self
                .attached_object(context)
                .and_then(|gid| self.battlefield.find(gid))
                .and_then(|g| of_state(&g.state)),
            ObjRef::Granter => context
                .granter
                .and_then(|g| self.granter_state(g))
                .and_then(|state| of_state(&state)),
            ObjRef::Triggering => context
                .trigger_context
                .as_ref()
                .and_then(|tc| tc.triggering_object.as_ref())
                .and_then(|snap| of_state(&snap.state))
                .or_else(from_source),
            ObjRef::Target(i) => match context.target_at(*i) {
                Some(crate::object::TargetChoice::Object(gid)) => self
                    .battlefield
                    .find(*gid)
                    .and_then(|g| of_state(&g.state))
                    .or_else(|| self.lki.get(*gid).and_then(|s| of_state(&s.state))),
                _ => None,
            },
            ObjRef::Result(_) | ObjRef::ActedOn(_) => {
                context.result_objects(obj).first().and_then(|o| {
                    self.battlefield
                        .find(o.group_id)
                        .and_then(|g| of_state(&g.state))
                })
            }
        }
    }

    pub(crate) fn can_be_attacked(&self, target: AttackTarget) -> bool {
        let is = |gid, card_type| {
            self.battlefield.find(gid).is_some_and(|group| {
                self.with_characteristics(group, |c| c.card_types.contains(&card_type))
            })
        };
        let still_there = match target {
            AttackTarget::Player(_) => true,
            AttackTarget::Planeswalker(gid) => is(gid, CardType::Planeswalker),
            AttackTarget::Battle(gid) => is(gid, CardType::Battle),
        };
        still_there
            && self
                .defender_seat_of(target)
                .is_some_and(|seat| seat != self.active_player && !self.players[seat].lost)
    }

    fn combat_entry_groups(
        &self,
        object: &Affected,
        controller: usize,
        context: &ResolutionContext,
    ) -> Vec<(GroupId, Qty)> {
        if let Affected::Ref(ObjRef::Result(step)) = object {
            let Some(result) = context.steps.get(*step) else {
                return Vec::new();
            };
            return result
                .objects
                .iter()
                .map(|item| {
                    let gid = self
                        .lki
                        .moved_to(item.group_id)
                        .and_then(|(zone, id)| {
                            (zone == crate::zone::ZoneId::Battlefield).then_some(id)
                        })
                        .unwrap_or(item.group_id);
                    (gid, item.qty.clone())
                })
                .collect();
        }
        self.get_affected_groups(object, controller, context)
            .into_iter()
            .map(|(gid, qty, _)| (gid, qty))
            .collect()
    }

    pub(crate) fn execute_enter_combat(
        &mut self,
        object: &Affected,
        entry: &CombatEntry,
        controller: usize,
        context: &ResolutionContext,
    ) {
        let groups = self.combat_entry_groups(object, controller, context);
        for (gid, qty) in groups {
            let Some(group) = self.battlefield.find(gid) else {
                continue;
            };
            let qty = qty.min(group.qty.clone());
            match entry {
                CombatEntry::Attacking { tapped, defender } => {
                    let gid = if *tapped {
                        self.modify_battlefield_state(gid, &qty, |s| s.tapped = true)
                            .unwrap_or(gid)
                    } else {
                        gid
                    };
                    let Some(group) = self.battlefield.find(gid) else {
                        continue;
                    };
                    if !self.combat_in_progress()
                        || !self.can_join_combat(gid)
                        || self.effective_controller(group) != self.active_player
                    {
                        continue;
                    }
                    let fixed = match defender {
                        DefenderSpec::Choose => None,
                        DefenderSpec::AsReturned => match context.joins_attack {
                            Some(target) if self.can_be_attacked(target) => Some(target),
                            _ => continue,
                        },
                        DefenderSpec::Player(player) => {
                            let seats = self.eval_context_player(player, controller, context);
                            match seats.first() {
                                Some(&seat)
                                    if seat != self.active_player && !self.players[seat].lost =>
                                {
                                    Some(AttackTarget::Player(seat))
                                }
                                _ => continue,
                            }
                        }
                    };
                    self.pending_combat_entries.push(PendingCombatEntry {
                        group: gid,
                        qty,
                        kind: PendingCombat::Attack { fixed },
                    });
                }
                CombatEntry::Tapped => {
                    self.modify_battlefield_state(gid, &qty, |s| s.tapped = true);
                }
                CombatEntry::Blocking { attacker } => {
                    let _ = attacker;
                    let Some(&crate::object::TargetChoice::Object(attacker_gid)) =
                        context.current_targets.first()
                    else {
                        continue;
                    };
                    let Some(group) = self.battlefield.find(gid) else {
                        continue;
                    };
                    let seat = self.effective_controller(group);
                    let attacked = self
                        .attacks
                        .iter()
                        .any(|a| a.attacker_group == attacker_gid && a.defender_seat == seat);
                    if !self.combat_in_progress() || !self.can_join_combat(gid) || !attacked {
                        continue;
                    }
                    let Some(new_gid) = self.modify_battlefield_state(gid, &qty, |s| {
                        s.blocking = Some(attacker_gid);
                    }) else {
                        continue;
                    };
                    let was_blocked = self.blocked_attackers.contains(&attacker_gid);
                    self.add_block(new_gid, qty.clone(), attacker_gid);
                    if self.is_banded(attacker_gid) {
                        self.block_whole_bands(&[new_gid], false, was_blocked);
                    } else {
                        self.note_becomes_blocked(attacker_gid, new_gid, &qty, !was_blocked);
                    }
                }
            }
        }
    }

    pub(crate) fn execute_reselect_attack(
        &mut self,
        target: &Affected,
        controller: usize,
        context: &ResolutionContext,
    ) {
        let groups = self.get_affected_groups(target, controller, context);
        for (gid, _, state) in groups {
            if state.attacking.is_none() {
                continue;
            }
            let qty = self
                .attacks
                .iter()
                .find(|a| a.attacker_group == gid)
                .map(|a| a.qty.clone())
                .unwrap_or(Qty::ONE);
            self.pending_combat_entries.push(PendingCombatEntry {
                group: gid,
                qty,
                kind: PendingCombat::Reselect,
            });
        }
    }

    fn attack_options(&self, seat: usize, locked_to: Option<usize>) -> Vec<AttackTarget> {
        let single = if self.config.attack_multiple_players {
            None
        } else {
            locked_to.or_else(|| self.attacks.first().map(|a| a.defender_seat))
        };
        let defending: Vec<usize> = (0..self.players.len())
            .filter(|&s| s != seat && !self.players[s].lost)
            .filter(|&s| single.is_none_or(|only| only == s))
            .collect();
        let mut options: Vec<AttackTarget> =
            defending.iter().map(|&s| AttackTarget::Player(s)).collect();
        for group in &self.battlefield.groups {
            let chars = self.compute_characteristics(group);
            if chars.card_types.contains(&CardType::Planeswalker)
                && defending.contains(&self.effective_controller(group))
            {
                options.push(AttackTarget::Planeswalker(group.id));
            }
            if chars.card_types.contains(&CardType::Battle)
                && group
                    .state
                    .protector
                    .is_some_and(|protector| defending.contains(&protector))
            {
                options.push(AttackTarget::Battle(group.id));
            }
        }
        options
    }

    pub(crate) fn settle_combat_entries(&mut self) -> CombatEntrySettling {
        let mut settling = CombatEntrySettling::Unchanged;
        while let Some(entry) = self.pending_combat_entries.first().cloned() {
            let Some(group) = self.battlefield.find(entry.group) else {
                self.pending_combat_entries.remove(0);
                settling = CombatEntrySettling::Changed;
                continue;
            };
            if !self.can_join_combat(entry.group)
                || group.state.attacking.is_none() && matches!(entry.kind, PendingCombat::Reselect)
            {
                self.pending_combat_entries.remove(0);
                settling = CombatEntrySettling::Changed;
                continue;
            }
            let seat = self.effective_controller(group);
            let current = group.state.attacking;
            let locked_to = current.and_then(|t| self.defender_seat_of(t));
            let options = match entry.kind {
                PendingCombat::Attack {
                    fixed: Some(target),
                } => vec![target],
                PendingCombat::Attack { fixed: None } => self.attack_options(seat, None),
                PendingCombat::AttackSeat(defender) => self
                    .attack_options(seat, Some(defender))
                    .into_iter()
                    .filter(|&target| self.defender_seat_of(target) == Some(defender))
                    .collect(),
                PendingCombat::Reselect => self.attack_options(seat, locked_to),
            };
            let only_current = matches!(entry.kind, PendingCombat::Reselect)
                && options.iter().all(|o| Some(*o) == current);
            if options.is_empty() || only_current {
                self.pending_combat_entries.remove(0);
                settling = CombatEntrySettling::Changed;
                continue;
            }
            if let [only] = options[..] {
                self.pending_combat_entries.remove(0);
                self.apply_attack_target(entry, only);
                settling = CombatEntrySettling::Changed;
                continue;
            }
            self.pending_request = Some(DecisionRequest::ChooseAttackTarget {
                seat,
                creature: entry.group,
                options,
            });
            return CombatEntrySettling::Asked;
        }
        settling
    }

    /// An attacked planeswalker or battle is one permanent of its pile.
    pub(crate) fn hold_attacked(&mut self, target: AttackTarget) -> AttackTarget {
        match target {
            AttackTarget::Player(_) => target,
            AttackTarget::Planeswalker(id) => AttackTarget::Planeswalker(self.hold_one(id)),
            AttackTarget::Battle(id) => AttackTarget::Battle(self.hold_one(id)),
        }
    }

    fn apply_attack_target(&mut self, entry: PendingCombatEntry, target: AttackTarget) {
        let Some(defender_seat) = self.defender_seat_of(target) else {
            return;
        };
        let target = self.hold_attacked(target);
        let enters = !matches!(entry.kind, PendingCombat::Reselect);
        let enters_unblocked = enters && self.blocks_are_declared();
        let Some(new_gid) = self.modify_battlefield_state(entry.group, &entry.qty, |s| {
            s.attacking = Some(target);
            s.unblocked |= enters_unblocked;
            s.last_defender = Some(defender_seat);
        }) else {
            return;
        };
        match entry.kind {
            PendingCombat::Attack { .. } | PendingCombat::AttackSeat(_) => {
                if let Some(existing) = self
                    .attacks
                    .iter_mut()
                    .find(|a| a.attacker_group == new_gid)
                {
                    existing.qty += &entry.qty;
                } else {
                    self.attacks.push(AttackDeclaration {
                        attacker_group: new_gid,
                        qty: entry.qty.clone(),
                        target,
                        defender_seat,
                    });
                }
                let name = self.group_name(new_gid);
                self.log_events.push(LogEvent::Note(format!(
                    "{} {} attacking Seat {}",
                    self.pile_text(&name, &entry.qty),
                    if entry.qty == Qty::ONE {
                        "enters"
                    } else {
                        "enter"
                    },
                    defender_seat + 1
                )));
            }
            PendingCombat::Reselect => {
                if let Some(declaration) = self
                    .attacks
                    .iter_mut()
                    .find(|a| a.attacker_group == new_gid)
                {
                    declaration.target = target;
                    declaration.defender_seat = defender_seat;
                }
            }
        }
    }

    pub(crate) fn apply_choose_attack_target(
        &mut self,
        target: AttackTarget,
    ) -> Result<(), DecisionError> {
        let Some(DecisionRequest::ChooseAttackTarget { options, .. }) =
            self.pending_request.clone()
        else {
            return Err(DecisionError::InvalidDecision(
                "Not choosing what a creature attacks".to_string(),
            ));
        };
        if !options.contains(&target) {
            return Err(DecisionError::InvalidDecision(
                "That is not something the creature can attack".to_string(),
            ));
        }
        self.pending_request = None;
        if !self.pending_combat_entries.is_empty() {
            let mut entry = self.pending_combat_entries.remove(0);
            if entry.qty > Qty::ONE && entry.qty <= Qty::from(MOST_ASKED_ONE_BY_ONE) {
                let mut others = entry.clone();
                others.qty -= Qty::ONE;
                entry.qty = Qty::ONE;
                self.pending_combat_entries.insert(0, others);
            }
            self.apply_attack_target(entry, target);
        }
        self.decision_log
            .push(Decision::ChooseAttackTarget { target });
        Ok(())
    }

    pub(crate) fn attack_tax(&self, target: AttackTarget) -> u32 {
        let Some(defender) = self.defender_seat_of(target) else {
            return 0;
        };
        let walker = !matches!(target, AttackTarget::Player(_));
        self.battlefield
            .groups
            .iter()
            .filter(|g| self.effective_controller(g) == defender)
            .map(|g| {
                let chars = self.compute_characteristics(g);
                let each = if walker {
                    chars.attack_tax_walkers
                } else {
                    chars.attack_tax_players
                };
                each.saturating_mul(
                    g.qty
                        .to_usize()
                        .map_or(u32::MAX, |n| n.try_into().unwrap_or(u32::MAX)),
                )
            })
            .fold(0u32, u32::saturating_add)
    }

    pub(crate) fn pay_attack_costs(
        &mut self,
        attacks: &[(GroupId, Qty, AttackTarget)],
        bands: &[Vec<usize>],
    ) -> Result<Payment, DecisionError> {
        let mut total = 0u32;
        for (_, qty, target) in attacks {
            let each = self.attack_tax(*target);
            total = total.saturating_add(
                each.saturating_mul(
                    qty.to_usize()
                        .map_or(u32::MAX, |n| n.try_into().unwrap_or(u32::MAX)),
                ),
            );
        }
        if total == 0 {
            return Ok(Payment::Paid);
        }
        let cost = mtg_ir::mana::ManaCost {
            generic: total as _,
            ..Default::default()
        };
        let seat = self.active_player;
        self.declaring_attackers = attacks
            .iter()
            .map(|(gid, _, _)| *gid)
            .filter(|gid| {
                self.battlefield
                    .find(*gid)
                    .is_some_and(|g| crate::keywords::taps_on_attack(&self.keywords_of(&g.state)))
            })
            .collect();
        let action = Decision::DeclareAttackers {
            attacks: attacks.to_vec(),
            bands: bands.to_vec(),
        };
        let paid = self.pay_for_action(seat, &cost, action);
        if paid != Ok(Payment::ByHand) {
            self.declaring_attackers.clear();
        }
        paid.map_err(|_| {
            DecisionError::InvalidDecision(
                "The cost of attacking with these creatures cannot be paid".to_string(),
            )
        })
    }

    pub(crate) fn defending_player_ref(
        &self,
        pref: &PlayerRef,
        context: &ResolutionContext,
    ) -> Vec<usize> {
        match pref {
            PlayerRef::DefendingPlayer(obj) => self
                .defending_player_of(obj, context)
                .filter(|&seat| !self.players[seat].lost)
                .into_iter()
                .collect(),
            _ => Vec::new(),
        }
    }

    pub(crate) fn block_tax(&self) -> u32 {
        self.battlefield
            .groups
            .iter()
            .map(|g| {
                self.compute_characteristics(g).block_tax.saturating_mul(
                    g.qty
                        .to_usize()
                        .map_or(u32::MAX, |n| n.try_into().unwrap_or(u32::MAX)),
                )
            })
            .fold(0u32, u32::saturating_add)
    }

    pub(crate) fn pay_block_costs(
        &mut self,
        seat: usize,
        each: u32,
        count: u32,
        action: Decision,
    ) -> Result<Payment, DecisionError> {
        let total = each.saturating_mul(count);
        if total == 0 {
            return Ok(Payment::Paid);
        }
        let cost = mtg_ir::mana::ManaCost {
            generic: total as _,
            ..Default::default()
        };
        self.pay_for_action(seat, &cost, action).map_err(|_| {
            DecisionError::InvalidDecision(
                "The cost of blocking with these creatures cannot be paid".to_string(),
            )
        })
    }
}
