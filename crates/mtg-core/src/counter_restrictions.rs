//! Static abilities that keep counters off objects (rule 113.6i) and objects off the
//! battlefield (rules 111.5 and 608.3e).

use crate::game::Game;
use crate::object::{Group, GroupId, ObjectState};
use mtg_ir::ability::Ability;
use mtg_ir::continuous::ContinuousModification;
use mtg_ir::filter::Filter;
use mtg_ir::obj_ref::CounterKind;

impl Game {
    /// Whether an ability says that counters of this kind can't be put on the object. The
    /// object's own ability works as it enters and while it is on the battlefield; an ability of
    /// another permanent works through its filter.
    pub(crate) fn counters_blocked(&self, state: &ObjectState, counter: CounterKind) -> bool {
        let blocks = |abilities: &[Ability], own: bool, viewer: usize| {
            abilities.iter().any(|a| {
                let Ability::Static(sa) = a else {
                    return false;
                };
                sa.modifications.iter().any(|m| {
                    matches!(m, ContinuousModification::CantHaveCounters(kind)
                        if kind.is_none() || *kind == Some(counter))
                }) && if own {
                    sa.filter == Filter::SelfRef
                } else {
                    sa.filter != Filter::SelfRef
                        && self.state_matches_filter(state, &sa.filter, viewer)
                }
            })
        };
        if let Some(def) = self.get_card_def(&state.kind)
            && blocks(&def.active_face(state).abilities, true, state.controller.0)
        {
            return true;
        }
        self.battlefield.groups.iter().any(|g| {
            let chars = self.compute_characteristics(g);
            blocks(&chars.abilities, false, chars.controller)
        })
    }

    /// Whether a token with these characteristics can't enter the battlefield because of a
    /// static ability, or because it would be a copy of an instant or sorcery card (rule 111.5).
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
        let state = ObjectState::new_token(definition.clone(), crate::object::PlayerId(seat));
        let token = Group::new(GroupId(0), crate::qty::Qty::ONE, state);
        self.cant_enter_battlefield(&token, seat)
    }

    /// Whether a static ability says that the object can't enter the battlefield under the
    /// control of `seat` (rules 111.5 and 608.3e). A player who paid to ignore the ability is
    /// not held back by it (rule 116.2d).
    pub(crate) fn cant_enter_battlefield(&self, entering: &Group, seat: usize) -> bool {
        self.battlefield.groups.iter().any(|source| {
            let (controller, bars) = self.with_characteristics(source, |chars| {
                let bars: Vec<Filter> = chars
                    .abilities
                    .iter()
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
                            Some(sa.filter.clone())
                        }
                        _ => None,
                    })
                    .collect();
                (chars.controller, bars)
            });
            bars.iter().any(|filter| {
                let chars = crate::continuous::ComputedCharacteristics::from_base(
                    &entering.state,
                    &*self.catalog,
                );
                self.chars_match(&chars, entering, filter, source.id, controller)
            })
        })
    }

    /// Whether counters of this kind can be put on the permanent now.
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

impl Game {
    /// Removes up to `count` counters of one kind from a permanent. Returns how many were taken.
    pub(crate) fn remove_counters_from(
        &mut self,
        gid: crate::object::GroupId,
        qty: &crate::qty::Qty,
        counter: CounterKind,
        count: &crate::qty::Qty,
    ) -> crate::qty::Qty {
        use crate::events::{GameEvent, GameEventKind};
        use crate::qty::Qty;
        let Some(group) = self.battlefield.find(gid) else {
            return Qty::ZERO;
        };
        let have = group
            .state
            .counters
            .get(&counter)
            .cloned()
            .unwrap_or(Qty::ZERO);
        let taken = have.clone().min(count.clone());
        if !taken.is_positive() {
            return Qty::ZERO;
        }
        let left = &have - &taken;
        let mut removed = Qty::ZERO;
        if self
            .modify_battlefield_state(gid, qty, |state| {
                if left.is_positive() {
                    state.counters.insert(counter, left.clone());
                } else {
                    state.counters.remove(&counter);
                }
            })
            .is_some()
        {
            removed = taken.clone();
            self.game_events.push(GameEvent {
                kind: GameEventKind::CountersRemoved {
                    object: gid,
                    counter,
                    count: taken,
                },
                qty: qty.clone(),
            });
        }
        removed
    }

    /// Moves counters from one permanent to another. When either part can't be done, nothing
    /// moves (rule 122.5).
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
    /// The counters an object has, or had when it left the battlefield. A permanent that is
    /// still there loses them as they move; one that is gone is not touched (rules 122.8, 122.9).
    pub(crate) fn counters_of_ref(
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
    /// What the counters of this kind that `putter` puts on a permanent are multiplied by: two
    /// for each permanent they control that doubles them (rules 122.6 and 122.6a).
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
                    .abilities
                    .iter()
                    .filter(|a| {
                        matches!(a, Ability::Static(sa) if sa.modifications.iter().any(doubles))
                    })
                    .count()
            });
            // Each permanent of a pile doubles them once more.
            let copies = g.qty.to_usize().unwrap_or(1) * doublers;
            for _ in 0..copies {
                factor = factor.saturating_mul(2);
            }
        }
        factor
    }
}
