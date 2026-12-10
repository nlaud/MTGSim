//! Mutate and merged permanents (rules 702.140 and 731).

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

/// The cards of a merged permanent that left the battlefield, which a player puts in order one
/// card at a time: the owner orders a graveyard or library pile from the top (rule 731.3a), and
/// the player who exiled them orders their timestamps from the oldest (rule 731.3b).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Arrangement {
    pub zone: ZoneId,
    pub chooser: usize,
    /// The cards not yet placed, each with its group while it waits in exile.
    pub remaining: Vec<(GroupId, ObjectState)>,
    pub placed: Vec<(GroupId, ObjectState)>,
    pub asking: bool,
    /// The cards return to the battlefield in the chosen order once it is complete, under
    /// their owner's control unless `return_under` names a player.
    pub then_return: bool,
    pub return_under: Option<usize>,
}

impl Game {
    /// What a mutating creature spell targets: a non-Human creature with the same owner as the
    /// spell (rule 702.140a).
    pub(crate) fn mutate_target_spec(owner: usize) -> TargetSpec {
        TargetSpec::single(TargetFilter::Permanent(Filter::And(vec![
            Filter::HasType(CardType::Creature),
            Filter::Not(Box::new(Filter::HasSubtype("Human".to_string()))),
            Filter::OwnedByPlayer(owner),
        ])))
    }

    /// Whether the target of a mutating creature spell on the stack is still legal as it begins
    /// to resolve (rule 702.140b).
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

    /// Asks the controller of a mutating creature spell whether it goes over or under the
    /// creature (rule 702.140c).
    pub(crate) fn ask_mutate_side(&mut self, spell: &Group) {
        let option = |index: usize, name: &str| FaceOption {
            face_index: index,
            name: name.to_string(),
            mana_cost: None,
            is_land: false,
            is_fused: false,
            is_prototyped: false,
            is_kicked: false,
            is_alternative: false,
            is_face_down: false,
            is_mutate: false,
            is_arrangement: false,
            is_timestamp_order: false,
            is_sticker_keeper: false,
            cost_now: None,
        };
        self.pending_mutate = Some(spell.id);
        self.pending_request = Some(DecisionRequest::ChooseFace {
            seat: spell.state.controller.0,
            spell_group_id: spell.id,
            options: vec![option(0, "Over"), option(1, "Under")],
            cancellable: false,
        });
    }

