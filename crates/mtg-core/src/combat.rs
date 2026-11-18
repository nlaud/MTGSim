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

/// Assigns combat damage according to rule 510.
pub fn assign_combat_damage(
    attackers: &[CombatantInfo],
    blockers: &[(GroupId, Vec<CombatantInfo>)], // (attacker_group_id, blockers of that attacker)
    defenders: &[usize],                        // defender seat per attacker
    is_first_strike: bool,
) -> Vec<CombatDamageEvent> {
    let mut events = Vec::new();

    for (i, attacker) in attackers.iter().enumerate() {
        if attacker.power <= 0 {
            continue;
        }

        let defender_seat = defenders.get(i).copied().unwrap_or(0);
        let cur_blockers = blockers
            .iter()
            .find(|(att_id, _)| *att_id == attacker.group_id)
            .map(|(_, b_list)| b_list.as_slice())
            .unwrap_or(&[]);

        let trample = has_trample(&attacker.keywords);
        let deathtouch = has_deathtouch(&attacker.keywords);

        if cur_blockers.is_empty() {
            // Unblocked attacker
            let total_damage = attacker.power as i64 * attacker.qty.to_i64().unwrap_or(1);
            events.push(CombatDamageEvent {
                source: attacker.group_id,
                target: CombatDamageTarget::Player(defender_seat),
                amount: Qty::from(total_damage),
            });
        } else {
            // Blocked attacker
            let mut remaining_power = attacker.power;
            for blocker in cur_blockers {
                if remaining_power <= 0 {
                    break;
                }
                let lethal_needed = if deathtouch {
                    1
                } else {
                    (blocker.toughness - blocker.marked_damage).max(1)
                };

                let assign = remaining_power.min(lethal_needed);
                events.push(CombatDamageEvent {
                    source: attacker.group_id,
                    target: CombatDamageTarget::Group(blocker.group_id),
                    amount: Qty::from(assign),
                });
                remaining_power -= assign;
            }

            // Excess damage
            if remaining_power > 0 {
                if trample {
                    let trample_damage =
                        remaining_power as i64 * attacker.qty.to_i64().unwrap_or(1);
                    events.push(CombatDamageEvent {
                        source: attacker.group_id,
                        target: CombatDamageTarget::Player(defender_seat),
                        amount: Qty::from(trample_damage),
                    });
                } else if !cur_blockers.is_empty() {
                    // Assign to last blocker
                    let last_blocker = &cur_blockers[cur_blockers.len() - 1];
                    events.push(CombatDamageEvent {
                        source: attacker.group_id,
                        target: CombatDamageTarget::Group(last_blocker.group_id),
                        amount: Qty::from(remaining_power),
                    });
                }
            }

            // Blockers assign damage to attacker
            for blocker in cur_blockers {
                let blocker_participates = if is_first_strike {
                    has_first_strike_damage(&blocker.keywords)
                } else {
                    has_regular_combat_damage(&blocker.keywords)
                };
                if blocker_participates && blocker.power > 0 {
                    let blocker_damage = blocker.power as i64 * blocker.qty.to_i64().unwrap_or(1);
                    events.push(CombatDamageEvent {
                        source: blocker.group_id,
                        target: CombatDamageTarget::Group(attacker.group_id),
                        amount: Qty::from(blocker_damage),
                    });
                }
            }
        }
    }

    events
}
