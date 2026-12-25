use crate::decision::DecisionRequest;
pub use crate::events::{CombatDamageEvent, CombatDamageTarget};
use crate::game::Game;
use crate::keywords::{
    has_deathtouch, has_first_strike_damage, has_trample, has_trample_over_planeswalkers,
};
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

#[derive(Clone)]
pub struct CombatantInfo {
    pub group_id: GroupId,
    pub qty: Qty,
    pub power: i32,
    pub toughness: i32,
    pub keywords: Vec<KeywordId>,
    pub marked_damage: i32,
    pub struck_first: bool,
    pub withers_for: Option<usize>,
}

pub struct AttackerInCombat {
    pub info: CombatantInfo,
    pub target: AttackTarget,
    pub defender_seat: usize,
    pub blocked: bool,
    pub blockers: Vec<CombatantInfo>,
    pub banded: bool,
    pub defender_divides: bool,
    pub assignment: Option<DamageAssignment>,
    pub target_loyalty: Option<i32>,
}

pub struct BlockerInCombat {
    pub info: CombatantInfo,
    pub seat: usize,
    pub divided_by: usize,
    pub attackers: Vec<BlockerShare>,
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
    pub blocking: bool,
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
                copies: if attacker.banded {
                    b.qty.clone()
                } else {
                    b.qty.div_whole(&a.qty).unwrap_or(Qty::ONE).max(Qty::ONE)
                },
                lethal: if deathtouch { left.min(1) } else { left },
            }
        })
        .collect()
}

fn tramples(attacker: &AttackerInCombat) -> bool {
    let keywords = &attacker.info.keywords;
    !attacker.defender_divides
        && (has_trample(keywords) || has_trample_over_planeswalkers(keywords))
}

