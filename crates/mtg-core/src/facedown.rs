use crate::catalog::CardDef;
use crate::copy::ArtSource;
use crate::decision::{DecisionError, DecisionRequest, PriorityAction, SpecialActionKind};
use crate::events::{GameEvent, GameEventKind};
use crate::game::Game;
use crate::mana_by_hand::Payment;
use crate::object::{Group, GroupId, ObjectKind, ObjectState, PlayerId};
use crate::qty::Qty;
use crate::resolution::{PendingResolutionChoice, ResolutionContext, StepResult, StepResultItem};
use crate::zone::{ObjectSnapshot, ZoneId};
use mtg_ir::card_face::CardFace;
use mtg_ir::card_type::CardType;
use mtg_ir::cost::Cost;
use mtg_ir::effect::{Effect, ManifestKind};
use mtg_ir::mana::ManaCost;
use mtg_ir::obj_ref::CounterKind;
use std::sync::LazyLock;

#[derive(PartialEq)]
pub struct TurnUpCost {
    pub costs: Vec<Cost>,
    pub adds_p1p1_counter: bool,
}

struct AttachAsTurnedUp {
    filter: Option<mtg_ir::Filter>,
    optional: bool,
}

pub(crate) const FACE_DOWN_NAME: &str = "a face-down card";
pub(crate) const FACE_DOWN_NAME_SENTENCE_START: &str = "A face-down card";

pub fn face_down_cast_cost() -> ManaCost {
    ManaCost {
        generic: 3,
        ..Default::default()
    }
}

static FACE_DOWN: LazyLock<CardFace> = LazyLock::new(|| CardFace {
    card_types: vec![CardType::Creature],
    power: Some(2),
    toughness: Some(2),
    ..Default::default()
});

pub fn face_down_face() -> &'static CardFace {
    &FACE_DOWN
}

impl CardDef {
    pub(crate) fn seen_face<'a>(&'a self, state: &ObjectState) -> &'a CardFace {
        if state.face_down {
            &FACE_DOWN
        } else {
            self.active_face(state)
        }
    }
}

impl Game {
    pub fn turn_up_costs(&self, gid: GroupId) -> Vec<TurnUpCost> {
        let Some(group) = self.battlefield.find(gid) else {
            return Vec::new();
        };
        if !group.state.face_down {
            return Vec::new();
        }
        let faces = self.faces_if_turned_up(group);
        let seat = self.effective_controller(group);
        let mut ways = Vec::new();
        let costs = if self.compute_characteristics(group).lost_all_abilities {
            Vec::new()
        } else {
            faces
                .iter()
                .flat_map(|face| &face.alternative_costs)
                .collect()
        };
        for cost in costs {
            let (costs, adds_p1p1_counter) = match cost {
                Cost::Morph(costs) => (self.morph_cost(seat, costs), false),
                Cost::Megamorph(costs) => (self.morph_cost(seat, costs), true),
                Cost::Disguise(costs) => (costs.clone(), false),
                _ => continue,
            };
            ways.push(TurnUpCost {
                costs,
                adds_p1p1_counter,
            });
        }
        if group.state.manifested
            && let Some(def) = self.get_card_def(&group.state.kind)
            && let face = def.faces.first().unwrap_or(&def.face)
            && face.card_types.contains(&CardType::Creature)
            && let Some(mana) = face.mana_cost.clone()
        {
            let by_mana_cost = TurnUpCost {
                costs: vec![Cost::Mana(mana)],
                adds_p1p1_counter: false,
            };
            if !ways.contains(&by_mana_cost) {
                ways.push(by_mana_cost);
            }
        }
        ways
    }

    fn faces_if_turned_up(&self, group: &Group) -> Vec<CardFace> {
        if let Some(copied) = self.latest_copy_effect(group) {
            return copied
                .and_then(|art| self.printed_face_of(&art))
                .into_iter()
                .collect();
        }
        let components = group.state.merged.iter().map(|part| &part.kind);
        std::iter::once(&group.state.kind)
            .chain(components)
            .filter_map(|kind| match kind {
                ObjectKind::Card(oracle_id) => self.printed_face_of(&ArtSource::Card {
                    oracle_id: oracle_id.clone(),
                    face: 0,
                }),
                ObjectKind::Token(token) => {
                    self.printed_face_of(&ArtSource::Token(Box::new(token.clone())))
                }
                ObjectKind::Ability(_) => None,
            })
            .collect()
    }

