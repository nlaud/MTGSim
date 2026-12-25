use crate::continuous::{ContinuousEffectRecord, EffectFilter};
use crate::decision::DecisionRequest;
use crate::decision::{Decision, DecisionError};
use crate::events::{GameEvent, GameEventKind};
use crate::game::{Game, LogEvent, PendingResolution};
use crate::keyword_costs::PendingKeywordCost;
use crate::keywords::Source;
use crate::object::{Group, GroupId, ObjectKind, ObjectState, PlayerId, TargetChoice};
use crate::optional_costs::{def_as_cast, effects_as_cast};
use crate::qty::Qty;
use crate::zone::{ObjectSnapshot, ZoneId};
use mtg_ir::card_type::CardType;
use mtg_ir::continuous::{ContinuousModification, EffectDuration};
use mtg_ir::effect::{Affected, Effect};
use mtg_ir::mana::ManaColor;
use mtg_ir::mana_production::{ChoiceMode, ManaProduction, ManaRestriction};
use mtg_ir::mentions::{Variant, mentions};
use mtg_ir::obj_ref::{CounterKind, ObjProperty, ObjRef, PlayerRef, Value};
use mtg_ir::{Condition, Filter};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PendingApnapDiscard {
    pub remaining_seats: Vec<usize>,
    pub wanted: usize,
    pub chosen: Vec<(usize, Vec<(GroupId, Qty)>)>,
}

#[derive(Clone, Debug)]
pub struct StepResultItem {
    pub group_id: GroupId,
    pub qty: Qty,
    pub snapshot: ObjectSnapshot,
}

#[derive(Clone, Debug, Default)]
pub struct StepResult {
    pub action: Option<mtg_ir::keyword_action::KeywordAction>,
    pub objects: Vec<StepResultItem>,
    pub players: Vec<usize>,
}

#[derive(Clone, Debug)]
pub struct PendingUnless {
    pub effects: Vec<Effect>,
    pub if_paid: bool,
    pub otherwise: Vec<Effect>,
    pub activity_branches: Vec<String>,
}

#[derive(Clone, Debug, Default)]
pub struct CastCopyState {
    pub queue: Vec<GroupId>,
    pub asked: Option<GroupId>,
    pub in_progress: bool,
    pub free: bool,
    pub transformed: bool,
    pub max_mana_value: Option<u32>,
    pub keyword_cast: Option<crate::card_abilities::KeywordCast>,
    pub only_playable: bool,
    pub only_one: bool,
    pub must_cast_as: Option<usize>,
    pub gives_haste: bool,
}

#[derive(Clone, Debug)]
pub enum PendingResolutionChoice {
    Cascade(crate::keywords::cascade::Cascading),
    Unless(PendingUnless),
    Repeat {
        cost: Vec<mtg_ir::cost::Cost>,
        times: u32,
    },
    Piles {
        state: crate::piles::PileState,
        manifest_dread: bool,
    },
    ExilePiles(Vec<Vec<GroupId>>),
    Party(crate::party::PartyState),
    CoinFlip(crate::coin::PendingCoinFlip),
    DieRoll(crate::die::PendingDieRoll),
    Shield(PendingShield),
    Door {
        group: GroupId,
        unlock: bool,
    },
    RevealTurnUp(GroupId),
    CastCopy(CastCopyState),
    Library(crate::library_actions::PendingLibraryBatch),
    Proliferate {
        controller: usize,
    },
    Populate {
        controller: usize,
    },
    Affect(Box<Effect>),
    Exploit,
    Encode,
    Myriad(crate::keywords::myriad::MyriadOffer),
    MayShuffle(Vec<usize>),
    Bolster {
        count: Qty,
    },
    Soulbond {
        seat: usize,
    },
    Amass {
        subtype: String,
        count: Qty,
    },
    Explore {
        explorers: Vec<crate::actions::explore::Explorer>,
    },
    Connive {
        connivers: Vec<crate::actions::connive::Conniver>,
    },
    RingBearer {
        seat: usize,
    },
    Villainous(crate::actions::villainous::PendingVillainous),
    KeywordCost(Box<crate::keyword_costs::PendingKeywordCost>),
    Endure {
        object: GroupId,
        seat: usize,
        count: u32,
    },
    Fabricate {
        object: GroupId,
        count: Qty,
    },
    DemonstrateOpponent,
    Discover(crate::actions::discover::Discovery),
    Blight {
        seat: usize,
        count: u32,
    },
    EmpowerJace {
        seat: usize,
        count: u32,
    },
    LearnAskDiscard {
        controller: usize,
    },
    LearnWaitDiscard {
        controller: usize,
    },
    LearnAskLesson {
        controller: usize,
    },
    ClashOpponent,
    Vote {
        options: Vec<String>,
        ballots: Vec<crate::actions::vote::Ballot>,
        votes: Vec<(usize, String)>,
    },
}

struct EffectWaitMarker {
    pending_request: Option<DecisionRequest>,
    queued_choices_len: usize,
    has_context_pending: bool,
    has_apnap_discard: bool,
    has_resolution_cast: bool,
    has_retarget: bool,
    has_sticker: bool,
    turn_up_choices_len: usize,
    has_command_zone: bool,
    has_replacement: bool,
    has_enter_copy: bool,
    has_cast: bool,
}

#[derive(Clone, Debug)]
pub struct ResolutionContext {
    pub source: GroupId,
    pub source_snapshot: Option<ObjectSnapshot>,
    pub targets: Vec<TargetChoice>,
    pub steps: Vec<StepResult>,
    pub trigger_context: Option<crate::events::TriggerContext>,
    pub x_value: Option<Qty>,
    pub chosen_modes: Vec<usize>,
    pub batch_qty: Qty,
    pub whole_pile: Option<crate::ability_piles::WholePile>,
    pub target_cursor: usize,
    pub target_base: usize,
    pub last_step: Option<usize>,
    pub acted_on_late: Vec<StepResultItem>,
    pub current_targets: Vec<TargetChoice>,
    pub chosen_permanent: Option<GroupId>,
    pub stop: bool,
    pub last_die_result: Option<i64>,
    pub excess_damage: Qty,
    pub life_lost: Qty,
    pub last_nonland_discarded: u32,
    pub last_sticker: Option<mtg_ir::sticker::StickerDef>,
    pub illegal_targets: Vec<bool>,
    pub division: Vec<u32>,
    pub queued_choices: Vec<crate::queued_choices::QueuedChoice>,
    pub granter: Option<crate::granter::Granter>,
    pub copy_link: Option<u64>,
    pub joins_attack: Option<crate::combat::AttackTarget>,
    pub stationed_by: Option<GroupId>,
    pub pending: Option<PendingResolutionChoice>,
    pub activity_branches: Vec<String>,
    pub activity_tracker: Option<Box<crate::activity::ActiveResolutionTracker>>,
    pub deferred_checks: Vec<crate::invariants::DeferredEffectCheck>,
}

#[derive(Clone, Debug)]
pub struct PendingShield {
    pub source_filter: Option<Filter>,
    pub target: mtg_ir::trigger::DamageTargetFilter,
    pub amount: Option<Qty>,
    pub source_name: String,
    pub creator: GroupId,
}

impl ResolutionContext {
    pub fn new(source: GroupId, targets: Vec<TargetChoice>) -> Self {
        Self {
            source,
            source_snapshot: None,
            targets,
            steps: Vec::new(),
            trigger_context: None,
            x_value: None,
            chosen_modes: Vec::new(),
            batch_qty: Qty::ONE,
            whole_pile: None,
            target_cursor: 0,
            target_base: 0,
            last_step: None,
            acted_on_late: Vec::new(),
            current_targets: Vec::new(),
            chosen_permanent: None,
            stop: false,
            last_die_result: None,
            excess_damage: Qty::ZERO,
            life_lost: Qty::ZERO,
            last_nonland_discarded: 0,
            last_sticker: None,
            illegal_targets: Vec::new(),
            division: Vec::new(),
            queued_choices: Vec::new(),
            granter: None,
            copy_link: None,
            joins_attack: None,
            stationed_by: None,
            pending: None,
            activity_branches: Vec::new(),
            activity_tracker: None,
            deferred_checks: Vec::new(),
        }
    }

    pub(crate) fn has_die_roll(&self) -> bool {
        matches!(self.pending, Some(PendingResolutionChoice::DieRoll(_)))
    }

    pub(crate) fn take_die_roll(&mut self) -> Option<crate::die::PendingDieRoll> {
        if matches!(self.pending, Some(PendingResolutionChoice::DieRoll(_)))
            && let Some(PendingResolutionChoice::DieRoll(state)) = self.pending.take()
        {
            Some(state)
        } else {
            None
        }
    }

    pub(crate) fn take_coin_flip(&mut self) -> Option<crate::coin::PendingCoinFlip> {
        if matches!(self.pending, Some(PendingResolutionChoice::CoinFlip(_)))
            && let Some(PendingResolutionChoice::CoinFlip(state)) = self.pending.take()
        {
            Some(state)
        } else {
            None
        }
    }

    pub(crate) fn take_party(&mut self) -> Option<crate::party::PartyState> {
        if matches!(self.pending, Some(PendingResolutionChoice::Party(_)))
            && let Some(PendingResolutionChoice::Party(state)) = self.pending.take()
        {
            Some(state)
        } else {
            None
        }
    }

    pub(crate) fn take_shield(&mut self) -> Option<PendingShield> {
        if matches!(self.pending, Some(PendingResolutionChoice::Shield(_)))
            && let Some(PendingResolutionChoice::Shield(shield)) = self.pending.take()
        {
            Some(shield)
        } else {
            None
        }
    }

    pub(crate) fn take_reveal_turn_up(&mut self) -> Option<GroupId> {
        if matches!(self.pending, Some(PendingResolutionChoice::RevealTurnUp(_)))
            && let Some(PendingResolutionChoice::RevealTurnUp(gid)) = self.pending.take()
        {
            Some(gid)
        } else {
            None
        }
    }

    fn claim_targets(&mut self, slots: usize) {
        let start = self.target_cursor.min(self.targets.len());
        let end = (start + slots).min(self.targets.len());
        self.current_targets = (start..end)
            .filter(|position| !self.is_illegal_target(*position))
            .map(|position| self.targets[position])
            .filter(TargetChoice::is_chosen)
            .collect();
        self.target_cursor += slots;
    }

    pub(crate) fn skip_targets(&mut self, slots: usize) {
        self.target_cursor += slots;
    }

    pub(crate) fn unclaim_targets(&mut self, slots: usize) {
        self.target_cursor = self.target_cursor.saturating_sub(slots);
    }

    pub(crate) fn claimed_from(&self, slots: usize) -> usize {
        self.target_cursor.saturating_sub(slots)
    }

    pub fn is_illegal_target(&self, position: usize) -> bool {
        self.illegal_targets.get(position).copied().unwrap_or(false)
    }

    pub fn target_at(&self, i: usize) -> Option<&TargetChoice> {
        let position = self.target_base + i;
        if self.is_illegal_target(position) {
            return None;
        }
        self.targets
            .get(position)
            .filter(|target| target.is_chosen())
    }

    pub(crate) fn source_card(&self) -> Option<String> {
        match &self.source_snapshot.as_ref()?.state.kind {
            ObjectKind::Card(card_id) => Some(card_id.clone()),
            ObjectKind::Token(token) => token.card(),
            ObjectKind::Ability(ability) => {
                ability.source_card_id.clone().or_else(|| {
                    match &ability.source_snapshot.as_ref()?.state.kind {
                        ObjectKind::Token(token) => token.card(),
                        _ => None,
                    }
                })
            }
        }
    }

    pub fn source_permanent(&self) -> GroupId {
        self.source_snapshot
            .as_ref()
            .map(|s| s.old_group_id)
            .unwrap_or(self.source)
    }

    pub(crate) fn record_late_objects(&mut self) {
        if let Some(step) = self.last_step.and_then(|step| self.steps.get_mut(step)) {
            step.objects.append(&mut self.acted_on_late);
        }
    }

    pub fn result_objects(&self, obj_ref: &ObjRef) -> &[StepResultItem] {
        let step = match obj_ref {
            ObjRef::Result(place) => self.steps.get(*place),
            ObjRef::ActedOn(action) => self
                .steps
                .iter()
                .rev()
                .find(|step| step.action == Some(*action)),
            _ => None,
        };
        step.map_or(&[], |step| step.objects.as_slice())
    }

