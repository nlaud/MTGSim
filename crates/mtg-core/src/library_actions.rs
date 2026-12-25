use crate::continuous::{ContinuousEffectRecord, EffectFilter};
use crate::decision::{
    Decision, DecisionError, DecisionRequest, LibraryArrangeKind, LibraryCardView,
    LibraryPickPurpose,
};
use crate::events::{GameEvent, GameEventKind};
use crate::game::{Game, LogEvent};
use crate::object::{Group, GroupId, ObjectKind, ObjectState};
use crate::qty::Qty;
use crate::replacement::{EnterCounters, PendingEvent};
use crate::resolution::{PendingResolutionChoice, ResolutionContext};
use crate::zone::ZoneId;
use mtg_ir::Filter;
use mtg_ir::continuous::{ContinuousModification, EffectDuration};
use mtg_ir::effect::{LibraryCardDest, LibraryRestDest};
use mtg_ir::keyword::KeywordId;
use mtg_ir::obj_ref::{CounterKind, Value};

#[derive(Clone, Debug)]
pub struct PendingArrange {
    pub seat: usize,
    pub library_owner: usize,
    pub kind: LibraryArrangeKind,
    pub cards: Vec<(GroupId, ObjectState)>,
    pub answer: Option<(Vec<GroupId>, Vec<GroupId>)>,
}

#[derive(Clone, Debug)]
pub struct PendingPick {
    pub seat: usize,
    pub library_owner: usize,
    pub purpose: LibraryPickPurpose,
    pub cards: Vec<(GroupId, ObjectState, bool)>,
    pub graveyard_cards: Vec<(GroupId, ObjectState)>,
    pub min: usize,
    pub max: usize,
    pub description: String,
    pub tapped: bool,
    pub plus_counters: u32,
    pub hexproof_until_next_turn: bool,
    pub shuffle_after: bool,
    pub shuffle_before_put: bool,
    pub outside_game: bool,
    pub source: GroupId,
    pub reveal_on_pick: bool,
    pub reveal_all: bool,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct LibraryMoveSpec {
    pub controller: usize,
    pub library_owner: usize,
    pub dest: LibraryCardDest,
    pub tapped: bool,
    pub plus_counters: u32,
    pub hexproof_until_next_turn: bool,
    pub source: GroupId,
    pub from: ZoneId,
}

#[derive(Clone, Debug)]
pub struct PendingLibraryBatch {
    pub arranges: Vec<PendingArrange>,
    pub arrange_cursor: usize,
    pub picks: Vec<PendingPick>,
    pub pick_cursor: usize,
    pub source_name: String,
    pub text: String,
}

fn order_matters<'a>(mut cards: impl Iterator<Item = &'a ObjectKind>) -> bool {
    cards
        .next()
        .is_some_and(|first| cards.any(|card| card != first))
}

impl PendingPick {
    fn only_asks_for_an_order(&self) -> bool {
        matches!(
            self.purpose,
            LibraryPickPurpose::Look {
                rest_to: LibraryRestDest::TopAnyOrder | LibraryRestDest::BottomAnyOrder,
                ..
            }
        ) && order_matters(self.cards.iter().map(|(_, state, _)| &state.kind))
    }
}

impl Game {
    pub(crate) fn source_info(&self, context: &ResolutionContext) -> (String, String) {
        let name = context
            .source_snapshot
            .as_ref()
            .and_then(|s| self.get_card_def(&s.state.kind))
            .map(|d| d.name.clone())
            .or_else(|| {
                self.stack
                    .find(context.source)
                    .and_then(|g| self.get_card_def(&g.state.kind))
                    .map(|d| d.name.clone())
            })
            .unwrap_or_default();
        (name, String::new())
    }