    fn printed_face_of(&self, art: &ArtSource) -> Option<CardFace> {
        match art {
            ArtSource::Card { oracle_id, face } => {
                let def = self.catalog.peek(oracle_id)?;
                Some(def.faces.get(*face).unwrap_or(&def.face).clone())
            }
            ArtSource::Token(token) => self.printed_face_of(token.copy_art.as_deref()?),
        }
    }

    pub(crate) fn face_up_actions(&self, seat: usize) -> Vec<PriorityAction> {
        self.battlefield
            .groups
            .iter()
            .filter(|g| g.state.face_down && self.effective_controller(g) == seat)
            .flat_map(|g| {
                self.turn_up_costs(g.id)
                    .into_iter()
                    .enumerate()
                    .filter(|(_, cost)| self.can_pay_special_costs(seat, g.id, &cost.costs, 0))
                    .map(|(cost, _)| PriorityAction::Special {
                        group_id: g.id,
                        action: SpecialActionKind::TurnFaceUp { cost },
                    })
                    .collect::<Vec<_>>()
            })
            .collect()
    }

    pub(crate) fn unlock_actions(&self, seat: usize) -> Vec<PriorityAction> {
        let mut out = Vec::new();
        for g in &self.battlefield.groups {
            for door in self.locked_doors(g.id) {
                if self.unlock_action_legal(seat, g.id, door) {
                    out.push(PriorityAction::Special {
                        group_id: g.id,
                        action: SpecialActionKind::UnlockDoor { door },
                    });
                }
            }
        }
        out
    }

    pub(crate) fn turn_face_up_by_cost(
        &mut self,
        seat: usize,
        gid: GroupId,
        cost: usize,
    ) -> Result<Payment, DecisionError> {
        let paid = self
            .turn_up_costs(gid)
            .into_iter()
            .nth(cost)
            .ok_or(DecisionError::ObjectNotFound(gid.0))?;
        let x = self.paid_x.take();
        if self.pay_special_costs(
            seat,
            gid,
            SpecialActionKind::TurnFaceUp { cost },
            &paid.costs,
        )? == Payment::ByHand
        {
            return Ok(Payment::ByHand);
        }
        let turned = match x {
            Some(x) => self
                .modify_battlefield_state(gid, &Qty::ONE, |state| state.x_value = Some(x))
                .unwrap_or(gid),
            None => gid,
        };
        self.turn_face_up(turned, &Qty::ONE, paid.adds_p1p1_counter);
        Ok(Payment::Paid)
    }

    pub(crate) fn turn_face_up(&mut self, gid: GroupId, qty: &Qty, megamorph: bool) {
        let Some(group) = self.battlefield.find(gid) else {
            return;
        };
        if !group.state.face_down {
            return;
        }
        if self.merged_has_instant_or_sorcery(&group.state) {
            let name = self.face_up_object_name(&group.state);
            self.log_events.push(crate::game::LogEvent::Note(format!(
                "The face-down card {name} is revealed and stays face down"
            )));
            return;
        }
        if self.as_turned_face_up_choice(gid).is_some() {
            let idle = self.turn_up_choices.is_empty();
            for _ in 0..qty.to_usize().unwrap_or(1) {
                self.turn_up_choices.push((gid, megamorph));
            }
            if idle {
                self.ask_turn_up_choice();
            }
            return;
        }
        self.finish_turn_face_up(gid, qty, megamorph, None);
    }

    fn ask_turn_up_choice(&mut self) {
        let Some(&(gid, _)) = self.turn_up_choices.first() else {
            return;
        };
        let (Some(group), Some(options)) = (
            self.battlefield.find(gid),
            self.as_turned_face_up_choice(gid),
        ) else {
            return;
        };
        let seat = self.effective_controller(group);
        let asker = self.enters_choose_asker(&group.state);
        self.pending_request = Some(crate::decision::DecisionRequest::ChooseNamed {
            seat,
            object: gid,
            options: options
                .into_iter()
                .enumerate()
                .map(|(index, option)| mtg_ir::ChosenValue::Characteristics { index, option })
                .collect(),
            words: Vec::new(),
            choice_kind: None,
            source_name: asker.source_name,
            text: asker.text,
        });
    }

    pub(crate) fn answer_turn_up_choice(&mut self, value: mtg_ir::ChosenValue) {
        if self.turn_up_choices.is_empty() {
            return;
        }
        let (gid, megamorph) = self.turn_up_choices.remove(0);
        self.pending_request = None;
        self.finish_turn_face_up(gid, &Qty::ONE, megamorph, Some(value));
        if !self.turn_up_choices.is_empty() {
            self.ask_turn_up_choice();
        } else if self.pending_resolution.is_some() {
            self.continue_resolution();
            self.release_pins();
            if self.pending_request.is_none() {
                self.priority_player = Some(self.active_player);
                self.consecutive_passes = 0;
            }
        } else {
            self.consecutive_passes = 0;
        }
    }

