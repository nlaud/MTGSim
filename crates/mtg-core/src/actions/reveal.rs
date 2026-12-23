use crate::events::{GameEvent, GameEventKind};
use crate::game::Game;
use crate::library_actions::LibraryMoveSpec;
use crate::object::{Group, GroupId, ObjectState};
use crate::qty::Qty;
use crate::resolution::{ResolutionContext, StepResult};
use crate::zone::ZoneId;
use mtg_ir::effect::{Effect, LibraryCardDest, LibraryRestDest, RevealZone};

impl Game {
    pub(crate) fn action_reveal_cards(
        &mut self,
        eff: &Effect,
        controller: usize,
        context: &mut ResolutionContext,
        _step_res: &mut StepResult,
    ) {
        let Effect::RevealCards {
            count,
            player,
            zone,
        } = eff
        else {
            return;
        };
        let seats = self.eval_context_player(player, controller, context);
        let n = self
            .eval_context_value(count, context)
            .to_usize()
            .unwrap_or(usize::MAX);
        match zone {
            RevealZone::Hand => {
                for seat in seats {
                    let states: Vec<ObjectState> = self.players[seat]
                        .hand
                        .groups
                        .iter()
                        .flat_map(|g| {
                            let times = g.qty.to_usize().unwrap_or(1);
                            std::iter::repeat_n(g.state.clone(), times)
                        })
                        .take(n)
                        .collect();
                    for state in states {
                        self.reveal_object_state(seat, &state);
                    }
                }
            }
            RevealZone::TopOfLibrary => {
                for seat in seats {
                    let cards = self.split_top_library_cards(seat, n);
                    for (_, state) in cards {
                        self.reveal_object_state(seat, &state);
                    }
                }
            }
        }
    }

    pub(crate) fn action_reveal_until(
        &mut self,
        eff: &Effect,
        controller: usize,
        context: &mut ResolutionContext,
        _step_res: &mut StepResult,
    ) {
        let Effect::RevealUntil {
            player,
            filter,
            count,
            found_to,
            rest_to,
            put_all_revealed,
        } = eff
        else {
            return;
        };
        let target_count = self
            .eval_context_value(count, context)
            .to_usize()
            .unwrap_or(1);
        let seats = self.eval_context_player(player, controller, context);
        let source = context.source_permanent();
        for seat in seats {
            let mut found: Vec<ObjectState> = Vec::new();
            let mut rest: Vec<ObjectState> = Vec::new();
            while found.len() < target_count {
                let mut next_gid = self.next_group_id;
                let popped = self.players[seat].library.pop_top(1, || {
                    let id = GroupId(next_gid);
                    next_gid += 1;
                    id
                });
                self.next_group_id = next_gid;
                let Some(group) = popped.into_iter().next() else {
                    break;
                };
                self.reveal_object_state(seat, &group.state);
                if self.state_matches_filter(&group.state, filter, Some(source), controller) {
                    found.push(group.state);
                } else {
                    rest.push(group.state);
                }
            }
            if *put_all_revealed {
                for state in rest.into_iter().chain(found) {
                    self.move_card_from_library_to_dest(
                        state,
                        LibraryMoveSpec {
                            controller,
                            library_owner: seat,
                            dest: *found_to,
                            tapped: false,
                            plus_counters: 0,
                            hexproof_until_next_turn: false,
                            source,
                            from: ZoneId::Library(seat),
                        },
                    );
                }
                continue;
            }
            for state in found {
                self.move_card_from_library_to_dest(
                    state,
                    LibraryMoveSpec {
                        controller,
                        library_owner: seat,
                        dest: *found_to,
                        tapped: false,
                        plus_counters: 0,
                        hexproof_until_next_turn: false,
                        source,
                        from: ZoneId::Library(seat),
                    },
                );
            }
            match rest_to {
                LibraryRestDest::TopAnyOrder => {
                    for mut state in rest.into_iter().rev() {
                        state.become_new_object();
                        let gid = self.gen_group_id();
                        self.players[seat].library.push_top_unmerged(Group::new(
                            gid,
                            Qty::ONE,
                            state,
                        ));
                    }
                }
                LibraryRestDest::BottomAnyOrder => {
                    for mut state in rest {
                        state.become_new_object();
                        let gid = self.gen_group_id();
                        self.players[seat]
                            .library
                            .push_bottom(Group::new(gid, Qty::ONE, state));
                    }
                }
                LibraryRestDest::BottomRandomOrder => {
                    let counted: Vec<(ObjectState, Qty)> = rest
                        .into_iter()
                        .map(|mut s| {
                            s.become_new_object();
                            (s, Qty::ONE)
                        })
                        .collect();
                    for (state, qty) in self.rng.shuffle_multiset(counted) {
                        let gid = self.gen_group_id();
                        self.players[seat]
                            .library
                            .push_bottom(Group::new(gid, qty, state));
                    }
                }
                LibraryRestDest::Graveyard => {
                    for mut state in rest {
                        state.become_new_object();
                        let gid = self.gen_group_id();
                        let landed =
                            self.players[seat]
                                .graveyard
                                .push_top(Group::new(gid, Qty::ONE, state));
                        self.game_events.push(GameEvent {
                            kind: GameEventKind::ZoneChange {
                                object: landed,
                                from: ZoneId::Library(seat),
                                to: ZoneId::Graveyard(seat),
                            },
                            qty: Qty::ONE,
                        });
                    }
                }
                LibraryRestDest::Exile => {
                    for mut state in rest {
                        state.become_new_object();
                        let gid = self.gen_group_id();
                        let landed =
                            self.exile
                                .insert(state, Qty::ONE, crate::PilePin::Unpinned, gid);
                        self.game_events.push(GameEvent {
                            kind: GameEventKind::ZoneChange {
                                object: landed,
                                from: ZoneId::Library(seat),
                                to: ZoneId::Exile,
                            },
                            qty: Qty::ONE,
                        });
                    }
                }
                LibraryRestDest::ShuffleIntoLibrary => {
                    for mut state in rest {
                        state.become_new_object();
                        let gid = self.gen_group_id();
                        self.players[seat]
                            .library
                            .push_bottom(Group::new(gid, Qty::ONE, state));
                    }
                    self.shuffle_library_preserving_new_objects(seat);
                }
                LibraryRestDest::Hand => {
                    for state in rest {
                        self.move_card_from_library_to_dest(
                            state,
                            LibraryMoveSpec {
                                controller,
                                library_owner: seat,
                                dest: LibraryCardDest::Hand,
                                tapped: false,
                                plus_counters: 0,
                                hexproof_until_next_turn: false,
                                source,
                                from: ZoneId::Library(seat),
                            },
                        );
                    }
                }
            }
        }
    }
}
