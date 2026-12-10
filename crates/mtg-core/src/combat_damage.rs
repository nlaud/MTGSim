//! Dealing combat damage (rules 510.2 and 120.3), and what lifelink and deathtouch add to any
//! damage (rules 702.2 and 702.15).
//!
//! All combat damage of a step is dealt at once. Each object that deals it triggers abilities for
//! itself, while an object or a player that is dealt damage by several sources notices it once.

use crate::combat::{CombatDamage, CombatDamageEvent, CombatDamageTarget, assign_combat_damage};
use crate::events::{GameEvent, GameEventKind};
use crate::game::{Game, LogEvent};
use crate::object::{GroupId, PlayerId, TargetChoice};
use crate::qty::Qty;
use crate::replacement::PendingEvent;
use mtg_ir::card_type::CardType;
use mtg_ir::keyword::KeywordId;
use mtg_ir::obj_ref::CounterKind;

/// The most objects whose damage is handled one at a time. The objects of a bigger pile share one
/// event, or a pile of millions would never finish.
const MOST_SINGLE_HITS: usize = 64;

/// How much damage one hit deals, and how many such hits there are.
type Dealt = Vec<(Qty, Qty)>;

fn add_dealt(dealt: &mut Dealt, each: Qty, count: Qty) {
    if each <= Qty::ZERO {
        return;
    }
    match dealt.iter_mut().find(|(amount, _)| *amount == each) {
        Some((_, hits)) => *hits += &count,
        None => dealt.push((each, count)),
    }
}

/// Damage that objects of a pile were dealt.
struct Taken {
    object: GroupId,
    count: Qty,
    each: Qty,
    excess: Qty,
}

impl Game {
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
        let shielded = self.spend_shields_in_combat(&damage);

        // Replacement and prevention effects apply to each combat damage event (rules 614, 615).
        let mut events: Vec<(CombatDamageEvent, Dealt)> = Vec::new();
        for event in &damage.events {
            // No damage is assigned to a player who left or to their permanents (rule 800.4e).
            let gone = match event.target {
                CombatDamageTarget::Player(seat) => self.players[seat].lost,
                CombatDamageTarget::Group(id) => self
                    .battlefield
                    .find(id)
                    .is_none_or(|g| self.players[self.effective_controller(g)].lost),
            };
            if gone
                || matches!(event.target, CombatDamageTarget::Group(id) if shielded.contains(&id))
            {
                continue;
            }
            let dealt = self.combat_damage_after_effects(&damage, event);
            let amount = dealt
                .iter()
                .fold(Qty::ZERO, |sum, (each, count)| &sum + &(each * count));
            if amount.is_positive() {
                let event = CombatDamageEvent {
                    amount,
                    ..event.clone()
                };
                events.push((event, dealt));
            }
        }

        let mut taken = self.mark_combat_damage(&damage, &events);
        let mut lost_life: Vec<(usize, Qty)> = Vec::new();
        for (event, _) in &events {
            self.log_combat_damage(event);
            match event.target {
                CombatDamageTarget::Player(seat) => {
                    if !self.player_cant_lose_life(seat) {
                        self.players[seat].life -= &event.amount;
                        match lost_life.iter_mut().find(|(s, _)| *s == seat) {
                            Some((_, amount)) => *amount += &event.amount,
                            None => lost_life.push((seat, event.amount.clone())),
                        }
                    }
                    self.record_commander_damage(event.source, seat, &event.amount);
                }
                CombatDamageTarget::Group(id) => {
                    if self.remove_defense_counters(id, &event.amount)
                        && !taken.iter().any(|t| t.object == id)
                    {
                        taken.push(Taken {
                            object: id,
                            count: Qty::ONE,
                            each: dealt_to(&events, event.target),
                            excess: Qty::ZERO,
                        });
                    }
                }
            }
        }