    pub(crate) fn finish_turn_face_up(
        &mut self,
        gid: GroupId,
        qty: &Qty,
        megamorph: bool,
        chosen: Option<mtg_ir::ChosenValue>,
    ) {
        // "As this is turned face up" abilities apply while it is turned over, not afterward
        // (rule 708.11).
        let as_turned_up = self.as_turned_face_up_counters(gid);
        let attach_effect = self.as_turned_face_up_attach(gid);
        let new_gid = self
            .modify_battlefield_state(gid, qty, |s| {
                for (counter, count) in &as_turned_up {
                    let entry = s.counters.entry(*counter).or_insert(Qty::ZERO);
                    *entry = &*entry + count;
                }
                if let Some(c) = chosen.clone() {
                    s.chosen = Some(c);
                }
                s.face_down = false;
                for part in &mut s.merged {
                    part.face_down = false;
                }
                s.manifested = false;
                s.face_down_ward = false;
                if megamorph {
                    let entry = s.counters.entry(CounterKind::P1P1).or_insert(Qty::ZERO);
                    *entry = &*entry + &Qty::ONE;
                }
            })
            .unwrap_or(gid);
        self.await_new_timestamp(new_gid);
        self.bump_characteristics_generation();
        self.game_events.push(GameEvent {
            kind: GameEventKind::TurnedFaceUp { object: new_gid },
            qty: qty.clone(),
        });
        if let Some(attach) = attach_effect {
            self.attach_turned_up_aura(new_gid, attach.filter.as_ref(), attach.optional);
        }
    }

    fn as_turned_face_up_choice(
        &self,
        gid: GroupId,
    ) -> Option<Vec<mtg_ir::replacement::EnterCharacteristicOption>> {
        let group = self.battlefield.find(gid)?;
        let def = self.get_card_def(&group.state.kind)?;
        for ability in def.faces.iter().flat_map(|f| f.abilities.iter()) {
            if let mtg_ir::Ability::Static(sa) = ability
                && let Some(rep) = &sa.replacement
                && let mtg_ir::replacement::ReplacementKind::AsEntersChoose {
                    choice:
                        mtg_ir::replacement::AsEntersChoice::CharacteristicOptions {
                            options,
                            as_turned_face_up: true,
                        },
                } = &rep.kind
                && !options.is_empty()
            {
                return Some(options.clone());
            }
        }
        None
    }

    pub(crate) fn reveal_if_face_down(&mut self, state: &crate::object::ObjectState) {
        if state.face_down {
            let name = self.face_up_object_name(state);
            self.log_events.push(crate::game::LogEvent::Note(format!(
                "The face-down card {name} is revealed"
            )));
        }
    }

    pub(crate) fn reveal_face_down_objects(&mut self, owner: Option<PlayerId>) {
        let hidden: Vec<ObjectState> = self
            .battlefield
            .groups
            .iter()
            .chain(self.stack.iter_top_to_bottom())
            .chain(
                self.exile
                    .groups
                    .iter()
                    .filter(|g| g.state.foretold.is_some()),
            )
            .filter(|g| g.state.face_down && owner.is_none_or(|o| g.state.owner == o))
            .map(|g| g.state.clone())
            .collect();
        for state in &hidden {
            self.reveal_if_face_down(state);
        }
    }

    fn as_turned_face_up_counters(&self, gid: GroupId) -> Vec<(CounterKind, Qty)> {
        let Some(group) = self.battlefield.find(gid) else {
            return Vec::new();
        };
        let Some(def) = self.get_card_def(&group.state.kind) else {
            return Vec::new();
        };
        let mut found = Vec::new();
        for ability in def.faces.iter().flat_map(|f| f.abilities.iter()) {
            if let mtg_ir::Ability::Static(sa) = ability
                && let Some(rep) = &sa.replacement
                && let mtg_ir::replacement::ReplacementKind::AsTurnedFaceUp { counter, count } =
                    &rep.kind
            {
                found.push((*counter, self.eval_enters_count(count, gid)));
            }
        }
        found
    }

    fn as_turned_face_up_attach(&self, gid: GroupId) -> Option<AttachAsTurnedUp> {
        let group = self.battlefield.find(gid)?;
        let def = self.get_card_def(&group.state.kind)?;
        for ability in def.faces.iter().flat_map(|f| f.abilities.iter()) {
            if let mtg_ir::Ability::Static(sa) = ability
                && let Some(rep) = &sa.replacement
                && let mtg_ir::replacement::ReplacementKind::AsTurnedFaceUpAttach {
                    filter,
                    optional,
                } = &rep.kind
            {
                return Some(AttachAsTurnedUp {
                    filter: filter.clone(),
                    optional: *optional,
                });
            }
        }
        None
    }

