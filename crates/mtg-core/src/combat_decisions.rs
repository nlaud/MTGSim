//! The decisions of the combat steps: attackers, blockers and combat damage (rules 508 to 510).

use crate::combat::{AttackDeclaration, BlockDeclaration, check_assignment, damage_choice};
use crate::decision::DecisionError;
use crate::decision::{BlockAssignment, Decision, DecisionRequest};
use crate::game::*;
use crate::keywords::{can_block, min_blockers, taps_on_attack};
use crate::object::GroupId;
use crate::qty::Qty;
use crate::turn::Step;

impl Game {
    pub(crate) fn attack_target_defender(&self, target: crate::combat::AttackTarget) -> usize {
        match target {
            crate::combat::AttackTarget::Player(seat) => seat,
            crate::combat::AttackTarget::Planeswalker(pw_gid) => self
                .battlefield
                .find(pw_gid)
                .map(|g| self.effective_controller(g))
                .unwrap_or(0),
            crate::combat::AttackTarget::Battle(b_gid) => self
                .battlefield
                .find(b_gid)
                .and_then(|g| g.state.protector)
                .unwrap_or(0),
        }
    }

    pub(crate) fn apply_declare_attackers(
        &mut self,
        attacks: Vec<(
            crate::object::GroupId,
            crate::qty::Qty,
            crate::combat::AttackTarget,
        )>,
    ) -> Result<(), DecisionError> {
        let req = self
            .pending_request
            .as_ref()
            .ok_or_else(|| DecisionError::InvalidDecision("No pending request".to_string()))?;
        let DecisionRequest::DeclareAttackers {
            seat: _,
            legal_attackers,
            defenders,
            ..
        } = req
        else {
            return Err(DecisionError::InvalidDecision(
                "Not declaring attackers".to_string(),
            ));
        };
        let legal_attackers = legal_attackers.clone();
        let defenders = defenders.clone();

        let mut total_attackers = Qty::ZERO;
        let mut declared_by_group: std::collections::HashMap<GroupId, Qty> =
            std::collections::HashMap::new();
        for (gid, qty, target) in &attacks {
            if !legal_attackers.contains(gid) || !defenders.contains(target) {
                return Err(DecisionError::InvalidDecision(
                    "Illegal attacker or defender".to_string(),
                ));
            }
            let group = self
                .battlefield
                .find(*gid)
                .ok_or(DecisionError::ObjectNotFound(gid.0))?;
            if group.qty < *qty {
                return Err(DecisionError::InsufficientQuantity);
            }
            if let crate::combat::AttackTarget::Player(def_seat) = *target {
                let chars = self.compute_characteristics(group);
                if chars.cant_attack_players.contains(&def_seat) {
                    return Err(DecisionError::InvalidDecision(
                        "That creature cannot attack that player".to_string(),
                    ));
                }
            }
            total_attackers += qty;
            *declared_by_group.entry(*gid).or_insert(Qty::ZERO) += qty;
        }
        for (gid, used) in &declared_by_group {
            let group = self
                .battlefield
                .find(*gid)
                .ok_or(DecisionError::ObjectNotFound(gid.0))?;
            if group.qty < *used {
                return Err(DecisionError::InsufficientQuantity);
            }
        }

        // Rule 802.3a / 508.1b: Restrictions that don't apply to a specific player apply to the
        // entire group of attacking creatures (such as "can't attack alone").
        if total_attackers == Qty::ONE {
            for (gid, qty, _) in &attacks {
                if qty.is_positive()
                    && let Some(group) = self.battlefield.find(*gid)
                    && self.compute_characteristics(group).cant_attack_alone
                {
                    return Err(DecisionError::InvalidDecision(
                        "That creature cannot attack alone".to_string(),
                    ));
                }
            }
        }

        // Rule 802.3a / 508.1d: Creatures that must attack each combat if able must attack some
        // defender they can legally attack, unless no legal attack exists for them.
        let total_legal_creatures = legal_attackers.iter().fold(Qty::ZERO, |sum, &gid| {
            let q = self
                .battlefield
                .find(gid)
                .map(|g| g.qty.clone())
                .unwrap_or(Qty::ZERO);
            sum + q
        });
        for &gid in &legal_attackers {
            if let Some(group) = self.battlefield.find(gid) {
                let chars = self.compute_characteristics(group);
                if chars.attacks_each_combat_if_able {
                    let can_hit_any = defenders.iter().any(|&t| match t {
                        crate::combat::AttackTarget::Player(def_seat) => {
                            !chars.cant_attack_players.contains(&def_seat)
                        }
                        _ => true,
                    });
                    let blocked_by_alone =
                        chars.cant_attack_alone && total_legal_creatures <= Qty::ONE;
                    if can_hit_any && !blocked_by_alone {
                        let used = declared_by_group.get(&gid).cloned().unwrap_or(Qty::ZERO);
                        if used < group.qty {
                            return Err(DecisionError::InvalidDecision(
                                "A creature that must attack each combat did not attack"
                                    .to_string(),
                            ));
                        }
                    }
                }
            }
        }

        // Rule 506.7: a creature had to attack when an effect required it to.
        let had_to_attack: Vec<GroupId> = legal_attackers
            .iter()
            .filter(|gid| {
                self.battlefield.find(**gid).is_some_and(|group| {
                    self.compute_characteristics(group)
                        .attacks_each_combat_if_able
                })
            })
            .copied()
            .collect();

        if !self.config.attack_multiple_players && !attacks.is_empty() {
            let mut chosen_defender: Option<usize> = None;
            for (_gid, _qty, target) in &attacks {
                let def_seat = self.attack_target_defender(*target);
                if let Some(chosen) = chosen_defender {
                    if chosen != def_seat {
                        return Err(DecisionError::InvalidDecision(
                            "Attacking multiple players is not allowed in this format".to_string(),
                        ));
                    }
                } else {
                    chosen_defender = Some(def_seat);
                }
            }
        }

        // Rules 508.1h to 508.1j: the costs to attack are paid before the declaration is final.
        self.pay_attack_costs(&attacks)?;

        for (gid, qty, target) in &attacks {
            let def_seat = self.attack_target_defender(*target);
            let new_split_id = self.gen_group_id();
            let mut split = self
                .battlefield
                .split_off(*gid, qty, new_split_id)
                .ok_or(DecisionError::ObjectNotFound(gid.0))?;
            if taps_on_attack(&self.keywords_of(&split.state)) {
                split.state.tapped = true;
            }
            split.state.attacking = Some(*target);
            split.state.last_defender = Some(def_seat);
            split.state.had_to_attack = had_to_attack.contains(gid);
            // The attackers keep their group id when the whole group attacks, so the
            // Auras and Equipment attached to it stay attached.
            let (keep_id, was_pinned) = (split.id, split.pinned);
            let new_gid = self
                .battlefield
                .insert(split.state, qty.clone(), was_pinned, keep_id);
            self.attacks.push(AttackDeclaration {
                attacker_group: new_gid,
                qty: qty.clone(),
                target: *target,
                defender_seat: def_seat,
            });
            self.combat_defenders_by_attacker.insert(new_gid, def_seat);
            let attacker_name = self.group_name(new_gid);
            self.log_events.push(LogEvent::Note(format!(
                "Seat {} attacks Seat {} with {}",
                self.active_player + 1,
                def_seat + 1,
                self.pile_text(&attacker_name, qty)
            )));
            self.game_events.push(crate::events::GameEvent {
                kind: crate::events::GameEventKind::Attacks {
                    attacker: new_gid,
                    defender_seat: def_seat,
                },
                qty: qty.clone(),
            });
        }

        if !self.attacks.is_empty() {
            let mut defenders: Vec<usize> = Vec::new();
            for a in &self.attacks {
                if !defenders.contains(&a.defender_seat) {
                    defenders.push(a.defender_seat);
                }
            }
            let attacking_player = self.active_player;
            self.game_events.push(crate::events::GameEvent {
                kind: crate::events::GameEventKind::AttackDeclared {
                    attacking_player,
                    defender: None,
                },
                qty: Qty::ONE,
            });
            for d in defenders {
                self.game_events.push(crate::events::GameEvent {
                    kind: crate::events::GameEventKind::AttackDeclared {
                        attacking_player,
                        defender: Some(d),
                    },
                    qty: Qty::ONE,
                });
            }
        }

        self.declared_attackers_this_step = true;
        if !self.attacks.is_empty() && !self.attacked_this_turn.contains(&self.active_player) {
            self.attacked_this_turn.push(self.active_player);
        }
        self.decision_log
            .push(Decision::DeclareAttackers { attacks });

        if self.attacks.is_empty() {
            self.step = Step::EndOfCombat;
        }
        self.priority_player = Some(self.active_player);
        Ok(())
    }

