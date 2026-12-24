use crate::decision::{Decision, DecisionError, DecisionRequest, FaceOption};
use crate::events::{GameEvent, GameEventKind};
use crate::game::Game;
use crate::object::{
    Group, GroupId, MergedComponent, ObjectKind, ObjectState, PlayerId, TargetChoice,
};
use crate::qty::Qty;
use crate::zone::ZoneId;
use mtg_ir::card_type::CardType;
use mtg_ir::filter::Filter;
use mtg_ir::target::{TargetFilter, TargetSpec};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Arrangement {
    pub zone: ZoneId,
    pub chooser: usize,
    pub remaining: Vec<(GroupId, ObjectState)>,
    pub placed: Vec<(GroupId, ObjectState)>,
    pub asking: bool,
    pub then_return: Option<ReturnToBattlefield>,
}

/// A flicker effect waits for the exiled cards to be ordered, then returns them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReturnToBattlefield {
    /// The player who controls the returned permanents, when it is not their owner.
    pub under: Option<usize>,
}

impl Game {
    pub(crate) fn mutate_target_spec(owner: usize) -> TargetSpec {
        TargetSpec::single(TargetFilter::Permanent(Filter::And(vec![
            Filter::HasType(CardType::Creature),
            Filter::Not(Box::new(Filter::HasSubtype("Human".to_string()))),
            Filter::OwnedByPlayer(owner),
        ])))
    }

    pub(crate) fn mutate_target_is_legal(&self, spell: &Group) -> bool {
        let Some(TargetChoice::Object(target)) = spell.state.targets.first() else {
            return false;
        };
        self.battlefield.find(*target).is_some()
            && !self
                .illegal_target_flags(spell)
                .first()
                .copied()
                .unwrap_or(true)
    }

    pub(crate) fn ask_mutate_side(&mut self, spell: &Group) {
        let option = |index: usize, name: &str| FaceOption {
            face_index: index,
            name: name.to_string(),
            mana_cost: None,
            is_land: false,
            is_fused: false,
            is_prototyped: false,
            keyword_cast: None,
            is_alternative: false,
            is_face_down: false,
            is_mutate: false,
            is_arrangement: false,
            is_timestamp_order: false,
            is_sticker_keeper: false,
            cost_now: None,
            unaffordable: false,
        };
        self.pending_mutate = Some(spell.id);
        self.pending_request = Some(DecisionRequest::ChooseFace {
            seat: spell.state.controller.0,
            spell_group_id: spell.id,
            options: vec![option(0, "Over"), option(1, "Under")],
            cancellable: false,
        });
    }

    pub(crate) fn apply_mutate_choice(&mut self, choice_index: usize) -> Result<(), DecisionError> {
        let Some(spell_id) = self.pending_mutate else {
            return Err(DecisionError::InvalidDecision(
                "No mutate choice is pending".to_string(),
            ));
        };
        if choice_index > 1 {
            return Err(DecisionError::InvalidDecision(
                "Mutate choice out of bounds".to_string(),
            ));
        }
        self.pending_mutate = None;
        self.pending_request = None;
        let Some(spell) = self.stack.find(spell_id).cloned() else {
            return Ok(());
        };
        let Some(TargetChoice::Object(target)) = spell.state.targets.first().copied() else {
            return Ok(());
        };
        self.stack.retain(|r| r.id != spell_id);
        self.merge_into(spell, target, choice_index == 0);
        self.consecutive_passes = 0;
        self.priority_player = Some(self.active_player);
        self.decision_log
            .push(Decision::ChooseFace { choice_index });
        Ok(())
    }