    pub(crate) fn split_top_library_cards(
        &mut self,
        seat: usize,
        count: usize,
    ) -> Vec<(GroupId, ObjectState)> {
        if count == 0 {
            return Vec::new();
        }
        let mut next_gid = self.next_group_id;
        let popped = self.players[seat].library.pop_top(count, || {
            let id = GroupId(next_gid);
            next_gid += 1;
            id
        });
        self.next_group_id = next_gid;
        let mut out = Vec::new();
        for g in popped {
            let n = g.qty.to_usize().unwrap_or(1);
            for _ in 0..n {
                let gid = self.gen_group_id();
                out.push((gid, g.state.clone()));
            }
        }
        for (gid, state) in out.iter().rev() {
            self.players[seat]
                .library
                .push_top_unmerged(Group::new(*gid, Qty::ONE, state.clone()));
        }
        out
    }

    pub(crate) fn expand_library_cards(
        &mut self,
        seat: usize,
        filter: Option<&Filter>,
        source: Option<GroupId>,
        viewer: usize,
        undefined_quality: bool,
    ) -> Vec<(GroupId, ObjectState, bool)> {
        let runs = self.players[seat].library.drain_top_to_bottom();
        let mut out = Vec::new();
        for g in runs {
            let n = g.qty.to_usize().unwrap_or(1);
            for _ in 0..n {
                let gid = self.gen_group_id();
                let selectable = if undefined_quality {
                    false
                } else if let Some(f) = filter {
                    self.state_matches_filter(&g.state, f, source, viewer)
                } else {
                    true
                };
                out.push((gid, g.state.clone(), selectable));
            }
        }
        for (gid, state, _) in &out {
            self.players[seat]
                .library
                .push_bottom(Group::new(*gid, Qty::ONE, state.clone()));
        }
        out
    }

    pub(crate) fn card_views_from_pairs(
        &self,
        items: &[(GroupId, ObjectState, bool)],
    ) -> Vec<LibraryCardView> {
        items
            .iter()
            .map(|(gid, state, selectable)| {
                let (card_id, name) = match &state.kind {
                    ObjectKind::Card(id) => {
                        let name = self
                            .catalog
                            .peek(id)
                            .map(|d| d.name.clone())
                            .unwrap_or_else(|| id.clone());
                        (id.clone(), name)
                    }
                    _ => (String::new(), self.public_object_name(state)),
                };
                LibraryCardView {
                    group_id: *gid,
                    card_id,
                    name,
                    selectable: *selectable,
                }
            })
            .collect()
    }

    pub(crate) fn reveal_object_state(&mut self, seat: usize, state: &ObjectState) {
        let card_id = match &state.kind {
            ObjectKind::Card(id) => id.clone(),
            _ => return,
        };
        self.log_events.push(LogEvent::Reveal {
            seat,
            card_id: card_id.clone(),
        });
        let temp_gid = self.gen_group_id();
        self.game_events.push(GameEvent {
            kind: GameEventKind::Reveal {
                player: seat,
                card: temp_gid,
            },
            qty: Qty::ONE,
        });
        let _ = card_id;
    }

    pub(crate) fn shuffle_library_preserving_new_objects(&mut self, seat: usize) {
        let runs = self.players[seat].library.drain_top_to_bottom();
        let mut counted: Vec<(ObjectState, Qty)> = Vec::new();
        for g in runs {
            let mut s = g.state;
            s.become_new_object();
            counted.push((s, g.qty));
        }
        for (state, qty) in self.rng.shuffle_multiset(counted) {
            let gid = self.gen_group_id();
            self.players[seat]
                .library
                .push_bottom(Group::new(gid, qty, state));
        }
        self.note_shuffled(seat);
    }

    pub(crate) fn note_shuffled(&mut self, seat: usize) {
        self.players[seat].library_shuffles += 1;
        self.log_events.push(crate::game::LogEvent::Note(format!(
            "Seat {} shuffles their library",
            seat + 1
        )));
        self.game_events.push(GameEvent {
            kind: GameEventKind::Shuffles { player: seat },
            qty: Qty::ONE,
        });
    }

    pub(crate) fn start_arrange_batch(
        &mut self,
        arranges: Vec<PendingArrange>,
        context: &mut ResolutionContext,
    ) {
        if arranges.is_empty() {
            return;
        }
        let (source_name, text) = self.source_info(context);
        let mut batch = PendingLibraryBatch {
            arranges,
            arrange_cursor: 0,
            picks: Vec::new(),
            pick_cursor: 0,
            source_name,
            text,
        };
        self.advance_library_batch(&mut batch, context);
    }

