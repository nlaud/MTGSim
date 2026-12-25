use crate::combat::AttackTarget;
use crate::continuous::ComputedCharacteristics;
use crate::decision::{BlockAssignment, DecisionError, DecisionRequest};
use crate::game::Game;
use crate::keywords::{
    can_block, can_block_fear, can_block_horsemanship, can_block_intimidate, can_block_shadow,
    can_block_skulk, landwalk_stops_blocks, min_blockers,
};
use crate::object::{Group, GroupId};
use crate::qty::Qty;

fn requirements_obeyed(chars: &ComputedCharacteristics, target: AttackTarget) -> usize {
    let attacks = usize::from(chars.attacks_each_combat_if_able);
    let AttackTarget::Player(seat) = target else {
        return attacks;
    };
    let away_from_goaders = chars.goaded_by.iter().filter(|by| **by != seat).count();
    let at_named_player = chars.attacks_players_if_able.contains(&seat);
    attacks + away_from_goaders + usize::from(at_named_player)
}

impl Game {
    fn can_attack_target(&self, attacker: &Group, target: AttackTarget) -> bool {
        match target {
            AttackTarget::Player(seat) => !self
                .compute_characteristics(attacker)
                .cant_attack_players
                .contains(&seat),
            _ => true,
        }
    }

    fn free_attack_targets(&self, id: GroupId, defenders: &[AttackTarget]) -> Vec<AttackTarget> {
        let Some(group) = self.battlefield.find(id) else {
            return Vec::new();
        };
        defenders
            .iter()
            .copied()
            .filter(|&t| self.can_attack_target(group, t) && self.attack_tax(t) == 0)
            .collect()
    }

    fn best_free_target(
        &self,
        attacker: &Group,
        defenders: &[AttackTarget],
    ) -> Option<(usize, AttackTarget)> {
        let chars = self.compute_characteristics(attacker);
        let mut best: Option<(usize, AttackTarget)> = None;
        for target in self.free_attack_targets(attacker.id, defenders) {
            let obeyed = requirements_obeyed(&chars, target);
            if obeyed > best.map_or(0, |(most, _)| most) {
                best = Some((obeyed, target));
            }
        }
        best
    }

    fn requirements_obeyed_by(&self, attacks: &[(GroupId, Qty, AttackTarget)]) -> Qty {
        attacks.iter().fold(Qty::ZERO, |sum, (id, qty, target)| {
            let each = self.battlefield.find(*id).map_or(0, |group| {
                requirements_obeyed(&self.compute_characteristics(group), *target)
            });
            &sum + &(qty * &Qty::from(each))
        })
    }

    fn targets_of_defender(&self, defenders: &[AttackTarget], seat: usize) -> Vec<AttackTarget> {
        defenders
            .iter()
            .copied()
            .filter(|target| self.attack_target_defender(*target) == seat)
            .collect()
    }

    pub(crate) fn required_attacks(
        &self,
        legal_attackers: &[GroupId],
        defenders: &[AttackTarget],
    ) -> Vec<(GroupId, Qty, AttackTarget)> {
        if self.config.attack_multiple_players {
            return self.required_attacks_among(legal_attackers, defenders);
        }
        let mut best = (Qty::ZERO, Vec::new());
        for seat in 0..self.players.len() {
            let targets = self.targets_of_defender(defenders, seat);
            let attacks = self.required_attacks_among(legal_attackers, &targets);
            let obeyed = self.requirements_obeyed_by(&attacks);
            if obeyed > best.0 {
                best = (obeyed, attacks);
            }
        }
        best.1
    }

