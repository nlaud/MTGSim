//! What a player has to declare in combat (rules 508.1d and 509.1c).
//!
//! A creature that must attack or block does so when it can without breaking a restriction, and
//! no player has to pay a cost for it. The check for blockers looks for a better declaration
//! instead of only refusing a bad one, so there is always a declaration that is accepted.

use crate::combat::AttackTarget;
use crate::decision::{BlockAssignment, DecisionError, DecisionRequest};
use crate::game::Game;
use crate::keywords::{can_block, min_blockers};
use crate::object::{Group, GroupId};
use crate::qty::Qty;

impl Game {
    /// Whether nothing stops this creature from attacking this player, planeswalker or battle.
    fn can_attack_target(&self, attacker: &Group, target: AttackTarget) -> bool {
        match target {
            AttackTarget::Player(seat) => !self
                .compute_characteristics(attacker)
                .cant_attack_players
                .contains(&seat),
            _ => true,
        }
    }

    /// What this creature can attack without a cost.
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

    /// The smallest attack the rules accept: every creature that must attack, attacking
    /// something that costs nothing (rule 508.1d). A creature that can't attack alone takes
    /// another creature with it, and stays home when there is none.
    pub(crate) fn required_attacks(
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
            let chars = self.compute_characteristics(group);
            if !chars.attacks_each_combat_if_able {
                continue;
            }
            if let Some(&target) = self.free_attack_targets(id, defenders).first() {
                alone = chars.cant_attack_alone && group.qty == Qty::ONE;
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

    /// Whether nothing stops this creature from blocking this attacker, apart from how many
    /// creatures block it (rule 509.1b).
    pub(crate) fn can_block_attacker(&self, blocker: &Group, attacker: &Group) -> bool {
        !self.compute_characteristics(attacker).cant_be_blocked
            && can_block(
                &self.keywords_of(&attacker.state),
                &self.keywords_of(&blocker.state),
            )
    }

    fn must_block(&self, id: GroupId) -> bool {
        self.battlefield
            .find(id)
            .is_some_and(|g| self.compute_characteristics(g).blocks_each_combat_if_able)
    }

    /// How many creatures of a pile take no part in these blocks.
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

    /// Takes one creature that does not have to block, for a block on `attacker` together with a
    /// creature of `except`. It comes from the creatures that block nothing, or else from a
    /// block that can go without harm to the other blocks.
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
                && !self.must_block(b.blocker)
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

    /// These blocks with more creatures of the pile `id` blocking `attacker`, if that is legal.
    fn with_more_blocks(
        &self,
        id: GroupId,
        attacker: &Group,
        blocks: &[BlockAssignment],
        legal_blockers: &[GroupId],
    ) -> Option<Vec<BlockAssignment>> {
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
            // A creature that does not have to block makes room.
            let index = blocks.iter().position(|b| {
                b.attacker == attacker.id && b.with_block.is_none() && !self.must_block(b.blocker)
            })?;
            let old = better.remove(index);
            let count = idle.min(old.blockers.clone());
            let rest = &old.blockers - &count;
            better.insert(index, block(id, count.clone(), count, None));
            if rest.is_positive() {
                better.push(block(old.blocker, rest.clone(), rest, None));
            }
            return Some(better);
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

        // Every attacker of the pile is blocked already, so join one of those blocks.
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

    /// A declaration with more of the creatures that must block than this one, if there is one.
    fn better_blocks(
        &self,
        blocks: &[BlockAssignment],
        legal_blockers: &[GroupId],
        attackers: &[GroupId],
    ) -> Option<Vec<BlockAssignment>> {
        legal_blockers
            .iter()
            .filter(|&&id| self.must_block(id))
            .find_map(|&id| {
                attackers
                    .iter()
                    .filter_map(|&a| self.battlefield.find(a))
                    .find_map(|a| self.with_more_blocks(id, a, blocks, legal_blockers))
            })
    }

    /// Checks that every creature that must block does, when it can without breaking a
    /// restriction and without a cost (rule 509.1c).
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

    /// The smallest declaration of attackers or blockers that the rules accept, when the game
    /// waits for one: only the creatures that must attack or block.
    pub fn required_combat_decision(&self) -> Option<crate::decision::Decision> {
        match self.pending_request.as_ref()? {
            DecisionRequest::DeclareAttackers {
                legal_attackers,
                defenders,
                ..
            } => Some(crate::decision::Decision::DeclareAttackers {
                attacks: self.required_attacks(legal_attackers, defenders),
            }),
            DecisionRequest::DeclareBlockers {
                legal_blockers,
                attackers,
                block_cost,
                ..
            } => {
                let mut blocks = Vec::new();
                if *block_cost == 0 {
                    // Each step adds creatures that must block and takes none away.
                    while let Some(better) = self.better_blocks(&blocks, legal_blockers, attackers)
                    {
                        blocks = better;
                    }
                }
                Some(crate::decision::Decision::DeclareBlockers { blocks })
            }
            _ => None,
        }
    }
}