    pub(crate) fn start_pick_batch(
        &mut self,
        picks: Vec<PendingPick>,
        context: &mut ResolutionContext,
    ) {
        if picks.is_empty() {
            return;
        }
        let (source_name, text) = self.source_info(context);
        let mut batch = PendingLibraryBatch {
            arranges: Vec::new(),
            arrange_cursor: 0,
            picks,
            pick_cursor: 0,
            source_name,
            text,
        };
        self.advance_library_batch(&mut batch, context);
    }

    fn advance_library_batch(
        &mut self,
        batch: &mut PendingLibraryBatch,
        context: &mut ResolutionContext,
    ) {
        while batch.arrange_cursor < batch.arranges.len() {
            let cur = &batch.arranges[batch.arrange_cursor];
            if cur.cards.is_empty() {
                batch.arrange_cursor += 1;
                continue;
            }
            let cards: Vec<LibraryCardView> = cur
                .cards
                .iter()
                .map(|(gid, s)| {
                    let (card_id, name) = match &s.kind {
                        ObjectKind::Card(id) => {
                            let name = self
                                .catalog
                                .peek(id)
                                .map(|d| d.name.clone())
                                .unwrap_or_else(|| id.clone());
                            (id.clone(), name)
                        }
                        _ => (String::new(), self.public_object_name(s)),
                    };
                    LibraryCardView {
                        group_id: *gid,
                        card_id,
                        name,
                        selectable: true,
                    }
                })
                .collect();
            self.pending_request = Some(DecisionRequest::ArrangeLibraryTop {
                seat: cur.seat,
                library_owner: cur.library_owner,
                arrange_kind: cur.kind,
                cards,
                source_name: batch.source_name.clone(),
                text: batch.text.clone(),
            });
            context.pending = Some(PendingResolutionChoice::Library(batch.clone()));
            return;
        }

        if !batch.arranges.is_empty() {
            let arranges = std::mem::take(&mut batch.arranges);
            batch.arrange_cursor = 0;
            for arr in arranges {
                self.finish_arrange(arr);
            }
        }

        if let Some(cur) = batch.picks.get(batch.pick_cursor) {
            let mut view_items: Vec<(GroupId, ObjectState, bool)> = cur.cards.clone();
            for (gid, state) in &cur.graveyard_cards {
                view_items.push((*gid, state.clone(), true));
            }
            if cur.max == 0
                && cur.min == 0
                && cur.graveyard_cards.is_empty()
                && (cur.cards.is_empty() || cur.only_asks_for_an_order())
            {
                let finished = cur.clone();
                batch.pick_cursor += 1;
                batch
                    .arranges
                    .extend(self.finish_pick(finished, Vec::new(), context));
                return self.advance_library_batch(batch, context);
            }
            let cards = self.card_views_from_pairs(&view_items);
            self.pending_request = Some(DecisionRequest::ChooseLibraryCards {
                seat: cur.seat,
                library_owner: cur.library_owner,
                purpose: cur.purpose,
                cards,
                min: cur.min,
                max: cur.max,
                description: cur.description.clone(),
                source_name: batch.source_name.clone(),
                text: batch.text.clone(),
            });
            context.pending = Some(PendingResolutionChoice::Library(batch.clone()));
            return;
        }
        self.resume_entering();
    }