    fn attach_turned_up_aura(
        &mut self,
        aura: GroupId,
        extra_filter: Option<&mtg_ir::Filter>,
        optional: bool,
    ) {
        let Some(group) = self.battlefield.find(aura) else {
            return;
        };
        if group.state.attached_to.is_some() {
            return;
        }
        let Some(enchant_filter) = self.enchant_filter_of(group) else {
            return;
        };
        let controller = self.effective_controller(group);
        let options: Vec<GroupId> = self
            .battlefield
            .groups
            .iter()
            .filter(|g| g.id != aura)
            .filter(|g| self.matches_filter_static(g, &enchant_filter, controller))
            .filter(|g| extra_filter.is_none_or(|f| self.matches_filter_static(g, f, controller)))
            .map(|g| g.id)
            .collect();
        match options[..] {
            [] => {}
            [only] if !optional => self.set_attachment(aura, &Qty::ONE, Some(only)),
            _ => {
                self.pending_request = Some(DecisionRequest::ChooseAttachment {
                    seat: controller,
                    attachment: aura,
                    options,
                    optional,
                });
            }
        }
    }

    pub(crate) fn turn_face_down(&mut self, gid: GroupId) {
        let Some(group) = self.battlefield.find(gid) else {
            return;
        };
        if group.state.face_down || group.state.melded.is_some() {
            return;
        }
        let double_faced = |kind: &ObjectKind| match kind {
            ObjectKind::Token(token) => token.back.is_some(),
            _ => self
                .get_card_def(kind)
                .is_none_or(|d| d.faces.len() > 1 && d.layout != mtg_ir::CardLayout::Split),
        };
        if double_faced(&group.state.kind)
            || group
                .state
                .merged
                .iter()
                .any(|part| double_faced(&part.kind))
        {
            return;
        }
        let one = Qty::ONE;
        if let Some(face_down) = self.modify_battlefield_state(gid, &one, |s| {
            s.face_down = true;
            for part in &mut s.merged {
                part.face_down = true;
            }
        }) {
            self.await_new_timestamp(face_down);
        }
        self.bump_characteristics_generation();
    }

    pub(crate) fn action_face_down(
        &mut self,
        eff: &Effect,
        controller: usize,
        context: &mut ResolutionContext,
        step_res: &mut StepResult,
    ) {
        match eff {
            Effect::TurnFaceDown { target } => {
                let affected = self.get_affected_groups(target, controller, context);
                for (gid, _, _) in affected {
                    self.turn_face_down(gid);
                }
            }
            Effect::TurnFaceUp { target } => {
                let affected = self.get_affected_groups(target, controller, context);
                for (gid, qty, _) in affected {
                    self.turn_face_up(gid, &qty, false);
                }
            }
            Effect::RevealFaceDown {
                target,
                if_type,
                optional,
            } => {
                let affected = self.get_affected_groups(target, controller, context);
                for (gid, _, state) in affected {
                    if let ObjectKind::Card(ref card_id) = state.kind {
                        self.log_events.push(crate::game::LogEvent::Reveal {
                            seat: state.controller.0,
                            card_id: card_id.clone(),
                        });
                    }
                    self.game_events.push(GameEvent {
                        kind: GameEventKind::Reveal {
                            player: state.controller.0,
                            card: gid,
                        },
                        qty: Qty::ONE,
                    });
                    // Rule 708.12: check the printed/front-face characteristics of the card
                    // beneath, ignoring continuous effects that apply to the face-down permanent.
                    if let Some(ct) = if_type {
                        let matches_type = matches!(state.kind, ObjectKind::Card(_))
                            && self
                                .get_card_def(&state.kind)
                                .is_some_and(|def| def.face.card_types.contains(ct));
                        if matches_type {
                            if *optional {
                                let source_name = self
                                    .stack
                                    .find(context.source)
                                    .map(|g| self.public_object_name(&g.state))
                                    .unwrap_or_default();
                                context.pending = Some(PendingResolutionChoice::RevealTurnUp(gid));
                                self.pending_request = Some(DecisionRequest::ChooseOptional {
                                    seat: controller,
                                    ability: context.source,
                                    source_name,
                                    text: "Turn it face up?".to_string(),
                                    skips_step: false,
                                });
                            } else {
                                self.turn_face_up(gid, &Qty::ONE, false);
                            }
                        }
                    }
                }
            }
            Effect::Manifest {
                player,
                kind,
                count,
            } => {
                let count = self.eval_context_value(count, context);
                let seats = self.eval_context_player(player, controller, context);
                for seat in self.apnap_order(seats) {
                    if *kind == ManifestKind::ManifestDread {
                        context
                            .queued_choices
                            .push(crate::queued_choices::QueuedChoice::ManifestDread { seat });
                        continue;
                    }
                    for _ in 0..count.to_usize().unwrap_or(0) {
                        let manifested = self.manifest_top_card(seat, *kind == ManifestKind::Cloak);
                        step_res
                            .objects
                            .extend(manifested.and_then(|gid| self.permanent_result(gid)));
                    }
                }
                self.run_queued_choices(context);
            }
            _ => {}
        }
    }

