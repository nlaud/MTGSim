//! Creatures that join combat without being declared, and attackers that reselect what they
//! attack (rules 506.3, 508.4 and 508.7).
//!
//! An effect that puts a creature onto the battlefield attacking records it here. Once the
//! effect has finished, its controller chooses what it attacks when there is a choice, and the
//! creature becomes an attacking creature. A creature that cannot be one stays on the
//! battlefield and is never considered attacking.

use crate::combat::{AttackDeclaration, AttackTarget};
use crate::decision::{Decision, DecisionError, DecisionRequest};
use crate::game::{Game, LogEvent};
use crate::object::GroupId;
use crate::qty::Qty;
use crate::resolution::ResolutionContext;
use crate::turn::Step;
use mtg_ir::card_type::CardType;
use mtg_ir::effect::{Affected, CombatEntry, DefenderSpec};
use mtg_ir::obj_ref::{ObjRef, PlayerRef};

/// What a creature that waits to join combat will do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PendingCombat {
    /// It becomes an attacking creature. `fixed` is the defender the effect names.
    Attack { fixed: Option<AttackTarget> },
    /// Its controller reselects what it attacks (rule 508.7).
    Reselect,
}

/// A creature waiting for its controller to choose what it attacks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PendingCombatEntry {
    pub group: GroupId,
    pub qty: Qty,
    pub kind: PendingCombat,
}

impl Game {
    /// Whether the game is in a step of the combat phase after attackers are declared.
    fn combat_in_progress(&self) -> bool {
        matches!(
            self.step,
            Step::DeclareAttackers
                | Step::DeclareBlockers
                | Step::FirstStrikeCombatDamage
                | Step::CombatDamage
                | Step::EndOfCombat
        )
    }

    /// Whether a battlefield group can be an attacking or blocking creature now: it is a
    /// creature that is not a battle (rule 506.3a and 506.3f).
    fn can_join_combat(&self, gid: GroupId) -> bool {
        let Some(group) = self.battlefield.find(gid) else {
            return false;
        };
        let chars = self.compute_characteristics(group);
        chars.card_types.contains(&CardType::Creature)
            && !chars.card_types.contains(&CardType::Battle)
    }

    /// The seat that is defending when `target` is attacked (rule 508.5).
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