    fn finish_arrange(&mut self, arr: PendingArrange) {
        if matches!(
            arr.kind,
            LibraryArrangeKind::Explore | LibraryArrangeKind::Clash
        ) {
            self.finish_revealed_cards(arr);
            return;
        }
        let count = arr.cards.len();
        if count > 0 {
            let mut next_gid = self.next_group_id;
            let _ = self.players[arr.library_owner].library.pop_top(count, || {
                let id = GroupId(next_gid);
                next_gid += 1;
                id
            });
            self.next_group_id = next_gid;
        }
        let by_id = |id: GroupId| -> Option<ObjectState> {
            arr.cards
                .iter()
                .find(|(gid, _)| *gid == id)
                .map(|(_, s)| s.clone())
        };
        let (top_ids, other_ids) = arr
            .answer
            .unwrap_or_else(|| (arr.cards.iter().map(|(gid, _)| *gid).collect(), Vec::new()));
        match arr.kind {
            LibraryArrangeKind::Scry => {
                for id in other_ids {
                    if let Some(mut state) = by_id(id) {
                        state.become_new_object();
                        let gid = self.gen_group_id();
                        self.players[arr.library_owner]
                            .library
                            .push_bottom(Group::new(gid, Qty::ONE, state));
                    }
                }
                for id in top_ids.into_iter().rev() {
                    if let Some(mut state) = by_id(id) {
                        state.become_new_object();
                        let gid = self.gen_group_id();
                        self.players[arr.library_owner]
                            .library
                            .push_top_unmerged(Group::new(gid, Qty::ONE, state));
                    }
                }
                self.game_events.push(GameEvent {
                    kind: GameEventKind::Scry { player: arr.seat },
                    qty: Qty::ONE,
                });
            }
            LibraryArrangeKind::Surveil => {
                for id in other_ids {
                    if let Some(mut state) = by_id(id) {
                        state.become_new_object();
                        self.bury_card(state, Qty::ONE, ZoneId::Library(arr.library_owner));
                    }
                }
                for id in top_ids.into_iter().rev() {
                    if let Some(mut state) = by_id(id) {
                        state.become_new_object();
                        let gid = self.gen_group_id();
                        self.players[arr.library_owner]
                            .library
                            .push_top_unmerged(Group::new(gid, Qty::ONE, state));
                    }
                }
                self.game_events.push(GameEvent {
                    kind: GameEventKind::Surveil { player: arr.seat },
                    qty: Qty::ONE,
                });
            }
            LibraryArrangeKind::Fateseal
            | LibraryArrangeKind::Reorder
            | LibraryArrangeKind::Explore
            | LibraryArrangeKind::Clash => {
                for id in other_ids {
                    if let Some(mut state) = by_id(id) {
                        state.become_new_object();
                        let gid = self.gen_group_id();
                        self.players[arr.library_owner]
                            .library
                            .push_bottom(Group::new(gid, Qty::ONE, state));
                    }
                }
                for id in top_ids.into_iter().rev() {
                    if let Some(mut state) = by_id(id) {
                        state.become_new_object();
                        let gid = self.gen_group_id();
                        self.players[arr.library_owner]
                            .library
                            .push_top_unmerged(Group::new(gid, Qty::ONE, state));
                    }
                }
            }
            LibraryArrangeKind::ReorderBottom => {
                for id in top_ids {
                    if let Some(mut state) = by_id(id) {
                        state.become_new_object();
                        let gid = self.gen_group_id();
                        self.players[arr.library_owner]
                            .library
                            .push_bottom(Group::new(gid, Qty::ONE, state));
                    }
                }
            }
        }
    }

    fn finish_revealed_cards(&mut self, arr: PendingArrange) {
        let from = ZoneId::Library(arr.library_owner);
        for card in arr.answer.map(|(_, moved)| moved).unwrap_or_default() {
            if arr.kind == LibraryArrangeKind::Explore {
                self.apply_and_execute_event(PendingEvent::ZoneChange {
                    object: card,
                    from,
                    to: ZoneId::Graveyard(arr.library_owner),
                    qty: Qty::ONE,
                    under: None,
                });
                continue;
            }
            let new_id = self.gen_group_id();
            let library = &mut self.players[arr.library_owner].library;
            if let Some(mut group) = library.split_off(card, &Qty::ONE, new_id) {
                group.state.become_new_object();
                library.push_bottom(group);
            }
        }
    }