    fn required_attacks_among(
        &self,
        legal_attackers: &[GroupId],
        defenders: &[AttackTarget],
    ) -> Vec<(GroupId, Qty, AttackTarget)> {
        let mut attacks = Vec::new();
        let mut alone = false;
        for &id in legal_attackers {
            let Some(group) = self.battlefield.find(id) else {
                continue;
            };
            if let Some((_, target)) = self.best_free_target(group, defenders) {
                alone =
                    group.qty == Qty::ONE && self.compute_characteristics(group).cant_attack_alone;
                attacks.push((id, group.qty.clone(), target));
            }
        }
        if attacks.len() == 1 && alone {
            let first = attacks[0].0;
            let partner = legal_attackers
                .iter()
                .filter(|&&id| id != first)
                .find_map(|&id| {
                    let target = *self.free_attack_targets(id, defenders).first()?;
                    Some((id, Qty::ONE, target))
                });
            match partner {
                Some(partner) => attacks.push(partner),
                None => attacks.clear(),
            }
        }
        attacks
    }

    pub(crate) fn check_attack_requirements(
        &self,
        attacks: &[(GroupId, Qty, AttackTarget)],
        legal_attackers: &[GroupId],
        defenders: &[AttackTarget],
    ) -> Result<(), DecisionError> {
        let mut defenders = defenders.to_vec();
        if !self.config.attack_multiple_players {
            let required = self.required_attacks(legal_attackers, &defenders);
            if self.requirements_obeyed_by(attacks) < self.requirements_obeyed_by(&required) {
                return Err(DecisionError::InvalidDecision(
                    "More creatures could attack as they must".to_string(),
                ));
            }
            if let Some((_, _, target)) = attacks.first() {
                defenders =
                    self.targets_of_defender(&defenders, self.attack_target_defender(*target));
            }
        }
        let must_attack = self.required_attacks_among(legal_attackers, &defenders);
        for &id in legal_attackers {
            let Some(group) = self.battlefield.find(id) else {
                continue;
            };
            let Some((most, _)) = self.best_free_target(group, &defenders) else {
                continue;
            };
            let chars = self.compute_characteristics(group);
            let mut attacking = Qty::ZERO;
            for (_, qty, target) in attacks.iter().filter(|(attacker, _, _)| *attacker == id) {
                if requirements_obeyed(&chars, *target) < most {
                    return Err(DecisionError::InvalidDecision(
                        if chars.goaded_by.is_empty() {
                            "A creature that must attack a player did not attack that player"
                        } else {
                            "A goaded creature must attack a player other than the player who goaded it if able"
                        }
                        .to_string(),
                    ));
                }
                attacking += qty;
            }
            let needed = must_attack
                .iter()
                .find(|(attacker, _, _)| *attacker == id)
                .map_or(&Qty::ZERO, |(_, qty, _)| qty);
            if attacking < *needed {
                return Err(DecisionError::InvalidDecision(
                    "A creature that must attack each combat did not attack".to_string(),
                ));
            }
        }
        Ok(())
    }

    pub(crate) fn can_block_attacker(&self, blocker: &Group, attacker: &Group) -> bool {
        let att_chars = self.compute_characteristics(attacker);
        if att_chars.cant_be_blocked || !self.sectors_allow_block(blocker, attacker) {
            return false;
        }
        let blk_chars = self.compute_characteristics(blocker);
        if attacker.state.ring_bearer_for == Some(att_chars.controller) {
            if let (Some(bp), Some(ap)) = (blk_chars.power, att_chars.power)
                && bp > ap
            {
                return false;
            }
        }
        if !can_block(&att_chars.keywords, &blk_chars.keywords)
            || !can_block_fear(&att_chars, &blk_chars)
            || !can_block_horsemanship(&att_chars, &blk_chars)
            || !can_block_shadow(&att_chars, &blk_chars)
            || !can_block_skulk(&att_chars, &blk_chars)
        {
            return false;
        }
        if !can_block_intimidate(
            &att_chars.keywords,
            &att_chars.colors,
            &blk_chars.card_types,
            &blk_chars.colors,
        ) {
            return false;
        }
        !landwalk_stops_blocks(self, &att_chars, blk_chars.controller)
            && !self.permanent_protected_from(attacker, blocker.id)
    }