    /// The choice of over or under: the spell merges with its target (rule 731.2).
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
        self.stack.runs.retain(|r| r.id != spell_id);
        self.merge_into(spell.state, target, choice_index == 0);
        // The spell is done resolving: the active player gets priority (rule 117.3b).
        self.consecutive_passes = 0;
        self.priority_player = Some(self.active_player);
        self.decision_log
            .push(Decision::ChooseFace { choice_index });
        Ok(())
    }

    /// Merges an object with a permanent: it goes on top of or under it, and the permanent
    /// becomes one object represented by more than one card (rules 731.2, 731.2b, 731.2c).
    /// It is not a new object and has not just entered the battlefield.
    pub(crate) fn merge_into(&mut self, object: ObjectState, target: GroupId, over: bool) {
        let new_gid = self.modify_battlefield_state(target, &Qty::ONE, |state| {
            let spell_part = MergedComponent {
                kind: object.kind,
                current_face: object.current_face,
                face_down: false,
                commander: object.commander,
            };
            // The stickers of a component are on the merged permanent (rule 123.5b).
            state.add_stickers(object.stickers);
            if over {
                // The permanent now has the status of the topmost component, which is face up
                // (rule 731.2e).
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
        self.game_events.push(GameEvent {
            kind: GameEventKind::Mutated { object: new_gid },
            qty: Qty::ONE,
        });
    }

    /// A graveyard or library that took the cards of a merged permanent is arranged by its
    /// owner, who may put them in any order (rule 731.3a). The cards wait for the choice.
    pub(crate) fn schedule_arrangement(
        &mut self,
        components: &[MergedComponent],
        owner: usize,
        to: ZoneId,
    ) {
        let (ZoneId::Graveyard(seat) | ZoneId::Library(seat)) = to else {
            return;
        };
        // The cards of the components, and the topmost card that moved before them.
        let mut count = components
            .iter()
            .filter(|c| matches!(c.kind, ObjectKind::Card(_)))
            .count();
        let top_is_card = match to {
            ZoneId::Graveyard(_) => self.players[seat].graveyard.runs.get(count),
            _ => self.players[seat].library.runs.get(count),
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
            then_return: false,
            return_under: None,
        });
    }

    /// The cards of an exiled merged permanent get a timestamp order, which the player who
    /// exiled it decides (rule 731.3b). The cards stay in exile while that player chooses.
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
                then_return: false,
                return_under: None,
            },
        );
    }

    /// Asks the controller of the resolving effect for the order of the cards it just exiled,
    /// before anything else happens to them (rule 731.3b).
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

    /// Asks for the next card of the arrangement, or puts the finished pile into its zone.
    pub(crate) fn advance_arrangements(&mut self) -> Option<DecisionRequest> {
        // Stickers get their card before the cards are arranged (rule 123.5c).
        if let Some(request) = self.ask_sticker_keeper() {
            return Some(request);
        }
        loop {
            let job = self.pending_arrangements.first()?;
            let names: Vec<String> = job
                .remaining
                .iter()
                .map(|(_, s)| self.object_name(s))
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
                    is_kicked: false,
                    is_alternative: false,
                    is_face_down: false,
                    is_mutate: false,
                    is_arrangement: true,
                    is_timestamp_order: timestamps,
                    is_sticker_keeper: false,
                    cost_now: None,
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

    /// The choice of the card that goes next, from the top of the pile down.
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
            // The effect that exiled the cards waits for the whole order (rule 608.2c).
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

    /// Puts an arranged pile into the graveyard or library, the first card on top, or gives
    /// the exiled cards their timestamps, the first card the oldest.
    fn finish_arrangement(&mut self, job: Arrangement) {
        let mut order = job.placed;
        order.extend(job.remaining);
        if job.zone == ZoneId::Exile {
            for (gid, _) in &order {
                let timestamp = crate::object::Stamp(self.gen_timestamp());
                if let Some(group) = self.exile.groups.iter_mut().find(|g| g.id == *gid) {
                    group.state.timestamp = timestamp;
                }
            }
            if job.then_return {
                let ids: Vec<GroupId> = order.iter().map(|(gid, _)| *gid).collect();
                self.return_flickered(&ids, job.return_under);
            }
            return;
        }
        for (_, state) in order.into_iter().rev() {
            let gid = self.gen_group_id();
            let group = Group::new(gid, Qty::ONE, state);
            match job.zone {
                ZoneId::Graveyard(s) => self.players[s].graveyard.push_top(group),
                ZoneId::Library(s) => self.players[s].library.push_top(group),
                _ => {}
            }
        }
    }

    /// Whether a merged permanent has an instant or sorcery card among its components
    /// (rule 731.2g).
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

    /// Puts the other components of a merged permanent into the zone it went to, and lets its
    /// owner arrange them (rules 731.3 and 731.3a). When the permanent is a token, a
    /// replacement effect that applies to cards but not to tokens applies to its components
    /// that are cards alone (rule 731.3e).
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
                // The topmost card went to exile ahead of the others.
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

    /// Where a card component of a merged token goes, after the replacement effects that apply
    /// to the card (rule 731.3e).
    fn component_destination(&mut self, card: &str, owner: usize, to: ZoneId) -> ZoneId {
        let state = ObjectState::new_card(card.to_string(), PlayerId(owner));
        let temp = self.gen_group_id();
        self.battlefield.insert(state, Qty::ONE, true, temp);
        let event = crate::replacement::PendingEvent::ZoneChange {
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

    /// The other components of a merged permanent that leaves the battlefield are put into
    /// the same zone as the permanent (rule 731.3). Tokens among them cease to exist.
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
                    self.players[s].hand.insert(state, Qty::ONE, false, gid);
                }
                ZoneId::Library(s) => {
                    self.players[s]
                        .library
                        .push_top(Group::new(gid, Qty::ONE, state));
                }
                ZoneId::Exile => {
                    // A timestamp of its own keeps the card apart from others of its name.
                    state.timestamp = crate::object::Stamp(self.gen_timestamp());
                    placed.push(self.exile.insert(state, Qty::ONE, false, gid));
                }
                ZoneId::Command => {
                    self.command.insert(state, Qty::ONE, false, gid);
                }
                ZoneId::Battlefield | ZoneId::Stack => {}
            }
        }
        placed
    }
}
