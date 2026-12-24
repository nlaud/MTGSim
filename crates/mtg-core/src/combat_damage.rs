use crate::combat::{CombatDamage, CombatDamageEvent, CombatDamageTarget, assign_combat_damage};
use crate::events::{GameEvent, GameEventKind};
use crate::game::{Game, LogEvent};
use crate::object::{GroupId, PlayerId, TargetChoice};
use crate::qty::Qty;
use crate::replacement::PendingEvent;
use mtg_ir::card_type::CardType;
use mtg_ir::keyword::KeywordId;
use mtg_ir::obj_ref::CounterKind;

const MOST_SINGLE_HITS: usize = 64;

struct EqualHits {
    each: Qty,
    count: Qty,
}

#[derive(Default)]
struct Dealt {
    hits: Vec<EqualHits>,
}

impl Dealt {
    fn add(&mut self, each: Qty, count: Qty) {
        if each <= Qty::ZERO {
            return;
        }
        match self.hits.iter_mut().find(|hits| hits.each == each) {
            Some(hits) => hits.count += &count,
            None => self.hits.push(EqualHits { each, count }),
        }
    }

    fn times(&self) -> Qty {
        self.hits
            .iter()
            .fold(Qty::ZERO, |sum, hits| &sum + &hits.count)
    }

    fn total(&self) -> Qty {
        self.hits
            .iter()
            .fold(Qty::ZERO, |sum, hits| &sum + &(&hits.each * &hits.count))
    }
}

struct Taken {
    object: GroupId,
    count: Qty,
    each: Qty,
    excess: Qty,
}

