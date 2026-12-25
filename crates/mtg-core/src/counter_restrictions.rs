use crate::DecisionError;
use crate::events::{GameEvent, GameEventKind};
use crate::game::Game;
use crate::object::{Group, GroupId, ObjectState};
use mtg_ir::Value;
use mtg_ir::ability::{Ability, StaticAbility};
use mtg_ir::continuous::ContinuousModification;
use mtg_ir::filter::Filter;
use mtg_ir::obj_ref::CounterKind;
use mtg_ir::qty::Qty;
use mtg_ir::replacement::{CounterModification, ReplacementKind};

impl Game {
    pub(crate) fn counters_blocked(&self, state: &ObjectState, counter: CounterKind) -> bool {
        let blocks = |sa: &StaticAbility| {
            sa.modifications.iter().any(|m| {
                matches!(m, ContinuousModification::CantHaveCounters(kind)
                    if kind.is_none() || *kind == Some(counter))
            })
        };
        let own = self.get_card_def(&state.kind).is_some_and(|def| {
            def.active_face(state).abilities.iter().any(
                |a| matches!(a, Ability::Static(sa) if blocks(sa) && sa.filter == Filter::SelfRef),
            )
        });
        own || self.battlefield.groups.iter().any(|g| {
            let chars = self.compute_characteristics(g);
            chars.iter_abilities().any(|a| {
                matches!(a, Ability::Static(sa) if blocks(sa)
                    && sa.filter != Filter::SelfRef
                    && self.state_matches_filter(state, &sa.filter, Some(g.id), chars.controller))
            })
        })
    }

    pub(crate) fn token_cant_enter(
        &self,
        definition: &crate::catalog::TokenDef,
        seat: usize,
    ) -> bool {
        use mtg_ir::card_type::CardType;
        if definition
            .card_types
            .iter()
            .any(|t| matches!(t, CardType::Instant | CardType::Sorcery))
        {
            return true;
        }
        let token = Self::token_about_to_enter(definition, seat);
        self.aura_would_enchant_nothing(&token) || self.cant_enter_battlefield(&token, seat)
    }

    fn token_about_to_enter(definition: &crate::catalog::TokenDef, seat: usize) -> Group {
        let state = ObjectState::new_token(definition.clone(), crate::object::PlayerId(seat));
        Group::new(GroupId(0), crate::qty::Qty::ONE, state)
    }

    pub(crate) fn token_copy_would_enchant_nothing(
        &self,
        copied: mtg_ir::CopiableValues,
        seat: usize,
    ) -> bool {
        let definition = crate::catalog::TokenDef::copying(copied);
        self.aura_would_enchant_nothing(&Self::token_about_to_enter(&definition, seat))
    }

    pub(crate) fn cant_enter_battlefield(&self, entering: &Group, seat: usize) -> bool {
        self.battlefield.groups.iter().any(|source| {
            let (controller, bars) = self.with_characteristics(source, |chars| {
                let bars: Vec<(usize, Filter)> = chars
                    .iter_abilities()
                    .enumerate()
                    .filter_map(|(index, ability)| match ability {
                        Ability::Static(sa)
                            if sa
                                .modifications
                                .contains(&ContinuousModification::CantEnterBattlefield)
                                && !self.static_ignored(source.id, index, seat)
                                && sa
                                    .condition
                                    .as_ref()
                                    .is_none_or(|c| self.eval_condition(c, chars.controller)) =>
                        {
                            Some((index, sa.filter.clone()))
                        }
                        _ => None,
                    })
                    .collect();
                (chars.controller, bars)
            });
            bars.iter().any(|(ab_idx, filter)| {
                let chars = crate::continuous::ComputedCharacteristics::from_base(
                    &entering.state,
                    &*self.catalog,
                );
                let blocked = self.chars_match(&chars, entering, filter, source.id, controller);
                if blocked {
                    self.record_static_rule_hit_by_group(source.id, *ab_idx);
                }
                blocked
            })
        })
    }

    pub(crate) fn permanent_blocks_counters(
        &self,
        gid: crate::object::GroupId,
        counter: CounterKind,
    ) -> bool {
        self.battlefield
            .find(gid)
            .is_some_and(|g| self.counters_blocked(&g.state, counter))
    }
}