    pub(crate) fn move_card_from_library_to_dest(
        &mut self,
        mut state: ObjectState,
        spec: LibraryMoveSpec,
    ) -> GroupId {
        let LibraryMoveSpec {
            library_owner,
            dest,
            from,
            ..
        } = spec;
        state.become_new_object();
        let gid = self.gen_group_id();
        match dest {
            LibraryCardDest::Hand => {
                let landed = self.players[library_owner].hand.insert(
                    state,
                    Qty::ONE,
                    crate::PilePin::Unpinned,
                    gid,
                );
                self.game_events.push(GameEvent {
                    kind: GameEventKind::ZoneChange {
                        object: landed,
                        from,
                        to: ZoneId::Hand(library_owner),
                    },
                    qty: Qty::ONE,
                });
                landed
            }
            LibraryCardDest::Battlefield => self.put_found_card_onto_battlefield(gid, state, spec),
            LibraryCardDest::TopOfLibrary => {
                self.players[library_owner]
                    .library
                    .push_top_unmerged(Group::new(gid, Qty::ONE, state));
                gid
            }
            LibraryCardDest::Graveyard => self.bury_card(state, Qty::ONE, from).1,
            LibraryCardDest::Exile | LibraryCardDest::ExileFaceDown => {
                let landed = self
                    .exile
                    .insert(state, Qty::ONE, crate::PilePin::Unpinned, gid);
                self.game_events.push(GameEvent {
                    kind: GameEventKind::ZoneChange {
                        object: landed,
                        from,
                        to: ZoneId::Exile,
                    },
                    qty: Qty::ONE,
                });
                landed
            }
        }
    }

    fn put_found_card_onto_battlefield(
        &mut self,
        card: GroupId,
        state: ObjectState,
        spec: LibraryMoveSpec,
    ) -> GroupId {
        let group = Group::new(card, Qty::ONE, state);
        match spec.from {
            ZoneId::Library(seat) => self.players[seat].library.push_top_unmerged(group),
            ZoneId::Graveyard(seat) => self.players[seat].graveyard.push_top_unmerged(group),
            _ => {
                self.command.insert_group(group, crate::PilePin::Pinned);
            }
        }
        if self.pending_enter_copy.is_none() && self.enter_queue.is_empty() {
            self.entering_together.clear();
        }
        let already_waiting = self.enter_queue.len();
        let held = std::mem::replace(&mut self.enter_hold, true);
        self.apply_and_execute_event(PendingEvent::ZoneChange {
            object: card,
            from: spec.from,
            to: ZoneId::Battlefield,
            qty: Qty::ONE,
            under: Some(spec.controller),
        });
        self.enter_hold = held;
        let Some(landed) = self.enter_queue.get(already_waiting).map(|entry| entry.0) else {
            return card;
        };
        if spec.tapped {
            self.modify_battlefield_state(landed, &Qty::ONE, |state| state.tapped = true);
        }
        if spec.plus_counters > 0 {
            let counters = EnterCounters::new(
                CounterKind::P1P1,
                Value::Fixed(Qty::from(spec.plus_counters)),
            );
            self.put_entering_counters(landed, spec.controller, &Qty::ONE, &counters);
        }
        if spec.hexproof_until_next_turn {
            let id = self.gen_effect_id();
            let timestamp = self.gen_timestamp();
            self.modify_battlefield_state(landed, &Qty::ONE, |state| {
                state.applied_effects.push(id);
            });
            self.continuous_effects.push(ContinuousEffectRecord {
                id,
                timestamp,
                source: spec.source,
                controller: spec.controller,
                duration: EffectDuration::UntilYourNextTurn,
                modification: ContinuousModification::AddKeyword(KeywordId::Hexproof),
                filter: EffectFilter::AppliedObjects,
                condition: None,
            });
            self.bump_characteristics_generation();
        }
        landed
    }

    fn zone_kind_to_dest(zone: mtg_ir::zone::ZoneKind) -> LibraryCardDest {
        match zone {
            mtg_ir::zone::ZoneKind::Battlefield => LibraryCardDest::Battlefield,
            mtg_ir::zone::ZoneKind::Library => LibraryCardDest::TopOfLibrary,
            mtg_ir::zone::ZoneKind::Graveyard => LibraryCardDest::Graveyard,
            mtg_ir::zone::ZoneKind::Exile => LibraryCardDest::Exile,
            _ => LibraryCardDest::Hand,
        }
    }