    pub fn eval_count(&self, obj_ref: &ObjRef) -> Qty {
        match obj_ref {
            ObjRef::Target(_) => Qty::ONE,
            ObjRef::Source | ObjRef::Granter => Qty::ONE,
            ObjRef::AttachedTo => {
                if self
                    .source_snapshot
                    .as_ref()
                    .is_some_and(|snap| snap.state.attached_to.is_some())
                {
                    Qty::ONE
                } else {
                    Qty::ZERO
                }
            }
            ObjRef::Triggering => self
                .trigger_context
                .as_ref()
                .and_then(|tc| tc.amount.clone())
                .unwrap_or(Qty::ONE),
            ObjRef::Result(_) | ObjRef::ActedOn(_) => self
                .result_objects(obj_ref)
                .iter()
                .fold(Qty::ZERO, |acc, item| acc + &item.qty),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum SpellExit {
    Resolved,
    DidNotResolve,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum MayAnswer {
    NotAsked,
    Accepted(GroupId),
}

impl Game {
    pub fn resolve_top_of_stack(&mut self) {
        self.resolve_top_object(MayAnswer::NotAsked);
    }

    fn resolve_top_object(&mut self, may: MayAnswer) {
        let whole_pile = self.ready_top_of_stack();
        let Some(spell_group) = self.stack.top().cloned() else {
            return;
        };
        self.stack_just_resolved = true;
        self.priority_player = Some(self.active_player);

        if matches!(spell_group.state.kind, ObjectKind::Ability(_)) {
            self.resolve_ability(spell_group, whole_pile, may);
            return;
        }

        let card_id = match &spell_group.state.kind {
            ObjectKind::Card(id) => id.clone(),
            _ => {
                self.stack.pop_top_group();
                return;
            }
        };
        let Some(def) = self.catalog.peek(&card_id).cloned() else {
            self.stack.pop_top_group();
            return;
        };

        let face_name = self.logged_spell_name(&card_id, &spell_group.state);
        self.log_events.push(LogEvent::ResolveSpell {
            card_id: card_id.clone(),
            face_name,
        });

        let mut spell_group = spell_group;
        if spell_group.state.mutating {
            if self.mutate_target_is_legal(&spell_group) {
                self.ask_mutate_side(&spell_group);
                return;
            }
            spell_group.state.mutating = false;
            spell_group.state.targets.clear();
        }

        let face = def.active_face(&spell_group.state).clone();
        if spell_group.state.face_down || face.is_permanent() {
            self.resolve_permanent_spell(spell_group, &face, card_id);
        } else {
            self.resolve_instant_or_sorcery(spell_group, &def, card_id);
        }
    }

    fn resolve_ability(
        &mut self,
        spell_group: Group,
        whole_pile: Option<crate::ability_piles::WholePile>,
        may: MayAnswer,
    ) {
        let ObjectKind::Ability(ref ab) = spell_group.state.kind else {
            return;
        };
        let targets = spell_group.state.targets.clone();

        let illegal_targets = self.illegal_target_flags(&spell_group);
        if !targets.is_empty() && illegal_targets.iter().all(|illegal| *illegal) {
            self.stack.pop_top_group();
            return;
        }

        let controller = spell_group.state.controller.0;

        if let Some(mtg_ir::Ability::Triggered(ref ta)) = ab.ability {
            if let Some(ref cond) = ta.intervening_if {
                let ctx_ref = ab.trigger_context.as_ref().cloned().unwrap_or_default();
                if !self.evaluate_condition_from(
                    &cond.as_it_resolves(),
                    controller,
                    Some(ab.source_group_id),
                    &ctx_ref,
                ) {
                    if self.activity.is_some()
                        && let Some(ref card_id) = ab.source_card_id
                        && let Some(idx) = ab.ability_index
                    {
                        let state = ab.source_snapshot.as_ref().map(|s| &s.state);
                        self.record_resolution_condition_false(
                            card_id,
                            state,
                            idx,
                            crate::activity::RecordedAbilityKind::Triggered,
                            "main",
                        );
                    }
                    self.stack.pop_top_group();
                    return;
                }
            }
        }

        if let Some(mtg_ir::Ability::Triggered(ref ta)) = ab.ability
            && ta.optional
            && self.draw_choice_blocked(controller, &ab.effects)
        {
            if self.activity.is_some()
                && let Some(ref card_id) = ab.source_card_id
                && let Some(idx) = ab.ability_index
            {
                let state = ab.source_snapshot.as_ref().map(|s| &s.state);
                self.record_resolution_declined(
                    card_id,
                    state,
                    idx,
                    crate::activity::RecordedAbilityKind::Triggered,
                    "main",
                );
            }
            self.stack.pop_top_group();
            return;
        }

        if let Some(mtg_ir::Ability::Triggered(ref ta)) = ab.ability
            && ta.optional
            && may != MayAnswer::Accepted(spell_group.id)
        {
            let asker = self.stack_object_asker(&spell_group.state);
            self.pending_optional = Some(spell_group.id);
            self.pending_request = Some(DecisionRequest::ChooseOptional {
                skips_step: false,
                seat: controller,
                ability: spell_group.id,
                source_name: asker.source_name,
                text: self.keyword_question(ta, ab).unwrap_or(asker.text),
            });
            return;
        }

        if self.ability_resolutions_this_turn.0 != self.turn_number {
            self.ability_resolutions_this_turn.0 = self.turn_number;
            self.ability_resolutions_this_turn.1.clear();
        }
        let key = (ab.source_group_id, ab.ability_index.unwrap_or(0));
        *self.ability_resolutions_this_turn.1.entry(key).or_insert(0) += 1;

        let mut context = ResolutionContext::new(spell_group.id, targets);
        context.illegal_targets = illegal_targets;
        context.source_snapshot = ab.source_snapshot.as_deref().cloned();
        context.trigger_context = ab.trigger_context.clone();
        context.x_value = ab.x_value.clone();
        context.chosen_modes = ab.chosen_modes.clone();
        context.batch_qty = spell_group.qty.clone();
        context.whole_pile = whole_pile;
        context.granter = ab.granter;
        context.copy_link = ab.copy_link;
        context.joins_attack = ab.joins_attack;
        context.stationed_by = ab.stationed_by;
        if self.activity.is_some()
            && let Some(ref card_id) = ab.source_card_id
            && let Some(idx) = ab.ability_index
        {
            let kind = match ab.kind {
                crate::object::AbilityKind::Activated => {
                    crate::activity::RecordedAbilityKind::Activated
                }
                crate::object::AbilityKind::Triggered => {
                    crate::activity::RecordedAbilityKind::Triggered
                }
            };
            let state = ab.source_snapshot.as_ref().map(|s| &s.state);
            context.activity_tracker = self.make_ability_tracker(card_id, state, idx, kind);
        }
        self.note_crewed(ab);
        let effects = ab.effects.clone();
        self.pending_resolution = Some(PendingResolution {
            spell: spell_group.id,
            card_id: ab.source_card_id.clone().unwrap_or_default(),
            controller,
            next: 0,
            context,
            effects,
        });
        self.continue_resolution();
    }

    fn resolve_permanent_spell(
        &mut self,
        mut spell_group: Group,
        face: &mtg_ir::CardFace,
        card_id: String,
    ) {
        let controller = self.compute_characteristics(&spell_group).controller;
        let enchant_spec = face.enchant_target_spec();
        let mut is_aura = !spell_group.state.face_down
            && (face.subtypes.iter().any(|s| s.eq_ignore_ascii_case("Aura"))
                || enchant_spec.is_some());

        if self.would_enter_as_a_spell_face(&spell_group) {
            self.stack.pop_top_group();
            self.put_away_spell(spell_group, SpellExit::DidNotResolve);
            return;
        }
        if is_aura {
            let target = spell_group.state.targets.first().cloned();
            let still_targetable = !self
                .illegal_target_flags(&spell_group)
                .first()
                .copied()
                .unwrap_or(false);
            let mut legal = false;
            match (&enchant_spec.as_ref().map(|s| &s.filter), &target) {
                (Some(mtg_ir::TargetFilter::Player), Some(TargetChoice::Player(p))) => {
                    legal = !self.players[p.0].lost && still_targetable;
                }
                (Some(mtg_ir::TargetFilter::Opponent), Some(TargetChoice::Player(p))) => {
                    legal = p.0 != controller && !self.players[p.0].lost && still_targetable;
                }
                (_, Some(TargetChoice::Object(target_gid))) => {
                    if let Some(target_group) = self.battlefield.find(*target_gid) {
                        let ok = match enchant_spec.as_ref().map(|s| &s.filter) {
                            Some(mtg_ir::TargetFilter::Permanent(filter)) => {
                                self.matches_filter_static(target_group, filter, controller)
                            }
                            Some(mtg_ir::TargetFilter::Player | mtg_ir::TargetFilter::Opponent) => {
                                false
                            }
                            _ => true,
                        };
                        legal = ok && still_targetable;
                    }
                }
                _ => {}
            }
            if !legal && spell_group.state.bestowed {
                spell_group.state.bestowed = false;
                spell_group.state.targets.clear();
                is_aura = false;
            } else if !legal {
                self.stack.pop_top_group();
                self.put_away_spell(spell_group, SpellExit::DidNotResolve);
                return;
            }
        }

        if self.cant_enter_battlefield(&spell_group, spell_group.state.controller.0) {
            self.stack.pop_top_group();
            self.put_away_spell(spell_group, SpellExit::DidNotResolve);
            return;
        }

        self.stack.pop_top_group();
        let mut state = spell_group.state;
        state.controller = PlayerId(controller);
        let (aura_target, aura_player) = if is_aura {
            match state.targets.first() {
                Some(TargetChoice::Object(gid)) => (
                    Some(
                        self.split_and_pin_one(ZoneId::Battlefield, *gid)
                            .unwrap_or(*gid),
                    ),
                    None,
                ),
                Some(TargetChoice::Player(p)) => (None, Some(p.0)),
                Some(TargetChoice::Skipped) | None => (None, None),
            }
        } else {
            (None, None)
        };
        state.targets.clear();
        state.spells_cast_before = 0;
        state.mana_spent = 0;
        state.foretold = None;
        state.summoning_sick = true;
        let sneaks_at = state.sneaks_at.take();
        state.tapped |= crate::keywords::sneak::sneaks(&state);
        if state.is_copy
            && let Some(token) = self.token_from_spell_copy(&state)
        {
            state = token;
        }
        state.attached_to = aura_target;
        state.attached_to_player = aura_player;
        self.prepare_entering_state(&mut state, controller);
        let new_gid = self.gen_group_id();
        let actual_gid = self.battlefield.insert(
            state,
            spell_group.qty.clone(),
            crate::zone::PilePin::Pinned,
            new_gid,
        );
        self.transfer_spell_effects_to_permanent(spell_group.id, actual_gid);
        self.follow_exile_link(spell_group.id, actual_gid);
        self.bump_characteristics_generation();
        self.apply_enters_battlefield_replacements(actual_gid, controller);
        self.return_dashed_at_the_end_step(actual_gid, controller);
        self.sacrifice_blitzed_at_the_end_step(actual_gid, controller);
        self.exile_warped_at_the_end_step(actual_gid, controller);
        self.sneak_into_combat(actual_gid, sneaks_at);
        self.push_room_entry_events(actual_gid);
        self.game_events.push(GameEvent {
            kind: GameEventKind::ZoneChange {
                object: actual_gid,
                from: ZoneId::Stack,
                to: ZoneId::Battlefield,
            },
            qty: spell_group.qty,
        });
        if aura_target.is_some() {
            self.game_events.push(GameEvent {
                kind: GameEventKind::Attached {
                    attachment: actual_gid,
                    target: aura_target,
                },
                qty: Qty::ONE,
            });
        }
        self.game_events.push(GameEvent {
            kind: GameEventKind::SpellResolved {
                spell: actual_gid,
                card_id: Some(card_id),
                controller,
            },
            qty: Qty::ONE,
        });
    }

    fn resolve_instant_or_sorcery(
        &mut self,
        spell_group: Group,
        def: &crate::CardDef,
        card_id: String,
    ) {
        let targets = spell_group.state.targets.clone();

        let illegal_targets = self.illegal_target_flags(&spell_group);
        if !targets.is_empty() && illegal_targets.iter().all(|illegal| *illegal) {
            self.stack.pop_top_group();
            self.put_away_spell(spell_group, SpellExit::DidNotResolve);
            return;
        }

        let controller = spell_group.state.controller.0;
        self.ascend_as_spell_resolves(def.active_face(&spell_group.state), controller);
        let mut context = ResolutionContext::new(spell_group.id, targets);
        context.illegal_targets = illegal_targets;
        context.batch_qty = spell_group.qty.clone();
        context.x_value = spell_group.state.x_value.clone();
        context.division = spell_group.state.division.clone();
        context.chosen_modes = spell_group.state.chosen_modes.clone();
        context.source_snapshot = Some(ObjectSnapshot {
            old_group_id: spell_group.id,
            state: spell_group.state.clone(),
            zone: ZoneId::Stack,
            types: None,
        });
        let spell_effects: Vec<Effect> = if spell_group.state.is_fused && def.faces.len() >= 2 {
            let mut effs = def.faces[0]
                .spell_effects()
                .into_iter()
                .cloned()
                .collect::<Vec<_>>();
            effs.push(Effect::NextCardText);
            effs.extend(def.faces[1].spell_effects().into_iter().cloned());
            effs
        } else {
            def.active_face(&spell_group.state)
                .spell_effects()
                .into_iter()
                .cloned()
                .collect()
        };
        let mut spell_effects = effects_as_cast(
            &spell_effects,
            &spell_group.state.optional_costs_paid,
            spell_group.state.cast_for,
        );
        spell_effects.splice(0..0, crate::keywords::gift::given_first(&spell_group.state));
        spell_effects.extend(self.spliced_text(&spell_group.state.spliced));

        if self.activity.is_some() {
            let face = def.active_face(&spell_group.state);
            let ab_idx = face
                .abilities
                .iter()
                .position(|a| matches!(a, mtg_ir::Ability::Spell(_)))
                .unwrap_or(0);
            context.activity_tracker = self.make_ability_tracker(
                &card_id,
                Some(&spell_group.state),
                ab_idx,
                crate::activity::RecordedAbilityKind::Spell,
            );
        }

        self.pending_resolution = Some(PendingResolution {
            spell: spell_group.id,
            card_id,
            controller,
            next: 0,
            context,
            effects: spell_effects,
        });
        self.continue_resolution();
    }

    /// Goes on with the spell or ability that stopped for a player's choice, once no spell is
    /// being cast. When it is done, the triggered abilities go on the stack and the active
    /// player gets priority.
    pub(crate) fn resume_resolution_after_choice(&mut self) {
        if self.pending_cast.is_some() || self.pending_resolution.is_none() {
            return;
        }
        self.continue_resolution();
        self.release_pins();
        if self.pending_request.is_none() && self.pending_resolution.is_none() {
            self.collect_triggers();
            self.priority_player = Some(self.active_player);
        }
    }

    pub(crate) fn continue_resolution(&mut self) {
        let Some(mut res) = self.pending_resolution.take() else {
            return;
        };
        let effects: Vec<Effect> = if !res.effects.is_empty() {
            res.effects.clone()
        } else if let Some(def) = self.catalog.peek(&res.card_id) {
            def.face.spell_effects().into_iter().cloned().collect()
        } else {
            return;
        };
        if res.context.pending.is_some() && self.pending_request.is_some() {
            self.pending_resolution = Some(res);
            return;
        }
        let asked = self.pending_request.clone();
        if res.context.stop {
            res.next = effects.len();
        }
        loop {
            self.ask_exile_order(res.controller);
            if self.pending_request != asked {
                self.pending_resolution = Some(res);
                return;
            }
            if !res.context.queued_choices.is_empty() {
                self.run_queued_choices(&mut res.context);
                res.context.record_late_objects();
                if self.pending_request != asked {
                    self.pending_resolution = Some(res);
                    return;
                }
                continue;
            }
            if res.context.pending.is_none() && res.context.activity_tracker.is_some() {
                self.finish_pending_activity_step(&mut res.context);
            }
            if self.verify_effects
                && !res.context.deferred_checks.is_empty()
                && self.pending_request == asked
                && !self.has_pending_effect_wait(&res.context)
            {
                self.flush_deferred_effect_checks(&mut res.context);
            }
            let Some(eff) = effects.get(res.next) else {
                break;
            };
            res.next += 1;
            self.execute_effect(eff, res.controller, &mut res.context);
            self.keep_day_and_night();
            self.check_citys_blessing();
            self.check_enduring_story();
            if res.context.stop {
                res.next = effects.len();
            }
            if self.pending_request != asked {
                self.pending_resolution = Some(res);
                self.start_required_cast();
                return;
            }
        }
        if res.context.activity_tracker.is_some() {
            self.finish_pending_activity_step(&mut res.context);
        }

        let is_spell_card = !res.card_id.is_empty();
        if let Some(spell_group) = self.stack.remove_group(res.spell) {
            let removed_is_ability = matches!(spell_group.state.kind, ObjectKind::Ability(_));
            self.put_away_spell(spell_group, SpellExit::Resolved);
            if !removed_is_ability {
                self.game_events.push(GameEvent {
                    kind: GameEventKind::SpellResolved {
                        spell: res.spell,
                        card_id: Some(res.card_id),
                        controller: res.controller,
                    },
                    qty: Qty::ONE,
                });
            }
        } else if is_spell_card {
            self.game_events.push(GameEvent {
                kind: GameEventKind::SpellResolved {
                    spell: res.spell,
                    card_id: Some(res.card_id),
                    controller: res.controller,
                },
                qty: Qty::ONE,
            });
        }
    }

    pub(crate) fn execute_effect(
        &mut self,
        eff: &Effect,
        controller: usize,
        context: &mut ResolutionContext,
    ) {
        let bound;
        let eff = if mtg_ir::controlled_by::mentions_controlled_by(eff) {
            let mut named = eff.clone();
            mtg_ir::controlled_by::rewrite_controlled_by(&mut named, |player| {
                Some(controlled_by_seats(
                    self.eval_context_player(player, controller, context),
                ))
            });
            bound = named;
            &bound
        } else {
            eff
        };
        let track_leaf =
            context.activity_tracker.is_some() && !crate::activity::is_branching_effect(eff);
        let leaf_snap = if track_leaf {
            let branch = crate::activity::join_branch(&context.activity_branches);
            self.record_tracker_branch_chance(context.activity_tracker.as_deref_mut(), &branch);
            Some((
                branch,
                crate::activity::StateFingerprint::capture(self),
                self.pending_request.clone(),
            ))
        } else {
            None
        };
        if let Some(moved) = self.where_act_moved_granter(context.granter, |game| {
            game.execute_effect_step(eff, controller, context);
        }) {
            context.granter = Some(moved);
        }
        if let Some((branch, snap, req_before)) = leaf_snap {
            if self.pending_request.is_some() && self.pending_request != req_before {
                if let Some(ref mut tracker) = context.activity_tracker {
                    tracker.pending_step = Some(crate::activity::PendingStepSnap {
                        branch,
                        snap,
                        declined: false,
                    });
                }
            } else if crate::activity::StateFingerprint::capture(self) != snap {
                self.record_tracker_branch_change(context.activity_tracker.as_deref_mut(), &branch);
            }
        }
    }

    pub(crate) fn execute_effect_step(
        &mut self,
        eff: &Effect,
        controller: usize,
        context: &mut ResolutionContext,
    ) {
        if self.asks_which_permanent(eff, controller, context) {
            return;
        }
        let mut step_res = StepResult::default();
        context.last_step = None;

        if !sub_effects_claim_targets(eff) {
            context.claim_targets(effect_target_slots(eff, self.players.len()));
        }

        let snap = (self.verify_effects && !crate::invariants::is_control_flow_effect(eff))
            .then(|| crate::invariants::EffectSnapshot::take(self, eff, controller, context));
        let wait_before = snap.as_ref().map(|_| self.effect_wait_marker(context));

        let acted_on = self.permanents_acted_on(eff, controller, context);
        if acted_on.len() > 1 {
            self.pin_piles(&acted_on);
        }

        let handled_special = match eff {
            Effect::Discard { count, player } => {
                let seats = self.eval_context_player(player, controller, context);
                if seats.len() > 1 {
                    let total = &self.eval_amount(count, context) * &context.batch_qty;
                    let wanted = total.to_usize().unwrap_or(usize::MAX);
                    self.discard_apnap(seats, wanted);
                    true
                } else {
                    false
                }
            }
            Effect::Exile {
                target: Affected::Filtered(Filter::SelfRef) | Affected::Ref(ObjRef::Source),
                until: None,
            } if self
                .stack
                .find(context.source)
                .is_some_and(|g| !matches!(g.state.kind, ObjectKind::Ability(_))) =>
            {
                if let Some(removed) = self.stack.remove_group(context.source) {
                    if !removed.state.is_copy {
                        let new_gid = self.gen_group_id();
                        step_res.objects.push(StepResultItem {
                            group_id: removed.id,
                            qty: removed.qty.clone(),
                            snapshot: ObjectSnapshot {
                                old_group_id: removed.id,
                                state: removed.state.clone(),
                                zone: ZoneId::Stack,
                                types: None,
                            },
                        });
                        let mut state = removed.state;
                        state.become_new_object();
                        let landed = self.exile.insert(
                            state,
                            removed.qty,
                            crate::PilePin::Unpinned,
                            new_gid,
                        );
                        self.lki.record_move(removed.id, ZoneId::Exile, landed);
                    }
                }
                true
            }
            _ => false,
        };

        let handled =
            handled_special || self.execute_action(eff, controller, context, &mut step_res);

        match eff {
            _ if handled_special => {}
            Effect::DealDamage { target, amount } => {
                if !self.has_undefined_commander_quality(amount, controller) {
                    let amt = &self.eval_amount(amount, context) * &context.batch_qty;
                    let source = context.source_permanent();
                    let deathtouch = self.source_has_deathtouch(source);
                    context.excess_damage = Qty::ZERO;
                    for (target, qty) in self.damage_recipients(target, controller, context) {
                        let excess = self.excess_over_lethal(&target, &amt, deathtouch);
                        context.excess_damage = &context.excess_damage + &excess;
                        self.apply_and_execute_event(crate::replacement::PendingEvent::Damage {
                            source,
                            target,
                            amount: amt.clone(),
                            is_combat: false,
                            qty,
                        });
                    }
                }
            }
            Effect::DealDamageDivided { target, .. } => {
                let slots = target.count.max(1) as usize;
                let start = context.claimed_from(slots);
                let source = context.source_permanent();
                let deathtouch = self.source_has_deathtouch(source);
                context.excess_damage = Qty::ZERO;
                for part in 0..slots {
                    let position = start + part;
                    let (Some(target), Some(&share)) =
                        (context.targets.get(position), context.division.get(part))
                    else {
                        continue;
                    };
                    if context.is_illegal_target(position) {
                        continue;
                    }
                    let target = *target;
                    let amount = &Qty::from(u64::from(share)) * &context.batch_qty;
                    let excess = self.excess_over_lethal(&target, &amount, deathtouch);
                    context.excess_damage = &context.excess_damage + &excess;
                    self.apply_and_execute_event(crate::replacement::PendingEvent::Damage {
                        source,
                        target,
                        amount,
                        is_combat: false,
                        qty: Qty::ONE,
                    });
                }
            }
            Effect::DealDamageFrom {
                source,
                target,
                amount,
            } => {
                let source = match source {
                    ObjRef::Granter => context.granter.map(|g| g.group),
                    ObjRef::AttachedTo => self.attached_object(context),
                    _ => Some(context.source_permanent()),
                };
                let Some(source) = source else { return };
                let amt = &self.eval_amount(amount, context) * &context.batch_qty;
                for (target, qty) in self.damage_recipients(target, controller, context) {
                    self.apply_and_execute_event(crate::replacement::PendingEvent::Damage {
                        source,
                        target,
                        amount: amt.clone(),
                        is_combat: false,
                        qty,
                    });
                }
            }
            Effect::DrawRevealDiscardUnlessLand { player } => {
                for p in self.eval_context_player(player, controller, context) {
                    let drawn_before = self.players[p].cards_drawn_this_turn;
                    self.draw_cards(p, 1);
                    if self.players[p].cards_drawn_this_turn == drawn_before {
                        continue;
                    }
                    let Some(card_id) = self.log_events.iter().rev().find_map(|e| match e {
                        LogEvent::Draw { seat, card_ids, .. } if *seat == p => {
                            card_ids.first().cloned()
                        }
                        _ => None,
                    }) else {
                        continue;
                    };
                    let is_land = self
                        .catalog
                        .peek(&card_id)
                        .is_some_and(|def| def.face.is_land());
                    if is_land {
                        continue;
                    }
                    let found = self.players[p].hand.groups.iter().find_map(|g| {
                        matches!(&g.state.kind, ObjectKind::Card(id) if *id == card_id)
                            .then(|| g.id)
                    });
                    if let Some(gid) = found {
                        self.discard_by_effect(p, &[(gid, Qty::ONE)]);
                    }
                }
            }
            Effect::BecomeAura { .. } => {
                let source_gid = context
                    .source_snapshot
                    .as_ref()
                    .map(|s| s.old_group_id)
                    .unwrap_or(context.source);
                if self.battlefield.find(source_gid).is_some() {
                    for modification in [
                        ContinuousModification::SetType(CardType::Enchantment),
                        ContinuousModification::SetSubtype("Aura".to_string()),
                        ContinuousModification::LoseTapActivatedAbilities,
                    ] {
                        let ts = self.gen_timestamp();
                        let eff_id = self.gen_effect_id();
                        self.continuous_effects.push(ContinuousEffectRecord {
                            id: eff_id,
                            timestamp: ts,
                            source: source_gid,
                            controller,
                            duration: EffectDuration::UntilSourceLeaves,
                            modification,
                            filter: EffectFilter::AppliedObjects,
                            condition: None,
                        });
                        let _ = self.modify_battlefield_state(source_gid, &Qty::ONE, |state| {
                            state.applied_effects.push(eff_id);
                        });
                    }
                    self.bump_characteristics_generation();
                }
            }
            Effect::DealDamageExcessToController { target, amount } => {
                let amt = &self.eval_amount(amount, context) * &context.batch_qty;
                let source = context.source_permanent();
                let deathtouch = self.source_has_deathtouch(source);
                context.excess_damage = Qty::ZERO;
                for (target, qty) in self.damage_recipients(target, controller, context) {
                    let excess = self.excess_over_lethal(&target, &amt, deathtouch);
                    context.excess_damage = &context.excess_damage + &excess;
                    let controller_before_damage = match target {
                        TargetChoice::Object(gid) => self
                            .battlefield
                            .find(gid)
                            .map(|g| self.effective_controller(g)),
                        TargetChoice::Player(_) | TargetChoice::Skipped => None,
                    };
                    let main = &amt - &excess;
                    self.apply_and_execute_event(crate::replacement::PendingEvent::Damage {
                        source,
                        target,
                        amount: main,
                        is_combat: false,
                        qty: qty.clone(),
                    });
                    if let Some(seat) = controller_before_damage
                        && excess.is_positive()
                    {
                        self.apply_and_execute_event(crate::replacement::PendingEvent::Damage {
                            source,
                            target: TargetChoice::Player(PlayerId(seat)),
                            amount: excess,
                            is_combat: false,
                            qty,
                        });
                    }
                }
            }
            Effect::Draw { count, player } => {
                if !self.has_undefined_commander_quality(count, controller) {
                    let cnt = self.eval_amount(count, context).to_usize().unwrap_or(1);
                    let total_cnt = cnt * context.batch_qty.to_usize().unwrap_or(1);
                    let targets = self.eval_context_player(player, controller, context);
                    let targets = self.apnap_order(targets);
                    let several = targets.len() > 1;
                    for p in targets {
                        self.draw_cards(p, total_cnt);
                        if several {
                            self.collect_triggers();
                        }
                    }
                }
            }
            Effect::GainLife { amount, player } => {
                if !self.has_undefined_commander_quality(amount, controller) {
                    let amt = self.eval_amount(amount, context);
                    let total_amt = &amt * &context.batch_qty;
                    let targets = self.eval_context_player(player, controller, context);
                    for p in targets {
                        if total_amt.is_zero() {
                            continue;
                        }
                        self.apply_and_execute_event(crate::replacement::PendingEvent::LifeGain {
                            player: p,
                            amount: total_amt.clone(),
                        });
                    }
                }
            }
            Effect::Retarget {
                must_change, limit, ..
            } => {
                for t in context.current_targets.clone() {
                    if let TargetChoice::Object(gid) = t
                        && self.stack.find(gid).is_some()
                    {
                        self.offer_retarget(gid, controller, *must_change, *limit);
                    }
                }
            }
            Effect::ReturnGranter { from, to } => {
                if let Some(granter) = context.granter
                    && granter.zone.kind() == *from
                    && let Some(group) = self.granter_object(granter)
                {
                    let state = group.state.clone();
                    let destination = match to {
                        mtg_ir::zone::ZoneKind::Battlefield => ZoneId::Battlefield,
                        _ => ZoneId::Hand(state.owner.0),
                    };
                    if destination != ZoneId::Battlefield
                        || self
                            .get_card_def(&state.kind)
                            .is_some_and(|d| d.active_face(&state).is_permanent())
                    {
                        step_res.objects.push(StepResultItem {
                            group_id: granter.group,
                            qty: Qty::ONE,
                            snapshot: ObjectSnapshot {
                                old_group_id: granter.group,
                                state,
                                zone: granter.zone,
                                types: None,
                            },
                        });
                        self.apply_and_execute_event(
                            crate::replacement::PendingEvent::ZoneChange {
                                under: (destination == ZoneId::Battlefield).then_some(controller),
                                object: granter.group,
                                from: granter.zone,
                                to: destination,
                                qty: Qty::ONE,
                            },
                        );
                    }
                }
            }
            Effect::ReturnCard { to, .. } | Effect::ReturnSource { to, .. } => {
                let transformed = matches!(
                    eff,
                    Effect::ReturnCard {
                        transformed: true,
                        ..
                    }
                );
                let moved = if matches!(eff, Effect::ReturnSource { .. }) {
                    let source = context.source_permanent();
                    let parts = self.lki.other_parts_of(source);
                    let card = match self.lki.moved_to(source) {
                        Some((ZoneId::Graveyard(_), landed)) => landed,
                        _ => source,
                    };
                    std::iter::once(card)
                        .chain(parts.into_iter().map(|(_, part)| part))
                        .map(TargetChoice::Object)
                        .collect()
                } else {
                    context.current_targets.clone()
                };
                for t in moved {
                    let TargetChoice::Object(gid) = t else {
                        continue;
                    };
                    let from_any = matches!(eff, Effect::ReturnSource { from, .. }
                        if *from == mtg_ir::zone::ZoneKind::Hand);
                    let Some((from, state)) = self.card_to_return(gid, from_any) else {
                        continue;
                    };
                    let owner = state.owner.0;
                    if *to == mtg_ir::zone::ZoneKind::Battlefield
                        && !self.card_can_enter_battlefield(&state, transformed)
                    {
                        continue;
                    }
                    let destination = match to {
                        mtg_ir::zone::ZoneKind::Battlefield => ZoneId::Battlefield,
                        mtg_ir::zone::ZoneKind::Exile => ZoneId::Exile,
                        _ => ZoneId::Hand(owner),
                    };
                    self.lki.record(gid, state.clone(), from);
                    step_res.objects.push(StepResultItem {
                        group_id: gid,
                        qty: Qty::ONE,
                        snapshot: ObjectSnapshot {
                            old_group_id: gid,
                            state,
                            zone: from,
                            types: None,
                        },
                    });
                    let (under, with_counter) = match eff {
                        Effect::ReturnSource {
                            under_owner: true,
                            with_counter,
                            ..
                        } => (owner, *with_counter),
                        Effect::ReturnSource { with_counter, .. } => (controller, *with_counter),
                        _ => (controller, None),
                    };
                    self.enters_with_counter = with_counter;
                    self.enters_transformed = transformed && destination == ZoneId::Battlefield;
                    self.apply_and_execute_event(crate::replacement::PendingEvent::ZoneChange {
                        under: (destination == ZoneId::Battlefield).then_some(under),
                        object: gid,
                        from,
                        to: destination,
                        qty: Qty::ONE,
                    });
                    self.enters_with_counter = None;
                    self.enters_transformed = false;
                }
            }
            Effect::SetLife { player, value } => {
                let new_life = self.eval_context_value(value, context);
                for p in self.eval_context_player(player, controller, context) {
                    let current = self.players[p].life.clone();
                    if new_life > current {
                        self.apply_and_execute_event(crate::replacement::PendingEvent::LifeGain {
                            player: p,
                            amount: &new_life - &current,
                        });
                    } else if new_life < current && !self.player_cant_lose_life(p) {
                        let lost = &current - &new_life;
                        self.players[p].life = new_life.clone();
                        self.record_life_change(p, -&lost);
                        self.game_events.push(GameEvent {
                            kind: GameEventKind::LifeChange {
                                player: p,
                                delta: -lost.to_i64().unwrap_or(0),
                            },
                            qty: Qty::ONE,
                        });
                    }
                }
            }
            Effect::ReturnAllFromGraveyard { filter, to } => {
                let seat = controller;
                let source = context.source_permanent();
                let ids: Vec<GroupId> = self.players[seat]
                    .graveyard
                    .iter_top_to_bottom()
                    .filter(|g| {
                        matches!(g.state.kind, ObjectKind::Card(_))
                            && self.state_matches_filter(&g.state, filter, Some(source), seat)
                    })
                    .map(|g| g.id)
                    .collect();
                let destination = match to {
                    mtg_ir::zone::ZoneKind::Battlefield => ZoneId::Battlefield,
                    _ => ZoneId::Hand(seat),
                };
                self.enter_together(|game| {
                    for gid in ids {
                        let Some((qty, state)) = game.players[seat]
                            .graveyard
                            .find(gid)
                            .map(|g| (g.qty.clone(), g.state.clone()))
                        else {
                            continue;
                        };
                        step_res.objects.push(StepResultItem {
                            group_id: gid,
                            qty: qty.clone(),
                            snapshot: ObjectSnapshot {
                                old_group_id: gid,
                                state,
                                zone: ZoneId::Graveyard(seat),
                                types: None,
                            },
                        });
                        game.apply_and_execute_event(
                            crate::replacement::PendingEvent::ZoneChange {
                                under: None,
                                object: gid,
                                from: ZoneId::Graveyard(seat),
                                to: destination,
                                qty,
                            },
                        );
                    }
                });
            }
            Effect::PutTopOntoBattlefield { player } => {
                for p in self.eval_context_player(player, controller, context) {
                    let Some(top) = self.players[p].library.top().map(|g| g.id) else {
                        continue;
                    };
                    self.apply_and_execute_event(crate::replacement::PendingEvent::ZoneChange {
                        under: None,
                        object: top,
                        from: ZoneId::Library(p),
                        to: ZoneId::Battlefield,
                        qty: Qty::ONE,
                    });
                }
            }
            Effect::LoseLife { amount, player } => {
                if !self.has_undefined_commander_quality(amount, controller) {
                    let amt = self.eval_amount(amount, context);
                    let total_amt = &amt * &context.batch_qty;
                    let targets = self.eval_context_player(player, controller, context);
                    for p in targets {
                        let before = self.players[p].life.clone();
                        self.lose_life(p, &total_amt, context.batch_qty.clone());
                        context.life_lost += &(&before - &self.players[p].life);
                    }
                }
            }
            Effect::GameResult { player, result } => {
                let seats = self.eval_context_player(player, controller, context);
                self.apply_game_result(&seats, *result);
            }
            Effect::GivePlayerCounters {
                player,
                counter,
                count,
            } => {
                let amt = &self.eval_amount(count, context) * &context.batch_qty;
                for p in self.eval_context_player(player, controller, context) {
                    self.give_player_counters(p, *counter, &amt);
                }
            }
            Effect::CopySpell {
                target: _,
                choose_new_targets,
            }
            | Effect::CopyAbility {
                target: _,
                choose_new_targets,
            } => {
                let target_gid = match eff {
                    Effect::CopySpell {
                        target: Affected::Ref(ObjRef::Triggering),
                        ..
                    }
                    | Effect::CopyAbility {
                        target: Affected::Ref(ObjRef::Triggering),
                        ..
                    } => context
                        .trigger_context
                        .as_ref()
                        .and_then(|tc| tc.triggering_object.as_ref())
                        .map(|snap| snap.old_group_id),
                    _ => context.current_targets.first().and_then(|t| match t {
                        TargetChoice::Object(gid) => Some(*gid),
                        _ => None,
                    }),
                };
                if let Some(tgid) = target_gid
                    && let Some(target_run) = self.stack.find(tgid)
                    && !(matches!(eff, Effect::CopySpell { .. })
                        && self.stack_object_cant_be_copied(&target_run.state))
                {
                    let Some(new_gid) = self.push_copy_of_stack_object(tgid, controller, None)
                    else {
                        return;
                    };
                    if *choose_new_targets {
                        self.offer_new_targets(new_gid, controller);
                    }
                }
            }
            Effect::PutCounters {
                target,
                counter,
                count,
            } => {
                let cnt = &self.eval_amount(count, context)
                    * &Qty::from(self.counters_put_factor(controller, *counter));
                for (gid, qty, _) in self.get_affected_groups(target, controller, context) {
                    let holder = self
                        .battlefield
                        .find(gid)
                        .map(|g| self.effective_controller(g))
                        .unwrap_or(controller);
                    self.apply_and_execute_event(crate::replacement::PendingEvent::PutCounters {
                        object: gid,
                        controller: holder,
                        counter: *counter,
                        count: &cnt * &context.times_on(gid),
                        qty,
                    });
                }
                let on_cards = self.eval_amount(count, context);
                for (card, qty) in self.exiled_cards(target, context) {
                    self.put_counters_on_exiled(card, &qty, *counter, &on_cards);
                }
            }
            Effect::PayAnyNumberOfTimes { cost } => {
                if self.can_pay_without_choices(controller, cost) {
                    context.pending = Some(PendingResolutionChoice::Repeat {
                        cost: cost.clone(),
                        times: 0,
                    });
                    let asker = self.stack_group_asker(context.source);
                    self.pending_request = Some(DecisionRequest::PayUnless {
                        seat: controller,
                        source: context.source_permanent(),
                        cost: cost.clone(),
                        if_paid: true,
                        or_sacrifice_source: false,
                        source_name: asker.source_name,
                        text: asker.text,
                    });
                } else {
                    context.stop = true;
                }
            }
            Effect::SelfReplacement {
                condition,
                replacement,
                replaced,
            } => {
                let tc = context.trigger_context.clone().unwrap_or_default();
                let after = context.target_cursor;
                let start = context.claimed_from(effect_target_slots(eff, self.players.len()));
                let track = context.activity_tracker.is_some();
                let cond_holds =
                    self.evaluate_condition_from(condition, controller, Some(context.source), &tc);
                if cond_holds {
                    if track {
                        let label =
                            format!("instead({})", crate::activity::condition_label(condition));
                        context.activity_branches.push(label);
                        let full = crate::activity::join_branch(&context.activity_branches);
                        self.record_tracker_branch_chance(
                            context.activity_tracker.as_deref_mut(),
                            &full,
                        );
                        self.record_tracker_condition_true(
                            context.activity_tracker.as_deref(),
                            &full,
                        );
                    }
                    for sub in replacement {
                        context.target_cursor = start;
                        self.execute_effect(sub, controller, context);
                    }
                    if track {
                        context.activity_branches.pop();
                    }
                } else {
                    if track {
                        let cond_name = crate::activity::condition_label(condition);
                        context
                            .activity_branches
                            .push(format!("instead({cond_name})"));
                        let instead_full = crate::activity::join_branch(&context.activity_branches);
                        self.record_tracker_condition_false(
                            context.activity_tracker.as_deref(),
                            &instead_full,
                        );
                        context.activity_branches.pop();

                        context.activity_branches.push(format!("base({cond_name})"));
                        let base_full = crate::activity::join_branch(&context.activity_branches);
                        self.record_tracker_branch_chance(
                            context.activity_tracker.as_deref_mut(),
                            &base_full,
                        );
                    }
                    context.target_cursor = start;
                    self.execute_effect(replaced, controller, context);
                    if track {
                        context.activity_branches.pop();
                    }
                }
                context.target_cursor = after;
            }
            Effect::Conditional { condition, effects } => {
                let tc = context.trigger_context.clone().unwrap_or_default();
                let track = context.activity_tracker.is_some();
                let holds = match condition {
                    Condition::Compare { lhs, cmp, rhs } if names_a_target(condition) => cmp
                        .compare_i64(
                            self.eval_context_value(lhs, context).to_i64().unwrap_or(0),
                            self.eval_context_value(rhs, context).to_i64().unwrap_or(0),
                        ),
                    Condition::ObjectMatches { object, filter } => {
                        self.object_named(object, context).is_some_and(|id| {
                            let source = context.source_permanent();
                            self.object_matches_or_did(id, filter, source, controller)
                        })
                    }
                    Condition::HasCounter { target, counter } if names_a_target(condition) => self
                        .object_named(target, context)
                        .and_then(|id| {
                            let now = self.battlefield.find(id).map(|group| &group.state);
                            now.or_else(|| self.lki.get(id).map(|before| &before.state))
                        })
                        .and_then(|state| state.counters.get(counter))
                        .is_some_and(Qty::is_positive),
                    _ => self.evaluate_condition_from(
                        condition,
                        controller,
                        Some(context.source),
                        &tc,
                    ),
                };
                if holds {
                    if track {
                        context.activity_branches.push(format!(
                            "if({})",
                            crate::activity::condition_label(condition)
                        ));
                        let full = crate::activity::join_branch(&context.activity_branches);
                        self.record_tracker_branch_chance(
                            context.activity_tracker.as_deref_mut(),
                            &full,
                        );
                        self.record_tracker_condition_true(
                            context.activity_tracker.as_deref(),
                            &full,
                        );
                    }
                    self.run_effects(effects, controller, context);
                    if track {
                        context.activity_branches.pop();
                    }
                } else {
                    context.skip_targets(self.target_slots_of(effects));
                    if track {
                        context.activity_branches.push(format!(
                            "if({})",
                            crate::activity::condition_label(condition)
                        ));
                        let full = crate::activity::join_branch(&context.activity_branches);
                        self.record_tracker_condition_false(
                            context.activity_tracker.as_deref(),
                            &full,
                        );
                        context.activity_branches.pop();
                    }
                }
            }
            Effect::RemoveCounters {
                target,
                counter,
                count,
            } => {
                let cnt = &self.eval_amount(count, context) * &context.batch_qty;
                for (gid, qty, _) in self.get_affected_groups(target, controller, context) {
                    self.remove_counters_from(gid, &qty, *counter, &cnt);
                }
                for (card, qty) in self.exiled_cards(target, context) {
                    self.remove_counters_from(card, &qty, *counter, &cnt);
                }
            }
            Effect::MoveAllCounters { from, to } => {
                let counters = self.take_counters_of_ref(from, context);
                let destinations = self.get_affected_groups(to, controller, context);
                if let [(to_gid, to_qty, _)] = destinations.as_slice() {
                    for (kind, count) in counters {
                        if !count.is_positive() || self.permanent_blocks_counters(*to_gid, kind) {
                            continue;
                        }
                        if self
                            .modify_battlefield_state(*to_gid, to_qty, |state| {
                                *state.counters.entry(kind).or_insert(Qty::ZERO) += &count;
                            })
                            .is_some()
                        {
                            self.game_events.push(GameEvent {
                                kind: GameEventKind::Counters {
                                    object: *to_gid,
                                    counter: kind,
                                    count: count.clone(),
                                },
                                qty: to_qty.clone(),
                            });
                        }
                    }
                }
            }
            Effect::MoveCounters {
                from,
                to,
                counter,
                count,
            } => {
                let cnt = &self.eval_amount(count, context) * &context.batch_qty;
                let sources = self.get_affected_groups(from, controller, context);
                let destinations = self.get_affected_groups(to, controller, context);
                if let ([(from_gid, from_qty, _)], [(to_gid, to_qty, _)]) =
                    (sources.as_slice(), destinations.as_slice())
                {
                    self.move_counters_between(
                        (*from_gid, from_qty),
                        (*to_gid, to_qty),
                        *counter,
                        &cnt,
                    );
                }
            }
            Effect::UnlessPays {
                cost,
                effects,
                if_paid,
                otherwise,
            } => {
                let resolved = self.resolve_effect_costs(cost, context);
                let track = context.activity_tracker.is_some();
                let branch_label = if *if_paid { "if_paid" } else { "unless_paid" };
                if self.can_pay_ward_cost(controller, &resolved, context.source_permanent()) {
                    context.pending = Some(PendingResolutionChoice::Unless(PendingUnless {
                        effects: effects.clone(),
                        if_paid: *if_paid,
                        otherwise: otherwise.clone(),
                        activity_branches: if track {
                            context.activity_branches.clone()
                        } else {
                            Vec::new()
                        },
                    }));
                    let asker = self.stack_group_asker(context.source);
                    self.pending_request = Some(DecisionRequest::PayUnless {
                        seat: controller,
                        source: context.source_permanent(),
                        cost: resolved,
                        if_paid: *if_paid,
                        or_sacrifice_source: !if_paid
                            && matches!(
                                effects.as_slice(),
                                [Effect::Sacrifice {
                                    target: Affected::Ref(ObjRef::Source),
                                    by_its_controller: false,
                                }]
                            ),
                        source_name: asker.source_name,
                        text: asker.text,
                    });
                } else if *if_paid {
                    if track {
                        context.activity_branches.push(branch_label.to_string());
                        let full = crate::activity::join_branch(&context.activity_branches);
                        self.record_tracker_declined(context.activity_tracker.as_deref(), &full);
                        context.activity_branches.pop();
                    }
                    context.skip_targets(self.target_slots_of(effects));
                    self.run_effects(otherwise, controller, context);
                } else {
                    if track {
                        context.activity_branches.push(branch_label.to_string());
                        let full = crate::activity::join_branch(&context.activity_branches);
                        self.record_tracker_branch_chance(
                            context.activity_tracker.as_deref_mut(),
                            &full,
                        );
                    }
                    self.run_effects(effects, controller, context);
                    if track {
                        context.activity_branches.pop();
                    }
                }
            }
            Effect::ContinuousMod {
                affected,
                power_mod,
                toughness_mod,
                keywords,
            } => {
                let target_groups = self.get_affected_groups(affected, controller, context);
                let ts = self.gen_timestamp();
                let source_gid = context.source;
                let times = target_groups.first().map_or(1, |(gid, _, _)| {
                    let times = context.times_on(*gid).to_i64();
                    times
                        .and_then(|t| i32::try_from(t).ok())
                        .unwrap_or(i32::MAX)
                });
                if *power_mod != 0 || *toughness_mod != 0 {
                    let eff_id = self.gen_effect_id();
                    self.continuous_effects.push(ContinuousEffectRecord {
                        id: eff_id,
                        timestamp: ts,
                        source: source_gid,
                        controller,
                        duration: EffectDuration::UntilEndOfTurn,
                        modification: ContinuousModification::ModifyPt {
                            power: power_mod.saturating_mul(times),
                            toughness: toughness_mod.saturating_mul(times),
                        },
                        filter: EffectFilter::AppliedObjects,
                        condition: None,
                    });
                    for (gid, qty, _) in &target_groups {
                        self.apply_eff_to_stack_or_battlefield(*gid, qty, eff_id, false);
                    }
                }
                for kw in keywords {
                    let eff_id = self.gen_effect_id();
                    self.continuous_effects.push(ContinuousEffectRecord {
                        id: eff_id,
                        timestamp: ts,
                        source: source_gid,
                        controller,
                        duration: EffectDuration::UntilEndOfTurn,
                        modification: ContinuousModification::AddKeyword(*kw),
                        filter: EffectFilter::AppliedObjects,
                        condition: None,
                    });
                    for (gid, qty, _) in &target_groups {
                        self.apply_eff_to_stack_or_battlefield(*gid, qty, eff_id, false);
                    }
                }
            }
            Effect::Continuous {
                affected,
                modifications,
                duration,
            } => {
                if matches!(
                    duration,
                    EffectDuration::WhileSourceOnBattlefield | EffectDuration::UntilSourceLeaves
                ) && self
                    .battlefield
                    .find(context.source_permanent())
                    .is_none_or(|g| self.effective_controller(g) != controller)
                {
                    return;
                }
                let target_groups = self.get_affected_groups(affected, controller, context);
                let ts = self.gen_timestamp();
                let granter = self.granter_of_source(context.source_permanent());
                let names_the_source = *duration == EffectDuration::WhileSourceOnBattlefield
                    || modifications.contains(&ContinuousModification::BlocksSourceIfAble);
                let source_gid = if names_the_source {
                    let source = context.source_permanent();
                    self.split_and_pin_one(ZoneId::Battlefield, source)
                        .unwrap_or(source)
                } else {
                    self.pin_granter_if_needed(Some(granter), modifications)
                        .map_or(context.source, |g| g.group)
                };
                let modifications: Vec<_> = modifications
                    .iter()
                    .flat_map(|m| self.keywords_among(m, controller, context.source_permanent()))
                    .collect();
                for m in modifications {
                    let eff_id = self.gen_effect_id();
                    let mod_to_apply = match m {
                        ContinuousModification::ChangeController(_) => {
                            ContinuousModification::ChangeController(controller)
                        }
                        other => other,
                    };
                    let is_control_change =
                        matches!(mod_to_apply, ContinuousModification::ChangeController(_));
                    self.continuous_effects.push(ContinuousEffectRecord {
                        id: eff_id,
                        timestamp: ts,
                        source: source_gid,
                        controller,
                        duration: *duration,
                        modification: mod_to_apply,
                        filter: EffectFilter::AppliedObjects,
                        condition: None,
                    });
                    for (gid, qty, _) in &target_groups {
                        self.apply_eff_to_stack_or_battlefield(
                            *gid,
                            qty,
                            eff_id,
                            is_control_change,
                        );
                    }
                }
            }
            Effect::AddMana { .. } | Effect::AddRestrictedMana { .. } => {
                let Some((player, mana, restriction)) = eff.added_mana() else {
                    return;
                };
                let chosen = self.source_chosen(context);
                let restriction = restriction.map(|r| r.with_chosen(chosen.as_ref()));
                let restriction = restriction.as_ref();
                let recipients = self.eval_context_player(player, controller, context);
                for p in recipients {
                    match mana {
                        ManaProduction::Fixed(cost) => {
                            self.players[p].mana_pool.add_cost_times(
                                cost,
                                &context.batch_qty,
                                restriction,
                            );
                        }
                        ManaProduction::ChosenColor { amount } => {
                            if let Some(mtg_ir::ChosenValue::Color { color }) = chosen.as_ref()
                                && let Some(mana_color) = color.to_mana_color()
                            {
                                let total = &self.eval_amount(amount, context) * &context.batch_qty;
                                self.players[p].mana_pool.add_limited(
                                    mana_color,
                                    &total,
                                    restriction,
                                );
                            }
                        }
                        ManaProduction::Circled => {
                            let options = self.circled_colors(context.source);
                            self.offer_mana(p, options, Qty::ONE, ChoiceMode::Same, restriction);
                        }
                        ManaProduction::CouldProduce { filter, any_type } => {
                            let options =
                                self.mana_types_could_produce(p, context.source, filter, *any_type);
                            self.offer_mana(p, options, Qty::ONE, ChoiceMode::Same, restriction);
                        }
                        ManaProduction::Flexible {
                            amount,
                            options,
                            mode,
                        } => {
                            let amount = self.eval_amount(amount, context);
                            let options = options.iter().copied().collect();
                            self.offer_mana(p, options, amount, *mode, restriction);
                        }
                        ManaProduction::CommanderColorIdentity { amount, mode } => {
                            let options = self.commander_mana_options(p);
                            let amount = self.eval_amount(amount, context);
                            self.offer_mana(p, options, amount, *mode, restriction);
                        }
                    }
                }
            }
            Effect::CreateDelayedTrigger {
                ability,
                one_shot,
                until_end_of_turn,
            } => {
                let id = self.gen_group_id().0;
                let object = context.targets.iter().find_map(|t| match t {
                    TargetChoice::Object(gid) => self
                        .snapshot_object(*gid, ZoneId::Battlefield)
                        .map(Box::new),
                    TargetChoice::Player(_) | TargetChoice::Skipped => None,
                });
                let object = object.or_else(|| self.pinned_triggering_object(context));
                self.delayed_triggers.push(crate::triggers::DelayedTrigger {
                    object,
                    id,
                    source: context.source_permanent(),
                    controller,
                    ability: (**ability).clone(),
                    one_shot: *one_shot,
                    until_end_of_turn: *until_end_of_turn,
                    x_value: context.x_value.clone(),
                    granter: context.granter,
                });
            }
            Effect::GrantTrigger {
                target,
                ability,
                until_end_of_turn,
            } => {
                let affected = self.get_affected_groups(target, controller, context);
                let ts = self.gen_timestamp();
                let granter = self.granter_of_source(context.source_permanent());
                let granter = self.pin_granter_if_needed(Some(granter), ability);
                let source_gid = granter.map_or(context.source, |g| g.group);
                let eff_id = self.gen_effect_id();
                let duration = if *until_end_of_turn {
                    EffectDuration::UntilEndOfTurn
                } else {
                    EffectDuration::Indefinite
                };
                self.continuous_effects.push(ContinuousEffectRecord {
                    id: eff_id,
                    timestamp: ts,
                    source: source_gid,
                    controller,
                    duration,
                    modification: ContinuousModification::AddAbility(Box::new(
                        mtg_ir::Ability::Triggered(*ability.clone()),
                    )),
                    filter: EffectFilter::AppliedObjects,
                    condition: None,
                });
                for (gid, qty, _) in &affected {
                    let granted = self
                        .modify_battlefield_state(*gid, qty, |state| {
                            state.applied_effects.push(eff_id);
                        })
                        .unwrap_or(*gid);
                    let target = self.hold_pile(granted);
                    self.granted_triggers.push(crate::triggers::GrantedTrigger {
                        target,
                        ability: (**ability).clone(),
                        until_end_of_turn: *until_end_of_turn,
                        granter,
                    });
                }
            }
            Effect::ReflexiveTrigger { ability } => {
                let (source_group_id, source_card_id, source_snapshot) =
                    match self.stack.find(context.source).map(|g| &g.state.kind) {
                        Some(ObjectKind::Ability(ab)) => (
                            ab.source_group_id,
                            ab.source_card_id.clone(),
                            ab.source_snapshot.clone(),
                        ),
                        _ => (
                            context.source_permanent(),
                            None,
                            context.source_snapshot.clone().map(Box::new),
                        ),
                    };
                let mut trigger_context = context.trigger_context.clone().unwrap_or_default();
                if trigger_context.triggering_object.is_none() {
                    trigger_context.triggering_object = self.object_of_last_step(context);
                }
                self.pending_triggers.push(crate::triggers::PendingTrigger {
                    source_group_id,
                    source_card_id,
                    source_snapshot,
                    ability_index: 0,
                    ability: (**ability).clone(),
                    controller,
                    trigger_context,
                    qty: Qty::ONE,
                    ordered: false,
                    x_value: None,
                    granter: context.granter,
                    copy_link: context.copy_link,
                });
            }
            Effect::CreateReplacement {
                replacement,
                duration,
            } => {
                let rep_id = self.gen_replacement_id();
                let source = self.source_of_ability(context.source);
                let initial_shield = match &replacement.kind {
                    mtg_ir::replacement::ReplacementKind::Damage {
                        modification: mtg_ir::replacement::DamageModification::PreventNext(val),
                        ..
                    } => Some(self.eval_amount(val, context)),
                    _ => None,
                };
                let src_name = context
                    .source_snapshot
                    .as_ref()
                    .map(|s| match &s.state.kind {
                        ObjectKind::Card(id) => self.card_name(id),
                        ObjectKind::Token(t) => t.name.clone(),
                        ObjectKind::Ability(ab) => ab
                            .source_card_id
                            .as_deref()
                            .map(|id| self.card_name(id))
                            .unwrap_or_default(),
                    })
                    .unwrap_or_default();
                if let mtg_ir::replacement::ReplacementKind::Damage {
                    target_filter: Some(mtg_ir::DamageTargetFilter::Creature(Some(filter))),
                    modification: mtg_ir::replacement::DamageModification::PreventNext(_),
                    ..
                } = &replacement.kind
                {
                    let creatures = self
                        .creatures_to_shield(filter, source, controller)
                        .into_iter()
                        .flat_map(|creature| self.separate_to_shield(creature))
                        .collect::<Vec<_>>();
                    for creature in creatures {
                        let id = self.gen_replacement_id();
                        self.shield_targets.push((id, creature));
                        self.add_replacement_effect(crate::replacement::ReplacementEffectRecord {
                            id,
                            source,
                            source_name: src_name.clone(),
                            controller,
                            effect: (**replacement).clone(),
                            duration: *duration,
                            remaining_shield: initial_shield.clone(),
                        });
                    }
                } else {
                    self.add_replacement_effect(crate::replacement::ReplacementEffectRecord {
                        id: rep_id,
                        source,
                        source_name: src_name,
                        controller,
                        effect: (**replacement).clone(),
                        duration: *duration,
                        remaining_shield: initial_shield,
                    });
                }
            }
            Effect::Modal(modes) => {
                let parts = context
                    .chosen_modes
                    .iter()
                    .filter_map(|index| {
                        Some(crate::queued_choices::Part {
                            effects: modes.modes.get(*index)?.effects.clone(),
                            label: format!("mode({index})"),
                        })
                    })
                    .collect();
                let run = crate::queued_choices::PartsToRun {
                    parts,
                    controller,
                    outer_base: Some(context.target_base),
                    activity_branches: context.activity_branches.clone(),
                };
                self.run_parts(run, context);
            }
            Effect::NextCardText => {
                context.target_base = context.target_cursor;
                context.steps.clear();
                return;
            }
            Effect::Venture => self.venture(controller),
            Effect::VentureInto { subtype } => self.venture_into(controller, Some(subtype)),
            Effect::TurnStructure { change } => self.apply_turn_change(controller, *change),
            Effect::DiscardHand { player } => {
                for p in self.eval_context_player(player, controller, context) {
                    let in_hand = self.players[p]
                        .hand
                        .total_count()
                        .to_usize()
                        .unwrap_or(usize::MAX);
                    self.discard_from_hand(p, in_hand);
                }
            }
            Effect::PutInLibrary { position, .. } => {
                self.put_targets_in_library(*position, context);
            }
            Effect::AttachEntering { object, target: _ } => {
                self.execute_attach_entering(object, context);
            }
            Effect::EnterCombat { object, entry } => {
                self.execute_enter_combat(object, entry, controller, context);
            }
            Effect::ReselectAttack { target } => {
                self.execute_reselect_attack(target, controller, context);
            }
            Effect::PreventAllDamageFrom { duration, .. } => {
                self.execute_prevent_all_damage_from(*duration, controller, context);
            }
            Effect::ExileTopOfLibrary {
                count,
                player,
                face_down,
                look,
            } => {
                let cnt = self.eval_amount(count, context).to_usize().unwrap_or(1);
                let total = cnt * context.batch_qty.to_usize().unwrap_or(1);
                for p in self.eval_context_player(player, controller, context) {
                    let mut next_gid = self.next_group_id;
                    let popped = self.players[p].library.pop_top(total, || {
                        let id = GroupId(next_gid);
                        next_gid += 1;
                        id
                    });
                    self.next_group_id = next_gid;
                    let pile_id = (*face_down).then(|| self.gen_group_id().0);
                    for group in popped {
                        let new_gid = self.gen_group_id();
                        let snap_state = group.state.clone();
                        let mut state = group.state;
                        state.face_down = *face_down;
                        state.face_down_viewers =
                            look.then_some(PlayerId(controller)).into_iter().collect();
                        state.exile_pile = pile_id;
                        state.exiled_with = self.pin_exile_link(context);
                        let actual = self.exile.insert(
                            state,
                            group.qty.clone(),
                            crate::PilePin::Unpinned,
                            new_gid,
                        );
                        step_res.objects.push(StepResultItem {
                            group_id: actual,
                            qty: group.qty.clone(),
                            snapshot: ObjectSnapshot {
                                old_group_id: actual,
                                state: snap_state,
                                zone: ZoneId::Exile,
                                types: None,
                            },
                        });
                        self.game_events.push(GameEvent {
                            kind: GameEventKind::ZoneChange {
                                object: actual,
                                from: ZoneId::Library(p),
                                to: ZoneId::Exile,
                            },
                            qty: group.qty,
                        });
                    }
                }
            }
            Effect::MayCastResult {
                step,
                without_paying,
            } => {
                if let Some(res_step) = context.steps.get(*step)
                    && let Some(item) = res_step.objects.first()
                    && let Some(exiled) = self.exile.find(item.group_id)
                    && let ObjectKind::Card(ref cid) = exiled.state.kind
                    && let Some(def) = self.catalog.peek(cid)
                    && !def.face.is_land()
                {
                    let targets =
                        self.expand_target_slots(controller, def.face.targets_for_modes(&[]));
                    let has_targets = targets.iter().all(|spec| {
                        !self
                            .get_legal_target_choices(
                                controller,
                                &spec.filter,
                                Some(Source::spell(exiled.id, &def.face)),
                            )
                            .is_empty()
                    });
                    if has_targets {
                        self.pending_resolution_cast =
                            Some((controller, exiled.id, *without_paying));
                        let asker = self.stack_group_asker(context.source);
                        self.pending_request = Some(DecisionRequest::ChooseOptional {
                            skips_step: false,
                            seat: controller,
                            ability: exiled.id,
                            source_name: asker.source_name,
                            text: format!("Cast {}?", def.face.name),
                        });
                    }
                }
            }
            Effect::PreventDamageFromChosenSource {
                source_filter,
                target,
                amount,
            } => {
                let options = self.damage_source_options(source_filter.as_ref());
                if !options.is_empty() {
                    let amount = amount
                        .as_ref()
                        .map(|v| &self.eval_context_value(v, context) * &context.batch_qty);
                    let asker = self.stack_group_asker(context.source);
                    context.pending = Some(PendingResolutionChoice::Shield(PendingShield {
                        source_filter: source_filter.clone(),
                        target: target.clone(),
                        amount,
                        source_name: asker.source_name.clone(),
                        creator: context.source,
                    }));
                    self.pending_request = Some(DecisionRequest::ChooseDamageSource {
                        seat: controller,
                        options,
                        source_name: asker.source_name,
                        text: asker.text,
                    });
                }
            }
            Effect::ChangeText {
                target,
                kind,
                from,
                to,
            } => {
                let mut found: Vec<String> = Vec::new();
                let all: Vec<&str> = match kind {
                    mtg_ir::effect::TextWordKind::Color => {
                        vec!["white", "blue", "black", "red", "green"]
                    }
                    mtg_ir::effect::TextWordKind::BasicLandType => {
                        vec!["Plains", "Island", "Swamp", "Mountain", "Forest"]
                    }
                    mtg_ir::effect::TextWordKind::CreatureType => {
                        for (gid, _, _) in self.get_affected_groups(target, controller, context) {
                            if let Some(g) = self.battlefield.find(gid) {
                                let chars = self.compute_characteristics(g);
                                for t in chars.subtypes.iter() {
                                    if !found.contains(t) {
                                        found.push(t.clone());
                                    }
                                }
                                collect_text_subtypes(&chars.clone_abilities(), &mut found);
                            }
                        }
                        found.iter().map(String::as_str).collect()
                    }
                };
                match (from, to) {
                    (Some(from), Some(to)) => {
                        let groups = self.get_affected_groups(target, controller, context);
                        let ts = self.gen_timestamp();
                        let id = self.gen_effect_id();
                        self.continuous_effects.push(ContinuousEffectRecord {
                            id,
                            timestamp: ts,
                            source: context.source,
                            controller,
                            duration: EffectDuration::Indefinite,
                            modification: ContinuousModification::TextChange {
                                from: from.clone(),
                                to: to.clone(),
                            },
                            filter: EffectFilter::AppliedObjects,
                            condition: None,
                        });
                        for (gid, qty, _) in &groups {
                            let _ = self.modify_battlefield_state(*gid, qty, |state| {
                                state.applied_effects.push(id);
                            });
                        }
                        self.bump_characteristics_generation();
                    }
                    _ => {
                        let words: Vec<String> = all
                            .iter()
                            .filter(|w| from.as_deref().is_none_or(|f| !f.eq_ignore_ascii_case(w)))
                            .map(|w| {
                                let mut c = w.chars();
                                c.next()
                                    .map(|f| f.to_uppercase().collect::<String>() + c.as_str())
                                    .unwrap_or_default()
                            })
                            .collect();
                        let asker = self.stack_group_asker(context.source);
                        context.unclaim_targets(effect_target_slots(eff, self.players.len()));
                        self.pending_request = Some(DecisionRequest::ChooseNamed {
                            seat: controller,
                            object: context.source,
                            options: words
                                .iter()
                                .enumerate()
                                .map(|(index, word)| mtg_ir::ChosenValue::Word {
                                    index,
                                    word: word.clone(),
                                })
                                .collect(),
                            words,
                            choice_kind: None,
                            source_name: asker.source_name,
                            text: asker.text,
                        });
                    }
                }
            }
            Effect::ExchangeText { target } => {
                let groups = self.get_affected_groups(target, controller, context);
                if groups.len() == 2 {
                    let texts: Vec<Vec<mtg_ir::Ability>> = groups
                        .iter()
                        .map(|(gid, _, _)| {
                            self.battlefield
                                .find(*gid)
                                .map(|g| printed_abilities(self, g))
                                .unwrap_or_default()
                        })
                        .collect();
                    for (i, (gid, qty, _)) in groups.iter().enumerate() {
                        let ts = self.gen_timestamp();
                        let id = self.gen_effect_id();
                        self.continuous_effects.push(ContinuousEffectRecord {
                            id,
                            timestamp: ts,
                            source: context.source,
                            controller,
                            duration: EffectDuration::Indefinite,
                            modification: ContinuousModification::ReplaceRulesText(
                                texts[1 - i].clone(),
                            ),
                            filter: EffectFilter::AppliedObjects,
                            condition: None,
                        });
                        let _ = self.modify_battlefield_state(*gid, qty, |state| {
                            state.applied_effects.push(id);
                        });
                    }
                    self.bump_characteristics_generation();
                }
            }
            Effect::NextSpellCostReduction { reduction } => self.next_spell_gets(
                controller,
                context,
                Filter::And(Vec::new()),
                ContinuousModification::CostReduction(reduction.clone()),
            ),
            Effect::NextSpellGains { filter, gains } => self.next_spell_gets(
                controller,
                context,
                filter.clone(),
                ContinuousModification::SpellsCastGain(gains.clone()),
            ),
            Effect::PumpByValue {
                affected,
                power,
                toughness,
            } => {
                let power_mod = self
                    .eval_context_value(power, context)
                    .to_i64()
                    .unwrap_or(0);
                let toughness_mod = self
                    .eval_context_value(toughness, context)
                    .to_i64()
                    .unwrap_or(0);
                let fixed = Effect::ContinuousMod {
                    affected: affected.clone(),
                    power_mod: i32::try_from(power_mod).unwrap_or(0),
                    toughness_mod: i32::try_from(toughness_mod).unwrap_or(0),
                    keywords: Vec::new(),
                };
                context.unclaim_targets(effect_target_slots(&fixed, self.players.len()));
                self.execute_effect(&fixed, controller, context);
                context.steps.pop();
            }
            Effect::NoteAmount { value } => {
                let amount = self.eval_context_value(value, context);
                let noted = u32::try_from(amount.to_i64().unwrap_or(0).max(0)).unwrap_or(u32::MAX);
                let source = context.source_permanent();
                self.modify_battlefield_state(source, &Qty::ONE, |state| {
                    state.chosen = Some(mtg_ir::ChosenValue::Amount { amount: noted });
                });
            }
            Effect::LimitBlocksToSectors => self.blocks_limited_to_sectors = true,
            Effect::ChooseColor | Effect::ChooseSector => {
                let options = if *eff == Effect::ChooseSector {
                    mtg_ir::Sector::ALL
                        .map(|sector| mtg_ir::ChosenValue::Sector { sector })
                        .to_vec()
                } else {
                    self.as_enters_choice_options(
                        &mtg_ir::replacement::AsEntersChoice::Color,
                        controller,
                    )
                };
                let asker = self.stack_group_asker(context.source);
                self.pending_request = Some(DecisionRequest::ChooseNamed {
                    seat: controller,
                    object: context.source,
                    options,
                    words: Vec::new(),
                    choice_kind: None,
                    source_name: asker.source_name,
                    text: asker.text,
                });
            }
            Effect::SeparateIntoPiles {
                count,
                opponent_separates,
            } => self.begin_piles(controller, *count, *opponent_separates, context),
            Effect::EachPlayerChoosesParty => self.begin_party_choice(context),
            Effect::FlipCoin {
                player,
                check_face_only,
                on_win,
                on_lose,
                on_heads,
                on_tails,
            } => {
                let flippers = self.eval_context_player(player, controller, context);
                let flipper = flippers.first().copied().unwrap_or(controller);
                self.begin_coin_flip(
                    flipper,
                    *check_face_only,
                    on_win,
                    on_lose,
                    on_heads,
                    on_tails,
                    controller,
                    context,
                );
            }
            Effect::RollDie {
                player,
                dice,
                modifier,
                ignore_lowest,
                results_table,
                effects,
                on_doubles,
                store_on_source,
            } => {
                let rollers = self.eval_context_player(player, controller, context);
                let roller = rollers.first().copied().unwrap_or(controller);
                self.begin_die_roll(
                    crate::die::DieRollSpec {
                        roller,
                        dice,
                        instruction_modifier: *modifier,
                        ignore_lowest: *ignore_lowest,
                        results_table,
                        effects,
                        on_doubles,
                        store_on_source: *store_on_source,
                        ..Default::default()
                    },
                    controller,
                    context,
                );
            }
            Effect::RerollStoredDice { any_number } => {
                self.begin_reroll_stored_dice(controller, *any_number, context);
            }
            _ => debug_assert!(handled, "an effect has no resolver"),
        }

        if step_res.objects.is_empty() {
            step_res.objects = acted_on;
        }
        step_res.objects.append(&mut context.acted_on_late);
        context.steps.push(step_res);
        context.last_step.get_or_insert(context.steps.len() - 1);
        if let (Some(snap), Some(before)) = (snap, wait_before) {
            if self.effect_started_wait(&before, context) {
                let mut check_ctx = context.clone();
                check_ctx.deferred_checks.clear();
                context
                    .deferred_checks
                    .push(crate::invariants::DeferredEffectCheck {
                        eff: eff.clone(),
                        controller,
                        context: check_ctx,
                        snap,
                    });
            } else if let Err(mismatch) =
                crate::invariants::verify_effect(self, eff, controller, context, &snap)
            {
                self.effect_mismatches.push(mismatch);
            }
        }
        context.chosen_permanent = None;
    }

    fn effect_wait_marker(&self, context: &ResolutionContext) -> EffectWaitMarker {
        EffectWaitMarker {
            pending_request: self.pending_request.clone(),
            queued_choices_len: context.queued_choices.len(),
            has_context_pending: context.pending.is_some(),
            has_apnap_discard: self.pending_apnap_discard.is_some(),
            has_resolution_cast: self.pending_resolution_cast.is_some(),
            has_retarget: self.pending_retarget.is_some(),
            has_sticker: self.pending_sticker.is_some(),
            turn_up_choices_len: self.turn_up_choices.len(),
            has_command_zone: self.pending_command_zone.is_some()
                || !self.queued_command_zone.is_empty()
                || !self.waiting_draws.is_empty(),
            has_replacement: self.pending_replacement.is_some()
                || !self.queued_replacements.is_empty(),
            has_enter_copy: self.pending_enter_copy.is_some() || !self.enter_queue.is_empty(),
            has_cast: self.pending_cast.is_some(),
        }
    }

    fn effect_started_wait(&self, before: &EffectWaitMarker, context: &ResolutionContext) -> bool {
        self.pending_request != before.pending_request
            || context.queued_choices.len() > before.queued_choices_len
            || (!before.has_context_pending && context.pending.is_some())
            || (!before.has_apnap_discard && self.pending_apnap_discard.is_some())
            || (!before.has_resolution_cast && self.pending_resolution_cast.is_some())
            || (!before.has_retarget && self.pending_retarget.is_some())
            || (!before.has_sticker && self.pending_sticker.is_some())
            || self.turn_up_choices.len() > before.turn_up_choices_len
            || (!before.has_command_zone
                && (self.pending_command_zone.is_some()
                    || !self.queued_command_zone.is_empty()
                    || !self.waiting_draws.is_empty()))
            || (!before.has_replacement
                && (self.pending_replacement.is_some() || !self.queued_replacements.is_empty()))
            || (!before.has_enter_copy
                && (self.pending_enter_copy.is_some() || !self.enter_queue.is_empty()))
            || (!before.has_cast && self.pending_cast.is_some())
    }

    pub(crate) fn has_pending_effect_wait(&self, context: &ResolutionContext) -> bool {
        !context.queued_choices.is_empty()
            || context.pending.is_some()
            || self.pending_apnap_discard.is_some()
            || self.pending_resolution_cast.is_some()
            || self.pending_retarget.is_some()
            || self.pending_sticker.is_some()
            || !self.turn_up_choices.is_empty()
            || self.pending_command_zone.is_some()
            || !self.queued_command_zone.is_empty()
            || !self.waiting_draws.is_empty()
            || self.pending_replacement.is_some()
            || !self.queued_replacements.is_empty()
            || self.pending_enter_copy.is_some()
            || !self.enter_queue.is_empty()
            || self.pending_cast.is_some()
    }

    pub(crate) fn flush_deferred_effect_checks(&mut self, context: &mut ResolutionContext) {
        let checks = std::mem::take(&mut context.deferred_checks);
        for mut deferred in checks {
            deferred.context.stop = context.stop;
            deferred.context.last_die_result = context.last_die_result;
            deferred.context.trigger_context = context.trigger_context.clone();
            if let Err(mismatch) = crate::invariants::verify_effect(
                self,
                &deferred.eff,
                deferred.controller,
                &deferred.context,
                &deferred.snap,
            ) {
                self.effect_mismatches.push(mismatch);
            }
        }
    }

    pub(crate) fn can_pay_ward_cost(
        &self,
        seat: usize,
        cost: &[mtg_ir::cost::Cost],
        source: GroupId,
    ) -> bool {
        let mut mana = mtg_ir::mana::ManaCost::default();
        let mut life = Qty::ZERO;
        let mut keyword = None;
        for c in cost {
            match c {
                mtg_ir::cost::Cost::Mana(mc) => mana = mana.add(mc),
                mtg_ir::cost::Cost::PayLife(Value::Fixed(q)) => life += q,
                c if crate::keyword_costs::resolution_cost(std::slice::from_ref(c)).is_some() => {
                    keyword = Some(c);
                }
                _ => return false,
            }
        }
        self.can_afford(seat, &mana)
            && self.players[seat].life >= life
            && !(life.is_positive()
                && self.event_is_prohibited(mtg_ir::replacement::ProhibitedEvent::PayLife, seat))
            && keyword
                .is_none_or(|cost| self.can_pay_resolution_keyword_cost(seat, cost, mana, source))
    }

    pub(crate) fn can_pay_without_choices(&self, seat: usize, cost: &[mtg_ir::cost::Cost]) -> bool {
        crate::keyword_costs::resolution_cost(cost).is_none()
            && self.can_pay_ward_cost(seat, cost, GroupId(0))
    }

    pub(crate) fn pay_ward_cost(
        &mut self,
        seat: usize,
        cost: &[mtg_ir::cost::Cost],
        source: GroupId,
    ) -> Result<(), crate::decision::DecisionError> {
        if !self.can_pay_ward_cost(seat, cost, source) {
            return Err(crate::decision::DecisionError::InvalidDecision(
                "The ward cost cannot be paid".to_string(),
            ));
        }
        for c in cost {
            match c {
                mtg_ir::cost::Cost::Mana(mc) => self.auto_pay_mana(seat, mc, &[])?,
                mtg_ir::cost::Cost::PayLife(Value::Fixed(q)) => self.pay_life(seat, q),
                _ => {}
            }
        }
        Ok(())
    }

    pub(crate) fn counter_stack_object(&mut self, gid: GroupId, qty: &Qty) {
        let Some(group) = self.stack.find(gid) else {
            return;
        };
        if let ObjectKind::Ability(ref ab) = group.state.kind
            && let Some(mtg_ir::Ability::Triggered(ref ta)) = ab.ability
            && ta.limit.is_some_and(|l| l.is_cant_be_countered())
        {
            return;
        }
        if self.stack_object_cant_be_countered(&group.state) {
            return;
        }
        let qty = qty.clone().min(group.qty.clone());
        let split_id = self.gen_group_id();
        let Some(object) = self.stack.split_off(gid, &qty, split_id) else {
            return;
        };
        let name = self.public_object_name(&object.state);
        self.log_events.push(LogEvent::countered(&name));
        if matches!(object.state.kind, ObjectKind::Ability(_)) {
            return;
        }
        self.game_events.push(crate::events::GameEvent {
            kind: crate::events::GameEventKind::CounterSpell { spell: gid },
            qty: qty.clone(),
        });
        self.put_away_spell(object, SpellExit::DidNotResolve);
    }

    fn put_away_spell(&mut self, spell: Group, exit: SpellExit) {
        if !matches!(spell.state.kind, ObjectKind::Ability(_)) {
            self.lki
                .record(spell.id, spell.state.clone(), ZoneId::Stack);
        }
        if exit == SpellExit::Resolved {
            self.begin_epic(&spell);
            self.begin_paradigm(&spell);
        }
        if spell.state.is_copy || matches!(spell.state.kind, ObjectKind::Ability(_)) {
            return;
        }
        let owner = spell.state.owner.0;
        let new_gid = self.gen_group_id();
        let rebounds = exit == SpellExit::Resolved && self.rebounds(&spell);
        let controller = spell.state.controller.0;
        let mut state = spell.state;
        self.reveal_if_face_down(&state);
        let encodes_on = state
            .encodes_on
            .filter(|_| exit == SpellExit::Resolved)
            .filter(|creature| self.battlefield.find(*creature).is_some());
        let exiled = crate::card_abilities::exiled_as_it_leaves_the_stack(&state)
            || self.is_exiled_instead_of_buried(&state)
            || exit == SpellExit::Resolved && self.has_paradigm(&state);
        let bought_back = exit == SpellExit::Resolved && state.was_bought_back();
        let adventure = exit == SpellExit::Resolved && state.cast_as_adventure;
        state.become_new_object();
        let omen = adventure && self.get_card_def(&state.kind).is_some_and(|d| d.has_omen());
        if let Some(creature) = encodes_on {
            self.exile_encoded(state, spell.qty, creature, controller);
        } else if exiled {
            self.exile
                .insert(state, spell.qty, crate::PilePin::Unpinned, new_gid);
        } else if bought_back {
            self.players[owner]
                .hand
                .insert(state, spell.qty, crate::PilePin::Unpinned, new_gid);
        } else if rebounds {
            let exiled = self
                .exile
                .insert(state, spell.qty, crate::PilePin::Pinned, new_gid);
            self.cast_again_next_upkeep(exiled, controller);
        } else if omen {
            state.stickers.clear();
            self.players[owner]
                .library
                .push_top(Group::new(new_gid, spell.qty, state));
            self.shuffle_library(owner);
        } else if adventure {
            state.on_an_adventure = true;
            self.exile
                .insert(state, spell.qty, crate::PilePin::Unpinned, new_gid);
        } else {
            let (to, landed) = self.bury_card(state.clone(), spell.qty.clone(), ZoneId::Stack);
            if exit == SpellExit::Resolved && matches!(to, ZoneId::Graveyard(_)) {
                self.trigger_haunt_of_spell(landed, &state, &spell.qty);
            }
        }
    }

    /// Records that each permanent a stack object targets became a target of it (rules 601.2c,
    /// 603.3d, 115.1), skipping the objects in `already`, which were targets before. A permanent
    /// that the stack object targets more than once becomes a target once.
    pub(crate) fn emit_becomes_target(&mut self, stack_object: GroupId, already: &[TargetChoice]) {
        let Some(run) = self.stack.find(stack_object) else {
            return;
        };
        let mut seen: Vec<GroupId> = Vec::new();
        for target in &run.state.targets {
            let TargetChoice::Object(gid) = target else {
                continue;
            };
            if seen.contains(gid)
                || already.contains(target)
                || self.battlefield.find(*gid).is_none()
            {
                continue;
            }
            seen.push(*gid);
        }
        for target in seen {
            self.game_events.push(GameEvent {
                kind: GameEventKind::BecomesTarget {
                    target,
                    targeter: Some(stack_object),
                },
                qty: Qty::ONE,
            });
        }
    }

    pub(crate) fn trigger_ward(&mut self, stack_object: GroupId) {
        let Some(run) = self.stack.find(stack_object) else {
            return;
        };
        let caster = run.state.controller.0;
        let targets = run.state.targets.clone();
        let mut wards = Vec::new();
        for target in targets {
            let TargetChoice::Object(gid) = target else {
                continue;
            };
            let Some(group) = self.battlefield.find(gid) else {
                continue;
            };
            let chars = self.compute_characteristics(group);
            if chars.controller == caster {
                continue;
            }
            let source_card_id = match &group.state.kind {
                ObjectKind::Card(id) => Some(id.clone()),
                _ => None,
            };
            for entry in &chars.abilities {
                if let mtg_ir::Ability::KeywordWith(ka) = &entry.ability
                    && ka.kind == mtg_ir::KeywordId::Ward
                {
                    wards.push((
                        gid,
                        chars.controller,
                        source_card_id.clone(),
                        ka.cost.clone(),
                        entry.copies,
                    ));
                }
            }
        }
        for (source, controller, source_card_id, cost, copies) in wards {
            let ab = crate::object::AbilityOnStack {
                source_group_id: source,
                source_card_id,
                source_snapshot: self
                    .snapshot_object(source, ZoneId::Battlefield)
                    .map(Box::new),
                ability_index: None,
                ability: None,
                kind: crate::object::AbilityKind::Triggered,
                controller: PlayerId(controller),
                targets: vec![TargetChoice::Object(stack_object)],
                chosen_modes: Vec::new(),
                x_value: None,
                effects: vec![Effect::CounterUnlessPays { cost }],
                trigger_context: None,
                granter: None,
                copy_link: None,
                joins_attack: None,
                stationed_by: None,
            };
            let mut state = ObjectState::new_ability(ab, PlayerId(controller));
            state.targets = vec![TargetChoice::Object(stack_object)];
            let gid = self.gen_group_id();
            self.stack
                .push_top(Group::new(gid, Qty::from(i64::from(copies.max(1))), state));
        }
    }

    pub(crate) fn stack_object_target_slots(
        &self,
        state: &ObjectState,
    ) -> Vec<mtg_ir::target::TargetSpec> {
        let specs = match &state.kind {
            ObjectKind::Card(_) if state.mutating => {
                vec![Self::mutate_target_spec(state.owner.0)]
            }
            ObjectKind::Card(card_id) => self
                .catalog
                .peek(card_id)
                .map(|def| {
                    let spliced = self.spliced_text(&state.spliced);
                    let def =
                        def_as_cast(def, &state.optional_costs_paid, state.cast_for, &spliced);
                    if state.is_fused && def.faces.len() >= 2 {
                        let mut specs = def.faces[0].targets_for_modes(&state.chosen_modes);
                        specs.extend(def.faces[1].targets_for_modes(&state.chosen_modes));
                        specs
                    } else {
                        def.active_face(state)
                            .targets_for_modes(&state.chosen_modes)
                    }
                })
                .unwrap_or_default(),
            ObjectKind::Ability(ab) => ab
                .effects
                .iter()
                .flat_map(|e| e.targets_for_modes(&[]))
                .cloned()
                .collect(),
            ObjectKind::Token(_) => Vec::new(),
        };
        self.expand_target_slots(state.controller.0, specs)
    }

    pub(crate) fn targeting_source(object: &Group) -> Source<'static> {
        match &object.state.kind {
            ObjectKind::Ability(ab) => Source::ability_of(ab.source_group_id),
            _ => Source::object(object.id),
        }
    }

    pub(crate) fn illegal_target_flags(&self, object: &Group) -> Vec<bool> {
        let targets = &object.state.targets;
        let controller = object.state.controller.0;
        let source = Self::targeting_source(object);
        let slots = self.stack_object_target_slots(&object.state);
        targets
            .iter()
            .enumerate()
            .map(|(i, target)| {
                if !target.is_chosen() {
                    return true;
                }
                if slots.len() == targets.len() {
                    return !self
                        .get_legal_target_choices(controller, &slots[i].filter, Some(source))
                        .contains(target);
                }
                match *target {
                    TargetChoice::Object(gid) => {
                        !(self.battlefield.find(gid).is_some()
                            || (gid != object.id && self.stack.find(gid).is_some())
                            || self.players.iter().any(|p| p.graveyard.find(gid).is_some()))
                    }
                    TargetChoice::Player(p) => self.players[p.0].lost,
                    TargetChoice::Skipped => true,
                }
            })
            .collect()
    }

    pub(crate) fn offer_new_targets(&mut self, copy: GroupId, controller: usize) {
        self.offer_retarget(copy, controller, false, mtg_ir::effect::RetargetLimit::All);
    }

    pub(crate) fn offer_retarget(
        &mut self,
        copy: GroupId,
        controller: usize,
        must_change: bool,
        limit: mtg_ir::effect::RetargetLimit,
    ) {
        use mtg_ir::effect::RetargetLimit;
        let one = limit == RetargetLimit::One;
        let must_change = must_change && limit == RetargetLimit::All;
        let Some(run) = self.stack.find(copy) else {
            return;
        };
        let slots = self.stack_object_target_slots(&run.state);
        if slots.is_empty() || slots.len() != run.state.targets.len() {
            return;
        }
        let original_targets = run.state.targets.clone();
        let source = Self::targeting_source(run);
        let legal_choices: Vec<Vec<TargetChoice>> = slots
            .iter()
            .enumerate()
            .map(|(i, spec)| {
                if !original_targets[i].is_chosen() {
                    return vec![TargetChoice::Skipped];
                }
                let mut choices =
                    self.get_legal_target_choices(controller, &spec.filter, Some(source));
                if let Some(orig) = original_targets.get(i) {
                    if must_change && choices.iter().any(|c| c != orig) {
                        choices.retain(|c| c != orig);
                    } else if !choices.contains(orig) {
                        choices.push(*orig);
                    }
                }
                choices
            })
            .collect();
        if legal_choices.iter().all(|c| c.len() <= 1) {
            if must_change {
                let changed: Vec<TargetChoice> = legal_choices
                    .iter()
                    .zip(&original_targets)
                    .map(|(choices, orig)| choices.first().copied().unwrap_or(*orig))
                    .collect();
                if let Some(run) = self.stack.find_mut(copy) {
                    run.state.targets = changed;
                }
                self.emit_becomes_target(copy, &original_targets);
            }
            return;
        }
        let asker = self.stack_object_asker(&run.state);
        self.pending_retarget = Some(copy);
        self.pending_retarget_one = one;
        self.pending_request = Some(DecisionRequest::ChooseTargets {
            seat: controller,
            spell_group_id: copy,
            targets: slots,
            legal_choices,
            current: original_targets,
            cancellable: false,
            source_name: asker.source_name,
            text: asker.text,
            asked_for: None,
        });
    }

    pub(crate) fn prepare_entering_state(&self, state: &mut ObjectState, controller: usize) {
        let Some(def) = self.get_card_def(&state.kind) else {
            return;
        };
        if state.face_down {
            return;
        }
        if def.is_room() {
            let cast_half = state
                .half_chosen
                .then(|| crate::room::Door::try_from(state.current_face).ok())
                .flatten();
            state.room = crate::room::RoomDoors::entering(cast_half);
            state.half_chosen = false;
        }
        if def.layout == mtg_ir::CardLayout::Prepare
            && def.faces.len() > 1
            && def
                .face
                .keywords
                .contains(&mtg_ir::keyword::KeywordId::EntersPrepared)
        {
            state.prepared = true;
        }
        let face = def.active_face(state);
        if face.card_types.contains(&CardType::Battle) {
            let siege = face
                .subtypes
                .iter()
                .any(|s| s.eq_ignore_ascii_case("Siege"));
            let candidates = self.protector_candidates(controller, siege);
            if candidates.len() == 1 {
                state.protector = Some(candidates[0]);
            }
        }
    }

    pub(crate) fn card_can_enter_battlefield(
        &self,
        state: &ObjectState,
        transformed: bool,
    ) -> bool {
        let ObjectKind::Card(card_id) = &state.kind else {
            return true;
        };
        let Some(def) = self.catalog.peek(card_id) else {
            return true;
        };
        let double_faced = def.layout == mtg_ir::CardLayout::Transform && def.faces.len() >= 2;
        let face = if transformed {
            if !double_faced {
                return false;
            }
            &def.faces[1]
        } else {
            def.faces.first().unwrap_or(&def.face)
        };
        face.is_permanent()
    }

    pub(crate) fn ability_context(
        &self,
        source: GroupId,
        state: &ObjectState,
    ) -> ResolutionContext {
        let mut context = ResolutionContext::new(source, Vec::new());
        let mut state = state.clone();
        if let Some(group) = self.battlefield.find(source) {
            state.controller = PlayerId(self.effective_controller(group));
        }
        context.source_snapshot = Some(ObjectSnapshot {
            old_group_id: source,
            state,
            zone: ZoneId::Battlefield,
            types: self.types_in_play(source),
        });
        context
    }

    pub(crate) fn context_controller(&self, context: &ResolutionContext) -> usize {
        if let Some(snap) = context.source_snapshot.as_ref() {
            return snap.state.controller.0;
        }
        let source = context.source_permanent();
        if let Some(group) = self.battlefield.find(source) {
            return self.effective_controller(group);
        }
        if let Some(group) = self.stack.find(context.source) {
            return group.state.controller.0;
        }
        0
    }

    fn offer_mana(
        &mut self,
        seat: usize,
        options: Vec<ManaColor>,
        amount: Qty,
        mode: ChoiceMode,
        restriction: Option<&ManaRestriction>,
    ) {
        if !amount.is_positive() {
            return;
        }
        match options.as_slice() {
            [] => {}
            [only] => self.players[seat]
                .mana_pool
                .add_limited(*only, &amount, restriction),
            _ => {
                self.color_choice_restriction = restriction.cloned();
                self.pending_request = Some(DecisionRequest::ChooseColorChoice {
                    seat,
                    options,
                    amount,
                    mode,
                });
            }
        }
    }

    pub(crate) fn eval_context_value(&self, val: &Value, context: &ResolutionContext) -> Qty {
        match val {
            Value::CountMatching(filter) => {
                let controller = self.context_controller(context);
                self.count_matching(filter, controller, context.source_permanent())
            }
            Value::Sum(a, b) => {
                &self.eval_context_value(a, context) + &self.eval_context_value(b, context)
            }
            Value::Product(a, b) => {
                &self.eval_context_value(a, context) * &self.eval_context_value(b, context)
            }
            Value::Difference(a, b) => {
                &self.eval_context_value(a, context) - &self.eval_context_value(b, context)
            }
            Value::OtherSpellsCastThisTurn => self.other_spells_cast_this_turn(),
            Value::ColorsSpentToCast => self.colors_spent_to_cast(Some(context.source)),
            Value::Devoured(filter) => self.devoured_by(Some(context.source_permanent()), filter),
            Value::SpellsCastBefore => self.spells_cast_before(Some(context.source_permanent())),
            Value::PermanentsBuriedThisTurn => self.permanents_buried_this_turn(),
            Value::VotesFor(choice) => self.votes_for(choice),
            Value::CreaturesAttackedThisTurn => {
                let controller = self.context_controller(context);
                self.creatures_attacked_this_turn(controller)
            }
            Value::CommanderProperty { player, prop } => {
                let controller = self.context_controller(context);
                self.commander_property(player, controller, prop.clone())
            }
            Value::CommanderColorIdentityCount(player) => {
                let controller = self.context_controller(context);
                self.commander_color_identity_count(player, controller)
                    .unwrap_or(Qty::ZERO)
            }
            Value::CardsDrawnThisTurn(player) => {
                let controller = self.context_controller(context);
                self.most_cards_drawn_this_turn(player, controller)
            }
            Value::CardsInHand => {
                let controller = self.context_controller(context);
                self.players[controller].hand.total_count()
            }
            Value::GreatestPower(filter) => {
                let controller = self.context_controller(context);
                self.greatest_power(filter, controller, context.source_permanent())
            }
            Value::ChosenAmount => match self.source_chosen(context) {
                Some(mtg_ir::ChosenValue::Amount { amount }) => Qty::from(i64::from(amount)),
                _ => Qty::ZERO,
            },
            Value::PlayerStat { stat, player } => {
                let controller = self.context_controller(context);
                self.eval_player_stat(stat, player, controller)
            }
            Value::LinkedExiled(prop) => self.linked_exiled_property(context, prop.clone()),
            Value::DieResult => Qty::from(context.last_die_result.unwrap_or(0)),
            Value::StoredDieSum => {
                let source_perm = context.source_permanent();
                let sum: i64 = self
                    .battlefield
                    .find(source_perm)
                    .map(|g| {
                        g.state
                            .stored_die_rolls
                            .iter()
                            .map(|(_, r)| i64::from(*r))
                            .sum()
                    })
                    .unwrap_or(0);
                Qty::from(sum)
            }
            Value::ExcessDamage => context.excess_damage.clone(),
            Value::LifeLostThisWay => context.life_lost.clone(),
            Value::OpponentsAttackedThisCombat => {
                self.opponents_attacked_this_combat(self.context_controller(context))
            }
            Value::StickerStat(stat) => self.sticker_stat(*stat, context),
            Value::CreaturesBlocking { of, beyond } => {
                self.creatures_blocking(of, *beyond, context)
            }
            Value::ColorPairs(filter) => {
                let controller = self.context_controller(context);
                self.count_color_pairs(filter, controller, context.source_permanent())
            }
            Value::Fixed(q) => q.clone(),
            Value::X => context.x_value.clone().unwrap_or(Qty::ZERO),
            Value::TimesKicked { with } => Qty::from(u64::from(
                self.source_times_kicked(Some(context.source), with.as_deref()),
            )),
            Value::EventAmount => context
                .trigger_context
                .as_ref()
                .and_then(|tc| tc.amount.clone())
                .unwrap_or(Qty::ZERO),
            Value::Count(obj_ref) => context.eval_count(obj_ref),
            Value::Property { of, prop } => {
                Qty::from(self.context_object_property(of, prop.clone(), context))
            }
        }
    }

    fn context_object_property(
        &self,
        obj_ref: &ObjRef,
        prop: ObjProperty,
        context: &ResolutionContext,
    ) -> i64 {
        match obj_ref {
            ObjRef::Target(i) => {
                let Some(TargetChoice::Object(gid)) = context.target_at(*i) else {
                    return 0;
                };
                match self.stack.find(*gid) {
                    Some(g) => self.get_object_property(&g.state, prop),
                    None => self.known_property(Some(*gid), None, &prop),
                }
            }
            ObjRef::Result(_) | ObjRef::ActedOn(_) => context
                .result_objects(obj_ref)
                .iter()
                .map(|item| self.get_object_property(&item.snapshot.state, prop.clone()))
                .sum(),
            ObjRef::Source => self.known_property(
                Some(context.source_permanent()),
                context.source_snapshot.as_ref(),
                &prop,
            ),
            ObjRef::Triggering => context
                .trigger_context
                .as_ref()
                .and_then(|tc| tc.triggering_object.as_ref())
                .map_or(0, |snap| {
                    self.known_property(Some(snap.old_group_id), Some(snap), &prop)
                }),
            ObjRef::AttachedTo => self.known_property(self.attached_object(context), None, &prop),
            ObjRef::Granter => context
                .granter
                .and_then(|g| self.granter_state(g))
                .map_or(0, |state| self.get_object_property(&state, prop)),
        }
    }

    pub(crate) fn most_cards_drawn_this_turn(&self, player: &PlayerRef, controller: usize) -> Qty {
        let seats: Vec<usize> = match player {
            PlayerRef::You => vec![controller],
            PlayerRef::Each(Filter::Controller(mtg_ir::filter::TargetController::Opponent)) => (0
                ..self.players.len())
                .filter(|s| *s != controller)
                .collect(),
            PlayerRef::Each(_) => (0..self.players.len()).collect(),
            PlayerRef::Target(_)
            | PlayerRef::Controller(_)
            | PlayerRef::Owner(_)
            | PlayerRef::DefendingPlayer(_)
            | PlayerRef::TriggeringPlayer
            | PlayerRef::Chosen
            | PlayerRef::Enchanted => Vec::new(),
        };
        let most = seats
            .into_iter()
            .map(|s| self.players[s].cards_drawn_this_turn)
            .max()
            .unwrap_or(0);
        Qty::from(most)
    }

    pub(crate) fn other_spells_cast_this_turn(&self) -> Qty {
        let cast: usize = self.players.iter().map(|p| p.spells_cast_this_turn).sum();
        Qty::from(cast.saturating_sub(1))
    }

    pub(crate) fn consume_shield_counter(&mut self, gid: GroupId, qty: &Qty) -> bool {
        let has = self.battlefield.find(gid).is_some_and(|g| {
            g.state
                .counters
                .get(&CounterKind::Shield)
                .is_some_and(|q| *q > Qty::ZERO)
        });
        if !has {
            return false;
        }
        self.modify_battlefield_state(gid, qty, |s| {
            let cur = s
                .counters
                .get(&CounterKind::Shield)
                .cloned()
                .unwrap_or(Qty::ZERO);
            let next = &cur - &Qty::ONE;
            if next.is_zero() {
                s.counters.remove(&CounterKind::Shield);
            } else {
                s.counters.insert(CounterKind::Shield, next);
            }
        });
        true
    }

    pub(crate) fn greatest_power(&self, filter: &Filter, viewer: usize, source: GroupId) -> Qty {
        let best = self
            .battlefield
            .groups
            .iter()
            .filter(|g| {
                self.matching_in_group(g, filter, source, viewer)
                    .is_positive()
            })
            .filter_map(|g| self.effective_power(g))
            .max()
            .unwrap_or(0);
        Qty::from(i64::from(best.max(0)))
    }

    pub(crate) fn eval_board_value(&self, val: &Value, viewer: usize, source: GroupId) -> i64 {
        match val {
            Value::Fixed(q) => q.to_i64().unwrap_or(0),
            Value::CountMatching(filter) => self
                .count_matching(filter, viewer, source)
                .to_i64()
                .unwrap_or(0),
            Value::GreatestPower(filter) => self
                .greatest_power(filter, viewer, source)
                .to_i64()
                .unwrap_or(0),
            Value::OtherSpellsCastThisTurn => {
                self.other_spells_cast_this_turn().to_i64().unwrap_or(0)
            }
            Value::PermanentsBuriedThisTurn => self
                .permanents_buried_this_turn()
                .to_i64()
                .unwrap_or(i64::MAX),
            Value::SpellsCastBefore => self
                .spells_cast_before(Some(source))
                .to_i64()
                .unwrap_or(i64::MAX),
            Value::Devoured(filter) => self
                .devoured_by(Some(source), filter)
                .to_i64()
                .unwrap_or(i64::MAX),
            Value::ColorsSpentToCast => self
                .colors_spent_to_cast(Some(source))
                .to_i64()
                .unwrap_or(0),
            Value::VotesFor(choice) => self.votes_for(choice).to_i64().unwrap_or(0),
            Value::CreaturesAttackedThisTurn => self
                .creatures_attacked_this_turn(viewer)
                .to_i64()
                .unwrap_or(0),
            Value::CommanderProperty { player, prop } => self
                .commander_property(player, viewer, prop.clone())
                .to_i64()
                .unwrap_or(0),
            Value::CommanderColorIdentityCount(player) => self
                .commander_color_identity_count(player, viewer)
                .unwrap_or(Qty::ZERO)
                .to_i64()
                .unwrap_or(0),
            Value::Sum(a, b) => {
                self.eval_board_value(a, viewer, source) + self.eval_board_value(b, viewer, source)
            }
            Value::Product(a, b) => {
                self.eval_board_value(a, viewer, source) * self.eval_board_value(b, viewer, source)
            }
            Value::Difference(a, b) => {
                self.eval_board_value(a, viewer, source) - self.eval_board_value(b, viewer, source)
            }
            Value::CardsDrawnThisTurn(player) => self
                .most_cards_drawn_this_turn(player, viewer)
                .to_i64()
                .unwrap_or(0),
            Value::CardsInHand => self.players[viewer]
                .hand
                .total_count()
                .to_i64()
                .unwrap_or(0),
            Value::ExcessDamage
            | Value::LifeLostThisWay
            | Value::StickerStat(_)
            | Value::CreaturesBlocking { .. } => 0,
            Value::OpponentsAttackedThisCombat => self
                .opponents_attacked_this_combat(viewer)
                .to_i64()
                .unwrap_or(0),
            Value::ColorPairs(filter) => self
                .count_color_pairs(filter, viewer, source)
                .to_i64()
                .unwrap_or(0),
            Value::ChosenAmount => self
                .battlefield
                .find(source)
                .and_then(|g| match g.state.chosen {
                    Some(mtg_ir::ChosenValue::Amount { amount }) => Some(i64::from(amount)),
                    _ => None,
                })
                .unwrap_or(0),
            Value::PlayerStat { stat, player } => self
                .eval_player_stat(stat, player, viewer)
                .to_i64()
                .unwrap_or(0),
            Value::TimesKicked { with } => {
                i64::from(self.source_times_kicked(Some(source), with.as_deref()))
            }
            Value::X
            | Value::EventAmount
            | Value::Property { .. }
            | Value::Count(_)
            | Value::DieResult
            | Value::LinkedExiled(_) => 0,
            Value::StoredDieSum => self
                .battlefield
                .find(source)
                .map(|g| {
                    g.state
                        .stored_die_rolls
                        .iter()
                        .map(|(_, r)| i64::from(*r))
                        .sum()
                })
                .unwrap_or(0),
        }
    }

    pub(crate) fn count_matching(&self, filter: &Filter, viewer: usize, source: GroupId) -> Qty {
        let mut total = Qty::ZERO;
        for g in &self.battlefield.groups {
            total += &self.matching_in_group(g, filter, source, viewer);
        }
        total
    }

    pub fn get_object_property(&self, state: &ObjectState, prop: ObjProperty) -> i64 {
        let def = self.get_card_def(&state.kind);
        match prop {
            ObjProperty::Power => state.effective_power(
                def.as_ref()
                    .and_then(|d| d.seen_face(state).power)
                    .unwrap_or(0),
            ) as i64,
            ObjProperty::Toughness => state.effective_toughness(
                def.as_ref()
                    .and_then(|d| d.seen_face(state).toughness)
                    .unwrap_or(0),
            ) as i64,
            ObjProperty::ManaValue => {
                let x_val = state
                    .x_value
                    .as_ref()
                    .and_then(|q| q.to_i64())
                    .unwrap_or(0)
                    .max(0) as u32;
                def.as_ref()
                    .and_then(|d| d.mana_cost_valued(d.seen_face(state)))
                    .map_or(0, |c| c.mana_value_with_x(x_val)) as i64
            }
            ObjProperty::CounterCount(counter) => state
                .counters
                .get(&counter)
                .and_then(|q| q.to_i64())
                .unwrap_or(0),
            ObjProperty::TimesMutated => state.times_mutated(),
            ObjProperty::ManaSpentToCast => state.mana_spent_to_cast(),
            ObjProperty::XValue => state.x_value.as_ref().and_then(|q| q.to_i64()).unwrap_or(0),
            ObjProperty::BasePower => def
                .as_ref()
                .and_then(|d| d.seen_face(state).power)
                .unwrap_or(0) as i64,
            ObjProperty::BaseToughness => def
                .as_ref()
                .and_then(|d| d.seen_face(state).toughness)
                .unwrap_or(0) as i64,
            ObjProperty::Controller
            | ObjProperty::Owner
            | ObjProperty::Colors
            | ObjProperty::CardTypes
            | ObjProperty::Subtypes => 0,
        }
    }

    pub(crate) fn eval_context_player(
        &self,
        pref: &PlayerRef,
        controller: usize,
        context: &ResolutionContext,
    ) -> Vec<usize> {
        match pref {
            PlayerRef::You => vec![controller],
            PlayerRef::Target(_) => context
                .current_targets
                .iter()
                .filter_map(|t| match t {
                    TargetChoice::Player(p) => Some(p.0),
                    TargetChoice::Object(_) | TargetChoice::Skipped => None,
                })
                .collect(),
            PlayerRef::TriggeringPlayer => context
                .trigger_context
                .as_ref()
                .and_then(|tc| tc.triggering_player)
                .into_iter()
                .collect(),
            PlayerRef::Controller(obj_ref) => {
                self.context_controllers(obj_ref, controller, context)
            }
            PlayerRef::Owner(obj_ref) => self.context_owners(obj_ref, controller, context),
            PlayerRef::Chosen | PlayerRef::Enchanted => {
                let source = context.source_permanent();
                let state = self
                    .battlefield
                    .find(source)
                    .map(|g| &g.state)
                    .or_else(|| context.source_snapshot.as_ref().map(|s| &s.state));
                state
                    .and_then(|s| s.named_player(pref))
                    .into_iter()
                    .collect()
            }
            PlayerRef::DefendingPlayer(_) => {
                let named = self.defending_player_ref(pref, context);
                if named.is_empty() {
                    self.resolve_defending_player(context)
                } else {
                    named
                }
            }
            PlayerRef::Each(filter) => {
                let n = self.players.len();
                (0..n)
                    .map(|offset| (self.active_player + offset) % n)
                    .filter(|&seat| !self.players[seat].lost)
                    .filter(|&seat| match filter {
                        Filter::Controller(mtg_ir::filter::TargetController::Opponent) => {
                            seat != controller
                        }
                        Filter::Controller(mtg_ir::filter::TargetController::You) => {
                            seat == controller
                        }
                        _ => true,
                    })
                    .collect()
            }
        }
    }

    fn object_of_last_step(&self, context: &ResolutionContext) -> Option<Box<ObjectSnapshot>> {
        let aimed_at = context
            .targets
            .iter()
            .take(context.target_cursor)
            .rev()
            .find_map(|target| match target {
                TargetChoice::Object(chosen) => Some(*chosen),
                _ => None,
            });
        let acted_on = || {
            let step = context.steps.iter().rev().find(|s| !s.objects.is_empty())?;
            step.objects.first().map(|item| item.group_id)
        };
        let object = aimed_at.or_else(acted_on)?;
        let now = match self.lki.moved_to(object) {
            Some((ZoneId::Battlefield, now)) if self.battlefield.find(object).is_none() => now,
            _ => object,
        };
        self.snapshot_object(now, ZoneId::Battlefield)
            .or_else(|| self.lki.get(object).cloned())
            .map(Box::new)
    }

    fn context_controllers(
        &self,
        obj_ref: &ObjRef,
        controller: usize,
        context: &ResolutionContext,
    ) -> Vec<usize> {
        match obj_ref {
            ObjRef::Target(i) => {
                if let Some(TargetChoice::Object(gid)) = context.target_at(*i) {
                    if let Some(g) = self.battlefield.find(*gid) {
                        return vec![self.effective_controller(g)];
                    }
                    if let Some(snap) = self.lki.get(*gid) {
                        return vec![snap.state.controller.0];
                    }
                }
                if let Some(TargetChoice::Player(p)) = context.target_at(*i) {
                    return vec![p.0];
                }
                vec![]
            }
            ObjRef::Result(_) | ObjRef::ActedOn(_) => {
                let mut seats = Vec::new();
                for item in context.result_objects(obj_ref) {
                    let s = item.snapshot.state.controller.0;
                    if !seats.contains(&s) {
                        seats.push(s);
                    }
                }
                seats
            }
            ObjRef::Source => vec![controller],
            ObjRef::AttachedTo => self
                .attached_object(context)
                .and_then(|gid| self.battlefield.find(gid))
                .map(|g| vec![self.effective_controller(g)])
                .unwrap_or_default(),
            ObjRef::Triggering => {
                if let Some(ref tc) = context.trigger_context
                    && let Some(ref snap) = tc.triggering_object
                {
                    return vec![snap.state.controller.0];
                }
                vec![]
            }
            ObjRef::Granter => context
                .granter
                .and_then(|g| self.granter_state(g))
                .map(|state| vec![state.controller.0])
                .unwrap_or_default(),
        }
    }

    fn context_owners(
        &self,
        obj_ref: &ObjRef,
        controller: usize,
        context: &ResolutionContext,
    ) -> Vec<usize> {
        match obj_ref {
            ObjRef::Target(i) => {
                if let Some(TargetChoice::Object(gid)) = context.target_at(*i) {
                    if let Some(g) = self.battlefield.find(*gid) {
                        return vec![g.state.owner.0];
                    }
                    if let Some(snap) = self.lki.get(*gid) {
                        return vec![snap.state.owner.0];
                    }
                }
                if let Some(TargetChoice::Player(p)) = context.target_at(*i) {
                    return vec![p.0];
                }
                vec![]
            }
            ObjRef::Result(_) | ObjRef::ActedOn(_) => {
                let mut seats = Vec::new();
                for item in context.result_objects(obj_ref) {
                    let s = item.snapshot.state.owner.0;
                    if !seats.contains(&s) {
                        seats.push(s);
                    }
                }
                seats
            }
            ObjRef::Source => {
                if let Some(snap) = &context.source_snapshot {
                    vec![snap.state.owner.0]
                } else if let Some(g) = self.battlefield.find(context.source) {
                    vec![g.state.owner.0]
                } else {
                    vec![controller]
                }
            }
            ObjRef::Triggering => {
                if let Some(ref tc) = context.trigger_context
                    && let Some(ref snap) = tc.triggering_object
                {
                    return vec![snap.state.owner.0];
                }
                vec![]
            }
            ObjRef::AttachedTo => self
                .attached_object(context)
                .and_then(|gid| self.battlefield.find(gid))
                .map(|g| vec![g.state.owner.0])
                .unwrap_or_default(),
            ObjRef::Granter => context
                .granter
                .and_then(|g| self.granter_state(g))
                .map(|state| vec![state.owner.0])
                .unwrap_or_default(),
        }
    }

    pub(crate) fn resolve_defending_player(&self, context: &ResolutionContext) -> Vec<usize> {
        let defender_for = |gid: GroupId| -> Option<usize> {
            self.attacks
                .iter()
                .find(|a| a.attacker_group == gid)
                .map(|a| a.defender_seat)
                .or_else(|| self.combat_defenders_by_attacker.get(&gid).copied())
        };
        if let Some(ref tc) = context.trigger_context {
            if let Some(ref snap) = tc.triggering_object
                && let Some(seat) = defender_for(snap.old_group_id)
            {
                return vec![seat];
            }
            if let Some(seat) = tc.triggering_player
                && seat != self.active_player
            {
                return vec![seat];
            }
        }
        if let Some(seat) = defender_for(context.source_permanent()) {
            return vec![seat];
        }
        for t in &context.targets {
            if let TargetChoice::Object(gid) = t
                && let Some(seat) = defender_for(*gid)
            {
                return vec![seat];
            }
        }
        let mut distinct: Vec<usize> = self.attacks.iter().map(|a| a.defender_seat).collect();
        distinct.sort_unstable();
        distinct.dedup();
        if distinct.len() == 1 {
            return distinct;
        }
        let mut recorded: Vec<usize> = self
            .combat_defenders_by_attacker
            .values()
            .copied()
            .collect();
        recorded.sort_unstable();
        recorded.dedup();
        if recorded.len() == 1 {
            return recorded;
        }
        Vec::new()
    }

    pub(crate) fn held_off_battlefield(&self, zone: ZoneId, id: GroupId) -> Option<Qty> {
        let group = match zone {
            ZoneId::Graveyard(s) => self.players[s].graveyard.find(id),
            ZoneId::Hand(s) => self.players[s].hand.find(id),
            ZoneId::Library(s) => self.players[s].library.find(id),
            ZoneId::Exile => self.exile.find(id),
            _ => None,
        };
        group.map(|g| g.qty.clone())
    }

    pub(crate) fn exile_triggering_object_from_its_new_zone(
        &mut self,
        context: &ResolutionContext,
        step_res: &mut StepResult,
    ) -> bool {
        let Some(snap) = context
            .trigger_context
            .as_ref()
            .and_then(|tc| tc.triggering_object.as_ref())
        else {
            return false;
        };
        let old_id = snap.old_group_id;
        if self.battlefield.find(old_id).is_some() {
            return false;
        }
        let Some((zone, gid)) = self.lki.moved_to(old_id) else {
            return false;
        };
        for (zone, part) in self.lki.other_parts_of(old_id) {
            if zone != ZoneId::Exile && self.held_off_battlefield(zone, part).is_some() {
                self.apply_and_execute_event(crate::replacement::PendingEvent::ZoneChange {
                    under: None,
                    object: part,
                    from: zone,
                    to: ZoneId::Exile,
                    qty: Qty::ONE,
                });
            }
        }
        let Some(held) = self.held_off_battlefield(zone, gid) else {
            return true;
        };
        let wanted = context
            .trigger_context
            .as_ref()
            .and_then(|tc| tc.amount.clone())
            .unwrap_or(Qty::ONE);
        let qty = if wanted <= held { wanted } else { held };
        if zone != ZoneId::Exile {
            step_res.objects.push(StepResultItem {
                group_id: gid,
                qty: qty.clone(),
                snapshot: (**snap).clone(),
            });
            self.apply_and_execute_event(crate::replacement::PendingEvent::ZoneChange {
                under: None,
                object: gid,
                from: zone,
                to: ZoneId::Exile,
                qty,
            });
        }
        true
    }

    pub(crate) fn mill_cards(&mut self, seat: usize, count: usize) -> Vec<GroupId> {
        let mut milled = Vec::new();
        if count == 0 || self.players[seat].lost {
            return milled;
        }
        let mult: usize = crate::replacement::collect_active_replacement_effects(self, None)
            .iter()
            .filter_map(|r| match &r.effect.kind {
                mtg_ir::replacement::ReplacementKind::Mill { player, multiplier }
                    if crate::replacement::player_matches_seat(r.controller, player, seat) =>
                {
                    Some(*multiplier as usize)
                }
                _ => None,
            })
            .product();
        let actual_count = count.saturating_mul(mult.max(1));
        for _ in 0..actual_count {
            let Some(top_id) = self.players[seat].library.top().map(|g| g.id) else {
                break;
            };
            self.apply_and_execute_event(crate::replacement::PendingEvent::ZoneChange {
                under: None,
                object: top_id,
                from: ZoneId::Library(seat),
                to: ZoneId::Graveyard(seat),
                qty: Qty::ONE,
            });
            milled.push(top_id);
        }
        milled
    }

    pub(crate) fn discard_from_hand(&mut self, seat: usize, wanted: usize) {
        self.discard_from_hand_tracking(seat, wanted);
    }

    pub(crate) fn discard_from_hand_tracking(&mut self, seat: usize, wanted: usize) -> u32 {
        let in_hand = self.players[seat]
            .hand
            .total_count()
            .to_usize()
            .unwrap_or(usize::MAX);
        if wanted == 0 || in_hand == 0 {
            return 0;
        }
        let groups: Vec<(GroupId, Qty)> = self.players[seat]
            .hand
            .groups
            .iter()
            .map(|g| (g.id, g.qty.clone()))
            .collect();
        if in_hand <= wanted {
            self.discard_by_effect(seat, &groups)
        } else {
            self.pending_request = Some(DecisionRequest::DiscardToHandSize {
                seat,
                count: wanted,
                cards: groups.into_iter().map(|(gid, _)| gid).collect(),
            });
            0
        }
    }

    pub(crate) fn excess_over_lethal(
        &self,
        target: &TargetChoice,
        amount: &Qty,
        deathtouch: bool,
    ) -> Qty {
        let TargetChoice::Object(gid) = target else {
            return Qty::ZERO;
        };
        let Some(group) = self.battlefield.find(*gid) else {
            return Qty::ZERO;
        };
        let chars = self.compute_characteristics(group);
        let lethal = if chars.card_types.contains(&CardType::Creature) {
            Qty::from(i64::from(
                (chars.toughness.unwrap_or(0) - group.state.marked_damage)
                    .clamp(0, if deathtouch { 1 } else { i32::MAX }),
            ))
        } else if chars.card_types.contains(&CardType::Planeswalker) {
            group
                .state
                .counters
                .get(&CounterKind::Loyalty)
                .cloned()
                .unwrap_or(Qty::ZERO)
        } else {
            return Qty::ZERO;
        };
        if *amount > lethal {
            amount - &lethal
        } else {
            Qty::ZERO
        }
    }

    pub(crate) fn damage_recipients(
        &self,
        target: &Affected,
        controller: usize,
        context: &ResolutionContext,
    ) -> Vec<(TargetChoice, Qty)> {
        match target {
            Affected::Target(_) => context
                .current_targets
                .iter()
                .map(|t| (*t, Qty::ONE))
                .collect(),
            Affected::Players(player) => self
                .eval_context_player(player, controller, context)
                .into_iter()
                .map(|seat| (TargetChoice::Player(PlayerId(seat)), Qty::ONE))
                .collect(),
            Affected::Filtered(_) | Affected::Chosen(_) | Affected::Ref(_) => self
                .get_affected_groups(target, controller, context)
                .into_iter()
                .map(|(gid, qty, _)| (TargetChoice::Object(gid), qty))
                .collect(),
        }
    }

    fn targeted_objects(&self, targets: &[TargetChoice]) -> Vec<(GroupId, Qty, ObjectState)> {
        let mut list: Vec<(GroupId, Qty, ObjectState)> = Vec::new();
        for target in targets {
            let TargetChoice::Object(gid) = target else {
                continue;
            };
            if let Some(pile) = self.battlefield.find(*gid) {
                match list.iter_mut().find(|(id, _, _)| *id == pile.id) {
                    Some((_, objects, _)) => {
                        *objects = (&*objects + &Qty::ONE).min(pile.qty.clone())
                    }
                    None => list.push((pile.id, Qty::ONE, pile.state.clone())),
                }
            } else if let Some(entry) = self.get_stack_target_group(*gid) {
                list.push(entry);
            }
        }
        list
    }

    pub(crate) fn get_affected_groups(
        &self,
        affected: &Affected,
        controller: usize,
        context: &ResolutionContext,
    ) -> Vec<(GroupId, Qty, ObjectState)> {
        match affected {
            Affected::Target(_) => self.targeted_objects(&context.current_targets),
            Affected::Ref(obj_ref) => {
                let named: Vec<(GroupId, Option<Qty>)> = match obj_ref {
                    ObjRef::Result(_) | ObjRef::ActedOn(_) => {
                        let mut objects: Vec<(GroupId, Option<Qty>)> = Vec::new();
                        for item in context.result_objects(obj_ref) {
                            match objects.iter_mut().find(|(gid, _)| *gid == item.group_id) {
                                Some((_, Some(qty))) => *qty = &*qty + &item.qty,
                                _ => objects.push((item.group_id, Some(item.qty.clone()))),
                            }
                        }
                        objects
                    }
                    _ => self
                        .object_named(obj_ref, context)
                        .map(|gid| (gid, None))
                        .into_iter()
                        .collect(),
                };
                named
                    .into_iter()
                    .filter_map(|(gid, acted_on)| {
                        let now = match self.lki.moved_to(gid) {
                            Some((ZoneId::Battlefield, now))
                                if self.battlefield.find(gid).is_none() =>
                            {
                                now
                            }
                            _ => gid,
                        };
                        self.battlefield
                            .find(now)
                            .map(|g| {
                                let qty = match acted_on {
                                    Some(qty) => qty.min(g.qty.clone()),
                                    None => context.meant_objects(g.id),
                                };
                                (g.id, qty, g.state.clone())
                            })
                            .or_else(|| self.get_stack_target_group(now))
                    })
                    .collect()
            }
            Affected::Players(_) => Vec::new(),
            Affected::Chosen(_) => context
                .chosen_permanent
                .and_then(|id| self.battlefield.find(id))
                .map(|group| (group.id, group.qty.clone(), group.state.clone()))
                .into_iter()
                .collect(),
            Affected::Filtered(filter) => {
                let mut list = Vec::new();
                for g in &self.battlefield.groups {
                    if self.matches_static_ability_filter(
                        g,
                        filter,
                        context.source_permanent(),
                        controller,
                    ) {
                        list.push((g.id, g.qty.clone(), g.state.clone()));
                    }
                }
                list
            }
        }
    }
}

/// The filter for permanents controlled by one of these seats. With no seat it matches nothing.
pub(crate) fn controlled_by_seats(seats: Vec<usize>) -> Filter {
    match seats[..] {
        [seat] => Filter::ControlledByPlayer(seat),
        _ => Filter::Or(seats.into_iter().map(Filter::ControlledByPlayer).collect()),
    }
}

fn sub_effects_claim_targets(effect: &Effect) -> bool {
    matches!(
        effect,
        Effect::Modal(_) | Effect::UnlessPays { .. } | Effect::Conditional { .. }
    )
}

fn names_a_target(condition: &Condition) -> bool {
    mentions(
        condition,
        &[
            Variant::of(&ObjRef::Target(0)),
            Variant::of(&ObjRef::Result(0)),
        ],
    )
}

pub(crate) fn effect_target_slots(eff: &Effect, players: usize) -> usize {
    eff.targets_for_modes(&[])
        .into_iter()
        .map(|spec| {
            let count = spec.count.max(1) as usize;
            match spec.filter {
                mtg_ir::target::TargetFilter::PerOpponent(_) => count * players.saturating_sub(1),
                _ => count,
            }
        })
        .sum()
}

pub(crate) fn predefined_token_type(subtypes: &[String]) -> CardType {
    if subtypes.iter().any(|s| s.eq_ignore_ascii_case("Shard")) {
        CardType::Enchantment
    } else {
        CardType::Artifact
    }
}

pub(crate) fn predefined_token_ability(subtypes: &[String]) -> Option<mtg_ir::Ability> {
    use mtg_ir::cost::Cost;
    use mtg_ir::mana::{ManaColor, ManaCost};
    use mtg_ir::mana_production::ManaProduction;
    use mtg_ir::obj_ref::{PlayerRef, Value};
    let named = |name: &str| subtypes.iter().any(|s| s.eq_ignore_ascii_case(name));
    if named("Treasure") {
        return Some(mtg_ir::Ability::Activated {
            costs: vec![Cost::Tap, Cost::SacrificeSelf],
            effects: vec![Effect::AddMana {
                player: PlayerRef::You,
                mana: ManaProduction::any_combination(
                    Value::Fixed(Qty::ONE),
                    ManaColor::FIVE.to_vec(),
                ),
            }],
            is_mana_ability: true,
            restrictions: Vec::new(),
            keyword: None,
        });
    }
    if named("Food") {
        return Some(mtg_ir::Ability::Activated {
            costs: vec![
                Cost::Mana(ManaCost {
                    generic: 2,
                    ..ManaCost::default()
                }),
                Cost::Tap,
                Cost::SacrificeSelf,
            ],
            effects: vec![Effect::GainLife {
                amount: Value::Fixed(Qty::Small(3)),
                player: PlayerRef::You,
            }],
            is_mana_ability: false,
            restrictions: Vec::new(),
            keyword: None,
        });
    }
    if named("Clue") {
        return Some(mtg_ir::Ability::Activated {
            costs: vec![
                Cost::Mana(ManaCost {
                    generic: 2,
                    ..ManaCost::default()
                }),
                Cost::SacrificeSelf,
            ],
            effects: vec![Effect::Draw {
                count: Value::Fixed(Qty::ONE),
                player: PlayerRef::You,
            }],
            is_mana_ability: false,
            restrictions: Vec::new(),
            keyword: None,
        });
    }
    if named("Shard") {
        return Some(mtg_ir::Ability::Activated {
            costs: vec![
                Cost::Mana(ManaCost {
                    generic: 2,
                    ..ManaCost::default()
                }),
                Cost::SacrificeSelf,
            ],
            effects: vec![
                Effect::Scry {
                    count: Value::Fixed(Qty::ONE),
                    player: PlayerRef::You,
                },
                Effect::Draw {
                    count: Value::Fixed(Qty::ONE),
                    player: PlayerRef::You,
                },
            ],
            is_mana_ability: false,
            restrictions: Vec::new(),
            keyword: None,
        });
    }
    if named("Lander") {
        return Some(mtg_ir::Ability::Activated {
            costs: vec![
                Cost::Mana(ManaCost {
                    generic: 2,
                    ..ManaCost::default()
                }),
                Cost::Tap,
                Cost::SacrificeSelf,
            ],
            effects: vec![Effect::SearchLibrary {
                searcher: PlayerRef::You,
                library_owner: PlayerRef::You,
                filter: Some(mtg_ir::Filter::And(vec![
                    mtg_ir::Filter::HasSupertype(mtg_ir::card_type::SuperType::Basic),
                    mtg_ir::Filter::HasType(mtg_ir::card_type::CardType::Land),
                ])),
                count: Value::Fixed(Qty::ONE),
                up_to: false,
                reveal: false,
                dest: mtg_ir::effect::LibraryCardDest::Battlefield,
                tapped: true,
                shuffle: true,
                shuffle_before_put: false,
                also_graveyard: false,
                may: false,
                undefined_quality: false,
                outside_game: false,
            }],
            is_mana_ability: false,
            restrictions: Vec::new(),
            keyword: None,
        });
    }
    None
}

impl Game {
    pub(crate) fn apply_pay_ward(&mut self, pay: bool) -> Result<(), DecisionError> {
        let Some(DecisionRequest::PayWard {
            seat,
            spell,
            ward_source,
            cost,
            ..
        }) = self.pending_request.clone()
        else {
            return Err(DecisionError::InvalidDecision(
                "Not paying a ward cost".to_string(),
            ));
        };
        if pay {
            self.pay_ward_cost(seat, &cost, ward_source)?;
        } else {
            self.counter_stack_object(spell, &Qty::ONE);
        }
        self.decision_log.push(Decision::PayWard { pay });
        self.pending_request = None;
        self.priority_player = Some(self.active_player);
        self.consecutive_passes = 0;
        if pay
            && let Some(cost) = crate::keyword_costs::resolution_cost(&cost)
            && let Some(res) = self.pending_resolution.take()
        {
            return self.settle_resolution_keyword_cost(
                res,
                PendingKeywordCost {
                    seat,
                    cost: cost.clone(),
                    answers: Default::default(),
                    then: PendingUnless {
                        effects: Vec::new(),
                        if_paid: true,
                        otherwise: Vec::new(),
                        activity_branches: Vec::new(),
                    },
                },
            );
        }
        if self.pending_resolution.is_some() {
            self.continue_resolution();
            self.release_pins();
        }
        Ok(())
    }

    pub(crate) fn apply_pay_unless(&mut self, pay: bool) -> Result<(), DecisionError> {
        let Some(DecisionRequest::PayUnless {
            seat, source, cost, ..
        }) = self.pending_request.clone()
        else {
            return Err(DecisionError::InvalidDecision(
                "Not paying an unless cost".to_string(),
            ));
        };
        if pay {
            self.pay_ward_cost(seat, &cost, source)?;
        }
        self.decision_log.push(Decision::PayUnless { pay });
        self.pending_request = None;
        if let Some(mut res) = self.pending_resolution.take() {
            match res.context.pending.take() {
                Some(PendingResolutionChoice::Repeat { cost: again, times }) => {
                    let times = times + u32::from(pay);
                    if pay && self.can_pay_without_choices(seat, &again) {
                        res.context.pending = Some(PendingResolutionChoice::Repeat {
                            cost: again.clone(),
                            times,
                        });
                        let asker = self.stack_group_asker(res.context.source);
                        self.pending_request = Some(DecisionRequest::PayUnless {
                            seat,
                            source: res.context.source_permanent(),
                            cost: again,
                            if_paid: true,
                            or_sacrifice_source: false,
                            source_name: asker.source_name,
                            text: asker.text,
                        });
                        self.pending_resolution = Some(res);
                        return Ok(());
                    }
                    if times == 0 {
                        res.context.stop = true;
                    } else {
                        let mut trigger_context =
                            res.context.trigger_context.take().unwrap_or_default();
                        trigger_context.amount = Some(Qty::from(i64::from(times)));
                        res.context.trigger_context = Some(trigger_context);
                    }
                    self.pending_resolution = Some(res);
                    self.continue_resolution();
                    self.release_pins();
                    return Ok(());
                }
                Some(PendingResolutionChoice::Unless(then)) => {
                    if let Some(cost) = crate::keyword_costs::resolution_cost(&cost).filter(|_| pay)
                    {
                        return self.settle_resolution_keyword_cost(
                            res,
                            PendingKeywordCost {
                                seat,
                                cost: cost.clone(),
                                answers: Default::default(),
                                then,
                            },
                        );
                    }
                    self.finish_unless(res, then, pay);
                    return Ok(());
                }
                other => {
                    res.context.pending = other;
                }
            }
            self.pending_resolution = Some(res);
            self.continue_resolution();
            self.release_pins();
        }
        Ok(())
    }

    fn target_slots_of(&self, effects: &[Effect]) -> usize {
        effects
            .iter()
            .map(|effect| effect_target_slots(effect, self.players.len()))
            .sum()
    }

    pub(crate) fn finish_unless(
        &mut self,
        mut res: crate::game::PendingResolution,
        then: PendingUnless,
        paid: bool,
    ) {
        let track = res.context.activity_tracker.is_some();
        let label = if then.if_paid {
            "if_paid"
        } else {
            "unless_paid"
        };
        if paid == then.if_paid {
            let saved = track.then(|| {
                let prev =
                    std::mem::replace(&mut res.context.activity_branches, then.activity_branches);
                res.context.activity_branches.push(label.to_string());
                let full = crate::activity::join_branch(&res.context.activity_branches);
                self.record_tracker_branch_chance(
                    res.context.activity_tracker.as_deref_mut(),
                    &full,
                );
                prev
            });
            self.run_effects(&then.effects, res.controller, &mut res.context);
            if let Some(prev) = saved {
                res.context.activity_branches = prev;
            }
        } else {
            if track {
                let mut branches = then.activity_branches;
                branches.push(label.to_string());
                let full = crate::activity::join_branch(&branches);
                self.record_tracker_declined(res.context.activity_tracker.as_deref(), &full);
            }
            res.context
                .skip_targets(self.target_slots_of(&then.effects));
            self.run_effects(&then.otherwise, res.controller, &mut res.context);
        }
        self.pending_resolution = Some(res);
        self.continue_resolution();
        self.release_pins();
    }

    pub(crate) fn apply_choose_optional(
        &mut self,
        accept: bool,
    ) -> Result<crate::game::DecisionOutcome, DecisionError> {
        let Some(DecisionRequest::ChooseOptional { ability, .. }) = self.pending_request.clone()
        else {
            return Err(DecisionError::InvalidDecision(
                "Not expecting ChooseOptional".to_string(),
            ));
        };
        if accept && (self.pending_resolution_cast.is_some() || self.cast_copy_asked().is_some()) {
            self.keep_cast_checkpoint();
        }
        if let Some((seat, exiled_gid, without_paying)) = self.pending_resolution_cast.take() {
            self.pending_request = None;
            self.decision_log.push(Decision::ChooseOptional { accept });
            let outcome = if accept {
                self.pending_cast = Some(crate::game::PendingCast {
                    alternative_cost: if without_paying {
                        Some(mtg_ir::mana::ManaCost::default())
                    } else {
                        None
                    },
                    face_index: Some(0),
                    ..crate::game::PendingCast::new(seat, exiled_gid)
                });
                self.advance_cast(seat)?
            } else {
                if let Some(ref mut res) = self.pending_resolution
                    && let Some(ref mut tracker) = res.context.activity_tracker
                    && let Some(ref mut step) = tracker.pending_step
                {
                    step.declined = true;
                }
                self.continue_resolution();
                crate::game::DecisionOutcome::Handled
            };
            self.release_pins();
            return Ok(outcome);
        }
        if let Some(asked) = self.cast_copy_asked() {
            self.answer_cast_copy(asked, accept);
            return Ok(crate::game::DecisionOutcome::Handled);
        }
        if self.answer_tribute(accept) || self.answer_step_skip(accept) {
            return Ok(crate::game::DecisionOutcome::Handled);
        }
        if self.answer_reveal_turn_up(accept) || self.answer_keyword_optional(accept) {
            return Ok(crate::game::DecisionOutcome::Handled);
        }
        self.pending_optional = None;
        self.pending_request = None;
        self.decision_log.push(Decision::ChooseOptional { accept });
        if accept {
            self.resolve_top_object(MayAnswer::Accepted(ability));
        } else {
            if self.activity.is_some()
                && let Some(top) = self.stack.top()
                && let ObjectKind::Ability(ref ab) = top.state.kind
                && let Some(ref card_id) = ab.source_card_id
                && let Some(idx) = ab.ability_index
            {
                let state = ab.source_snapshot.as_ref().map(|s| &s.state);
                self.record_resolution_declined(
                    card_id,
                    state,
                    idx,
                    crate::activity::RecordedAbilityKind::Triggered,
                    "main",
                );
            }
            self.stack.pop_top_group();
        }
        self.release_pins();
        Ok(crate::game::DecisionOutcome::Handled)
    }

    fn answer_keyword_optional(&mut self, accept: bool) -> bool {
        let pending = self.pending_resolution.as_mut().and_then(|res| {
            match res.context.pending.as_ref()? {
                PendingResolutionChoice::LearnAskDiscard { .. }
                | PendingResolutionChoice::LearnAskLesson { .. }
                | PendingResolutionChoice::MayShuffle(_)
                | PendingResolutionChoice::Myriad(_) => res.context.pending.take(),
                _ => None,
            }
        });
        let Some(pending) = pending else {
            return false;
        };
        self.pending_request = None;
        self.decision_log.push(Decision::ChooseOptional { accept });
        match pending {
            PendingResolutionChoice::LearnAskDiscard { controller } => {
                self.answer_learn_ask_discard(controller, accept);
            }
            PendingResolutionChoice::LearnAskLesson { controller } => {
                self.answer_learn_ask_lesson(controller, accept);
            }
            PendingResolutionChoice::MayShuffle(seats) => self.answer_may_shuffle(seats, accept),
            PendingResolutionChoice::Myriad(offer) => self.answer_myriad(offer, accept),
            _ => {}
        }
        if self.pending_request.is_none() {
            self.resume_resolution_after_choice();
        }
        true
    }

    fn answer_reveal_turn_up(&mut self, accept: bool) -> bool {
        let gid = self
            .pending_resolution
            .as_mut()
            .and_then(|res| res.context.take_reveal_turn_up());
        let Some(gid) = gid else {
            return false;
        };
        self.pending_request = None;
        self.decision_log.push(Decision::ChooseOptional { accept });
        if accept {
            self.turn_face_up(gid, &Qty::ONE, false);
            if self.pending_request.is_some() {
                return true;
            }
        } else if let Some(ref mut res) = self.pending_resolution
            && let Some(ref mut tracker) = res.context.activity_tracker
            && let Some(ref mut step) = tracker.pending_step
        {
            step.declined = true;
        }
        self.continue_resolution();
        self.release_pins();
        true
    }

    pub(crate) fn events_this_turn(&self) -> impl Iterator<Item = &GameEvent> {
        let collected: &[GameEvent] = if self.turn_events.0 == self.turn_number {
            &self.turn_events.1
        } else {
            &[]
        };
        collected.iter().chain(&self.game_events)
    }

    pub(crate) fn creatures_attacked_this_turn(&self, seat: usize) -> Qty {
        let mut total = Qty::ZERO;
        for ev in self.events_this_turn() {
            if let GameEventKind::Attacks { attacker, .. } = &ev.kind {
                let owner_or_ctrl = self
                    .battlefield
                    .find(*attacker)
                    .map(|g| self.effective_controller(g))
                    .or_else(|| self.lki.get(*attacker).map(|s| s.state.controller.0))
                    .unwrap_or(self.active_player);
                if owner_or_ctrl == seat {
                    total += &ev.qty;
                }
            }
        }
        total
    }

    pub(crate) fn discard_apnap(&mut self, seats: Vec<usize>, wanted: usize) {
        let mut pending = PendingApnapDiscard {
            remaining_seats: seats,
            wanted,
            chosen: Vec::new(),
        };
        self.advance_apnap_discard(&mut pending);
        if pending.remaining_seats.is_empty() && self.pending_request.is_none() {
            self.finish_apnap_discard(pending.chosen);
        } else {
            self.pending_apnap_discard = Some(pending);
        }
    }

    fn advance_apnap_discard(&mut self, pending: &mut PendingApnapDiscard) {
        while let Some(&seat) = pending.remaining_seats.first() {
            let in_hand = self.players[seat]
                .hand
                .total_count()
                .to_usize()
                .unwrap_or(usize::MAX);
            if pending.wanted == 0 || in_hand == 0 {
                pending.remaining_seats.remove(0);
                continue;
            }
            let groups: Vec<(GroupId, Qty)> = self.players[seat]
                .hand
                .groups
                .iter()
                .map(|g| (g.id, g.qty.clone()))
                .collect();
            if in_hand <= pending.wanted {
                pending.remaining_seats.remove(0);
                pending.chosen.push((seat, groups));
            } else {
                self.pending_request = Some(DecisionRequest::DiscardToHandSize {
                    seat,
                    count: pending.wanted,
                    cards: groups.into_iter().map(|(gid, _)| gid).collect(),
                });
                return;
            }
        }
    }

    fn finish_apnap_discard(&mut self, chosen: Vec<(usize, Vec<(GroupId, Qty)>)>) {
        for (seat, cards) in chosen {
            self.discard_by_effect(seat, &cards);
        }
    }

    pub(crate) fn apply_resolution_discard(
        &mut self,
        card_ids: Vec<GroupId>,
    ) -> Result<(), DecisionError> {
        let Some(DecisionRequest::DiscardToHandSize { seat, count, cards }) =
            self.pending_request.clone()
        else {
            return Err(DecisionError::InvalidDecision(
                "Not expecting a discard choice".to_string(),
            ));
        };
        self.validate_hand_picks(seat, &card_ids, &cards, count)?;
        let Some(mut pending) = self.pending_apnap_discard.take() else {
            return Err(DecisionError::InvalidDecision(
                "No pending multi-player discard".to_string(),
            ));
        };
        if pending.remaining_seats.first().copied() == Some(seat) {
            pending.remaining_seats.remove(0);
        }
        let mut chosen: Vec<(GroupId, Qty)> = Vec::new();
        for gid in &card_ids {
            match chosen.iter_mut().find(|(id, _)| id == gid) {
                Some((_, qty)) => *qty += &Qty::ONE,
                None => chosen.push((*gid, Qty::ONE)),
            }
        }
        pending.chosen.push((seat, chosen));
        self.decision_log.push(Decision::Discard { card_ids });
        self.pending_request = None;
        self.advance_apnap_discard(&mut pending);
        if pending.remaining_seats.is_empty() && self.pending_request.is_none() {
            self.finish_apnap_discard(pending.chosen);
            if self.pending_request.is_none() {
                self.continue_resolution();
                self.release_pins();
            }
        } else {
            self.pending_apnap_discard = Some(pending);
        }
        Ok(())
    }
}

fn printed_abilities(game: &Game, group: &crate::object::Group) -> Vec<mtg_ir::Ability> {
    match game.get_card_def(&group.state.kind) {
        Some(_) => crate::continuous::ComputedCharacteristics::from_base(
            &group.state,
            game.catalog.as_ref(),
        )
        .clone_abilities(),
        None => game.compute_characteristics(group).clone_abilities(),
    }
}

fn collect_text_subtypes(abilities: &[mtg_ir::Ability], out: &mut Vec<String>) {
    fn walk(value: &serde_json::Value, out: &mut Vec<String>) {
        match value {
            serde_json::Value::Object(map) => {
                for (key, inner) in map {
                    if key == "subtypes"
                        && let serde_json::Value::Array(items) = inner
                    {
                        for item in items {
                            if let serde_json::Value::String(word) = item
                                && !out.contains(word)
                            {
                                out.push(word.clone());
                            }
                        }
                    } else {
                        walk(inner, out);
                    }
                }
            }
            serde_json::Value::Array(items) => items.iter().for_each(|i| walk(i, out)),
            _ => {}
        }
    }
    if let Ok(value) = serde_json::to_value(abilities) {
        walk(&value, out);
    }
}