impl ObjectState {
    pub(crate) fn has_counters_to_remove(&self, counter: CounterKind, count: &Value) -> bool {
        matches!(count, Value::Fixed(count)
            if self.counters.get(&counter).is_some_and(|have| have >= count))
    }

    pub(crate) fn take_counters(
        &mut self,
        counter: CounterKind,
        count: &Value,
    ) -> Result<(CounterKind, Qty), DecisionError> {
        let Value::Fixed(taken) = count else {
            return Err(DecisionError::InvalidDecision(
                "The number of counters to remove is not known".to_string(),
            ));
        };
        if !self.has_counters_to_remove(counter, count) {
            return Err(DecisionError::InvalidDecision(
                "Not enough counters to remove".to_string(),
            ));
        }
        let left = &self.counters[&counter] - taken;
        if left.is_positive() {
            self.counters.insert(counter, left);
        } else {
            self.counters.remove(&counter);
        }
        Ok((counter, taken.clone()))
    }
}

impl Game {
    pub(crate) fn counters_on(&self, object: GroupId, counter: CounterKind) -> Qty {
        self.battlefield
            .find(object)
            .or_else(|| self.exile.find(object))
            .and_then(|group| group.state.counters.get(&counter).cloned())
            .unwrap_or(Qty::ZERO)
    }

    pub(crate) fn emit_counters_removed(
        &mut self,
        object: GroupId,
        qty: &Qty,
        removed: Vec<(CounterKind, Qty)>,
    ) {
        for (counter, count) in removed {
            self.game_events.push(GameEvent {
                kind: GameEventKind::CountersRemoved {
                    object,
                    counter,
                    count,
                },
                qty: qty.clone(),
            });
        }
    }

    pub(crate) fn remove_counters_from(
        &mut self,
        gid: crate::object::GroupId,
        qty: &crate::qty::Qty,
        counter: CounterKind,
        count: &crate::qty::Qty,
    ) -> crate::qty::Qty {
        let have = self.counters_on(gid, counter);
        let taken = have.clone().min(count.clone());
        if !taken.is_positive() {
            return Qty::ZERO;
        }
        let left = &have - &taken;
        let mut removed = Qty::ZERO;
        let change = |state: &mut crate::object::ObjectState| {
            if left.is_positive() {
                state.counters.insert(counter, left.clone());
            } else {
                state.counters.remove(&counter);
            }
        };
        let changed = if self.battlefield.find(gid).is_some() {
            self.modify_battlefield_state(gid, qty, change).map(|_| gid)
        } else {
            self.modify_exiled_state(gid, qty, change)
        };
        if let Some(object) = changed {
            removed = taken.clone();
            self.game_events.push(GameEvent {
                kind: GameEventKind::CountersRemoved {
                    object,
                    counter,
                    count: taken,
                },
                qty: qty.clone(),
            });
        }
        removed
    }

    pub(crate) fn move_counters_between(
        &mut self,
        from: (crate::object::GroupId, &crate::qty::Qty),
        to: (crate::object::GroupId, &crate::qty::Qty),
        counter: CounterKind,
        count: &crate::qty::Qty,
    ) {
        use crate::events::{GameEvent, GameEventKind};
        use crate::qty::Qty;
        if from.0 == to.0 || self.permanent_blocks_counters(to.0, counter) {
            return;
        }
        let (Some(source), Some(_)) = (self.battlefield.find(from.0), self.battlefield.find(to.0))
        else {
            return;
        };
        let have = source
            .state
            .counters
            .get(&counter)
            .cloned()
            .unwrap_or(Qty::ZERO);
        if &have < count || !count.is_positive() {
            return;
        }
        let taken = self.remove_counters_from(from.0, from.1, counter, count);
        if !taken.is_positive() {
            return;
        }
        if self
            .modify_battlefield_state(to.0, to.1, |state| {
                *state.counters.entry(counter).or_insert(Qty::ZERO) += &taken;
            })
            .is_some()
        {
            self.game_events.push(GameEvent {
                kind: GameEventKind::Counters {
                    object: to.0,
                    counter,
                    count: taken,
                },
                qty: to.1.clone(),
            });
        }
    }
}