    fn must_block(&self, id: GroupId) -> bool {
        self.battlefield
            .find(id)
            .is_some_and(|g| self.compute_characteristics(g).blocks_each_combat_if_able)
    }

    fn requirements_obeyed_by_block(&self, blocker: GroupId, attacker: GroupId) -> usize {
        usize::from(self.must_block(blocker))
            + usize::from(self.named_attackers(blocker).contains(&attacker))
    }

    fn requirements_obeyed_by_blocks(&self, blocks: &[BlockAssignment]) -> Qty {
        blocks.iter().fold(Qty::ZERO, |sum, b| {
            let each = Qty::from(self.requirements_obeyed_by_block(b.blocker, b.attacker));
            &sum + &(&b.blockers * &each)
        })
    }

    fn idle_blockers(&self, id: GroupId, blocks: &[BlockAssignment]) -> Qty {
        let used = blocks
            .iter()
            .filter(|b| b.blocker == id)
            .fold(Qty::ZERO, |sum, b| &sum + &b.blockers);
        match self.battlefield.find(id) {
            Some(group) if group.qty > used => &group.qty - &used,
            _ => Qty::ZERO,
        }
    }

    fn take_block_partner(
        &self,
        attacker: &Group,
        except: GroupId,
        blocks: &mut Vec<BlockAssignment>,
        legal_blockers: &[GroupId],
    ) -> Option<GroupId> {
        let fits = |id: GroupId| {
            id != except
                && self
                    .battlefield
                    .find(id)
                    .is_some_and(|g| self.can_block_attacker(g, attacker))
        };
        if let Some(&id) = legal_blockers
            .iter()
            .find(|&&id| fits(id) && self.idle_blockers(id, blocks).is_positive())
        {
            return Some(id);
        }
        let index = blocks.iter().enumerate().position(|(i, b)| {
            fits(b.blocker)
                && !self.named_attackers(b.blocker).contains(&b.attacker)
                && b.with_block.is_none()
                && !blocks.iter().any(|o| o.with_block == Some(i as u32))
                && self
                    .battlefield
                    .find(b.attacker)
                    .is_some_and(|a| min_blockers(&self.keywords_of(&a.state)) <= 1)
        })?;
        let freed = blocks.remove(index);
        for b in blocks.iter_mut() {
            b.with_block = b
                .with_block
                .map(|k| if k as usize > index { k - 1 } else { k });
        }
        Some(freed.blocker)
    }

    fn with_more_blocks(
        &self,
        id: GroupId,
        attacker: &Group,
        blocks: &[BlockAssignment],
        legal_blockers: &[GroupId],
        other_attackers: &mut Vec<GroupId>,
    ) -> Option<Vec<BlockAssignment>> {
        other_attackers.retain(|other| *other != attacker.id);
        let idle = self.idle_blockers(id, blocks);
        let blocker = self.battlefield.find(id)?;
        if !idle.is_positive() || !self.can_block_attacker(blocker, attacker) {
            return None;
        }
        let needed = min_blockers(&self.keywords_of(&attacker.state));
        let only_one = self
            .compute_characteristics(attacker)
            .cant_be_blocked_by_more_than_one;
        if only_one && needed > 1 {
            return None;
        }
        let block = |blocker, blockers: Qty, attackers: Qty, with_block| BlockAssignment {
            blocker,
            blockers,
            attacker: attacker.id,
            attackers,
            with_block,
        };
        let mut better = blocks.to_vec();
        let taken = blocks
            .iter()
            .filter(|b| b.attacker == attacker.id && b.with_block.is_none())
            .fold(Qty::ZERO, |sum, b| &sum + &b.attackers);
        let free = if attacker.qty > taken {
            &attacker.qty - &taken
        } else {
            Qty::ZERO
        };

        if only_one {
            if free.is_positive() {
                let count = idle.min(free);
                better.push(block(id, count.clone(), count, None));
                return Some(better);
            }
            let index = blocks
                .iter()
                .position(|b| b.attacker == attacker.id && b.with_block.is_none())?;
            let old = better.remove(index);
            let count = idle.min(old.blockers.clone());
            let rest = &old.blockers - &count;
            better.insert(index, block(id, count.clone(), count, None));
            if rest.is_positive() {
                better.push(block(old.blocker, rest.clone(), rest, None));
            }
            let moved = self.move_block_elsewhere(&old, &better, legal_blockers, other_attackers);
            return Some(moved.unwrap_or(better));
        }

        if free.is_positive() {
            if needed > 1 && idle == Qty::ONE {
                let partner = self.take_block_partner(attacker, id, &mut better, legal_blockers)?;
                let root = better.len() as u32;
                better.push(block(id, Qty::ONE, Qty::ONE, None));
                better.push(block(partner, Qty::ONE, Qty::ONE, Some(root)));
            } else {
                better.push(block(id, idle, Qty::ONE, None));
            }
            return Some(better);
        }

        let root = blocks.iter().position(|b| {
            b.attacker == attacker.id && b.with_block.is_none() && b.attackers <= idle
        })?;
        let attackers = blocks[root].attackers.clone();
        let count = if attackers == Qty::ONE {
            idle
        } else {
            attackers.clone()
        };
        better.push(block(id, count, attackers, Some(root as u32)));
        Some(better)
    }