    pub(crate) fn merge_into(&mut self, spell: Group, target: GroupId, over: bool) {
        let spell_id = spell.id;
        let object = if spell.state.is_copy {
            self.token_from_spell_copy(&spell.state)
                .unwrap_or(spell.state)
        } else {
            spell.state
        };
        let new_gid = self.modify_battlefield_state(target, &Qty::ONE, |state| {
            let spell_part = MergedComponent {
                kind: object.kind,
                current_face: object.current_face,
                face_down: false,
                commander: object.commander,
            };
            state.add_stickers(object.stickers);
            state.applied_effects.extend(object.applied_effects);
            if over {
                let old = MergedComponent {
                    kind: std::mem::replace(&mut state.kind, spell_part.kind),
                    current_face: std::mem::replace(
                        &mut state.current_face,
                        spell_part.current_face,
                    ),
                    face_down: std::mem::replace(&mut state.face_down, false),
                    commander: std::mem::replace(&mut state.commander, spell_part.commander),
                };
                state.manifested = false;
                state.face_down_ward = false;
                state.merged.insert(0, old);
            } else {
                state.merged.push(spell_part);
            }
        });
        let Some(new_gid) = new_gid else {
            return;
        };
        self.transfer_spell_effects_to_permanent(spell_id, new_gid);
        self.game_events.push(GameEvent {
            kind: GameEventKind::Mutated { object: new_gid },
            qty: Qty::ONE,
        });
    }

    pub(crate) fn schedule_arrangement(
        &mut self,
        components: &[MergedComponent],
        owner: usize,
        to: ZoneId,
    ) {
        let (ZoneId::Graveyard(seat) | ZoneId::Library(seat)) = to else {
            return;
        };
        let mut count = components
            .iter()
            .filter(|c| matches!(c.kind, ObjectKind::Card(_)))
            .count();
        let top_is_card = match to {
            ZoneId::Graveyard(_) => self.players[seat].graveyard.get_from_top(count),
            _ => self.players[seat].library.get_from_top(count),
        }
        .is_some_and(|run| matches!(run.state.kind, ObjectKind::Card(_)));
        if top_is_card {
            count += 1;
        }
        if count < 2 {
            return;
        }
        let mut spare: Vec<GroupId> = (0..count).map(|_| self.gen_group_id()).collect();
        let mut next = || spare.pop().unwrap_or(GroupId(0));
        let taken = match to {
            ZoneId::Graveyard(_) => self.players[seat].graveyard.pop_top(count, &mut next),
            _ => self.players[seat].library.pop_top(count, &mut next),
        };
        let mut cards = Vec::new();
        for group in taken {
            for _ in 0..group.qty.to_usize().unwrap_or(1) {
                cards.push((group.id, group.state.clone()));
            }
        }
        self.pending_arrangements.push(Arrangement {
            zone: to,
            chooser: owner,
            remaining: cards,
            placed: Vec::new(),
            asking: false,
            then_return: None,
        });
    }

    pub(crate) fn schedule_exile_order(&mut self, groups: &[GroupId], chooser: usize) {
        let cards: Vec<(GroupId, ObjectState)> = groups
            .iter()
            .filter_map(|gid| self.exile.find(*gid).map(|g| (*gid, g.state.clone())))
            .collect();
        if cards.len() < 2 {
            return;
        }
        self.pending_arrangements.insert(
            0,
            Arrangement {
                zone: ZoneId::Exile,
                chooser,
                remaining: cards,
                placed: Vec::new(),
                asking: false,
                then_return: None,
            },
        );
    }

    pub(crate) fn ask_exile_order(&mut self, exiler: usize) {
        if self.pending_request.is_some() {
            return;
        }
        let exile_order = self
            .pending_arrangements
            .first_mut()
            .filter(|job| job.zone == ZoneId::Exile && !job.asking)
            .map(|job| job.chooser = exiler)
            .is_some();
        if !exile_order && self.pending_sticker_keepers.is_empty() {
            return;
        }
        if let Some(request) = self.advance_arrangements() {
            self.pending_request = Some(request);
        }
    }