impl Game {
    pub fn perform_combat_damage(&mut self, is_first_strike: bool) {
        let chosen = self.damage_assignments.take().unwrap_or_default();
        let mut attackers = self.combat_attackers();
        for attacker in &mut attackers {
            attacker.assignment = chosen
                .iter()
                .find(|a| a.attacker == attacker.info.group_id)
                .cloned();
        }
        let mut blockers = self.combat_blockers(&attackers);
        for blocker in &mut blockers {
            blocker.assignment = chosen
                .iter()
                .find(|a| a.attacker == blocker.info.group_id)
                .cloned();
        }
        self.damage_divided_by.clear();
        let damage = assign_combat_damage(&attackers, &blockers, is_first_strike);
        let shielded = self.spend_shields_in_combat(&damage);

        let mut events: Vec<(CombatDamageEvent, Dealt)> = Vec::new();
        for event in &damage.events {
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
            let amount = dealt.total();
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
        for (event, dealt) in &events {
            self.log_combat_damage(event);
            match event.target {
                CombatDamageTarget::Player(seat) => {
                    if self.infects_for(event.source).is_some() {
                        self.give_player_counters(seat, CounterKind::Poison, &event.amount);
                    } else if !self.player_cant_lose_life(seat) {
                        self.players[seat].life -= &event.amount;
                        self.record_life_change(seat, -&event.amount);
                        match lost_life.iter_mut().find(|(s, _)| *s == seat) {
                            Some((_, amount)) => *amount += &event.amount,
                            None => lost_life.push((seat, event.amount.clone())),
                        }
                    }
                    self.give_toxic_poison(event.source, seat, &dealt.times());
                    self.note_damage_taken(seat, &event.amount);
                    self.record_commander_damage(event.source, seat, &event.amount);
                    self.note_types_that_damaged_a_player(event.source);
                    self.note_freerunning_damage(event.source);
                }
                CombatDamageTarget::Group(id) => {
                    let Some(kind) = self.counters_damage_removes(id) else {
                        continue;
                    };
                    self.remove_damage_counters(id, kind, &event.amount);
                    if !taken.iter().any(|t| t.object == id) {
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
            for hits in &dealt.hits {
                self.game_events.push(GameEvent {
                    kind: GameEventKind::CombatDamage(CombatDamageEvent {
                        amount: hits.each.clone(),
                        ..event.clone()
                    }),
                    qty: hits.count.clone(),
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
            let copies = self
                .battlefield
                .find(id)
                .map_or(Qty::ONE, |g| g.qty.clone());
            let hit = if marked.is_zero() {
                Qty::ONE
            } else {
                marked.min(copies)
            };
            if self.consume_shield_counter(id, &hit) {
                shielded.push(id);
            }
        }
        shielded
    }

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
            match crate::replacement::apply_replacement_chain_in_order(self, pending) {
                PendingEvent::Damage { amount, .. } => amount,
                _ => Qty::ZERO,
            }
        };
        let mut dealt = Dealt::default();
        let hits = damage
            .hits
            .iter()
            .filter(|h| h.source == event.source && h.target == event.target);
        for hit in hits {
            if let Some(count) = hit.count.to_usize().filter(|n| *n <= MOST_SINGLE_HITS) {
                for _ in 0..count {
                    dealt.add(after(hit.each.clone()), Qty::ONE);
                }
                continue;
            }
            let rest = after(&hit.count * &hit.each);
            match rest.div_whole(&hit.count) {
                Some(each) => dealt.add(each, hit.count.clone()),
                None => dealt.add(rest, Qty::ONE),
            }
        }
        dealt
    }

    fn mark_combat_damage(
        &mut self,
        damage: &CombatDamage,
        events: &[(CombatDamageEvent, Dealt)],
    ) -> Vec<Taken> {
        let mut taken: Vec<Taken> = Vec::new();
        for (i, mark) in damage.marks.iter().enumerate() {
            if damage.marks[..i].iter().any(|m| m.target == mark.target) {
                self.pin_in_place(mark.target);
            }
        }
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
            let withered = mark
                .withering
                .and_then(|by| self.wither_creature(mark.target, &count, &amount, by, deathtouch));
            let marked = withered.or_else(|| {
                self.modify_battlefield_state(mark.target, &count, |state| {
                    state.marked_damage = state.marked_damage.saturating_add(each);
                    state.deathtouch_damage |= deathtouch;
                })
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

    pub(crate) fn pin_in_place(&mut self, permanent: GroupId) {
        if let Some(group) = self.battlefield.find_mut(permanent) {
            group.pinned = true;
        }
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

    fn counters_damage_removes(&self, id: GroupId) -> Option<CounterKind> {
        let group = self.battlefield.find(id)?;
        self.with_characteristics(group, |c| {
            if c.card_types.contains(&CardType::Planeswalker) {
                Some(CounterKind::Loyalty)
            } else if c.card_types.contains(&CardType::Battle) {
                Some(CounterKind::Defense)
            } else {
                None
            }
        })
    }

    fn remove_damage_counters(&mut self, id: GroupId, kind: CounterKind, amount: &Qty) {
        let Some(qty) = self.battlefield.find(id).map(|g| g.qty.clone()) else {
            return;
        };
        self.modify_battlefield_state(id, &qty, |state| {
            let current = state.counters.get(&kind).cloned().unwrap_or(Qty::ZERO);
            let rest = &current - &current.clone().min(amount.clone());
            state.counters.insert(kind, rest);
        });
    }

    pub(crate) fn push_life_lost(&mut self, player: usize, amount: &Qty) {
        self.game_events.push(GameEvent {
            kind: GameEventKind::LifeChange {
                player,
                delta: -amount.to_i64().unwrap_or(i64::MAX),
            },
            qty: Qty::ONE,
        });
    }

    pub(crate) fn controller_of_source_with(
        &self,
        source: GroupId,
        keyword: KeywordId,
    ) -> Option<usize> {
        if let Some(group) = self.battlefield.find(source) {
            return self.with_characteristics(group, |c| {
                c.keywords.contains(&keyword).then_some(c.controller)
            });
        }
        if let Some(spell) = self.stack.find(source) {
            return self
                .has_keyword(&spell.state, keyword)
                .then_some(spell.state.controller.0);
        }
        let snap = self.lki.get(source)?;
        let has = match &snap.types {
            Some(types) => types.keywords.contains(&keyword),
            None => self.has_keyword(&snap.state, keyword),
        };
        has.then_some(snap.state.controller.0)
    }

    pub(crate) fn source_has_deathtouch(&self, source: GroupId) -> bool {
        self.controller_of_source_with(source, KeywordId::Deathtouch)
            .is_some()
    }

    pub(crate) fn source_has_lifelink(&self, source: GroupId) -> bool {
        self.controller_of_source_with(source, KeywordId::Lifelink)
            .is_some()
    }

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

fn dealt_to(events: &[(CombatDamageEvent, Dealt)], target: CombatDamageTarget) -> Qty {
    events
        .iter()
        .filter(|(event, _)| event.target == target)
        .fold(Qty::ZERO, |sum, (event, _)| &sum + &event.amount)
}