    fn move_block_elsewhere(
        &self,
        old: &BlockAssignment,
        blocks: &[BlockAssignment],
        legal_blockers: &[GroupId],
        other_attackers: &mut Vec<GroupId>,
    ) -> Option<Vec<BlockAssignment>> {
        let obeyed = self.requirements_obeyed_by_block(old.blocker, old.attacker);
        if obeyed == 0 {
            return None;
        }
        let without_it = self.requirements_obeyed_by_blocks(blocks);
        for id in other_attackers.clone() {
            if !other_attackers.contains(&id)
                || self.requirements_obeyed_by_block(old.blocker, id) < obeyed
            {
                continue;
            }
            let moved = self.battlefield.find(id).and_then(|attacker| {
                self.with_more_blocks(
                    old.blocker,
                    attacker,
                    blocks,
                    legal_blockers,
                    other_attackers,
                )
            });
            if let Some(moved) = moved
                && self.requirements_obeyed_by_blocks(&moved) > without_it
            {
                return Some(moved);
            }
        }
        None
    }

    fn named_attackers(&self, blocker: GroupId) -> Vec<GroupId> {
        self.battlefield
            .find(blocker)
            .map(|g| self.compute_characteristics(g).must_block.clone())
            .unwrap_or_default()
    }

    fn without_blocks_elsewhere(
        &self,
        id: GroupId,
        named: &[GroupId],
        blocks: &[BlockAssignment],
    ) -> Vec<BlockAssignment> {
        let root = |index: usize| blocks[index].with_block.map_or(index, |k| k as usize);
        let left: Vec<usize> = blocks
            .iter()
            .enumerate()
            .filter(|(_, b)| b.blocker == id && !named.contains(&b.attacker))
            .map(|(index, _)| root(index))
            .collect();
        let needs_company = |b: &BlockAssignment| {
            self.battlefield
                .find(b.attacker)
                .is_some_and(|a| min_blockers(&self.keywords_of(&a.state)) > 1)
        };
        let mut kept: Vec<BlockAssignment> = Vec::new();
        let mut new_roots: Vec<(usize, u32)> = Vec::new();
        for (index, block) in blocks.iter().enumerate() {
            let old_root = root(index);
            let gang_changed = left.contains(&old_root);
            if gang_changed && (block.blocker == id || needs_company(block)) {
                continue;
            }
            let with_block = new_roots
                .iter()
                .find(|(old, _)| *old == old_root)
                .map(|(_, new)| *new);
            if with_block.is_none() {
                new_roots.push((old_root, kept.len() as u32));
            }
            kept.push(BlockAssignment {
                with_block,
                ..block.clone()
            });
        }
        kept
    }

