use crate::decision::DecisionRequest;
pub use crate::events::{CombatDamageEvent, CombatDamageTarget};
use crate::events::{GameEvent, GameEventKind};
use crate::game::Game;
use crate::keywords::{
    can_block, has_deathtouch, has_first_strike_damage, has_regular_combat_damage, has_trample,
};
use crate::object::{Group, GroupId, PlayerId};
use crate::qty::Qty;
use mtg_ir::card_type::CardType;
use mtg_ir::keyword::KeywordId;
use mtg_ir::obj_ref::CounterKind;
use serde::{Deserialize, Serialize};

/// Where members of a combat group go when an effect splits or removes them.
#[derive(Clone, Copy, Debug)]
pub enum CombatMove {
    /// Into another group on the battlefield.
    To(GroupId),
    /// Off the battlefield, under the id of the group that left.
    Left(GroupId),
}

/// Target of an attack: a player seat, a planeswalker permanent, or a battle permanent (rules 506.2, 508.1).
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

/// Attack declaration: an attacker group, quantity, target, and defending player seat index.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct AttackDeclaration {
    pub attacker_group: GroupId,
    pub qty: Qty,
    pub target: AttackTarget,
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
    pub target: AttackTarget,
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
            let combat_target = match attacker.target {
                AttackTarget::Player(seat) => CombatDamageTarget::Player(seat),
                AttackTarget::Planeswalker(gid) | AttackTarget::Battle(gid) => {
                    CombatDamageTarget::Group(gid)
                }
            };
            let trample = has_trample(&a.keywords);
            let deathtouch = has_deathtouch(&a.keywords);
            if !attacker.blocked || (attacker.blockers.is_empty() && trample) {
                add_damage(
                    &mut damage.events,
                    a.group_id,
                    combat_target,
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
                        combat_target,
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

impl Game {
    /// Moves combat participation of `qty` members of group `from` to `to`.
    pub fn move_combat_members(&mut self, from: GroupId, to: CombatMove, qty: &Qty) {
        // The attacker pile held this many before the move.
        let before = &self
            .battlefield
            .find(from)
            .map(|g| g.qty.clone())
            .unwrap_or(Qty::ZERO)
            + qty;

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
            let now = match to {
                CombatMove::To(id) | CombatMove::Left(id) => id,
            };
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

    /// Moves the share of blockers that blocks `moved` of the `before` attackers in `from` so
    /// that they block `to` instead, splitting each blocking pile as needed.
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

    /// The request for the next defending player who has not declared blockers, in turn order
    /// from the active player (rule 802.4). Each blocks only creatures attacking them, with
    /// creatures they control (rule 802.4a). A player with nothing that can block those
    /// attackers has nothing to decide and is passed over.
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

    /// The request for the attacking player to divide combat damage in this step, unless no
    /// attacker has a choice or the player has divided it already.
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

    /// Each attacking group still on the battlefield, with its blockers still there.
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
            })
        };

        let mut attackers = Vec::new();
        for att in &self.attacks {
            // An attacker that left the battlefield deals and takes no damage.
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

    pub fn perform_combat_damage(&mut self, is_first_strike: bool) {
        // Each attacker divides its damage as its controller chose, if it had a choice.
        let chosen = self.damage_assignments.take().unwrap_or_default();
        let mut attackers = self.combat_attackers();
        for attacker in &mut attackers {
            attacker.assignment = chosen
                .iter()
                .find(|a| a.attacker == attacker.info.group_id)
                .cloned();
        }
        let damage = assign_combat_damage(&attackers, is_first_strike);

        // Replacement and prevention effects apply to each combat damage event (Rules 614, 615).
        let mut final_events = Vec::new();
        let mut original_total_for_target: std::collections::HashMap<CombatDamageTarget, Qty> =
            std::collections::HashMap::new();
        let mut new_total_for_target: std::collections::HashMap<CombatDamageTarget, Qty> =
            std::collections::HashMap::new();

        for evt in damage.events {
            // Rule 800.4e: combat damage to a player who left or permanent controlled by a player who left is not assigned
            match evt.target {
                CombatDamageTarget::Player(seat) if self.players[seat].lost => continue,
                CombatDamageTarget::Group(gid) => {
                    if let Some(g) = self.battlefield.find(gid) {
                        if self.players[self.effective_controller(g)].lost {
                            continue;
                        }
                    } else {
                        continue;
                    }
                }
                _ => {}
            }
            *original_total_for_target
                .entry(evt.target)
                .or_insert(Qty::ZERO) += &evt.amount;
            let pending_target = match evt.target {
                CombatDamageTarget::Player(seat) => {
                    crate::object::TargetChoice::Player(PlayerId(seat))
                }
                CombatDamageTarget::Group(gid) => crate::object::TargetChoice::Object(gid),
            };
            // Every object of a pile of identical attackers is a source of its own, so the effects
            // apply to its damage one object at a time (rules 614.5, 615.10).
            let objects = self
                .battlefield
                .find(evt.source)
                .and_then(|g| g.qty.to_usize())
                .filter(|n| (2..=64).contains(n))
                .filter(|n| evt.amount.to_i64().is_some_and(|a| a % *n as i64 == 0))
                .unwrap_or(1);
            let each_amount = Qty::from(evt.amount.to_i64().unwrap_or(0) / objects as i64);
            let each_amount = if objects == 1 {
                evt.amount.clone()
            } else {
                each_amount
            };
            let mut total = Qty::ZERO;
            for _ in 0..objects {
                let pending = crate::replacement::PendingEvent::Damage {
                    source: evt.source,
                    target: pending_target,
                    amount: each_amount.clone(),
                    is_combat: true,
                    qty: Qty::ONE,
                };
                // Combat damage is dealt at once, so the effects that apply to it are put in
                // order without a question.
                if let crate::replacement::PendingEvent::Damage { amount, .. } =
                    crate::replacement::apply_replacement_chain_in_order(self, pending)
                {
                    total += &amount;
                }
            }
            *new_total_for_target.entry(evt.target).or_insert(Qty::ZERO) += &total;
            if total > Qty::ZERO {
                final_events.push(CombatDamageEvent {
                    source: evt.source,
                    target: evt.target,
                    amount: total,
                });
            }
        }

        // Mark damage object by object: a pile whose objects take different damage splits.
        for mark in &damage.marks {
            let Some(group) = self.battlefield.find(mark.target) else {
                continue;
            };
            if self.players[self.effective_controller(group)].lost {
                continue;
            }
            let orig = original_total_for_target
                .get(&CombatDamageTarget::Group(mark.target))
                .cloned()
                .unwrap_or(Qty::ZERO);
            let new_tot = new_total_for_target
                .get(&CombatDamageTarget::Group(mark.target))
                .cloned()
                .unwrap_or(Qty::ZERO);
            if new_tot.is_zero() && !orig.is_zero() {
                continue;
            }
            let (each, deathtouch) = (mark.each, mark.deathtouch);
            let dmg_to_mark = if orig == new_tot {
                each
            } else if let (Some(o), Some(n)) = (orig.to_i64(), new_tot.to_i64()) {
                if o > 0 {
                    ((each as i64 * n) / o) as i32
                } else {
                    each
                }
            } else {
                each
            };
            let count = group.qty.clone().min(mark.count.clone());
            self.modify_battlefield_state(mark.target, &count, |state| {
                state.marked_damage += dmg_to_mark;
                if deathtouch {
                    state.deathtouch_damage = true;
                }
            });
        }

        for evt in &final_events {
            let source_name = self.group_name(evt.source);
            let target_name = match evt.target {
                CombatDamageTarget::Player(seat) => format!("Seat {}", seat + 1),
                CombatDamageTarget::Group(gid) => self.group_name(gid),
            };
            self.log_events.push(crate::game::LogEvent::Note(format!(
                "{source_name} deals {} combat damage to {target_name}",
                evt.amount
            )));
            match evt.target {
                CombatDamageTarget::Player(seat) => {
                    if !self.players[seat].lost {
                        if !self.player_cant_lose_life(seat) {
                            self.players[seat].life -= &evt.amount;
                        }
                        self.record_commander_damage(evt.source, seat, &evt.amount);
                    }
                }
                CombatDamageTarget::Group(gid) => {
                    let dmg = evt.amount.to_i64().unwrap_or(0);
                    if let Some(group) = self.battlefield.find(gid) {
                        let chars = self.compute_characteristics(group);
                        let is_pw = chars.card_types.contains(&CardType::Planeswalker);
                        let is_battle = chars.card_types.contains(&CardType::Battle);
                        if is_pw {
                            let current = group
                                .state
                                .counters
                                .get(&CounterKind::Loyalty)
                                .cloned()
                                .unwrap_or(Qty::ZERO);
                            let remove = current.clone().min(Qty::Small(dmg));
                            self.modify_battlefield_state(gid, &group.qty.clone(), |state| {
                                state
                                    .counters
                                    .insert(CounterKind::Loyalty, &current - &remove);
                            });
                            self.bump_characteristics_generation();
                        } else if is_battle {
                            let current = group
                                .state
                                .counters
                                .get(&CounterKind::Defense)
                                .cloned()
                                .unwrap_or(Qty::ZERO);
                            let remove = current.clone().min(Qty::Small(dmg));
                            self.modify_battlefield_state(gid, &group.qty.clone(), |state| {
                                state
                                    .counters
                                    .insert(CounterKind::Defense, &current - &remove);
                            });
                            self.bump_characteristics_generation();
                        }
                    }
                }
            }
            // Lifelink (rule 702.15b): the source's controller gains the damage it dealt.
            if let Some(src_group) = self.battlefield.find(evt.source)
                && self.has_keyword(&src_group.state, KeywordId::Lifelink)
            {
                let ctrl = self.effective_controller(src_group);
                self.players[ctrl].life += &evt.amount;
            }
        }

        for evt in &final_events {
            self.game_events.push(GameEvent {
                kind: GameEventKind::CombatDamage(evt.clone()),
                qty: Qty::ONE,
            });
        }
        self.combat_damage_events.extend(final_events);
    }
}
