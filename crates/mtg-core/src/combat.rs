use crate::decision::DecisionRequest;
pub use crate::events::{CombatDamageEvent, CombatDamageTarget};
use crate::game::Game;
use crate::keywords::{can_block, has_deathtouch, has_first_strike_damage, has_trample};
use crate::object::{Group, GroupId};
use crate::qty::Qty;
use mtg_ir::keyword::KeywordId;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug)]
pub enum CombatMove {
    To(GroupId),
    Left(GroupId),
}

#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, ts_rs::TS,
)]
#[serde(tag = "kind", content = "value", rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum AttackTarget {
    Player(usize),
    Planeswalker(GroupId),
    Battle(GroupId),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct AttackDeclaration {
    pub attacker_group: GroupId,
    pub qty: Qty,
    pub target: AttackTarget,
    pub defender_seat: usize,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct BlockDeclaration {
    pub blocker_group: GroupId,
    pub qty: Qty,
    pub attacker_group: GroupId,
}

pub struct CombatantInfo {
    pub group_id: GroupId,
    pub qty: Qty,
    pub power: i32,
    pub toughness: i32,
    pub keywords: Vec<KeywordId>,
    pub marked_damage: i32,
    pub struck_first: bool,
}

pub struct AttackerInCombat {
    pub info: CombatantInfo,
    pub target: AttackTarget,
    pub defender_seat: usize,
    pub blocked: bool,
    pub blockers: Vec<CombatantInfo>,
    pub assignment: Option<DamageAssignment>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct CopyDamage {
    pub copies: Qty,
    pub each: i32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct BlockerDamage {
    pub blocker: GroupId,
    pub split: Vec<CopyDamage>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct DamageAssignment {
    pub attacker: GroupId,
    pub blockers: Vec<BlockerDamage>,
    pub player: i32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct BlockerShare {
    pub blocker: GroupId,
    pub copies: Qty,
    pub lethal: i32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct DamageChoice {
    pub attacker: GroupId,
    pub attackers: Qty,
    pub power: i32,
    pub trample: bool,
    pub deathtouch: bool,
    pub defender_seat: usize,
    pub blockers: Vec<BlockerShare>,
    pub suggested: DamageAssignment,
}

fn shares(attacker: &AttackerInCombat) -> Vec<BlockerShare> {
    let a = &attacker.info;
    let deathtouch = has_deathtouch(&a.keywords);
    attacker
        .blockers
        .iter()
        .map(|b| {
            let left = (b.toughness - b.marked_damage).max(0);
            BlockerShare {
                blocker: b.group_id,
                copies: b.qty.div_whole(&a.qty).unwrap_or(Qty::ONE).max(Qty::ONE),
                lethal: if deathtouch { left.min(1) } else { left },
            }
        })
        .collect()
}

fn suggested_assignment(attacker: &AttackerInCombat, shares: &[BlockerShare]) -> DamageAssignment {
    let a = &attacker.info;
    let mut remaining = a.power.max(0);
    let mut blockers: Vec<BlockerDamage> = Vec::new();
    for share in shares {
        let mut split = Vec::new();
        let mut left = share.copies.clone();
        if share.lethal > 0 && remaining > 0 {
            let full = Qty::from(remaining / share.lethal).min(left.clone());
            if full.is_positive() {
                split.push(CopyDamage {
                    copies: full.clone(),
                    each: share.lethal,
                });
                left = &left - &full;
                let used = full.to_i64().unwrap_or(0) * i64::from(share.lethal);
                remaining -= i32::try_from(used).unwrap_or(remaining);
            }
            if left.is_positive() && remaining > 0 && remaining < share.lethal {
                split.push(CopyDamage {
                    copies: Qty::ONE,
                    each: remaining,
                });
                left = &left - &Qty::ONE;
                remaining = 0;
            }
        }
        if left.is_positive() {
            split.push(CopyDamage {
                copies: left,
                each: 0,
            });
        }
        blockers.push(BlockerDamage {
            blocker: share.blocker,
            split,
        });
    }
    let mut player = 0;
    if remaining > 0 {
        if has_trample(&a.keywords) {
            player = remaining;
        } else {
            let last = blockers.iter_mut().rev().find_map(|b| {
                let i = b.split.iter().rposition(|c| c.each > 0)?;
                Some((b, i))
            });
            match last {
                Some((b, i)) => give_one_more(&mut b.split, i, remaining),
                None => {
                    if let Some(b) = blockers.first_mut() {
                        give_one_more(&mut b.split, 0, remaining);
                    }
                }
            }
        }
    }
    DamageAssignment {
        attacker: a.group_id,
        blockers,
        player,
    }
}

fn give_one_more(split: &mut Vec<CopyDamage>, i: usize, extra: i32) {
    let Some(entry) = split.get_mut(i) else {
        return;
    };
    let each = entry.each + extra;
    if entry.copies == Qty::ONE {
        entry.each = each;
    } else {
        entry.copies = &entry.copies - &Qty::ONE;
        split.insert(
            i + 1,
            CopyDamage {
                copies: Qty::ONE,
                each,
            },
        );
    }
}

pub fn damage_choice(attacker: &AttackerInCombat, is_first_strike: bool) -> Option<DamageChoice> {
    let a = &attacker.info;
    if !deals_damage_now(a, is_first_strike) || a.power <= 0 || !attacker.blocked {
        return None;
    }
    let shares = shares(attacker);
    let copies = shares.iter().fold(Qty::ZERO, |sum, s| &sum + &s.copies);
    let trample = has_trample(&a.keywords);
    if shares.is_empty() || (copies <= Qty::ONE && !trample) {
        return None;
    }
    let suggested = suggested_assignment(attacker, &shares);
    Some(DamageChoice {
        attacker: a.group_id,
        attackers: a.qty.clone(),
        power: a.power,
        trample,
        deathtouch: has_deathtouch(&a.keywords),
        defender_seat: attacker.defender_seat,
        blockers: shares,
        suggested,
    })
}

pub fn check_assignment(
    choice: &DamageChoice,
    assignment: &DamageAssignment,
) -> Result<(), String> {
    if assignment.attacker != choice.attacker {
        return Err("The division is for another attacker".to_string());
    }
    if assignment.blockers.len() != choice.blockers.len() {
        return Err("The division must name each blocker once".to_string());
    }
    let mut total = Qty::from(assignment.player);
    let mut all_lethal = true;
    for share in &choice.blockers {
        let mut named = assignment
            .blockers
            .iter()
            .filter(|b| b.blocker == share.blocker);
        let (Some(part), None) = (named.next(), named.next()) else {
            return Err("The division must name each blocker once".to_string());
        };
        let mut copies = Qty::ZERO;
        for c in &part.split {
            if c.each < 0 || c.copies.is_negative() {
                return Err("Damage cannot be less than nothing".to_string());
            }
            copies += &c.copies;
            total += &(&c.copies * &Qty::from(c.each));
            if c.copies.is_positive() && c.each < share.lethal {
                all_lethal = false;
            }
        }
        if copies != share.copies {
            return Err("The division must cover each blocking creature once".to_string());
        }
    }
    if assignment.player < 0 {
        return Err("Damage cannot be less than nothing".to_string());
    }
    if total != Qty::from(choice.power) {
        return Err(format!(
            "The division must assign exactly {} damage",
            choice.power
        ));
    }
    if assignment.player > 0 && !choice.trample {
        return Err("Only an attacker with trample assigns damage to the player".to_string());
    }
    if assignment.player > 0 && !all_lethal {
        return Err(
            "Each blocking creature needs lethal damage before the rest tramples over".to_string(),
        );
    }
    Ok(())
}

fn deals_damage_now(creature: &CombatantInfo, is_first_strike: bool) -> bool {
    if is_first_strike {
        has_first_strike_damage(&creature.keywords)
    } else {
        !creature.struck_first || creature.keywords.contains(&KeywordId::DoubleStrike)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DamageHit {
    pub source: GroupId,
    pub target: CombatDamageTarget,
    pub count: Qty,
    pub each: Qty,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DamageMark {
    pub target: GroupId,
    pub count: Qty,
    pub each: i32,
    pub deathtouch: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CombatDamage {
    pub events: Vec<CombatDamageEvent>,
    pub hits: Vec<DamageHit>,
    pub marks: Vec<DamageMark>,
}

impl CombatDamage {
    fn add_hits(&mut self, source: GroupId, target: CombatDamageTarget, count: Qty, each: i32) {
        let each = Qty::from(each);
        let amount = &count * &each;
        if amount.is_zero() {
            return;
        }
        self.hits.push(DamageHit {
            source,
            target,
            count,
            each,
        });
        if let Some(event) = self
            .events
            .iter_mut()
            .find(|e| e.source == source && e.target == target)
        {
            event.amount += &amount;
        } else {
            self.events.push(CombatDamageEvent {
                source,
                target,
                amount,
            });
        }
    }
}

fn add_mark(marks: &mut Vec<DamageMark>, target: GroupId, count: Qty, each: i32, deathtouch: bool) {
    if each <= 0 || count.is_zero() {
        return;
    }
    if let Some(mark) = marks
        .iter_mut()
        .find(|m| m.target == target && m.each == each && m.deathtouch == deathtouch)
    {
        mark.count += &count;
    } else {
        marks.push(DamageMark {
            target,
            count,
            each,
            deathtouch,
        });
    }
}

pub fn assign_combat_damage(attackers: &[AttackerInCombat], is_first_strike: bool) -> CombatDamage {
    let mut damage = CombatDamage::default();

    for attacker in attackers {
        let a = &attacker.info;
        let units = a.qty.clone();
        let units_i = units.to_i64().unwrap_or(1).max(1);
        if deals_damage_now(a, is_first_strike) && a.power > 0 {
            let combat_target = match attacker.target {
                AttackTarget::Player(seat) => CombatDamageTarget::Player(seat),
                AttackTarget::Planeswalker(gid) | AttackTarget::Battle(gid) => {
                    CombatDamageTarget::Group(gid)
                }
            };
            let trample = has_trample(&a.keywords);
            let deathtouch = has_deathtouch(&a.keywords);
            if !attacker.blocked || (attacker.blockers.is_empty() && trample) {
                damage.add_hits(a.group_id, combat_target, units.clone(), a.power);
            } else if !attacker.blockers.is_empty() {
                let shares = shares(attacker);
                let chosen = attacker.assignment.clone().filter(|chosen| {
                    damage_choice(attacker, is_first_strike)
                        .is_some_and(|choice| check_assignment(&choice, chosen).is_ok())
                });
                let assignment = chosen.unwrap_or_else(|| suggested_assignment(attacker, &shares));
                for part in &assignment.blockers {
                    for c in &part.split {
                        damage.add_hits(
                            a.group_id,
                            CombatDamageTarget::Group(part.blocker),
                            &c.copies * &units,
                            c.each,
                        );
                        add_mark(
                            &mut damage.marks,
                            part.blocker,
                            &c.copies * &units,
                            c.each,
                            deathtouch,
                        );
                    }
                }
                if assignment.player > 0 {
                    damage.add_hits(a.group_id, combat_target, units.clone(), assignment.player);
                }
            }
        }

        let mut each_attacker_takes: i32 = 0;
        let mut deathtouched = false;
        for blocker in &attacker.blockers {
            if deals_damage_now(blocker, is_first_strike) && blocker.power > 0 {
                let total = &Qty::from(blocker.power) * &blocker.qty;
                damage.add_hits(
                    blocker.group_id,
                    CombatDamageTarget::Group(a.group_id),
                    blocker.qty.clone(),
                    blocker.power,
                );
                let each = total
                    .to_i64()
                    .map_or(i64::from(blocker.power), |t| t / units_i);
                each_attacker_takes =
                    each_attacker_takes.saturating_add(i32::try_from(each).unwrap_or(i32::MAX));
                deathtouched |= has_deathtouch(&blocker.keywords);
            }
        }
        add_mark(
            &mut damage.marks,
            a.group_id,
            units,
            each_attacker_takes,
            deathtouched,
        );
    }

    damage
}

impl Game {
    pub fn move_combat_members(&mut self, from: GroupId, to: CombatMove, qty: &Qty) {
        let before = &self
            .battlefield
            .find(from)
            .map(|g| g.qty.clone())
            .unwrap_or(Qty::ZERO)
            + qty;
        let (CombatMove::To(now) | CombatMove::Left(now)) = to;
        self.move_waiting_abilities(from, now, qty, &before);

        if let Some(pos) = self.attacks.iter().position(|a| a.attacker_group == from) {
            let take = self.attacks[pos].qty.clone().min(qty.clone());
            let target = self.attacks[pos].target;
            let defender_seat = self.attacks[pos].defender_seat;
            self.attacks[pos].qty = &self.attacks[pos].qty - &take;
            if self.attacks[pos].qty.is_zero() {
                self.attacks.remove(pos);
            }
            if let CombatMove::To(to) = to {
                if self.blocked_attackers.contains(&from) {
                    self.blocked_attackers.insert(to);
                }
                if let Some(other) = self.attacks.iter_mut().find(|a| a.attacker_group == to) {
                    other.qty += &take;
                } else {
                    self.attacks.push(AttackDeclaration {
                        attacker_group: to,
                        qty: take,
                        target,
                        defender_seat,
                    });
                }
                self.combat_defenders_by_attacker.insert(to, defender_seat);
            }
            self.move_blockers_of(from, now, qty, &before);
        }

        if let Some(pos) = self.blocks.iter().position(|b| b.blocker_group == from) {
            let take = self.blocks[pos].qty.clone().min(qty.clone());
            let attacker_group = self.blocks[pos].attacker_group;
            self.blocks[pos].qty = &self.blocks[pos].qty - &take;
            if self.blocks[pos].qty.is_zero() {
                self.blocks.remove(pos);
            }
            if let CombatMove::To(to) = to {
                self.add_block(to, take, attacker_group);
            }
        }
    }

    pub fn move_blockers_of(&mut self, from: GroupId, to: GroupId, moved: &Qty, before: &Qty) {
        let blocking: Vec<(GroupId, Qty)> = self
            .blocks
            .iter()
            .filter(|b| b.attacker_group == from)
            .map(|b| (b.blocker_group, b.qty.clone()))
            .collect();
        for (blocker, block_qty) in blocking {
            let share = match (block_qty.to_i64(), moved.to_i64(), before.to_i64()) {
                (Some(b), Some(m), Some(t)) if t > 0 => Qty::from(b * m / t),
                _ => block_qty.clone(),
            };
            if share.is_zero() {
                continue;
            }
            let spare = self.gen_group_id();
            let Some(new_blocker) = self.battlefield.modify_state(
                blocker,
                &share,
                |state| state.blocking = Some(to),
                spare,
            ) else {
                continue;
            };
            if let Some(pos) = self
                .blocks
                .iter()
                .position(|b| b.blocker_group == blocker && b.attacker_group == from)
            {
                self.blocks[pos].qty = &self.blocks[pos].qty - &share;
                if self.blocks[pos].qty.is_zero() {
                    self.blocks.remove(pos);
                }
            }
            self.add_block(new_blocker, share, to);
        }
    }

    pub fn add_block(&mut self, blocker_group: GroupId, qty: Qty, attacker_group: GroupId) {
        self.blocked_attackers.insert(attacker_group);
        if let Some(other) = self
            .blocks
            .iter_mut()
            .find(|b| b.blocker_group == blocker_group && b.attacker_group == attacker_group)
        {
            other.qty += &qty;
        } else {
            self.blocks.push(BlockDeclaration {
                blocker_group,
                qty,
                attacker_group,
            });
        }
    }

    pub fn has_first_strike_combatants(&self) -> bool {
        let attackers = self.attacks.iter().map(|a| a.attacker_group);
        let blockers = self.blocks.iter().map(|b| b.blocker_group);
        attackers.chain(blockers).any(|id| {
            self.battlefield
                .find(id)
                .is_some_and(|g| has_first_strike_damage(&self.keywords_of(&g.state)))
        })
    }

    pub fn next_block_request(&mut self) -> Option<DecisionRequest> {
        let count = self.players.len();
        for offset in 1..count {
            let seat = (self.active_player + offset) % count;
            if self.players[seat].lost || self.blockers_declared_by.contains(&seat) {
                continue;
            }
            let attackers: Vec<GroupId> = self
                .attacks
                .iter()
                .filter(|a| a.defender_seat == seat)
                .map(|a| a.attacker_group)
                .collect();
            if attackers.is_empty() {
                continue;
            }
            let attacker_info: Vec<(Vec<KeywordId>, bool)> = attackers
                .iter()
                .filter_map(|id| self.battlefield.find(*id))
                .map(|g| {
                    let chars = self.compute_characteristics(g);
                    (chars.keywords, chars.cant_be_blocked)
                })
                .collect();
            let mut legal_blockers = Vec::new();
            for g in &self.battlefield.groups {
                let chars = self.compute_characteristics(g);
                if chars.controller == seat && !g.state.tapped {
                    if chars
                        .card_types
                        .contains(&mtg_ir::card_type::CardType::Creature)
                        && !chars.cant_block
                    {
                        if attacker_info.iter().any(|(a_kw, cant_be_blocked)| {
                            !cant_be_blocked && can_block(a_kw, &chars.keywords)
                        }) {
                            legal_blockers.push(g.id);
                        }
                    }
                }
            }
            if legal_blockers.is_empty() {
                self.blockers_declared_by.push(seat);
                continue;
            }
            return Some(DecisionRequest::DeclareBlockers {
                seat,
                legal_blockers,
                attackers,
                block_cost: self.block_tax(),
            });
        }
        None
    }

    pub fn damage_assignment_request(&self, is_first_strike: bool) -> Option<DecisionRequest> {
        if self.damage_assignments.is_some() {
            return None;
        }
        let choices: Vec<_> = self
            .combat_attackers()
            .iter()
            .filter_map(|a| damage_choice(a, is_first_strike))
            .collect();
        if choices.is_empty() {
            return None;
        }
        Some(DecisionRequest::AssignCombatDamage {
            seat: self.active_player,
            first_strike: is_first_strike,
            choices,
        })
    }

    pub fn combat_attackers(&self) -> Vec<AttackerInCombat> {
        let combatant = |g: &Group| -> Option<CombatantInfo> {
            let chars = self.compute_characteristics(g);
            Some(CombatantInfo {
                group_id: g.id,
                qty: g.qty.clone(),
                power: chars.power.unwrap_or(0),
                toughness: chars.toughness.unwrap_or(0),
                keywords: chars.keywords,
                marked_damage: g.state.marked_damage,
                struck_first: g.state.struck_first,
            })
        };

        let mut attackers = Vec::new();
        for att in &self.attacks {
            let Some(info) = self
                .battlefield
                .find(att.attacker_group)
                .and_then(combatant)
            else {
                continue;
            };
            let blocks: Vec<&BlockDeclaration> = self
                .blocks
                .iter()
                .filter(|b| b.attacker_group == att.attacker_group)
                .collect();
            let blockers = blocks
                .iter()
                .filter_map(|b| self.battlefield.find(b.blocker_group).and_then(combatant))
                .collect();
            attackers.push(AttackerInCombat {
                info,
                target: att.target,
                defender_seat: att.defender_seat,
                blocked: self.blocked_attackers.contains(&att.attacker_group) || !blocks.is_empty(),
                blockers,
                assignment: None,
            });
        }
        attackers
    }
}