    fn finish_pick(
        &mut self,
        pick: PendingPick,
        chosen: Vec<GroupId>,
        context: &mut ResolutionContext,
    ) -> Option<PendingArrange> {
        if pick.outside_game {
            for id in chosen {
                if let Some((gid, state, _)) = pick.cards.iter().find(|(g, _, _)| *g == id) {
                    let _ = gid;
                    if let ObjectKind::Card(card_id) = &state.kind {
                        if let Some(pos) = self.players[pick.seat]
                            .sideboard
                            .iter()
                            .position(|c| c == card_id)
                        {
                            self.players[pick.seat].sideboard.remove(pos);
                        }
                    }
                    if pick.reveal_on_pick {
                        self.reveal_object_state(pick.seat, state);
                    }
                    self.move_card_from_library_to_dest(
                        state.clone(),
                        LibraryMoveSpec {
                            controller: pick.seat,
                            library_owner: pick.seat,
                            dest: LibraryCardDest::Hand,
                            tapped: false,
                            plus_counters: 0,
                            hexproof_until_next_turn: false,
                            source: pick.source,
                            from: ZoneId::Command,
                        },
                    );
                }
            }
            return None;
        }

        let owner = pick.library_owner;
        let mut arrange = None;
        match pick.purpose {
            LibraryPickPurpose::Search {
                dest,
                reveal,
                shuffle,
                ..
            } => {
                let target_dest = Self::zone_kind_to_dest(dest);
                let mut found_from_lib = Vec::new();
                let mut found_from_gy = Vec::new();
                for id in &chosen {
                    if let Some((_, state, _)) = pick.cards.iter().find(|(g, _, _)| g == id) {
                        found_from_lib.push((*id, state.clone()));
                        self.players[owner].library.remove_group(*id);
                    } else if let Some((_, state)) =
                        pick.graveyard_cards.iter().find(|(g, _)| g == id)
                    {
                        found_from_gy.push((*id, state.clone()));
                        self.players[pick.seat].graveyard.remove_group(*id);
                    }
                }
                if reveal {
                    for (_, state) in found_from_lib.iter().chain(found_from_gy.iter()) {
                        self.reveal_object_state(pick.seat, state);
                    }
                }
                if pick.shuffle_before_put && (shuffle || pick.shuffle_after) {
                    self.shuffle_library_preserving_new_objects(owner);
                }
                for (_, state) in found_from_lib {
                    let landed = self.move_card_from_library_to_dest(
                        state,
                        LibraryMoveSpec {
                            controller: pick.seat,
                            library_owner: owner,
                            dest: target_dest,
                            tapped: pick.tapped,
                            plus_counters: pick.plus_counters,
                            hexproof_until_next_turn: pick.hexproof_until_next_turn,
                            source: pick.source,
                            from: ZoneId::Library(owner),
                        },
                    );
                    context
                        .acted_on_late
                        .extend(self.as_acted_on(landed, &Qty::ONE));
                }
                for (_, state) in found_from_gy {
                    let landed = self.move_card_from_library_to_dest(
                        state,
                        LibraryMoveSpec {
                            controller: pick.seat,
                            library_owner: pick.seat,
                            dest: target_dest,
                            tapped: pick.tapped,
                            plus_counters: pick.plus_counters,
                            hexproof_until_next_turn: pick.hexproof_until_next_turn,
                            source: pick.source,
                            from: ZoneId::Graveyard(pick.seat),
                        },
                    );
                    context
                        .acted_on_late
                        .extend(self.as_acted_on(landed, &Qty::ONE));
                }
                context.record_late_objects();
                if !pick.shuffle_before_put && (shuffle || pick.shuffle_after) {
                    self.shuffle_library_preserving_new_objects(owner);
                }
            }
            LibraryPickPurpose::Look {
                chosen_to,
                rest_to,
                reveal,
                reveal_all,
                face_down,
            } => {
                let count = pick.cards.len();
                let mut next_gid = self.next_group_id;
                let _ = self.players[owner].library.pop_top(count, || {
                    let id = GroupId(next_gid);
                    next_gid += 1;
                    id
                });
                self.next_group_id = next_gid;
                let dest = Self::zone_kind_to_dest(chosen_to);
                let mut rest_states = Vec::new();
                for (gid, state, _) in &pick.cards {
                    if reveal_all {
                        self.reveal_object_state(pick.seat, state);
                    }
                    if chosen.contains(gid) {
                        if reveal && !reveal_all {
                            self.reveal_object_state(pick.seat, state);
                        }
                        let landed = self.move_card_from_library_to_dest(
                            state.clone(),
                            LibraryMoveSpec {
                                controller: pick.seat,
                                library_owner: owner,
                                dest,
                                tapped: pick.tapped,
                                plus_counters: pick.plus_counters,
                                hexproof_until_next_turn: pick.hexproof_until_next_turn,
                                source: pick.source,
                                from: ZoneId::Library(owner),
                            },
                        );
                        if face_down {
                            self.hide_away(landed, pick.seat, context);
                        }
                    } else {
                        rest_states.push(state.clone());
                    }
                }
                match rest_to {
                    LibraryRestDest::TopAnyOrder | LibraryRestDest::BottomAnyOrder => {
                        arrange = self.put_back_in_any_order(
                            pick.seat,
                            owner,
                            rest_states,
                            rest_to == LibraryRestDest::TopAnyOrder,
                        );
                    }
                    LibraryRestDest::BottomRandomOrder => {
                        let counted: Vec<(ObjectState, Qty)> = rest_states
                            .into_iter()
                            .map(|mut s| {
                                s.become_new_object();
                                (s, Qty::ONE)
                            })
                            .collect();
                        for (state, qty) in self.rng.shuffle_multiset(counted) {
                            let gid = self.gen_group_id();
                            self.players[owner]
                                .library
                                .push_bottom(Group::new(gid, qty, state));
                        }
                    }
                    LibraryRestDest::Graveyard => {
                        for mut state in rest_states {
                            state.become_new_object();
                            self.bury_card(state, Qty::ONE, ZoneId::Library(owner));
                        }
                    }
                    LibraryRestDest::Exile => {
                        for mut state in rest_states {
                            state.become_new_object();
                            let gid = self.gen_group_id();
                            let landed =
                                self.exile
                                    .insert(state, Qty::ONE, crate::PilePin::Unpinned, gid);
                            self.game_events.push(GameEvent {
                                kind: GameEventKind::ZoneChange {
                                    object: landed,
                                    from: ZoneId::Library(owner),
                                    to: ZoneId::Exile,
                                },
                                qty: Qty::ONE,
                            });
                        }
                    }
                    LibraryRestDest::ShuffleIntoLibrary => {
                        for mut state in rest_states {
                            state.become_new_object();
                            let gid = self.gen_group_id();
                            self.players[owner].library.push_bottom(Group::new(
                                gid,
                                Qty::ONE,
                                state,
                            ));
                        }
                        self.shuffle_library_preserving_new_objects(owner);
                    }
                    LibraryRestDest::Hand => {
                        for state in rest_states {
                            self.move_card_from_library_to_dest(
                                state,
                                LibraryMoveSpec {
                                    controller: pick.seat,
                                    library_owner: owner,
                                    dest: LibraryCardDest::Hand,
                                    tapped: false,
                                    plus_counters: 0,
                                    hexproof_until_next_turn: false,
                                    source: pick.source,
                                    from: ZoneId::Library(owner),
                                },
                            );
                        }
                    }
                }
                if pick.shuffle_after {
                    self.shuffle_library_preserving_new_objects(owner);
                }
            }
        }
        arrange
    }