        for (event, dealt) in &events {
            for (each, count) in dealt {
                self.game_events.push(GameEvent {
                    kind: GameEventKind::CombatDamage(CombatDamageEvent {
                        amount: each.clone(),
                        ..event.clone()
                    }),
                    qty: count.clone(),
                });
            }
        }
        for hurt in taken {
            self.game_events.push(GameEvent {
                kind: GameEventKind::TookCombatDamage {
                    object: hurt.object,
                    amount: hurt.each,
                    excess: hurt.excess,
                },
                qty: hurt.count,
            });
        }
        for (seat, amount) in lost_life {
            self.push_life_lost(seat, &amount);
        }
        let events: Vec<CombatDamageEvent> = events.into_iter().map(|(event, _)| event).collect();
        self.gain_life_from_combat(&events);
        self.combat_damage_events.extend(events);
    }

    /// A shield counter on a permanent prevents all damage it would be dealt at once
    /// (rule 122.1c). Returns the groups whose objects used one.
    fn spend_shields_in_combat(&mut self, damage: &CombatDamage) -> Vec<GroupId> {
        let mut shielded = Vec::new();
        for event in &damage.events {
            let CombatDamageTarget::Group(id) = event.target else {
                continue;
            };
            if shielded.contains(&id) {
                continue;
            }
            let marked = damage
                .marks
                .iter()
                .filter(|m| m.target == id)
                .fold(Qty::ZERO, |sum, m| &sum + &m.count);
            let hit = if marked.is_zero() { Qty::ONE } else { marked };
            if self.consume_shield_counter(id, &hit) {
                shielded.push(id);
            }
        }
        shielded
    }

    /// What the hits of one event deal after replacement and prevention effects. Every object of a
    /// pile is a source of its own, so the effects apply to one object at a time (rules 614.5 and
    /// 615.10).
    fn combat_damage_after_effects(
        &mut self,
        damage: &CombatDamage,
        event: &CombatDamageEvent,
    ) -> Dealt {
        let target = match event.target {
            CombatDamageTarget::Player(seat) => TargetChoice::Player(PlayerId(seat)),
            CombatDamageTarget::Group(id) => TargetChoice::Object(id),
        };
        let mut after = |amount: Qty| {
            let pending = PendingEvent::Damage {
                source: event.source,
                target,
                amount,
                is_combat: true,
                qty: Qty::ONE,
            };
            // Combat damage is dealt at once, so the effects that apply to it are put in order
            // without a question.
            match crate::replacement::apply_replacement_chain_in_order(self, pending) {
                PendingEvent::Damage { amount, .. } => amount,
                _ => Qty::ZERO,
            }
        };
        let mut dealt = Vec::new();
        let hits = damage
            .hits
            .iter()
            .filter(|h| h.source == event.source && h.target == event.target);
        for hit in hits {
            if let Some(count) = hit.count.to_usize().filter(|n| *n <= MOST_SINGLE_HITS) {
                for _ in 0..count {
                    add_dealt(&mut dealt, after(hit.each.clone()), Qty::ONE);
                }
                continue;
            }
            let rest = after(&hit.count * &hit.each);
            match rest.div_whole(&hit.count) {
                Some(each) => add_dealt(&mut dealt, each, hit.count.clone()),
                None => add_dealt(&mut dealt, rest, Qty::ONE),
            }
        }
        dealt
    }

    /// Marks damage object by object: a pile whose objects take different damage splits.
    fn mark_combat_damage(
        &mut self,
        damage: &CombatDamage,
        events: &[(CombatDamageEvent, Dealt)],
    ) -> Vec<Taken> {
        let mut taken: Vec<Taken> = Vec::new();
        for mark in &damage.marks {
            let target = CombatDamageTarget::Group(mark.target);
            let assigned = damage
                .events
                .iter()
                .filter(|e| e.target == target)
                .fold(Qty::ZERO, |sum, e| &sum + &e.amount);
            let dealt = dealt_to(events, target);
            let each = match (assigned.to_i64(), dealt.to_i64()) {
                (Some(assigned), Some(dealt)) if assigned != dealt => {
                    let part =
                        i128::from(mark.each) * i128::from(dealt) / i128::from(assigned.max(1));
                    i32::try_from(part).unwrap_or(i32::MAX)
                }
                _ => mark.each,
            };
            let Some(group) = self.battlefield.find(mark.target) else {
                continue;
            };
            if each <= 0 {
                continue;
            }
            let deathtouch = mark.deathtouch;
            let amount = Qty::from(i64::from(each));
            let excess =
                self.excess_over_lethal(&TargetChoice::Object(mark.target), &amount, deathtouch);
            let count = group.qty.clone().min(mark.count.clone());
            let marked = self.modify_battlefield_state(mark.target, &count, |state| {
                state.marked_damage = state.marked_damage.saturating_add(each);
                state.deathtouch_damage |= deathtouch;
            });
            let Some(object) = marked else {
                continue;
            };
            match taken.iter_mut().find(|t| t.object == object) {
                Some(before) => {
                    before.each += &amount;
                    before.excess += &excess;
                }
                None => taken.push(Taken {
                    object,
                    count,
                    each: amount,
                    excess,
                }),
            }
        }
        taken
    }

    fn log_combat_damage(&mut self, event: &CombatDamageEvent) {
        let source = self.group_name(event.source);
        let target = match event.target {
            CombatDamageTarget::Player(seat) => format!("Seat {}", seat + 1),
            CombatDamageTarget::Group(id) => self.group_name(id),
        };
        self.log_events.push(LogEvent::Note(format!(
            "{source} deals {} combat damage to {target}",
            event.amount
        )));
    }

    /// Damage removes loyalty counters from a planeswalker and defense counters from a battle
    /// (rules 120.3c and 120.3h). Returns whether the permanent is one of those.
    fn remove_defense_counters(&mut self, id: GroupId, amount: &Qty) -> bool {
        let Some(group) = self.battlefield.find(id) else {
            return false;
        };
        let qty = group.qty.clone();
        let kind = self.with_characteristics(group, |c| {
            if c.card_types.contains(&CardType::Planeswalker) {
                Some(CounterKind::Loyalty)
            } else if c.card_types.contains(&CardType::Battle) {
                Some(CounterKind::Defense)
            } else {
                None
            }
        });
        let Some(kind) = kind else {
            return false;
        };
        self.modify_battlefield_state(id, &qty, |state| {
            let current = state.counters.get(&kind).cloned().unwrap_or(Qty::ZERO);
            let rest = &current - &current.clone().min(amount.clone());
            state.counters.insert(kind, rest);
        });
        true
    }

    /// Damage to a player makes that player lose life (rule 120.3a).
    pub(crate) fn push_life_lost(&mut self, player: usize, amount: &Qty) {
        self.game_events.push(GameEvent {
            kind: GameEventKind::LifeChange {
                player,
                delta: -amount.to_i64().unwrap_or(i64::MAX),
            },
            qty: Qty::ONE,
        });
    }

    /// The controller of a source of damage, if the source has the keyword now or had it as it
    /// left (rules 702.2e and 702.15c).
    fn controller_of_source_with(&self, source: GroupId, keyword: KeywordId) -> Option<usize> {
        if let Some(group) = self.battlefield.find(source) {
            return self.with_characteristics(group, |c| {
                c.keywords.contains(&keyword).then_some(c.controller)
            });
        }
        let state = match self.stack.find(source) {
            Some(spell) => &spell.state,
            None => &self.lki.get(source)?.state,
        };
        self.has_keyword(state, keyword)
            .then_some(state.controller.0)
    }

    pub(crate) fn source_has_deathtouch(&self, source: GroupId) -> bool {
        self.controller_of_source_with(source, KeywordId::Deathtouch)
            .is_some()
    }

    pub(crate) fn source_has_lifelink(&self, source: GroupId) -> bool {
        self.controller_of_source_with(source, KeywordId::Lifelink)
            .is_some()
    }

    /// The controller of a source with lifelink gains life for the damage (rule 702.15b).
    pub(crate) fn gain_life_from_lifelink(&mut self, source: GroupId, amount: Qty) {
        if let Some(player) = self.controller_of_source_with(source, KeywordId::Lifelink)
            && amount.is_positive()
            && !self.player_cant_gain_life(player)
        {
            let gain = PendingEvent::LifeGain { player, amount };
            let gain = crate::replacement::apply_replacement_chain_in_order(self, gain);
            self.execute_final_event(gain);
        }
    }

    /// Each source with lifelink is a life gain of its own (rule 702.15e).
    fn gain_life_from_combat(&mut self, events: &[CombatDamageEvent]) {
        let mut sources: Vec<(GroupId, Qty)> = Vec::new();
        for event in events {
            match sources.iter_mut().find(|(id, _)| *id == event.source) {
                Some((_, amount)) => *amount += &event.amount,
                None => sources.push((event.source, event.amount.clone())),
            }
        }
        for (source, amount) in sources {
            let pile = self
                .battlefield
                .find(source)
                .map_or(Qty::ONE, |g| g.qty.clone());
            match (amount.div_whole(&pile), pile.to_usize()) {
                (Some(each), Some(count)) if count <= MOST_SINGLE_HITS => {
                    for _ in 0..count {
                        self.gain_life_from_lifelink(source, each.clone());
                    }
                }
                _ => self.gain_life_from_lifelink(source, amount),
            }
        }
    }
}

/// All the damage that one player or the objects of one group were dealt.
fn dealt_to(events: &[(CombatDamageEvent, Dealt)], target: CombatDamageTarget) -> Qty {
    events
        .iter()
        .filter(|(event, _)| event.target == target)
        .fold(Qty::ZERO, |sum, (event, _)| &sum + &event.amount)
}
