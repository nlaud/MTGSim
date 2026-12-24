use crate::decision::LibraryPickPurpose;
use crate::events::{GameEvent, GameEventKind};
use crate::game::Game;
use crate::library_actions::PendingPick;
use crate::object::{ObjectState, PlayerId};
use crate::qty::Qty;
use crate::resolution::{ResolutionContext, StepResult};
use mtg_ir::effect::{Effect, LibraryCardDest};
use mtg_ir::filter::Filter;
use mtg_ir::obj_ref::Value;
use mtg_ir::replacement::ReplacementKind;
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
    fn search_top_limit(&self, searcher: usize) -> Option<usize> {
        let mut limit: Option<usize> = None;
        for g in &self.battlefield.groups {
            let ctrl = self.effective_controller(g);
            for ab in &self.abilities_in_play(g) {
                let mtg_ir::Ability::Static(sa) = ab else {
                    continue;
                };
                let Some(ref repl) = sa.replacement else {
                    continue;
                };
                if let Some(ref cond) = repl.condition
                    && !self.eval_condition(cond, ctrl)
                {
                    continue;
                }
                if let ReplacementKind::SearchLibraryTop { player, count } = &repl.kind
                    && crate::replacement::player_filter_matches(ctrl, player, searcher)
                {
                    let n = *count as usize;
                    limit = Some(limit.map_or(n, |cur| cur.min(n)));
                }
            }
        }
        limit
    }

    fn with_known_values(&self, filter: Filter, context: &ResolutionContext) -> Filter {
        let each = |parts: Vec<Filter>| {
            parts
                .into_iter()
                .map(|part| self.with_known_values(part, context))
                .collect()
        };
        match filter {
            Filter::And(parts) => Filter::And(each(parts)),
            Filter::Or(parts) => Filter::Or(each(parts)),
            Filter::Not(part) => Filter::Not(Box::new(self.with_known_values(*part, context))),
            Filter::PropertyCompare { prop, cmp, value } => Filter::PropertyCompare {
                prop,
                cmp,
                value: Box::new(Value::Fixed(self.eval_context_value(&value, context))),
            },
            other => other,
        }
    }

    pub(crate) fn action_search_library(
        &mut self,
        eff: &Effect,
        controller: usize,
        context: &mut ResolutionContext,
        _step_res: &mut StepResult,
    ) {
        let Effect::SearchLibrary {
            searcher,
            library_owner,
            filter,
            count,
            up_to,
            reveal,
            dest,
            tapped,
            shuffle,
            shuffle_before_put,
            also_graveyard,
            may,
            undefined_quality,
            outside_game,
        } = eff
        else {
            return;
        };
        let filter = &filter
            .clone()
            .map(|filter| self.with_known_values(filter, context));
        let searchers = self.apnap_order(self.eval_context_player(searcher, controller, context));
        let owners = self.eval_context_player(library_owner, controller, context);
        let max_want = self
            .eval_context_value(count, context)
            .to_usize()
            .unwrap_or(1);
        let source = context.source_permanent();
        let undefined_quality = *undefined_quality
            || filter.as_ref().is_some_and(|f| {
                mtg_ir::mentions::mentions(
                    f,
                    &[mtg_ir::mentions::Variant::of(&mtg_ir::Filter::ChosenName)],
                ) && self.source_chosen(context).is_none()
            });
        let mut picks = Vec::new();
        for seat in searchers {
            if *outside_game {
                let mut cards = Vec::new();
                for card_id in self.players[seat].sideboard.clone() {
                    let state = ObjectState::new_card(card_id, PlayerId(seat));
                    let selectable = if undefined_quality {
                        false
                    } else if let Some(f) = filter {
                        self.state_matches_filter(&state, f, Some(source), seat)
                    } else {
                        true
                    };
                    if selectable {
                        let gid = self.gen_group_id();
                        cards.push((gid, state, true));
                    }
                }
                let max = max_want.min(cards.len());
                let min = 0;
                if max == 0 {
                    continue;
                }
                picks.push(PendingPick {
                    seat,
                    library_owner: seat,
                    purpose: LibraryPickPurpose::Search {
                        dest: dest_to_zone_kind(*dest),
                        tapped: *tapped,
                        reveal: *reveal,
                        shuffle: false,
                    },
                    cards,
                    graveyard_cards: Vec::new(),
                    min,
                    max,
                    description: filter
                        .as_ref()
                        .map(|_| "matching card".to_string())
                        .unwrap_or_else(|| "card".to_string()),
                    plus_counters: 0,
                    hexproof_until_next_turn: false,
                    shuffle_after: false,
                    shuffle_before_put: false,
                    may_shuffle: false,
                    outside_game: true,
                    source,
                    reveal_on_pick: *reveal,
                    reveal_all: false,
                });
                continue;
            }
            let owner = owners.first().copied().unwrap_or(seat);
            let actual_owner = if owners.len() > 1 { seat } else { owner };
            self.game_events.push(GameEvent {
                kind: GameEventKind::SearchesLibrary { player: seat },
                qty: Qty::ONE,
            });
            let cards = if let Some(top_n) = self.search_top_limit(seat) {
                self.split_top_library_cards(actual_owner, top_n)
                    .into_iter()
                    .map(|(gid, state)| {
                        let selectable = if undefined_quality {
                            false
                        } else if let Some(f) = filter {
                            self.state_matches_filter(&state, f, Some(source), seat)
                        } else {
                            true
                        };
                        (gid, state, selectable)
                    })
                    .collect()
            } else {
                self.expand_library_cards(
                    actual_owner,
                    filter.as_ref(),
                    Some(source),
                    seat,
                    undefined_quality,
                )
            };
            let mut graveyard_cards = Vec::new();
            if *also_graveyard && !undefined_quality {
                let gy: Vec<_> = self.players[seat]
                    .graveyard
                    .iter_top_to_bottom()
                    .map(|g| (g.id, g.state.clone()))
                    .collect();
                for (gid, state) in gy {
                    let ok = match filter {
                        Some(f) => self.state_matches_filter(&state, f, Some(source), seat),
                        None => true,
                    };
                    if ok {
                        graveyard_cards.push((gid, state));
                    }
                }
            }
            let selectable_count =
                cards.iter().filter(|(_, _, ok)| *ok).count() + graveyard_cards.len();
            let max = if undefined_quality {
                0
            } else {
                max_want.min(selectable_count)
            };
            let min = if *may || *up_to || filter.is_some() || undefined_quality {
                0
            } else {
                max
            };
            picks.push(PendingPick {
                seat,
                library_owner: actual_owner,
                purpose: LibraryPickPurpose::Search {
                    dest: dest_to_zone_kind(*dest),
                    tapped: *tapped,
                    reveal: *reveal,
                    shuffle: *shuffle,
                },
                cards,
                graveyard_cards,
                min,
                max,
                description: if undefined_quality {
                    "undefined quality".to_string()
                } else if filter.is_some() {
                    "matching card".to_string()
                } else {
                    "card".to_string()
                },
                plus_counters: 0,
                hexproof_until_next_turn: false,
                shuffle_after: *shuffle,
                shuffle_before_put: *shuffle_before_put,
                may_shuffle: false,
                outside_game: false,
                source,
                reveal_on_pick: *reveal,
                reveal_all: false,
            });
        }
        self.start_pick_batch(picks, context);
    }
}