    /// The defending player of a permanent: the player it attacks, or attacked before it left
    /// combat (rule 508.5).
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
            ObjRef::Result(i) => context
                .steps
                .get(*i)
                .and_then(|r| r.objects.first())
                .and_then(|o| {
                    self.battlefield
                        .find(o.group_id)
                        .and_then(|g| of_state(&g.state))
                }),
        }
    }

    /// The groups an effect puts into combat, with how many of each.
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

    /// Puts permanents into combat as an effect says (rules 506.3, 508.4).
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
                    // Rule 506.3b: only a creature of the attacking player attacks.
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
                        DefenderSpec::Player(player) => {
                            let seats = self.eval_context_player(player, controller, context);
                            // Rules 506.3c, 508.4a and 508.4b: a player who left the game is
                            // not attacked, and neither is the attacking player.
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
                    // Rule 506.3e: it blocks an attacker that attacks its controller, a
                    // planeswalker they control or a battle they protect.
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
                    self.add_block(new_gid, qty, attacker_gid);
                }
            }
        }
    }

    /// Lets the controller of the named attacking creatures reselect what they attack
    /// (rule 508.7).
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

    /// What a creature of `seat` can attack: the opponents still in the game, their
    /// planeswalkers and the battles they protect. Without the option to attack several
    /// players, the choice stays with the defending player of the attackers already declared
    /// (rules 506.2a and 508.7d).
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

    /// Settles the creatures that wait to join combat: asks their controller what they attack
    /// when there is a choice. Returns true when something changed or a request is pending.
    pub(crate) fn settle_combat_entries(&mut self) -> bool {
        let mut changed = false;
        while let Some(entry) = self.pending_combat_entries.first().cloned() {
            let Some(group) = self.battlefield.find(entry.group) else {
                self.pending_combat_entries.remove(0);
                changed = true;
                continue;
            };
            if !self.can_join_combat(entry.group)
                || group.state.attacking.is_none() && matches!(entry.kind, PendingCombat::Reselect)
            {
                self.pending_combat_entries.remove(0);
                changed = true;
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
                PendingCombat::Reselect => self.attack_options(seat, locked_to),
            };
            let only_current = matches!(entry.kind, PendingCombat::Reselect)
                && options.iter().all(|o| Some(*o) == current);
            if options.is_empty() || only_current {
                self.pending_combat_entries.remove(0);
                changed = true;
                continue;
            }
            if let [only] = options[..] {
                self.pending_combat_entries.remove(0);
                self.apply_attack_target(entry, only);
                changed = true;
                continue;
            }
            self.pending_request = Some(DecisionRequest::ChooseAttackTarget {
                seat,
                creature: entry.group,
                options,
            });
            return true;
        }
        changed
    }

    /// Makes the creatures of an entry attack `target`.
    fn apply_attack_target(&mut self, entry: PendingCombatEntry, target: AttackTarget) {
        let Some(defender_seat) = self.defender_seat_of(target) else {
            return;
        };
        let Some(new_gid) = self.modify_battlefield_state(entry.group, &entry.qty, |s| {
            s.attacking = Some(target);
            s.last_defender = Some(defender_seat);
        }) else {
            return;
        };
        match entry.kind {
            PendingCombat::Attack { .. } => {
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
                    "{} enters attacking Seat {}",
                    self.pile_text(&name, &entry.qty),
                    defender_seat + 1
                )));
            }
            PendingCombat::Reselect => {
                // The attacker stays an attacker; only what it attacks changes (rule 508.7a).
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

    /// The controller's choice of what a creature attacks (rules 508.4 and 508.7).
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
            let entry = self.pending_combat_entries.remove(0);
            self.apply_attack_target(entry, target);
        }
        self.decision_log
            .push(Decision::ChooseAttackTarget { target });
        Ok(())
    }

    /// The generic mana each creature costs to attack `target`: the sum of what the permanents
    /// of the defending player ask (rules 508.1h to 508.1j).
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

    /// Pays the cost of attacking with these creatures as they are declared. The total is fixed
    /// once the attackers and their defenders are chosen (rule 508.1h), and a declaration the
    /// player cannot pay for is illegal (rule 508.1).
    pub(crate) fn pay_attack_costs(
        &mut self,
        attacks: &[(GroupId, Qty, AttackTarget)],
    ) -> Result<(), DecisionError> {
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
            return Ok(());
        }
        let cost = mtg_ir::mana::ManaCost {
            generic: total as _,
            ..Default::default()
        };
        let seat = self.active_player;
        if !self.can_afford(seat, &cost) {
            return Err(DecisionError::InvalidDecision(
                "The cost of attacking with these creatures cannot be paid".to_string(),
            ));
        }
        self.auto_pay_mana(seat, &cost, &[])
    }

    /// The defending player named by a player reference, for effects that refer to one.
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

    /// The generic mana each blocking creature costs, summed over every permanent that asks
    /// for one (rules 509.1d to 509.1f).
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

    /// Pays the cost of blocking with `count` creatures as they are declared. A declaration
    /// the player cannot pay for is illegal (rule 509.1).
    pub(crate) fn pay_block_costs(
        &mut self,
        seat: usize,
        each: u32,
        count: u32,
    ) -> Result<(), DecisionError> {
        let total = each.saturating_mul(count);
        if total == 0 {
            return Ok(());
        }
        let cost = mtg_ir::mana::ManaCost {
            generic: total as _,
            ..Default::default()
        };
        if !self.can_afford(seat, &cost) {
            return Err(DecisionError::InvalidDecision(
                "The cost of blocking with these creatures cannot be paid".to_string(),
            ));
        }
        self.auto_pay_mana(seat, &cost, &[])
    }

    /// Checks that every creature that must block if able does, as far as the player can pay
    /// for it (rules 509.1c and 509.1d).
    pub(crate) fn check_block_requirements(
        &self,
        seat: usize,
        blocks: &[crate::decision::BlockAssignment],
        required: &[GroupId],
        block_cost: u32,
    ) -> Result<(), DecisionError> {
        let count = |b: &crate::decision::BlockAssignment| {
            b.blockers
                .to_usize()
                .map_or(u32::MAX, |n| n.try_into().unwrap_or(u32::MAX))
        };
        let declared = blocks.iter().fold(0u32, |s, b| s.saturating_add(count(b)));
        for id in required {
            let Some(group) = self.battlefield.find(*id) else {
                continue;
            };
            let used = blocks
                .iter()
                .filter(|b| b.blocker == *id)
                .fold(Qty::ZERO, |sum, b| &sum + &b.blockers);
            if used >= group.qty {
                continue;
            }
            let more = declared.saturating_add(1);
            let cost = mtg_ir::mana::ManaCost {
                generic: block_cost.saturating_mul(more) as _,
                ..Default::default()
            };
            if block_cost == 0 || self.can_afford(seat, &cost) {
                return Err(DecisionError::InvalidDecision(
                    "A creature that must block if able has to be declared as a blocker"
                        .to_string(),
                ));
            }
        }
        Ok(())
    }
}