    pub(crate) fn apply_declare_blockers(
        &mut self,
        blocks: Vec<crate::decision::BlockAssignment>,
    ) -> Result<(), DecisionError> {
        let req = self
            .pending_request
            .as_ref()
            .ok_or_else(|| DecisionError::InvalidDecision("No pending request".to_string()))?;
        let DecisionRequest::DeclareBlockers {
            seat: block_seat,
            legal_blockers,
            attackers,
            block_cost,
        } = req
        else {
            return Err(DecisionError::InvalidDecision(
                "Not declaring blockers".to_string(),
            ));
        };
        let block_seat = *block_seat;
        let block_cost = *block_cost;
        let required: Vec<GroupId> = legal_blockers
            .iter()
            .copied()
            .filter(|id| {
                self.battlefield
                    .find(*id)
                    .is_some_and(|g| self.compute_characteristics(g).blocks_each_combat_if_able)
            })
            .collect();
        self.check_block_requirements(block_seat, &blocks, &required, block_cost)?;

        for (i, block) in blocks.iter().enumerate() {
            // A block that joins another blocks that block's attackers.
            if let Some(k) = block.with_block {
                let joined = usize::try_from(k)
                    .ok()
                    .filter(|&k| k < i)
                    .and_then(|k| blocks.get(k));
                let fits = joined.is_some_and(|j| {
                    j.with_block.is_none()
                        && j.attacker == block.attacker
                        && j.attackers == block.attackers
                });
                if !fits {
                    return Err(DecisionError::InvalidDecision(
                        "A block can only join an earlier block on the same attackers".to_string(),
                    ));
                }
            }
            if !legal_blockers.contains(&block.blocker) || !attackers.contains(&block.attacker) {
                return Err(DecisionError::InvalidDecision(
                    "Illegal blocker or attacker".to_string(),
                ));
            }
            let group = self
                .battlefield
                .find(block.blocker)
                .ok_or(DecisionError::ObjectNotFound(block.blocker.0))?;
            let attacker = self
                .battlefield
                .find(block.attacker)
                .ok_or(DecisionError::ObjectNotFound(block.attacker.0))?;
            // Together the blocks use no more of a pile than it holds: each blocker
            // blocks once, and each attacker of a pile is taken by one block (rule
            // 509.1a). A single attacker can take any number of blocks.
            let used = blocks
                .iter()
                .filter(|b| b.blocker == block.blocker)
                .fold(Qty::ZERO, |sum, b| &sum + &b.blockers);
            let taken = blocks
                .iter()
                .filter(|b| b.attacker == block.attacker && b.with_block.is_none())
                .fold(Qty::ZERO, |sum, b| &sum + &b.attackers);
            if group.qty < used
                || attacker.qty < block.attackers
                || (attacker.qty > Qty::ONE && attacker.qty < taken)
            {
                return Err(DecisionError::InsufficientQuantity);
            }
            // Each blocked attacker gets the same number of blockers.
            let even = match (block.blockers.to_i64(), block.attackers.to_i64()) {
                (Some(b), Some(a)) => a > 0 && b >= a && b % a == 0,
                _ => block.blockers == block.attackers,
            };
            if !even {
                return Err(DecisionError::InvalidDecision(
                    "Each blocked attacker needs the same number of blockers".to_string(),
                ));
            }
            if !can_block(
                &self.keywords_of(&attacker.state),
                &self.keywords_of(&group.state),
            ) {
                return Err(DecisionError::InvalidDecision(
                    "That creature cannot block that attacker".to_string(),
                ));
            }
            // Rule 702.111b: an attacker with menace is blocked by two or more creatures.
            // A single attacker takes the blockers of every block on it; the attackers
            // of a pile each take their share of one block and of the blocks joining it.
            let needed = min_blockers(&self.keywords_of(&attacker.state)) as i64;
            let share = |b: &BlockAssignment| match (b.blockers.to_i64(), b.attackers.to_i64()) {
                (Some(b), Some(a)) if a > 0 => b / a,
                _ => i64::MAX,
            };
            let root = block.with_block.map_or(i, |k| k as usize);
            let per_attacker = if attacker.qty == Qty::ONE {
                blocks
                    .iter()
                    .filter(|b| b.attacker == block.attacker)
                    .fold(0i64, |sum, b| sum.saturating_add(share(b)))
            } else {
                blocks
                    .iter()
                    .enumerate()
                    .filter(|(j, b)| *j == root || b.with_block == Some(root as u32))
                    .fold(0i64, |sum, (_, b)| sum.saturating_add(share(b)))
            };
            if per_attacker < needed {
                return Err(DecisionError::InvalidDecision(
                    "A creature with menace needs two or more blockers".to_string(),
                ));
            }
            // Rule 509.1b: an attacker that can't be blocked by more than one creature
            // takes at most one blocker.
            if per_attacker > 1
                && self
                    .compute_characteristics(attacker)
                    .cant_be_blocked_by_more_than_one
            {
                return Err(DecisionError::InvalidDecision(
                    "That creature can't be blocked by more than one creature".to_string(),
                ));
            }
        }

        // The cost of the blockers is paid as they are declared (rules 509.1d to 509.1f).
        let blocker_count = blocks.iter().fold(0u32, |sum, b| {
            sum.saturating_add(
                b.blockers
                    .to_usize()
                    .map_or(u32::MAX, |n| n.try_into().unwrap_or(u32::MAX)),
            )
        });
        self.pay_block_costs(block_seat, block_cost, blocker_count)?;

        // The attackers each block took, by its index in the declaration.
        let mut blocked_groups: Vec<GroupId> = Vec::with_capacity(blocks.len());
        for (i, block) in blocks.iter().enumerate() {
            let single = self
                .battlefield
                .find(block.attacker)
                .is_some_and(|g| g.qty == Qty::ONE);
            // The blocked attackers leave their pile for a group of their own, unless
            // the pile is exactly those attackers. A joining block takes the attackers
            // of the block it joins.
            let mut target_att_gid = block.attacker;
            if let Some(k) = block.with_block {
                target_att_gid = blocked_groups[k as usize];
            } else if let Some(att_group) = self.battlefield.find(block.attacker)
                && att_group.qty > block.attackers
            {
                let new_att_split_id = self.gen_group_id();
                let split_att = self
                    .battlefield
                    .split_off(block.attacker, &block.attackers, new_att_split_id)
                    .ok_or(DecisionError::ObjectNotFound(block.attacker.0))?;
                let new_att_gid = split_att.id;
                self.battlefield.insert(
                    split_att.state,
                    block.attackers.clone(),
                    true,
                    new_att_gid,
                );
                self.bump_characteristics_generation();

                if let Some(pos) = self
                    .attacks
                    .iter()
                    .position(|a| a.attacker_group == block.attacker)
                {
                    self.attacks[pos].qty = &self.attacks[pos].qty - &block.attackers;
                    let target = self.attacks[pos].target;
                    let def_seat = self.attacks[pos].defender_seat;
                    self.attacks.push(AttackDeclaration {
                        attacker_group: new_att_gid,
                        qty: block.attackers.clone(),
                        target,
                        defender_seat: def_seat,
                    });
                }
                target_att_gid = new_att_gid;
            }

            let new_split_id = self.gen_group_id();
            let mut split = self
                .battlefield
                .split_off(block.blocker, &block.blockers, new_split_id)
                .ok_or(DecisionError::ObjectNotFound(block.blocker.0))?;
            split.state.blocking = Some(target_att_gid);
            let new_gid = split.id;
            self.battlefield
                .insert(split.state, block.blockers.clone(), true, new_gid);
            self.blocks.push(BlockDeclaration {
                blocker_group: new_gid,
                qty: block.blockers.clone(),
                attacker_group: target_att_gid,
            });
            let first_block = self.blocked_attackers.insert(target_att_gid);
            let (blocker_name, attacker_name) =
                (self.group_name(new_gid), self.group_name(target_att_gid));
            self.log_events.push(LogEvent::Note(format!(
                "Seat {} blocks {} with {}",
                block_seat + 1,
                attacker_name,
                self.pile_text(&blocker_name, &block.blockers)
            )));
            self.game_events.push(crate::events::GameEvent {
                kind: crate::events::GameEventKind::Blocks {
                    blocker: new_gid,
                    attacker: target_att_gid,
                },
                qty: block.blockers.clone(),
            });
            let blocker_total = total_blockers_on(&blocks, i, single);
            // One event for each blocker (rule 509.3d), and one for the first block of the
            // attacker (rule 509.3c).
            self.game_events.push(crate::events::GameEvent {
                kind: crate::events::GameEventKind::BecomesBlocked {
                    attacker: target_att_gid,
                    blocker: new_gid,
                    first: false,
                    blockers: blocker_total,
                },
                qty: block.blockers.clone(),
            });
            if first_block {
                self.game_events.push(crate::events::GameEvent {
                    kind: crate::events::GameEventKind::BecomesBlocked {
                        attacker: target_att_gid,
                        blocker: new_gid,
                        first: true,
                        blockers: blocker_total,
                    },
                    qty: Qty::ONE,
                });
            }
            blocked_groups.push(target_att_gid);
        }

        // The next defending player declares next. Once all have, the active player
        // gets priority.
        self.blockers_declared_by.push(block_seat);
        if self.next_block_request().is_none() {
            self.declared_blockers_this_step = true;
            self.emit_unblocked_attackers();
            self.priority_player = Some(self.active_player);
        }
        self.decision_log.push(Decision::DeclareBlockers { blocks });
        Ok(())
    }