impl Game {
    pub(crate) fn take_counters_of_ref(
        &mut self,
        obj: &mtg_ir::obj_ref::ObjRef,
        context: &crate::resolution::ResolutionContext,
    ) -> Vec<(CounterKind, crate::qty::Qty)> {
        use mtg_ir::obj_ref::ObjRef;
        let (gid, snapshot) = match obj {
            ObjRef::Source => (Some(context.source), context.source_snapshot.clone()),
            ObjRef::Triggering => (
                None,
                context
                    .trigger_context
                    .as_ref()
                    .and_then(|tc| tc.triggering_object.as_ref().map(|b| (**b).clone())),
            ),
            ObjRef::Granter => (self.granter_permanent(context.granter), None),
            _ => (None, None),
        };
        if let Some(gid) = gid
            && let Some(group) = self.battlefield.find(gid)
        {
            let counters: Vec<_> = group
                .state
                .counters
                .iter()
                .map(|(k, v)| (*k, v.clone()))
                .collect();
            let qty = group.qty.clone();
            for (kind, count) in &counters {
                self.remove_counters_from(gid, &qty, *kind, count);
            }
            return counters;
        }
        snapshot
            .map(|s| {
                s.state
                    .counters
                    .iter()
                    .map(|(k, v)| (*k, v.clone()))
                    .collect()
            })
            .unwrap_or_default()
    }
}

impl Game {
    pub(crate) fn put_counters_by(
        &mut self,
        putter: usize,
        object: GroupId,
        counter: CounterKind,
        count: &Qty,
    ) {
        let holder = self
            .battlefield
            .find(object)
            .map_or(putter, |group| self.effective_controller(group));
        let count = count * &Qty::from(self.counters_put_factor(putter, counter));
        self.apply_and_execute_event(crate::replacement::PendingEvent::PutCounters {
            object,
            controller: holder,
            counter,
            count,
            qty: Qty::ONE,
        });
    }

    /// How many counters a player puts on a permanent they control to pay a cost of `count`
    /// counters. That player orders the effects that change the number (rule 616.1), and more
    /// counters come from the additions before the doublings.
    pub(crate) fn counters_put_to_pay(&self, seat: usize, counter: CounterKind, count: i64) -> Qty {
        let mut added = 0i64;
        let mut factor = self.counters_put_factor(seat, counter);
        for effect in crate::replacement::collect_active_replacement_effects(self, None) {
            let ReplacementKind::Counters {
                player,
                modification,
            } = &effect.effect.kind
            else {
                continue;
            };
            if !crate::replacement::player_matches_seat(effect.controller, player, seat) {
                continue;
            }
            for _ in 0..crate::replacement::replacement_copies(self, &effect) {
                match modification {
                    CounterModification::Add { amount } => added += i64::from(*amount),
                    CounterModification::Double => factor = factor.saturating_mul(2),
                }
            }
        }
        Qty::from((count + added).saturating_mul(factor))
    }

    pub(crate) fn counters_put_factor(&self, putter: usize, counter: CounterKind) -> i64 {
        let mut factor = 1i64;
        for g in &self.battlefield.groups {
            let doublers = self.with_characteristics(g, |chars| {
                if chars.controller != putter {
                    return 0;
                }
                let doubles = |m: &ContinuousModification| {
                    matches!(m, ContinuousModification::DoubleCountersYouPut(kind)
                        if kind.is_none_or(|k| k == counter))
                };
                chars
                    .iter_abilities()
                    .enumerate()
                    .filter(|(ab_idx, a)| {
                        let matched = matches!(a, Ability::Static(sa) if sa.modifications.iter().any(doubles));
                        if matched {
                            self.record_static_rule_hit_by_group(g.id, *ab_idx);
                        }
                        matched
                    })
                    .count()
            });
            let copies = g.qty.to_usize().unwrap_or(1) * doublers;
            for _ in 0..copies {
                factor = factor.saturating_mul(2);
            }
        }
        factor
    }
}