    pub(crate) fn advance_arrangements(&mut self) -> Option<DecisionRequest> {
        if let Some(request) = self.ask_sticker_keeper() {
            return Some(request);
        }
        loop {
            let job = self.pending_arrangements.first()?;
            let names: Vec<String> = job
                .remaining
                .iter()
                .map(|(_, s)| self.public_object_name(s))
                .collect();
            let all_same = names.windows(2).all(|w| w[0] == w[1]);
            if job.remaining.len() <= 1 || all_same {
                let job = self.pending_arrangements.remove(0);
                self.finish_arrangement(job);
                continue;
            }
            let timestamps = job.zone == ZoneId::Exile;
            let mut options = Vec::new();
            let mut seen: Vec<&String> = Vec::new();
            for (i, name) in names.iter().enumerate() {
                if seen.contains(&name) {
                    continue;
                }
                seen.push(name);
                options.push(FaceOption {
                    face_index: i,
                    name: name.clone(),
                    mana_cost: None,
                    is_land: false,
                    is_fused: false,
                    is_prototyped: false,
                    keyword_cast: None,
                    is_alternative: false,
                    is_face_down: false,
                    is_mutate: false,
                    is_arrangement: true,
                    is_timestamp_order: timestamps,
                    is_sticker_keeper: false,
                    cost_now: None,
                    unaffordable: false,
                });
            }
            let chooser = job.chooser;
            let spell_group_id = GroupId(0);
            self.pending_arrangements[0].asking = true;
            return Some(DecisionRequest::ChooseFace {
                seat: chooser,
                spell_group_id,
                options,
                cancellable: false,
            });
        }
    }

    pub(crate) fn apply_arrangement_choice(
        &mut self,
        choice_index: usize,
    ) -> Result<(), DecisionError> {
        let Some(DecisionRequest::ChooseFace { options, .. }) = &self.pending_request else {
            return Err(DecisionError::InvalidDecision(
                "No arrangement is pending".to_string(),
            ));
        };
        let index = options
            .get(choice_index)
            .map(|o| o.face_index)
            .ok_or_else(|| DecisionError::InvalidDecision("Choice out of bounds".to_string()))?;
        let job = &mut self.pending_arrangements[0];
        job.asking = false;
        let card = job.remaining.remove(index);
        job.placed.push(card);
        let exile = job.zone == ZoneId::Exile;
        self.decision_log
            .push(Decision::ChooseFace { choice_index });
        if exile {
            self.pending_request = None;
            if let Some(request) = self.advance_arrangements() {
                self.pending_request = Some(request);
            } else if self.pending_resolution.is_some() {
                self.continue_resolution();
                self.release_pins();
            }
        }
        Ok(())
    }

    fn finish_arrangement(&mut self, job: Arrangement) {
        let mut order = job.placed;
        order.extend(job.remaining);
        if job.zone == ZoneId::Exile {
            for (gid, _) in &order {
                let timestamp = crate::object::Stamp(self.gen_timestamp());
                if let Some(group) = self.exile.groups.iter_mut().find(|g| g.id == *gid) {
                    group.timestamps.object = timestamp;
                }
            }
            if let Some(back) = job.then_return {
                let ids: Vec<GroupId> = order.iter().map(|(gid, _)| *gid).collect();
                self.return_flickered(&ids, back.under);
            }
            return;
        }
        for (_, state) in order.into_iter().rev() {
            let gid = self.gen_group_id();
            let group = Group::new(gid, Qty::ONE, state);
            match job.zone {
                ZoneId::Graveyard(s) => {
                    self.players[s].graveyard.push_top(group);
                }
                ZoneId::Library(s) => {
                    self.players[s].library.push_top(group);
                }
                _ => {}
            }
        }
    }

