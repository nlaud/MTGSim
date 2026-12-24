use crate::combat::{AttackDeclaration, AttackTarget, BlockDeclaration, check_assignment};
use crate::decision::DecisionError;
use crate::decision::{BlockAssignment, Decision, DecisionRequest};
use crate::game::*;
use crate::keywords::{min_blockers, taps_on_attack};
use crate::mana_by_hand::Payment;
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
        bands: Vec<Vec<usize>>,
    ) -> Result<(), DecisionError> {
        let req = self
            .pending_request
            .as_ref()
            .ok_or_else(|| DecisionError::InvalidDecision("No pending request".to_string()))?;
        let DecisionRequest::DeclareAttackers {
            seat: _,
            legal_attackers,
            defenders,
            band_rules,
            ..
        } = req
        else {
            return Err(DecisionError::InvalidDecision(
                "Not declaring attackers".to_string(),
            ));
        };
        let legal_attackers = legal_attackers.clone();
        let defenders = defenders.clone();
        self.check_bands(band_rules, &attacks, &bands)?;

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

        for (gid, needed, wanted) in self.required_attacks(&legal_attackers, &defenders) {
            let required = self
                .battlefield
                .find(gid)
                .is_some_and(|g| self.compute_characteristics(g).attacks_each_combat_if_able);
            let used = declared_by_group.get(&gid).cloned().unwrap_or(Qty::ZERO);
            let names_player = matches!(wanted, crate::combat::AttackTarget::Player(seat)
            if self.battlefield.find(gid).is_some_and(|group| {
                self.compute_characteristics(group)
                    .attacks_players_if_able
                    .contains(&seat)
            }));
            let at_the_player = attacks
                .iter()
                .filter(|(attacker, _, target)| *attacker == gid && *target == wanted)
                .fold(Qty::ZERO, |sum, (_, qty, _)| &sum + qty);
            if names_player && at_the_player < needed {
                return Err(DecisionError::InvalidDecision(
                    "A creature that must attack a player did not attack that player".to_string(),
                ));
            }
            if required && used < needed {
                return Err(DecisionError::InvalidDecision(
                    "A creature that must attack each combat did not attack".to_string(),
                ));
            }
        }

        let had_to_attack: Vec<GroupId> = legal_attackers
            .iter()
            .filter(|gid| {
                self.battlefield.find(**gid).is_some_and(|group| {
                    let chars = self.compute_characteristics(group);
                    chars.attacks_each_combat_if_able || !chars.attacks_players_if_able.is_empty()
                })
            })
            .copied()
            .collect();

        for (gid, _qty, target) in &attacks {
            if let Some(group) = self.battlefield.find(*gid) {
                let goaded_by = self.compute_characteristics(group).goaded_by;
                if !goaded_by.is_empty() {
                    let def_seat = self.attack_target_defender(*target);
                    if goaded_by.contains(&def_seat) {
                        let other_player_exists = defenders.iter().any(|d| {
                            let s = self.attack_target_defender(*d);
                            matches!(d, crate::combat::AttackTarget::Player(_))
                                && !goaded_by.contains(&s)
                        });
                        if other_player_exists {
                            return Err(DecisionError::InvalidDecision(
                                "A goaded creature must attack a player other than the player who goaded it if able"
                                    .to_string(),
                            ));
                        }
                    }
                }
            }
        }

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

        if self.pay_attack_costs(&attacks, &bands)? == Payment::ByHand {
            return Ok(());
        }

        for (index, (gid, qty, target)) in attacks.iter().enumerate() {
            let def_seat = self.attack_target_defender(*target);
            let new_split_id = self.gen_group_id();
            let (mut split, place) = self
                .battlefield
                .split_off_in_place(*gid, qty, new_split_id)
                .ok_or(DecisionError::ObjectNotFound(gid.0))?;
            let attack_taps =
                !split.state.tapped && taps_on_attack(&self.keywords_of(&split.state));
            if attack_taps {
                split.state.tapped = true;
            }
            split.state.attacking = Some(*target);
            split.state.attacked_this_turn = true;
            split.state.band = bands
                .iter()
                .position(|band| band.contains(&index))
                .and_then(|band| u32::try_from(band).ok());
            split.state.last_defender = Some(def_seat);
            split.state.had_to_attack = had_to_attack.contains(gid);
            let new_gid = self.battlefield.put_back(place, split);
            if attack_taps {
                self.emit_becomes_tapped(new_gid, qty.clone());
            }
            match self
                .attacks
                .iter_mut()
                .find(|a| a.attacker_group == new_gid)
            {
                Some(same) => same.qty += qty,
                None => self.attacks.push(AttackDeclaration {
                    attacker_group: new_gid,
                    qty: qty.clone(),
                    target: *target,
                    defender_seat: def_seat,
                }),
            }
            self.combat_defenders_by_attacker.insert(new_gid, def_seat);
            if let AttackTarget::Player(seat) = target {
                self.players_attacked_this_combat.insert(*seat);
            }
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
        if !self.attacks.is_empty() {
            if !self.attacked_this_turn.contains(&self.active_player) {
                self.attacked_this_turn.push(self.active_player);
            }
            self.bump_characteristics_generation();
        }
        self.decision_log
            .push(Decision::DeclareAttackers { attacks, bands });

        if self.attacks.is_empty() {
            self.step = Step::EndOfCombat;
        }
        self.priority_player = Some(self.active_player);
        if !self.ask_exert_attackers() {
            self.ask_enlist_attackers();
        }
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
        for i in 0..blocks.len() {
            self.check_block(&blocks, i, legal_blockers, attackers)?;
        }

        self.check_block_requirements(&blocks, legal_blockers, attackers, block_cost)?;

        let blocker_count = blocks.iter().fold(0u32, |sum, b| {
            sum.saturating_add(
                b.blockers
                    .to_usize()
                    .map_or(u32::MAX, |n| n.try_into().unwrap_or(u32::MAX)),
            )
        });
        let action = Decision::DeclareBlockers {
            blocks: blocks.clone(),
        };
        if self.pay_block_costs(block_seat, block_cost, blocker_count, action)? == Payment::ByHand {
            return Ok(());
        }

        let mut blocked_groups: Vec<GroupId> = Vec::with_capacity(blocks.len());
        for i in 0..blocks.len() {
            let blocked = self.place_block(&blocks, i, block_seat, &blocked_groups)?;
            blocked_groups.push(blocked);
        }

        let new_blockers: Vec<GroupId> = self
            .blocks
            .iter()
            .filter(|b| blocked_groups.contains(&b.attacker_group))
            .map(|b| b.blocker_group)
            .collect();
        self.block_whole_bands(&new_blockers, true, false);

        self.blockers_declared_by.push(block_seat);
        if self.next_block_request().is_none() {
            self.declared_blockers_this_step = true;
            self.emit_unblocked_attackers();
            self.priority_player = Some(self.active_player);
        }
        self.decision_log.push(Decision::DeclareBlockers { blocks });
        Ok(())
    }

    fn check_block(
        &self,
        blocks: &[BlockAssignment],
        i: usize,
        legal_blockers: &[GroupId],
        attackers: &[GroupId],
    ) -> Result<(), DecisionError> {
        let block = &blocks[i];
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
        let even = match (block.blockers.to_i64(), block.attackers.to_i64()) {
            (Some(b), Some(a)) => a > 0 && b >= a && b % a == 0,
            _ => block.blockers == block.attackers,
        };
        if !even {
            return Err(DecisionError::InvalidDecision(
                "Each blocked attacker needs the same number of blockers".to_string(),
            ));
        }
        if !self.can_block_attacker(group, attacker) {
            return Err(DecisionError::InvalidDecision(
                "That creature cannot block that attacker".to_string(),
            ));
        }
        let needed =
            u32::try_from(min_blockers(&self.keywords_of(&attacker.state))).unwrap_or(u32::MAX);
        let per_attacker = blockers_per_attacker(blocks, i, &attacker.qty);
        if per_attacker < needed {
            return Err(DecisionError::InvalidDecision(
                "A creature with menace needs two or more blockers".to_string(),
            ));
        }
        if per_attacker > 1
            && self
                .compute_characteristics(attacker)
                .cant_be_blocked_by_more_than_one
        {
            return Err(DecisionError::InvalidDecision(
                "That creature can't be blocked by more than one creature".to_string(),
            ));
        }
        Ok(())
    }

    fn place_block(
        &mut self,
        blocks: &[BlockAssignment],
        i: usize,
        block_seat: usize,
        blocked_groups: &[GroupId],
    ) -> Result<GroupId, DecisionError> {
        let block = &blocks[i];
        let attacker_pile = self
            .battlefield
            .find(block.attacker)
            .map_or(Qty::ZERO, |g| g.qty.clone());
        let mut target_att_gid = block.attacker;
        if let Some(k) = block.with_block {
            target_att_gid = blocked_groups[k as usize];
        } else if let Some(att_group) = self.battlefield.find(block.attacker)
            && att_group.qty > block.attackers
        {
            let new_att_split_id = self.gen_group_id();
            let (split_att, place) = self
                .battlefield
                .split_off_in_place(block.attacker, &block.attackers, new_att_split_id)
                .ok_or(DecisionError::ObjectNotFound(block.attacker.0))?;
            let new_att_gid =
                self.battlefield
                    .insert_group_at(place, split_att, crate::zone::PilePin::Pinned);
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
        let (mut split, place) = self
            .battlefield
            .split_off_in_place(block.blocker, &block.blockers, new_split_id)
            .ok_or(DecisionError::ObjectNotFound(block.blocker.0))?;
        split.state.blocking = Some(target_att_gid);
        let new_gid = self
            .battlefield
            .insert_group_at(place, split, crate::zone::PilePin::Pinned);
        self.blocks.push(BlockDeclaration {
            blocker_group: new_gid,
            qty: block.blockers.clone(),
            attacker_group: target_att_gid,
        });
        let first_block = self.blocked_attackers.insert(target_att_gid);
        self.set_unblocked(target_att_gid, false);
        let (blocker_name, attacker_name) =
            (self.group_name(new_gid), self.group_name(target_att_gid));
        self.log_events.push(LogEvent::Note(format!(
            "Seat {} blocks {} with {}",
            block_seat + 1,
            attacker_name,
            self.pile_text(&blocker_name, &block.blockers)
        )));
        if self.is_banded(target_att_gid) {
            return Ok(target_att_gid);
        }
        self.game_events.push(crate::events::GameEvent {
            kind: crate::events::GameEventKind::Blocks {
                blocker: new_gid,
                attacker: target_att_gid,
                first: true,
            },
            qty: block.blockers.clone(),
        });
        let blocker_total = blockers_per_attacker(blocks, i, &attacker_pile);
        self.push_becomes_blocked(
            target_att_gid,
            new_gid,
            &block.blockers,
            blocker_total,
            first_block,
        );
        Ok(target_att_gid)
    }

    pub(crate) fn note_becomes_blocked(
        &mut self,
        attacker: GroupId,
        blocker: GroupId,
        qty: &Qty,
        first: bool,
    ) {
        let blockers = self
            .blocks
            .iter()
            .filter(|b| b.attacker_group == attacker)
            .fold(Qty::ZERO, |sum, b| &sum + &b.qty)
            .to_usize()
            .and_then(|n| u32::try_from(n).ok())
            .unwrap_or(u32::MAX);
        self.push_becomes_blocked(attacker, blocker, qty, blockers, first);
    }

    fn push_becomes_blocked(
        &mut self,
        attacker: GroupId,
        blocker: GroupId,
        qty: &Qty,
        blockers: u32,
        first: bool,
    ) {
        self.game_events.push(crate::events::GameEvent {
            kind: crate::events::GameEventKind::BecomesBlocked {
                attacker,
                blocker: Some(blocker),
                blockers,
            },
            qty: qty.clone(),
        });
        if first {
            let attackers = self
                .battlefield
                .find(attacker)
                .map_or(Qty::ONE, |g| g.qty.clone());
            self.game_events.push(crate::events::GameEvent {
                kind: crate::events::GameEventKind::BecomesBlocked {
                    attacker,
                    blocker: None,
                    blockers,
                },
                qty: attackers,
            });
        }
    }

    pub(crate) fn apply_assign_combat_damage(
        &mut self,
        assignments: Vec<crate::combat::DamageAssignment>,
    ) -> Result<(), DecisionError> {
        let Some(DecisionRequest::AssignCombatDamage {
            seat,
            choices,
            first_strike,
        }) = self.pending_request.clone()
        else {
            return Err(DecisionError::InvalidDecision(
                "Not assigning combat damage".to_string(),
            ));
        };
        let now = self.damage_choices(seat, first_strike);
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
        self.damage_assignments
            .get_or_insert_default()
            .extend(assignments.iter().cloned());
        self.damage_divided_by.push(seat);
        self.decision_log
            .push(Decision::AssignCombatDamage { assignments });
        Ok(())
    }
}

impl Game {
    pub(crate) fn set_unblocked(&mut self, attacker: GroupId, unblocked: bool) {
        if let Some(group) = self
            .battlefield
            .groups
            .iter_mut()
            .find(|group| group.id == attacker)
        {
            group.state.unblocked = unblocked;
        }
    }

    pub(crate) fn blocks_are_declared(&self) -> bool {
        match self.step {
            Step::DeclareBlockers => self.declared_blockers_this_step,
            Step::FirstStrikeCombatDamage | Step::CombatDamage | Step::EndOfCombat => true,
            _ => false,
        }
    }

    pub(crate) fn emit_unblocked_attackers(&mut self) {
        let unblocked: Vec<(GroupId, Qty)> = self
            .attacks
            .iter()
            .filter(|a| !self.blocked_attackers.contains(&a.attacker_group))
            .map(|a| (a.attacker_group, a.qty.clone()))
            .collect();
        for (attacker, qty) in unblocked {
            self.set_unblocked(attacker, true);
            self.game_events.push(crate::events::GameEvent {
                kind: crate::events::GameEventKind::Unblocked { attacker },
                qty,
            });
        }
    }
}

fn blockers_per_attacker(blocks: &[BlockAssignment], i: usize, attacker_pile: &Qty) -> u32 {
    let share = |b: &BlockAssignment| match (b.blockers.to_i64(), b.attackers.to_i64()) {
        (Some(x), Some(a)) if a > 0 => u32::try_from(x / a).unwrap_or(u32::MAX),
        _ => u32::MAX,
    };
    let root = blocks[i].with_block.map_or(i, |k| k as usize);
    let same_block = |j: usize, b: &BlockAssignment| {
        if *attacker_pile == Qty::ONE {
            b.attacker == blocks[i].attacker
        } else {
            j == root || b.with_block == Some(root as u32)
        }
    };
    blocks
        .iter()
        .enumerate()
        .filter(|(j, b)| same_block(*j, b))
        .fold(0u32, |sum, (_, b)| sum.saturating_add(share(b)))
}
