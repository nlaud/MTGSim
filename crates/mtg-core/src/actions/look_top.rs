use crate::decision::LibraryPickPurpose;
use crate::game::Game;
use crate::library_actions::{LibraryMoveSpec, PendingPick};
use crate::object::GroupId;
use crate::resolution::{ResolutionContext, StepResult};
use crate::zone::ZoneId;
use mtg_ir::effect::{Effect, LibraryCardDest, LibraryRestDest};
use mtg_ir::zone::ZoneKind;

fn dest_to_zone_kind(dest: LibraryCardDest) -> ZoneKind {
    match dest {
        LibraryCardDest::Hand => ZoneKind::Hand,
        LibraryCardDest::Battlefield => ZoneKind::Battlefield,
        LibraryCardDest::TopOfLibrary => ZoneKind::Library,
        LibraryCardDest::Graveyard => ZoneKind::Graveyard,
        LibraryCardDest::Exile | LibraryCardDest::ExileFaceDown => ZoneKind::Exile,
    }
}

impl Game {
    pub(crate) fn action_look_at_top(
        &mut self,
        eff: &Effect,
        controller: usize,
        context: &mut ResolutionContext,
        _step_res: &mut StepResult,
    ) {
        let Effect::LookAtTop {
            player,
            count,
            pick_count,
            up_to,
            filter,
            reveal,
            reveal_all,
            chosen_to,
            rest_to,
            tapped: _,
            plus_counters,
            hexproof_until_next_turn,
            shuffle,
            may_shuffle,
        } = eff
        else {
            return;
        };
        let total_look = self
            .eval_context_value(count, context)
            .to_usize()
            .unwrap_or(0);
        if total_look == 0 {
            return;
        }
        let pick_max = self
            .eval_context_value(pick_count, context)
            .to_usize()
            .unwrap_or(0);
        let source = context.source_permanent();
        let seats = self.eval_context_player(player, controller, context);
        let mut picks = Vec::new();
        for seat in seats {
            let raw = self.split_top_library_cards(seat, total_look);
            if raw.is_empty() {
                if *shuffle {
                    self.shuffle_library_preserving_new_objects(seat);
                }
                continue;
            }
            if *rest_to == LibraryRestDest::Hand && filter.is_none() {
                let mut next_gid = self.next_group_id;
                let _ = self.players[seat].library.pop_top(raw.len(), || {
                    let id = GroupId(next_gid);
                    next_gid += 1;
                    id
                });
                self.next_group_id = next_gid;
                for (_, state) in raw {
                    if *reveal_all {
                        self.reveal_object_state(seat, &state);
                    }
                    self.move_card_from_library_to_dest(
                        state,
                        LibraryMoveSpec {
                            controller: seat,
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
                if *shuffle {
                    self.shuffle_library_preserving_new_objects(seat);
                }
                continue;
            }
            let cards: Vec<_> = raw
                .into_iter()
                .map(|(gid, state)| {
                    let selectable = match filter {
                        Some(f) => self.state_matches_filter(&state, f, Some(source), seat),
                        None => true,
                    };
                    (gid, state, selectable)
                })
                .collect();
            let selectable_count = cards.iter().filter(|(_, _, ok)| *ok).count();
            let max = pick_max.min(selectable_count);
            let min = if *up_to || filter.is_some() { 0 } else { max };
            picks.push(PendingPick {
                seat,
                library_owner: seat,
                purpose: LibraryPickPurpose::Look {
                    chosen_to: dest_to_zone_kind(*chosen_to),
                    rest_to: *rest_to,
                    reveal: *reveal,
                    reveal_all: *reveal_all,
                    face_down: *chosen_to == LibraryCardDest::ExileFaceDown,
                },
                cards,
                graveyard_cards: Vec::new(),
                min,
                max,
                description: if filter.is_some() {
                    "matching card".to_string()
                } else {
                    "card".to_string()
                },
                plus_counters: *plus_counters,
                hexproof_until_next_turn: *hexproof_until_next_turn,
                shuffle_after: *shuffle,
                shuffle_before_put: false,
                may_shuffle: *may_shuffle,
                outside_game: false,
                source,
                reveal_on_pick: *reveal,
                reveal_all: *reveal_all,
            });
        }
        self.start_pick_batch(picks, context);
    }
}