    pub(crate) fn merged_has_instant_or_sorcery(&self, state: &ObjectState) -> bool {
        if state.merged.is_empty() {
            return false;
        }
        std::iter::once(&state.kind)
            .chain(state.merged.iter().map(|part| &part.kind))
            .any(|kind| {
                self.get_card_def(kind).is_some_and(|d| {
                    let face = d.faces.first().unwrap_or(&d.face);
                    face.card_types.contains(&CardType::Instant)
                        || face.card_types.contains(&CardType::Sorcery)
                })
            })
    }

    pub(crate) fn place_merged(
        &mut self,
        components: &[MergedComponent],
        owner: usize,
        to: ZoneId,
        top_is_token: bool,
        top: Option<GroupId>,
    ) {
        let mut zones: Vec<(ZoneId, Vec<MergedComponent>)> = Vec::new();
        for part in components {
            let dest = match (&part.kind, top_is_token) {
                (ObjectKind::Card(card), true) => self.component_destination(card, owner, to),
                _ => to,
            };
            match zones.iter_mut().find(|(z, _)| *z == dest) {
                Some((_, parts)) => parts.push(part.clone()),
                None => zones.push((dest, vec![part.clone()])),
            }
        }
        for (zone, parts) in zones {
            let mut placed = self.place_merged_components(&parts, owner, zone);
            self.schedule_arrangement(&parts, owner, zone);
            if zone == ZoneId::Exile {
                if let Some(top) = top.filter(|gid| {
                    self.exile
                        .find(*gid)
                        .is_some_and(|g| matches!(g.state.kind, ObjectKind::Card(_)))
                }) {
                    placed.insert(0, top);
                }
                self.schedule_exile_order(&placed, owner);
            }
        }
    }

    fn component_destination(&mut self, card: &str, owner: usize, to: ZoneId) -> ZoneId {
        let state = ObjectState::new_card(card.to_string(), PlayerId(owner));
        let temp = self.gen_group_id();
        self.battlefield
            .insert(state, Qty::ONE, crate::PilePin::Pinned, temp);
        let event = crate::replacement::PendingEvent::ZoneChange {
            under: None,
            object: temp,
            from: ZoneId::Battlefield,
            to,
            qty: Qty::ONE,
        };
        let result = crate::replacement::apply_replacement_chain(self, event, Vec::new());
        self.battlefield.groups.retain(|g| g.id != temp);
        match result {
            Ok(crate::replacement::PendingEvent::ZoneChange { to, .. }) => to,
            _ => to,
        }
    }

    pub(crate) fn place_merged_components(
        &mut self,
        components: &[MergedComponent],
        owner: usize,
        to: ZoneId,
    ) -> Vec<GroupId> {
        let mut placed = Vec::new();
        for part in components {
            let ObjectKind::Card(card) = &part.kind else {
                continue;
            };
            let mut state = ObjectState::new_card(card.clone(), PlayerId(owner));
            state.commander = part.commander;
            let gid = self.gen_group_id();
            match to {
                ZoneId::Graveyard(s) => {
                    self.note_graveyard_entry(s, &state, &Qty::ONE);
                    self.players[s]
                        .graveyard
                        .push_top(Group::new(gid, Qty::ONE, state));
                }
                ZoneId::Hand(s) => {
                    self.players[s]
                        .hand
                        .insert(state, Qty::ONE, crate::PilePin::Unpinned, gid);
                }
                ZoneId::Library(s) => {
                    self.players[s]
                        .library
                        .push_top(Group::new(gid, Qty::ONE, state));
                }
                ZoneId::Exile => {
                    let stamp = crate::object::Stamp(self.gen_timestamp());
                    placed.push(self.exile.insert_group(
                        Group::new(gid, Qty::ONE, state).with_timestamp(stamp),
                        crate::PilePin::Unpinned,
                    ));
                }
                ZoneId::Command => {
                    self.command
                        .insert(state, Qty::ONE, crate::PilePin::Unpinned, gid);
                }
                ZoneId::Battlefield | ZoneId::Stack => {}
            }
        }
        placed
    }
}