    fn block_of_named_attacker(
        &self,
        id: GroupId,
        blocks: &[BlockAssignment],
        legal_blockers: &[GroupId],
        attackers: &[GroupId],
    ) -> Option<Vec<BlockAssignment>> {
        let named = self.named_attackers(id);
        if named.is_empty() {
            return None;
        }
        let kept = self.without_blocks_elsewhere(id, &named, blocks);
        let obeyed = self.requirements_obeyed_by_blocks(blocks);
        named
            .iter()
            .filter(|a| attackers.contains(a))
            .filter_map(|a| self.battlefield.find(*a))
            .filter_map(|a| {
                self.with_more_blocks(id, a, &kept, legal_blockers, &mut attackers.to_vec())
            })
            .find(|better| self.requirements_obeyed_by_blocks(better) > obeyed)
    }

    fn better_blocks(
        &self,
        blocks: &[BlockAssignment],
        legal_blockers: &[GroupId],
        attackers: &[GroupId],
    ) -> Option<Vec<BlockAssignment>> {
        let named = legal_blockers
            .iter()
            .find_map(|&id| self.block_of_named_attacker(id, blocks, legal_blockers, attackers));
        if named.is_some() {
            return named;
        }
        let obeyed = self.requirements_obeyed_by_blocks(blocks);
        legal_blockers
            .iter()
            .filter(|&&id| self.must_block(id))
            .find_map(|&id| {
                attackers
                    .iter()
                    .filter_map(|&a| self.battlefield.find(a))
                    .filter_map(|a| {
                        self.with_more_blocks(
                            id,
                            a,
                            blocks,
                            legal_blockers,
                            &mut attackers.to_vec(),
                        )
                    })
                    .find(|better| self.requirements_obeyed_by_blocks(better) > obeyed)
            })
    }

    fn required_blocks(
        &self,
        legal_blockers: &[GroupId],
        attackers: &[GroupId],
    ) -> Vec<BlockAssignment> {
        let must_block_units: usize = legal_blockers
            .iter()
            .filter(|&&id| self.must_block(id) || !self.named_attackers(id).is_empty())
            .filter_map(|&id| self.battlefield.find(id))
            .map(|g| g.qty.to_usize().unwrap_or(usize::MAX))
            .fold(0, usize::saturating_add);
        std::iter::successors(Some(Vec::new()), |blocks| {
            self.better_blocks(blocks, legal_blockers, attackers)
        })
        .take(must_block_units.saturating_mul(2).saturating_add(1))
        .last()
        .unwrap_or_default()
    }

    pub(crate) fn check_block_requirements(
        &self,
        blocks: &[BlockAssignment],
        legal_blockers: &[GroupId],
        attackers: &[GroupId],
        block_cost: u32,
    ) -> Result<(), DecisionError> {
        if block_cost == 0
            && self
                .better_blocks(blocks, legal_blockers, attackers)
                .is_some()
        {
            return Err(DecisionError::InvalidDecision(
                "A creature that must block if able has to be declared as a blocker".to_string(),
            ));
        }
        Ok(())
    }

    pub fn required_combat_decision(&self) -> Option<crate::decision::Decision> {
        match self.pending_request.as_ref()? {
            DecisionRequest::DeclareAttackers {
                legal_attackers,
                defenders,
                ..
            } => Some(crate::decision::Decision::DeclareAttackers {
                attacks: self.required_attacks(legal_attackers, defenders),
                bands: Vec::new(),
            }),
            DecisionRequest::DeclareBlockers {
                legal_blockers,
                attackers,
                block_cost,
                ..
            } => {
                let blocks = if *block_cost == 0 {
                    self.required_blocks(legal_blockers, attackers)
                } else {
                    Vec::new()
                };
                Some(crate::decision::Decision::DeclareBlockers { blocks })
            }
            _ => None,
        }
    }
}