    pub(crate) fn begin_manifest_dread(&mut self, seat: usize, context: &mut ResolutionContext) {
        let cards = expand_top(self, seat, 2);
        if cards.len() < 2 {
            let manifested = self.manifest_top_card(seat, false);
            self.note_manifested(manifested, context);
            self.keyword_action_done(mtg_ir::KeywordAction::ManifestDread, seat, None);
            return;
        }
        let piles = cards.iter().map(|c| vec![self.pile_card(c)]).collect();
        context.pending = Some(PendingResolutionChoice::Piles {
            state: crate::piles::PileState {
                library_owner: seat,
                cards,
                first_pile: None,
                separator: seat,
                picker: seat,
            },
            manifest_dread: true,
        });
        self.pending_request = Some(DecisionRequest::ChoosePile {
            seat,
            piles,
            purpose: crate::piles::PilePurpose::Manifest,
        });
    }

    pub(crate) fn note_manifested(
        &self,
        manifested: Option<GroupId>,
        context: &mut ResolutionContext,
    ) {
        if let Some(item) = manifested.and_then(|gid| self.permanent_result(gid))
            && let Some(step) = context.steps.last_mut()
        {
            step.objects.push(item);
        }
    }

    pub(crate) fn cant_manifest(&self, seat: usize, card: &Group) -> bool {
        let mut face_down = card.clone();
        face_down.state.face_down = true;
        face_down.state.manifested = true;
        face_down.state.controller = crate::object::PlayerId(seat);
        self.cant_enter_battlefield(&face_down, seat)
    }

    pub(crate) fn manifest_top_card(&mut self, seat: usize, cloak: bool) -> Option<GroupId> {
        let top = self.players[seat]
            .library
            .top()
            .filter(|card| !self.cant_manifest(seat, card))
            .map(|g| g.id)?;
        let new_id = self.gen_group_id();
        let group = self.players[seat]
            .library
            .split_off(top, &Qty::ONE, new_id)?;
        Some(self.put_face_down(seat, group, cloak, ZoneId::Library(seat)))
    }

    pub(crate) fn permanent_result(&self, gid: GroupId) -> Option<StepResultItem> {
        let group = self.battlefield.find(gid)?;
        Some(StepResultItem {
            group_id: gid,
            qty: Qty::ONE,
            snapshot: ObjectSnapshot {
                old_group_id: gid,
                state: group.state.clone(),
                zone: ZoneId::Battlefield,
                types: None,
            },
        })
    }

    pub(crate) fn put_face_down(
        &mut self,
        seat: usize,
        group: Group,
        cloak: bool,
        from: ZoneId,
    ) -> GroupId {
        let mut state = group.state;
        state.become_new_object();
        state.face_down = true;
        state.manifested = true;
        state.face_down_ward = cloak;
        state.controller = crate::object::PlayerId(seat);
        state.summoning_sick = true;
        let new_gid = self.gen_group_id();
        let gid = self
            .battlefield
            .insert(state, Qty::ONE, crate::PilePin::Pinned, new_gid);
        self.bump_characteristics_generation();
        self.apply_enters_battlefield_replacements(gid, seat);
        self.game_events.push(GameEvent {
            kind: GameEventKind::ZoneChange {
                object: gid,
                from,
                to: ZoneId::Battlefield,
            },
            qty: Qty::ONE,
        });
        gid
    }
}

fn expand_top(game: &Game, seat: usize, n: usize) -> Vec<crate::object::ObjectState> {
    let mut cards = Vec::new();
    'outer: for run in game.players[seat].library.iter_top_to_bottom() {
        let times = run.qty.to_usize().unwrap_or(1);
        for _ in 0..times {
            if cards.len() >= n {
                break 'outer;
            }
            cards.push(run.state.clone());
        }
    }
    cards
}
