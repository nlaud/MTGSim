pub use crate::events::{CombatDamageEvent, CombatDamageTarget};
use crate::keywords::{
    has_deathtouch, has_first_strike_damage, has_regular_combat_damage, has_trample,
};
use crate::object::GroupId;
use crate::qty::Qty;
use mtg_ir::keyword::KeywordId;
use serde::{Deserialize, Serialize};

/// Attack declaration: an attacker group, quantity, and defending player seat index.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct AttackDeclaration {
    pub attacker_group: GroupId,
    pub qty: Qty,
    pub defender_seat: usize,
}

/// Block declaration: a blocker group, quantity, and attacker group being blocked.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct BlockDeclaration {
    pub blocker_group: GroupId,
    pub qty: Qty,
    pub attacker_group: GroupId,
}

/// Information about a creature in combat used for damage assignment (rule 510).
pub struct CombatantInfo {
    pub group_id: GroupId,
    pub qty: Qty,
    pub power: i32,
    pub toughness: i32,
    pub keywords: Vec<KeywordId>,
    pub marked_damage: i32,
}

/// One attacking group in a combat damage step.
pub struct AttackerInCombat {
    pub info: CombatantInfo,
    pub defender_seat: usize,
    /// Whether the attacker was blocked this combat. It stays blocked after its blockers leave
    /// (rule 509.1h).
    pub blocked: bool,
    /// The creatures that block it and are still on the battlefield, in the order they blocked.
    pub blockers: Vec<CombatantInfo>,
    /// How its controller divides its damage, when it has a choice. Without one, it takes the
    /// suggested division.
    pub assignment: Option<DamageAssignment>,
}

/// Damage that each attacker of a pile assigns to some of the copies of one blocker it faces:
/// `copies` of them take `each`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct CopyDamage {
    pub copies: Qty,
    pub each: i32,
}

/// How each attacker of a pile divides its damage among its share of one blocking pile. The
/// copies of the share can take different amounts, so one can die while another lives.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct BlockerDamage {
    pub blocker: GroupId,
    pub split: Vec<CopyDamage>,
}

/// How each attacker of a pile divides its combat damage among the creatures blocking it,
/// and with trample the player it attacks (rules 510.1c and 702.19b). Every attacker of the
/// pile divides its damage the same way among its own share of the blockers.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct DamageAssignment {
    pub attacker: GroupId,
    pub blockers: Vec<BlockerDamage>,
    /// Damage each attacker tramples over to the player.
    pub player: i32,
}

/// One blocking pile that each attacker of a pile faces: `copies` of it, and the damage that
/// is lethal to each copy.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct BlockerShare {
    pub blocker: GroupId,
    pub copies: Qty,
    /// Lethal damage for one copy: its toughness less the damage marked on it, or 1 from a
    /// source with deathtouch (rules 702.2c and 702.19b).
    pub lethal: i32,
}

/// A blocked attacker whose controller chooses how it divides its combat damage: it is
/// blocked by two or more creatures, or it has trample.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct DamageChoice {
    pub attacker: GroupId,
    /// How many attackers the pile holds. Each divides its damage the same way.
    pub attackers: Qty,
    /// The damage each attacker deals.
    pub power: i32,
    pub trample: bool,
    pub deathtouch: bool,
    pub defender_seat: usize,
    pub blockers: Vec<BlockerShare>,
    /// A legal division to start from: lethal damage to each blocker in the order they
    /// blocked, and the rest to the player with trample or to the last blocker hit without.
    pub suggested: DamageAssignment,
}

/// The copies of each blocking pile that each attacker of the pile faces.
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