    pub(crate) fn apply_assign_combat_damage(
        &mut self,
        assignments: Vec<crate::combat::DamageAssignment>,
    ) -> Result<(), DecisionError> {
        let Some(DecisionRequest::AssignCombatDamage {
            choices,
            first_strike,
            ..
        }) = self.pending_request.clone()
        else {
            return Err(DecisionError::InvalidDecision(
                "Not assigning combat damage".to_string(),
            ));
        };
        // The board may have changed since the request, so the choices are taken again.
        let now: Vec<_> = self
            .combat_attackers()
            .iter()
            .filter_map(|a| damage_choice(a, first_strike))
            .collect();
        if now != choices || assignments.len() != choices.len() {
            return Err(DecisionError::InvalidDecision(
                "Divide the damage of each attacker the request lists once".to_string(),
            ));
        }
        for choice in &choices {
            let mut given = assignments.iter().filter(|a| a.attacker == choice.attacker);
            let (Some(assignment), None) = (given.next(), given.next()) else {
                return Err(DecisionError::InvalidDecision(
                    "Divide the damage of each attacker the request lists once".to_string(),
                ));
            };
            check_assignment(choice, assignment).map_err(DecisionError::InvalidDecision)?;
        }
        self.damage_assignments = Some(assignments.clone());
        self.decision_log
            .push(Decision::AssignCombatDamage { assignments });
        Ok(())
    }
}