    pub(crate) fn put_back_in_any_order(
        &mut self,
        seat: usize,
        library_owner: usize,
        cards: Vec<ObjectState>,
        on_top: bool,
    ) -> Option<PendingArrange> {
        let asks = order_matters(cards.iter().map(|state| &state.kind));
        let mut placed = Vec::new();
        for mut state in cards {
            state.become_new_object();
            placed.push((self.gen_group_id(), state));
        }
        let library = &mut self.players[library_owner].library;
        if on_top || asks {
            for (id, state) in placed.iter().rev() {
                library.push_top_unmerged(Group::new(*id, Qty::ONE, state.clone()));
            }
        } else {
            for (id, state) in placed.iter().cloned() {
                library.push_bottom(Group::new(id, Qty::ONE, state));
            }
        }
        asks.then_some(PendingArrange {
            seat,
            library_owner,
            kind: if on_top {
                LibraryArrangeKind::Reorder
            } else {
                LibraryArrangeKind::ReorderBottom
            },
            cards: placed,
            answer: None,
        })
    }

    pub(crate) fn apply_arrange_library_top(
        &mut self,
        top: Vec<GroupId>,
        other: Vec<GroupId>,
    ) -> Result<(), DecisionError> {
        let Some(DecisionRequest::ArrangeLibraryTop {
            arrange_kind,
            cards,
            ..
        }) = self.pending_request.clone()
        else {
            return Err(DecisionError::InvalidDecision(
                "Not arranging library cards".to_string(),
            ));
        };
        if arrange_kind.keeps_cards_together() && !other.is_empty() {
            return Err(DecisionError::InvalidDecision(
                "All cards must be placed together".to_string(),
            ));
        }
        let mut expected: Vec<u64> = cards.iter().map(|c| c.group_id.0).collect();
        expected.sort_unstable();
        let mut got: Vec<u64> = top.iter().chain(other.iter()).map(|g| g.0).collect();
        got.sort_unstable();
        if expected != got {
            return Err(DecisionError::InvalidDecision(
                "Every shown card must be placed once".to_string(),
            ));
        }
        self.pending_request = None;
        self.decision_log.push(Decision::ArrangeLibraryTop {
            top: top.clone(),
            other: other.clone(),
        });
        let Some(mut res) = self.pending_resolution.take() else {
            return Ok(());
        };
        let Some(PendingResolutionChoice::Library(mut batch)) = res.context.pending.take() else {
            self.pending_resolution = Some(res);
            return Ok(());
        };
        if let Some(arr) = batch.arranges.get_mut(batch.arrange_cursor) {
            arr.answer = Some((top, other));
            batch.arrange_cursor += 1;
        }
        self.advance_library_batch(&mut batch, &mut res.context);
        self.pending_resolution = Some(res);
        if self.pending_request.is_none() {
            self.continue_resolution();
            self.release_pins();
        }
        Ok(())
    }