/// The division an attacker takes unless its controller chooses another: lethal damage to
/// each copy of each blocker in the order they blocked, then the rest to the player with
/// trample, or to the last copy that took damage without it.
fn suggested_assignment(attacker: &AttackerInCombat, shares: &[BlockerShare]) -> DamageAssignment {
    let a = &attacker.info;
    let mut remaining = a.power.max(0);
    let mut blockers: Vec<BlockerDamage> = Vec::new();
    for share in shares {
        let mut split = Vec::new();
        let mut left = share.copies.clone();
        if share.lethal > 0 && remaining > 0 {
            // As many copies as the damage left can kill, then one copy with the rest.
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
            // Without trample the rest goes to the last copy that took damage, or to the first
            // copy when none did.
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

/// Adds `extra` damage to one copy of the entry at `i`, splitting that copy off the entry.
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

/// The choice an attacker's controller makes in this damage step, if it has one: a blocked
/// attacker that deals damage now, with two or more blocking creatures or with trample.
pub fn damage_choice(attacker: &AttackerInCombat, is_first_strike: bool) -> Option<DamageChoice> {
    let a = &attacker.info;
    if !deals_damage_now(&a.keywords, is_first_strike) || a.power <= 0 || !attacker.blocked {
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

/// Checks a division against the rules: it covers each blocker's copies exactly once, it
/// assigns all the attacker's damage and no less than nothing to anything, and it gives the
/// player damage only with trample and only once every blocker has lethal damage (rules
/// 510.1c and 702.19b).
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

/// Whether a creature deals damage in this combat damage step (rules 510.4, 702.4b, 702.7b).
fn deals_damage_now(keywords: &[KeywordId], is_first_strike: bool) -> bool {
    if is_first_strike {
        has_first_strike_damage(keywords)
    } else {
        has_regular_combat_damage(keywords)
    }
}

/// Adds damage to the event for this source and target, so each pair has one event.
fn add_damage(
    events: &mut Vec<CombatDamageEvent>,
    source: GroupId,
    target: CombatDamageTarget,
    amount: Qty,
) {
    if amount.is_zero() {
        return;
    }
    if let Some(event) = events
        .iter_mut()
        .find(|e| e.source == source && e.target == target)
    {
        event.amount += &amount;
    } else {
        events.push(CombatDamageEvent {
            source,
            target,
            amount,
        });
    }
}

/// Damage marked on part of a group: `count` of its objects each take `each` damage.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DamageMark {
    pub target: GroupId,
    pub count: Qty,
    pub each: i32,
    /// The source has deathtouch (rule 702.2b).
    pub deathtouch: bool,
}

/// The result of one combat damage step: what each source dealt in total, and how that
/// damage lands on the objects of each group.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CombatDamage {
    /// One event per source and target, with the total amount.
    pub events: Vec<CombatDamageEvent>,
    /// Damage per object. A pile whose objects take different damage gets one mark per amount.
    pub marks: Vec<DamageMark>,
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

/// Assigns combat damage according to rule 510.
///
/// Each attacker and each blocker deals damage only in a step it takes part in, so a blocker
/// with first strike hits an attacker without it in the first step. A pile of attackers
/// blocked by a pile of blockers is that many identical pairs: each attacker faces its share of
/// each blocker pile and divides its damage among them as its controller chose (rule 510.1c),
/// with trample over to the player (rule 702.19b), or else as suggested. A blocked attacker
/// whose blockers have all left deals no damage unless it has trample.
pub fn assign_combat_damage(attackers: &[AttackerInCombat], is_first_strike: bool) -> CombatDamage {
    let mut damage = CombatDamage::default();

    for attacker in attackers {
        let a = &attacker.info;
        let units = a.qty.clone();
        let units_i = units.to_i64().unwrap_or(1).max(1);
        if deals_damage_now(&a.keywords, is_first_strike) && a.power > 0 {
            let player = CombatDamageTarget::Player(attacker.defender_seat);
            let trample = has_trample(&a.keywords);
            let deathtouch = has_deathtouch(&a.keywords);
            if !attacker.blocked || (attacker.blockers.is_empty() && trample) {
                add_damage(
                    &mut damage.events,
                    a.group_id,
                    player,
                    &Qty::from(a.power) * &units,
                );
            } else if !attacker.blockers.is_empty() {
                let shares = shares(attacker);
                let chosen = attacker.assignment.clone().filter(|chosen| {
                    damage_choice(attacker, is_first_strike)
                        .is_some_and(|choice| check_assignment(&choice, chosen).is_ok())
                });
                let assignment = chosen.unwrap_or_else(|| suggested_assignment(attacker, &shares));
                // The events keep the order of the division: the blockers, then the player.
                for part in &assignment.blockers {
                    let total = part
                        .split
                        .iter()
                        .fold(Qty::ZERO, |sum, c| &sum + &(&c.copies * &Qty::from(c.each)));
                    add_damage(
                        &mut damage.events,
                        a.group_id,
                        CombatDamageTarget::Group(part.blocker),
                        &total * &units,
                    );
                    for c in &part.split {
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
                    add_damage(
                        &mut damage.events,
                        a.group_id,
                        player,
                        &Qty::from(assignment.player) * &units,
                    );
                }
            }
        }

        // Blockers hit the attacker they block, in the steps they take part in. A blocker pile
        // spreads evenly over the attackers it blocks, one share per attacker. Every attacker
        // of the pile takes the damage of all its blockers, so it gets one mark with the sum:
        // marks with the same amount would otherwise merge as if they hit different attackers.
        let mut each_attacker_takes: i32 = 0;
        let mut deathtouched = false;
        for blocker in &attacker.blockers {
            if deals_damage_now(&blocker.keywords, is_first_strike) && blocker.power > 0 {
                let total = &Qty::from(blocker.power) * &blocker.qty;
                add_damage(
                    &mut damage.events,
                    blocker.group_id,
                    CombatDamageTarget::Group(a.group_id),
                    total.clone(),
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