impl Game {
    /// Rule 509.3g: once blockers are declared, each attacker that no creature blocks is unblocked.
    pub(crate) fn emit_unblocked_attackers(&mut self) {
        let unblocked: Vec<(GroupId, Qty)> = self
            .attacks
            .iter()
            .filter(|a| !self.blocked_attackers.contains(&a.attacker_group))
            .map(|a| (a.attacker_group, a.qty.clone()))
            .collect();
        for (attacker, qty) in unblocked {
            self.game_events.push(crate::events::GameEvent {
                kind: crate::events::GameEventKind::Unblocked { attacker },
                qty,
            });
        }
    }
}

/// How many creatures block the attacker that block `i` is on, counting every block on a
/// single attacker, or the block and those joining it for a pile (rule 509.3e).
fn total_blockers_on(blocks: &[crate::decision::BlockAssignment], i: usize, single: bool) -> u32 {
    let share =
        |b: &crate::decision::BlockAssignment| match (b.blockers.to_i64(), b.attackers.to_i64()) {
            (Some(x), Some(a)) if a > 0 => u32::try_from(x / a).unwrap_or(u32::MAX),
            _ => u32::MAX,
        };
    let root = blocks[i].with_block.map_or(i, |k| k as usize);
    blocks
        .iter()
        .enumerate()
        .filter(|(j, b)| {
            if single {
                b.attacker == blocks[i].attacker
            } else {
                *j == root || b.with_block == Some(root as u32)
            }
        })
        .fold(0u32, |sum, (_, b)| sum.saturating_add(share(b)))
}
