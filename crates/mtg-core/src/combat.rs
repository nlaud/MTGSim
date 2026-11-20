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
    /// The creatures that block it and are still on the battlefield, in damage order.
    pub blockers: Vec<CombatantInfo>,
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
/// each blocker pile, assigns lethal damage to them in order (rule 510.1c), and with trample
/// assigns the rest to the player (rule 702.19b). A blocked attacker whose blockers have all
/// left deals no damage unless it has trample.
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
                // One attacker of the pile against its share of each blocker pile: the damage
                // each of those blocker objects takes, in damage assignment order.
                let mut remaining = a.power;
                let mut per_copy: Vec<Vec<i32>> = Vec::new();
                for blocker in &attacker.blockers {
                    let copies = blocker.qty.to_i64().map_or(1, |b| (b / units_i).max(1));
                    let lethal = if deathtouch {
                        1
                    } else {
                        (blocker.toughness - blocker.marked_damage).max(1)
                    };
                    let mut slot = Vec::new();
                    for _ in 0..copies {
                        if remaining <= 0 {
                            break;
                        }
                        let give = remaining.min(lethal);
                        slot.push(give);
                        remaining -= give;
                    }
                    per_copy.push(slot);
                }
                // With trample the rest goes to the player, after the blockers (rule 702.19b).
                // Without it the rest goes to the last blocker it hits.
                let trampled = remaining > 0 && trample;
                if remaining > 0
                    && !trample
                    && let Some(last) = per_copy.iter_mut().rev().find_map(|s| s.last_mut())
                {
                    *last += remaining;
                }
                for (blocker, slot) in attacker.blockers.iter().zip(per_copy) {
                    let total: i32 = slot.iter().sum();
                    add_damage(
                        &mut damage.events,
                        a.group_id,
                        CombatDamageTarget::Group(blocker.group_id),
                        &Qty::from(total) * &units,
                    );
                    for each in slot {
                        add_mark(
                            &mut damage.marks,
                            blocker.group_id,
                            units.clone(),
                            each,
                            deathtouch,
                        );
                    }
                }
                // The events keep damage assignment order: the blockers first, then the player.
                if trampled {
                    add_damage(
                        &mut damage.events,
                        a.group_id,
                        player,
                        &Qty::from(remaining) * &units,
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