fn suggested_assignment(
    a: &CombatantInfo,
    shares: &[BlockerShare],
    tramples: bool,
) -> DamageAssignment {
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
        if tramples {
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

fn sparing_assignment(a: &CombatantInfo, shares: &[BlockerShare]) -> DamageAssignment {
    let taker = (0..shares.len()).min_by_key(|i| {
        let lethal = shares[*i].lethal;
        (lethal <= a.power, lethal)
    });
    let blockers = shares
        .iter()
        .enumerate()
        .map(|(i, share)| {
            let mut split = vec![CopyDamage {
                copies: share.copies.clone(),
                each: 0,
            }];
            if Some(i) == taker {
                give_one_more(&mut split, 0, a.power.max(0));
            }
            BlockerDamage {
                blocker: share.blocker,
                split,
            }
        })
        .collect();
    DamageAssignment {
        attacker: a.group_id,
        blockers,
        player: 0,
    }
}

fn suggested_for_attacker(
    attacker: &AttackerInCombat,
    shares: &[BlockerShare],
) -> DamageAssignment {
    if attacker.defender_divides {
        sparing_assignment(&attacker.info, shares)
    } else {
        suggested_assignment(&attacker.info, shares, tramples(attacker))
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
    let trample = tramples(attacker);
    if shares.is_empty() || (copies <= Qty::ONE && !trample) {
        return None;
    }
    let suggested = suggested_for_attacker(attacker, &shares);
    Some(DamageChoice {
        attacker: a.group_id,
        attackers: a.qty.clone(),
        power: a.power,
        trample,
        deathtouch: has_deathtouch(&a.keywords),
        defender_seat: attacker.defender_seat,
        blocking: false,
        blockers: shares,
        suggested,
    })
}

pub fn blocker_damage_choice(
    blocker: &BlockerInCombat,
    is_first_strike: bool,
) -> Option<DamageChoice> {
    let b = &blocker.info;
    if !deals_damage_now(b, is_first_strike) || b.power <= 0 {
        return None;
    }
    Some(DamageChoice {
        attacker: b.group_id,
        attackers: b.qty.clone(),
        power: b.power,
        trample: false,
        deathtouch: has_deathtouch(&b.keywords),
        defender_seat: blocker.seat,
        blocking: true,
        blockers: blocker.attackers.clone(),
        suggested: if blocker.divided_by == blocker.seat {
            suggested_assignment(b, &blocker.attackers, false)
        } else {
            sparing_assignment(b, &blocker.attackers)
        },
    })
}

pub fn check_assignment(
    choice: &DamageChoice,
    assignment: &DamageAssignment,
) -> Result<(), String> {
    if assignment.attacker != choice.attacker {
        return Err("The division is for another creature".to_string());
    }
    if assignment.blockers.len() != choice.blockers.len() {
        return Err("The division must name each creature once".to_string());
    }
    let mut total = Qty::from(assignment.player);
    let mut all_lethal = true;
    for share in &choice.blockers {
        let mut named = assignment
            .blockers
            .iter()
            .filter(|b| b.blocker == share.blocker);
        let (Some(part), None) = (named.next(), named.next()) else {
            return Err("The division must name each creature once".to_string());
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
            return Err("The division must cover each copy of a creature once".to_string());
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
    pub source: GroupId,
    pub target: GroupId,
    pub count: Qty,
    pub each: i32,
    pub deathtouch: bool,
    pub on_every_copy: bool,
    pub withering: Option<usize>,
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

fn add_mark(marks: &mut Vec<DamageMark>, mark: DamageMark) {
    if mark.each <= 0 || mark.count.is_zero() {
        return;
    }
    let same = marks.iter_mut().find(|m| {
        m.source == mark.source
            && m.target == mark.target
            && m.deathtouch == mark.deathtouch
            && m.on_every_copy == mark.on_every_copy
            && m.withering == mark.withering
            && (m.on_every_copy || m.each == mark.each)
    });
    match same {
        Some(same) if mark.on_every_copy => same.each = same.each.saturating_add(mark.each),
        Some(same) => same.count += &mark.count,
        None => marks.push(mark),
    }
}

fn assign_excess_damage(
    damage: &mut CombatDamage,
    pw_assigned: &mut std::collections::BTreeMap<GroupId, i32>,
    attacker: &AttackerInCombat,
    amount: i32,
    trample_pw: bool,
) {
    if amount <= 0 {
        return;
    }
    let a = &attacker.info;
    let units = a.qty.clone();
    let units_i = units.to_i64().unwrap_or(1).max(1) as i32;
    match attacker.target {
        AttackTarget::Player(seat) => {
            damage.add_hits(a.group_id, CombatDamageTarget::Player(seat), units, amount);
        }
        AttackTarget::Battle(gid) => {
            damage.add_hits(a.group_id, CombatDamageTarget::Group(gid), units, amount);
        }
        AttackTarget::Planeswalker(gid) => {
            if let Some(loyalty) = attacker.target_loyalty {
                if trample_pw {
                    let already = pw_assigned.get(&gid).copied().unwrap_or(0);
                    let needed = (loyalty - already).max(0);
                    let to_pw = amount.min(needed);
                    let excess = amount - to_pw;
                    *pw_assigned.entry(gid).or_insert(0) += to_pw.saturating_mul(units_i);
                    damage.add_hits(
                        a.group_id,
                        CombatDamageTarget::Group(gid),
                        units.clone(),
                        to_pw,
                    );
                    if excess > 0 {
                        damage.add_hits(
                            a.group_id,
                            CombatDamageTarget::Player(attacker.defender_seat),
                            units,
                            excess,
                        );
                    }
                } else {
                    *pw_assigned.entry(gid).or_insert(0) += amount.saturating_mul(units_i);
                    damage.add_hits(a.group_id, CombatDamageTarget::Group(gid), units, amount);
                }
            } else if trample_pw {
                damage.add_hits(
                    a.group_id,
                    CombatDamageTarget::Player(attacker.defender_seat),
                    units,
                    amount,
                );
            }
        }
    }
}

impl CombatDamage {
    fn add_division(&mut self, source: &CombatantInfo, division: &DamageAssignment, banded: bool) {
        let units = &source.qty;
        let units_i = i32::try_from(units.to_i64().unwrap_or(i64::MAX)).unwrap_or(i32::MAX);
        let deathtouch = has_deathtouch(&source.keywords);
        for part in &division.blockers {
            for c in &part.split {
                self.add_hits(
                    source.group_id,
                    CombatDamageTarget::Group(part.blocker),
                    &c.copies * units,
                    c.each,
                );
                let (count, each) = if banded {
                    (c.copies.clone(), c.each.saturating_mul(units_i))
                } else {
                    (&c.copies * units, c.each)
                };
                add_mark(
                    &mut self.marks,
                    DamageMark {
                        source: source.group_id,
                        target: part.blocker,
                        count,
                        each,
                        deathtouch,
                        on_every_copy: banded && part.split.len() == 1,
                        withering: source.withers_for,
                    },
                );
            }
        }
    }
}

pub fn assign_combat_damage(
    attackers: &[AttackerInCombat],
    blockers: &[BlockerInCombat],
    is_first_strike: bool,
) -> CombatDamage {
    let mut damage = CombatDamage::default();
    let mut pw_assigned = std::collections::BTreeMap::<GroupId, i32>::new();

    for attacker in attackers {
        let a = &attacker.info;
        let units = a.qty.clone();
        let units_i = units.to_i64().unwrap_or(1).max(1);
        if deals_damage_now(a, is_first_strike) && a.power > 0 {
            let trample_pw = has_trample_over_planeswalkers(&a.keywords);
            let trample = has_trample(&a.keywords) || trample_pw;
            if !attacker.blocked || (attacker.blockers.is_empty() && trample) {
                assign_excess_damage(&mut damage, &mut pw_assigned, attacker, a.power, trample_pw);
            } else if !attacker.blockers.is_empty() {
                let chosen = attacker.assignment.clone().filter(|chosen| {
                    damage_choice(attacker, is_first_strike)
                        .is_some_and(|choice| check_assignment(&choice, chosen).is_ok())
                });
                let assignment =
                    chosen.unwrap_or_else(|| suggested_for_attacker(attacker, &shares(attacker)));
                damage.add_division(a, &assignment, attacker.banded);
                assign_excess_damage(
                    &mut damage,
                    &mut pw_assigned,
                    attacker,
                    assignment.player,
                    trample_pw,
                );
            }
        }

        for blocker in &attacker.blockers {
            if blockers.iter().any(|b| b.info.group_id == blocker.group_id) {
                continue;
            }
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
                add_mark(
                    &mut damage.marks,
                    DamageMark {
                        source: blocker.group_id,
                        target: a.group_id,
                        count: units.clone(),
                        each: i32::try_from(each).unwrap_or(i32::MAX),
                        deathtouch: has_deathtouch(&blocker.keywords),
                        on_every_copy: true,
                        withering: blocker.withers_for,
                    },
                );
            }
        }
    }

    for blocker in blockers {
        let Some(choice) = blocker_damage_choice(blocker, is_first_strike) else {
            continue;
        };
        let chosen = blocker
            .assignment
            .clone()
            .filter(|chosen| check_assignment(&choice, chosen).is_ok())
            .unwrap_or(choice.suggested);
        damage.add_division(&blocker.info, &chosen, true);
    }

    damage
}

struct BlockerPart<'a> {
    pile: GroupId,
    blockers: &'a Qty,
    taken: &'a Qty,
    blocks_once: bool,
}

fn share_of(blockers: &Qty, moved: &Qty, before: &Qty) -> Qty {
    match (blockers.to_i64(), moved.to_i64(), before.to_i64()) {
        (Some(b), Some(m), Some(t)) if t > 0 => Qty::from(b * m / t),
        _ => blockers.clone(),
    }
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
        if let CombatMove::To(part) = to
            && let Some(seat) = self.controllers_seen.get(&from).copied()
        {
            self.controllers_seen.insert(part, seat);
        }
        if self.move_attackers(from, to, qty, &before) {
            self.move_blockers_of(from, now, qty, &before);
        }

        let blocked: Vec<(GroupId, Qty)> = self
            .blocks
            .iter()
            .filter(|b| b.blocker_group == from)
            .map(|b| (b.attacker_group, b.qty.clone()))
            .collect();
        for (attacker, blockers) in &blocked {
            let taken = self.take_from_block(from, *attacker, qty);
            let part = BlockerPart {
                pile: from,
                blockers,
                taken: &taken,
                blocks_once: blocked.len() == 1,
            };
            let faced = self.separate_attackers_of(*attacker, &part);
            if let CombatMove::To(to) = to {
                if faced != *attacker
                    && let Some(group) = self.battlefield.find_mut(to)
                {
                    group.state.blocking = Some(faced);
                }
                self.add_block(to, taken, faced);
            }
        }
    }

    fn separate_attackers_of(&mut self, attacker: GroupId, part: &BlockerPart) -> GroupId {
        let attackers = self
            .attacks
            .iter()
            .find(|a| a.attacker_group == attacker)
            .and_then(|a| a.qty.to_i64());
        let (Some(attackers), Some(blockers), Some(taken)) =
            (attackers, part.blockers.to_i64(), part.taken.to_i64())
        else {
            return attacker;
        };
        if self.marks_combat_damage
            || self.is_banded(attacker)
            || attackers <= 1
            || taken <= 0
            || blockers % attackers != 0
        {
            return attacker;
        }
        let on_each = blockers / attackers;
        let moved = (taken + on_each - 1) / on_each;
        let companions = moved * on_each - taken;
        if moved >= attackers || (companions > 0 && !part.blocks_once) {
            return attacker;
        }
        let (moved, before) = (Qty::from(moved), Qty::from(attackers));
        let new_id = self.gen_group_id();
        let Some((group, place)) = self
            .battlefield
            .split_off_in_place(attacker, &moved, new_id)
        else {
            return attacker;
        };
        let faced = self
            .battlefield
            .insert_group_at(place, group, crate::zone::PilePin::Pinned);
        self.move_attackers(attacker, CombatMove::To(faced), &moved, &before);
        let others: Vec<(GroupId, Qty)> = self
            .blocks
            .iter()
            .filter(|b| b.attacker_group == attacker && b.blocker_group != part.pile)
            .map(|b| (b.blocker_group, b.qty.clone()))
            .collect();
        for (blocker, qty) in others {
            let share = share_of(&qty, &moved, &before);
            self.give_blockers_to(blocker, &share, attacker, faced);
        }
        self.give_blockers_to(part.pile, &Qty::from(companions), attacker, faced);
        faced
    }

    fn move_attackers(&mut self, from: GroupId, to: CombatMove, qty: &Qty, before: &Qty) -> bool {
        let (CombatMove::To(now) | CombatMove::Left(now)) = to;
        self.move_waiting_abilities(from, now, qty, before);
        let Some(pos) = self.attacks.iter().position(|a| a.attacker_group == from) else {
            return false;
        };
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
        true
    }

    fn take_from_block(&mut self, blocker: GroupId, attacker: GroupId, most: &Qty) -> Qty {
        let Some(pos) = self
            .blocks
            .iter()
            .position(|b| b.blocker_group == blocker && b.attacker_group == attacker)
        else {
            return Qty::ZERO;
        };
        let take = self.blocks[pos].qty.clone().min(most.clone());
        self.blocks[pos].qty = &self.blocks[pos].qty - &take;
        if self.blocks[pos].qty.is_zero() {
            self.blocks.remove(pos);
        }
        take
    }

    pub fn move_blockers_of(&mut self, from: GroupId, to: GroupId, moved: &Qty, before: &Qty) {
        let blocking: Vec<(GroupId, Qty)> = self
            .blocks
            .iter()
            .filter(|b| b.attacker_group == from)
            .map(|b| (b.blocker_group, b.qty.clone()))
            .collect();
        if self.is_banded(from) || self.is_banded(to) {
            for (blocker, block_qty) in blocking {
                if moved == before {
                    self.take_from_block(blocker, from, &block_qty);
                }
                self.add_block(blocker, block_qty, to);
            }
            return;
        }
        for (blocker, block_qty) in blocking {
            let share = share_of(&block_qty, moved, before);
            self.give_blockers_to(blocker, &share, from, to);
        }
    }

    fn give_blockers_to(&mut self, blocker: GroupId, share: &Qty, from: GroupId, to: GroupId) {
        if share.is_zero() {
            return;
        }
        let spare = self.gen_group_id();
        let Some(new_blocker) =
            self.battlefield
                .modify_state(blocker, share, |state| state.blocking = Some(to), spare)
        else {
            return;
        };
        self.take_from_block(blocker, from, share);
        self.add_block(new_blocker, share.clone(), to);
    }

    pub fn add_block(&mut self, blocker_group: GroupId, qty: Qty, attacker_group: GroupId) {
        self.blocked_attackers.insert(attacker_group);
        self.set_unblocked(attacker_group, false);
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
            let attacker_groups: Vec<&Group> = attackers
                .iter()
                .filter_map(|id| self.battlefield.find(*id))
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
                        if attacker_groups
                            .iter()
                            .any(|att| self.can_block_attacker(g, att))
                        {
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
        let count = self.players.len();
        (0..count)
            .map(|offset| (self.active_player + offset) % count)
            .filter(|seat| !self.damage_divided_by.contains(seat))
            .find_map(|seat| {
                let choices = self.damage_choices(seat, is_first_strike);
                (!choices.is_empty()).then_some(DecisionRequest::AssignCombatDamage {
                    seat,
                    first_strike: is_first_strike,
                    choices,
                })
            })
    }

    pub(crate) fn damage_choices(&self, seat: usize, is_first_strike: bool) -> Vec<DamageChoice> {
        let attackers = self.combat_attackers();
        let blockers = self.combat_blockers(&attackers);
        let divided_by = |attacker: &AttackerInCombat| {
            if attacker.defender_divides {
                attacker.defender_seat
            } else {
                self.active_player
            }
        };
        let of_attackers = attackers
            .iter()
            .filter(|a| divided_by(a) == seat)
            .filter_map(|a| damage_choice(a, is_first_strike));
        let of_blockers = blockers
            .iter()
            .filter(|b| b.divided_by == seat)
            .filter_map(|b| blocker_damage_choice(b, is_first_strike));
        of_attackers.chain(of_blockers).collect()
    }

    pub(crate) fn combat_blockers(&self, attackers: &[AttackerInCombat]) -> Vec<BlockerInCombat> {
        let mut found: Vec<BlockerInCombat> = Vec::new();
        for attacker in attackers.iter().filter(|a| a.banded) {
            for blocker in &attacker.blockers {
                let a = &attacker.info;
                let left = (a.toughness - a.marked_damage).max(0);
                let share = BlockerShare {
                    blocker: a.group_id,
                    copies: a.qty.clone(),
                    lethal: if has_deathtouch(&blocker.keywords) {
                        left.min(1)
                    } else {
                        left
                    },
                };
                match found
                    .iter_mut()
                    .find(|b| b.info.group_id == blocker.group_id)
                {
                    Some(known) => known.attackers.push(share),
                    None => found.push(BlockerInCombat {
                        info: blocker.clone(),
                        seat: attacker.defender_seat,
                        divided_by: attacker.defender_seat,
                        attackers: vec![share],
                        assignment: None,
                    }),
                }
            }
        }
        found.retain(|b| b.attackers.len() > 1 || b.attackers[0].copies > Qty::ONE);
        for blocker in &mut found {
            let blocked: Vec<(GroupId, Qty)> = blocker
                .attackers
                .iter()
                .map(|share| (share.blocker, share.copies.clone()))
                .collect();
            if self.opposing_player_divides(&blocked) {
                blocker.divided_by = self.active_player;
            }
        }
        found
    }

    pub fn combat_attackers(&self) -> Vec<AttackerInCombat> {
        let combatant = |g: &Group| -> Option<CombatantInfo> {
            let chars = self.compute_characteristics(g);
            Some(CombatantInfo {
                group_id: g.id,
                qty: g.qty.clone(),
                power: chars.power.unwrap_or(0),
                toughness: chars.toughness.unwrap_or(0),
                withers_for: [KeywordId::Wither, KeywordId::Infect]
                    .iter()
                    .any(|keyword| chars.keywords.contains(keyword))
                    .then_some(chars.controller),
                keywords: chars.keywords.clone(),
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
            let mut blockers: Vec<CombatantInfo> = blocks
                .iter()
                .filter_map(|b| self.battlefield.find(b.blocker_group).and_then(combatant))
                .collect();
            blockers.sort_by_key(|b| {
                self.blocks
                    .iter()
                    .position(|block| block.blocker_group == b.group_id)
            });
            let target_loyalty = match att.target {
                AttackTarget::Planeswalker(gid) => self.battlefield.find(gid).and_then(|g| {
                    let chars = self.compute_characteristics(g);
                    if chars
                        .card_types
                        .contains(&mtg_ir::card_type::CardType::Planeswalker)
                    {
                        Some(
                            g.state
                                .counters
                                .get(&mtg_ir::obj_ref::CounterKind::Loyalty)
                                .and_then(|q| q.to_i64())
                                .unwrap_or(0) as i32,
                        )
                    } else {
                        None
                    }
                }),
                _ => None,
            };
            let mut attacker = AttackerInCombat {
                info,
                target: att.target,
                defender_seat: att.defender_seat,
                blocked: self.blocked_attackers.contains(&att.attacker_group) || !blocks.is_empty(),
                blockers,
                banded: self.is_banded(att.attacker_group),
                defender_divides: false,
                assignment: None,
                target_loyalty,
            };
            let blocking: Vec<(GroupId, Qty)> = shares(&attacker)
                .into_iter()
                .map(|share| (share.blocker, share.copies))
                .collect();
            attacker.defender_divides = self.opposing_player_divides(&blocking);
            attackers.push(attacker);
        }
        attackers
    }
}