    pub(crate) fn apply_choose_library_cards(
        &mut self,
        chosen: Vec<GroupId>,
    ) -> Result<(), DecisionError> {
        let Some(DecisionRequest::ChooseLibraryCards {
            cards, min, max, ..
        }) = self.pending_request.clone()
        else {
            return Err(DecisionError::InvalidDecision(
                "Not choosing library cards".to_string(),
            ));
        };
        if chosen.len() < min || chosen.len() > max {
            return Err(DecisionError::InvalidDecision(format!(
                "Choose between {min} and {max} cards"
            )));
        }
        for (i, id) in chosen.iter().enumerate() {
            if chosen[..i].contains(id) {
                return Err(DecisionError::InvalidDecision(
                    "Cannot choose the same card twice".to_string(),
                ));
            }
            if !cards.iter().any(|c| c.group_id == *id && c.selectable) {
                return Err(DecisionError::InvalidDecision(
                    "Chosen card is not a valid choice".to_string(),
                ));
            }
        }
        self.pending_request = None;
        self.decision_log.push(Decision::ChooseLibraryCards {
            chosen: chosen.clone(),
        });
        let Some(mut res) = self.pending_resolution.take() else {
            return Ok(());
        };
        let Some(PendingResolutionChoice::Library(mut batch)) = res.context.pending.take() else {
            self.pending_resolution = Some(res);
            return Ok(());
        };
        if let Some(pick) = batch.picks.get(batch.pick_cursor).cloned() {
            batch.pick_cursor += 1;
            batch
                .arranges
                .extend(self.finish_pick(pick, chosen, &mut res.context));
        }
        self.advance_library_batch(&mut batch, &mut res.context);
        self.pending_resolution = Some(res);
        if self.pending_request.is_none() {
            self.continue_resolution();
            self.release_pins();
        }
        Ok(())
    }
}
