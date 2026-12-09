use crate::continuous::ContinuousEffectRecord;
use crate::decision::DecisionRequest;
use crate::decision::{Decision, DecisionError};
use crate::events::{GameEvent, GameEventKind};
use crate::game::{Game, LogEvent, PendingResolution};
use crate::object::{Group, GroupId, ObjectKind, ObjectState, PlayerId, TargetChoice};
use crate::qty::Qty;
use crate::zone::{ObjectSnapshot, ZoneId};
use mtg_ir::Filter;
use mtg_ir::card_type::CardType;
use mtg_ir::continuous::{ContinuousModification, EffectDuration};
use mtg_ir::effect::{Affected, Effect};
use mtg_ir::mana_production::ManaProduction;
use mtg_ir::obj_ref::{CounterKind, ObjProperty, ObjRef, PlayerRef, Value};
use serde::{Deserialize, Serialize};

/// Queued multi-player discard during spell/ability resolution (rule 608.2e).
/// Choices are collected in APNAP order before any cards leave hands simultaneously.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PendingApnapDiscard {
    pub remaining_seats: Vec<usize>,
    pub wanted: usize,
    pub chosen: Vec<(usize, Vec<(GroupId, Qty)>)>,
}

/// An object or group acted upon in a resolution step.
#[derive(Clone, Debug)]
pub struct StepResultItem {
    pub group_id: GroupId,
    pub qty: Qty,
    pub snapshot: ObjectSnapshot,
}

/// The result produced by a single step of an ability.
#[derive(Clone, Debug, Default)]
pub struct StepResult {
    pub objects: Vec<StepResultItem>,
    pub players: Vec<usize>,
}

/// Execution context for resolving a spell or ability.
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
    /// The pile of identical permanents that the resolving abilities act on, one for each
    /// permanent or several for each, when they all resolve in one step.
    pub whole_pile: Option<(GroupId, Qty)>,
    /// How many of `targets` earlier effects of the ability have used. Each effect that names
    /// a target owns the next targets in the list (rule 115.1).
    pub target_cursor: usize,
    /// Where the targets of the current mode start: a mode refers to its own targets as the
    /// first, second and so on (rule 700.2).
    pub target_base: usize,
    /// The targets the effect being carried out chose.
    pub current_targets: Vec<TargetChoice>,
    /// The effect that happens unless the controller pays, while they are asked.
    pub pending_unless: Option<Effect>,
    /// The cost of an effect that may be paid any number of times, and how many times it was
    /// paid so far, while the controller is asked (rule 603.12a).
    pub pending_repeat: Option<(Vec<mtg_ir::cost::Cost>, u32)>,
    /// Set when the rest of the effects of the ability do not happen.
    pub stop: bool,
    /// The piles of an effect that waits for its players to separate and pick (rule 700.3).
    pub pending_piles: Option<crate::piles::PileState>,
    /// The parties of an effect that waits for the players to choose them (rule 700.8d).
    pub pending_party: Option<crate::party::PartyState>,
    /// The coin flip waiting for its player to call heads or tails (rule 705.2).
    pub pending_coin_flip: Option<crate::coin::PendingCoinFlip>,
    /// The die roll waiting for modifiers or ignore choices (rule 706).
    pub pending_die_roll: Option<crate::die::PendingDieRoll>,
    /// The result of the most recent die roll in this resolution (rule 706.4).
    pub last_die_result: Option<i64>,
    /// The damage in excess of lethal that the last damage effect dealt (rule 120.4a).
    pub excess_damage: Qty,
    /// The sticker that a sticker choice of this ability put on a permanent last.
    pub last_sticker: Option<mtg_ir::sticker::StickerDef>,
    /// Whether the pending effect happens only when the controller pays (rule 118.12).
    pub unless_if_paid: bool,
    /// For each of `targets`, whether it was an illegal target when the spell or ability began
    /// to resolve. Such a target is not affected and gives no information (rule 608.2b).
    pub illegal_targets: Vec<bool>,
    /// How the divided amount of the spell was split among its targets (rule 601.2d).
    pub division: Vec<u32>,
    /// A prevention shield that waits for its controller to choose the source of damage it
    /// applies to (rule 609.7a).
    pub pending_shield: Option<PendingShield>,
    /// The copies of cards the controller may still cast during this resolution, in order
    /// (rule 707.12a).
    pub cast_copy_queue: Vec<GroupId>,
    /// The copy the controller is being asked about, if any.
    pub cast_copy_asked: Option<GroupId>,
    /// Set while a copy is being cast: whether its mana cost is skipped (rule 707.12).
    pub cast_copy_in_progress: Option<bool>,
    /// Whether the copies in the queue are cast without paying their mana costs.
    pub cast_copy_free: bool,
    pub cast_copy_transformed: bool,
    /// The Room whose half an unlock or lock effect waits for its controller to choose, and
    /// whether the effect unlocks (rules 709.5f and 709.5g).
    pub pending_door: Option<(GroupId, bool)>,
    /// The pile choice in progress picks the card to manifest (manifest dread).
    pub manifest_dread: bool,
    /// Choices of several players that wait their turn (rule 101.4).
    pub queued_choices: Vec<crate::queued_choices::QueuedChoice>,
    /// The object that granted this ability, when the ability names it (rule 201.5a).
    pub granter: Option<crate::granter::Granter>,
    /// The copy effect that gave this ability when it came from a copy (rule 707.7).
    pub copy_link: Option<u64>,
    /// Face-down exile piles waiting for `ChoosePile` during `PutExiledToGraveyard` (rule 406.4).
    pub pending_exile_piles: Vec<Vec<GroupId>>,
    /// Face-down permanent revealed by `RevealFaceDown` awaiting an optional turn-face-up answer.
    pub pending_reveal_turn_up: Option<GroupId>,
}

/// A prevention shield that is made once its source of damage is chosen (rule 609.7a).
#[derive(Clone, Debug)]
pub struct PendingShield {
    pub source_filter: Option<Filter>,
    pub target: mtg_ir::trigger::DamageTargetFilter,
    /// How much damage it prevents, or `None` for all of the next damage.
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
            current_targets: Vec::new(),
            pending_unless: None,
            pending_repeat: None,
            stop: false,
            pending_piles: None,
            pending_party: None,
            pending_coin_flip: None,
            pending_die_roll: None,
            last_die_result: None,
            excess_damage: Qty::ZERO,
            last_sticker: None,
            unless_if_paid: false,
            illegal_targets: Vec::new(),
            division: Vec::new(),
            pending_shield: None,
            cast_copy_queue: Vec::new(),
            cast_copy_asked: None,
            cast_copy_in_progress: None,
            cast_copy_transformed: false,
            cast_copy_free: false,
            pending_door: None,
            manifest_dread: false,
            queued_choices: Vec::new(),
            granter: None,
            copy_link: None,
            pending_exile_piles: Vec::new(),
            pending_reveal_turn_up: None,
        }
    }

    /// Whether the target at this position of `targets` was illegal when resolution began.
    pub fn is_illegal_target(&self, position: usize) -> bool {
        self.illegal_targets.get(position).copied().unwrap_or(false)
    }

    /// The `i`-th target of the current mode, or of the whole ability when it has no modes. A
    /// target that was illegal when resolution began gives nothing (rule 608.2b).
    pub fn target_at(&self, i: usize) -> Option<&TargetChoice> {
        let position = self.target_base + i;
        if self.is_illegal_target(position) {
            return None;
        }
        self.targets.get(position)
    }

    /// The permanent that is the source of the ability, for "itself" and "another" in filters.
    /// An ability on the stack has its own group id, so the permanent comes from the snapshot.
    pub fn source_permanent(&self) -> GroupId {
        self.source_snapshot
            .as_ref()
            .map(|s| s.old_group_id)
            .unwrap_or(self.source)
    }

    /// Evaluates the total count of objects referenced by an `ObjRef`.
    pub fn eval_count(&self, obj_ref: &ObjRef) -> Qty {
        match obj_ref {
            ObjRef::Target(_) => Qty::ONE,
            ObjRef::Source | ObjRef::Granter => Qty::ONE,
            ObjRef::Triggering => self
                .trigger_context
                .as_ref()
                .and_then(|tc| tc.amount.clone())
                .unwrap_or(Qty::ONE),
            ObjRef::Result(step) => {
                if let Some(res) = self.steps.get(*step) {
                    res.objects
                        .iter()
                        .fold(Qty::ZERO, |acc, item| acc + &item.qty)
                } else {
                    Qty::ZERO
                }
            }
        }
    }

    /// Evaluates a dynamic value using the resolution context.
    pub fn eval_value<F>(&self, val: &Value, prop_lookup: &F, count_matching: usize) -> Qty
    where
        F: Fn(&ObjRef, ObjProperty) -> i64,
    {
        match val {
            Value::Fixed(q) => q.clone(),
            Value::X => self.x_value.clone().unwrap_or(Qty::ZERO),
            Value::EventAmount => self
                .trigger_context
                .as_ref()
                .and_then(|tc| tc.amount.clone())
                .unwrap_or(Qty::ZERO),
            Value::Count(obj_ref) => self.eval_count(obj_ref),
            Value::CountMatching(_) => Qty::from(count_matching),
            // The engine stream evaluates these two.
            Value::OtherSpellsCastThisTurn
            | Value::CreaturesAttackedThisTurn
            | Value::GreatestPower(_)
            | Value::ChosenAmount
            | Value::PlayerStat { .. }
            | Value::CardsDrawnThisTurn(_)
            | Value::DieResult
            | Value::StoredDieSum
            | Value::CommanderProperty { .. }
            | Value::CommanderColorIdentityCount(_)
            | Value::CardsInHand
            | Value::StickerStat(_)
            | Value::ColorPairs(_)
            | Value::LinkedExiled(_) => Qty::ZERO,
            Value::ExcessDamage => self.excess_damage.clone(),
            Value::Property { of, prop } => {
                let v = prop_lookup(of, prop.clone());
                Qty::from(v)
            }
            Value::Sum(a, b) => {
                let va = self.eval_value(a, prop_lookup, count_matching);
                let vb = self.eval_value(b, prop_lookup, count_matching);
                &va + &vb
            }
            Value::Product(a, b) => {
                let va = self.eval_value(a, prop_lookup, count_matching);
                let vb = self.eval_value(b, prop_lookup, count_matching);
                &va * &vb
            }
            Value::Difference(a, b) => {
                let va = self.eval_value(a, prop_lookup, count_matching);
                let vb = self.eval_value(b, prop_lookup, count_matching);
                &va - &vb
            }
        }
    }

    /// Resolves a `PlayerRef` to the target player seat indices.
    pub fn eval_player<F, G>(
        &self,
        pref: &PlayerRef,
        controller: usize,
        controller_lookup: &F,
        owner_lookup: &G,
    ) -> Vec<usize>
    where
        F: Fn(&ObjRef) -> Vec<usize>,
        G: Fn(&ObjRef) -> Vec<usize>,
    {
        match pref {
            PlayerRef::You => vec![controller],
            PlayerRef::Target(_) => self
                .current_targets
                .iter()
                .filter_map(|t| match t {
                    TargetChoice::Player(p) => Some(p.0),
                    TargetChoice::Object(_) => None,
                })
                .collect(),
            PlayerRef::TriggeringPlayer => {
                if let Some(ref tc) = self.trigger_context
                    && let Some(p) = tc.triggering_player
                {
                    vec![p]
                } else {
                    vec![]
                }
            }
            PlayerRef::Controller(obj_ref) => controller_lookup(obj_ref),
            PlayerRef::Owner(obj_ref) => owner_lookup(obj_ref),
            PlayerRef::Each(_) => vec![], // Resolved by game loop over players
            PlayerRef::DefendingPlayer(_) => vec![], // Resolved by the game, which knows combat
        }
    }
}

impl Game {
    pub fn resolve_top_of_stack(&mut self) {
        let whole_pile = self.prepare_top_of_stack();
        // The object stays on the stack while it resolves, so it shows there while its
        // controller makes a choice it asks for (rule 608.2).
        let Some(spell_group) = self.stack.runs.first().cloned() else {
            return;
        };
        self.stack_just_resolved = true;
        // Whatever this resolution asks for, the active player receives priority after it
        // (rule 117.3b).
        self.priority_player = Some(self.active_player);

        // Ability on the stack resolution (rules 113.7, 608.2)
        if let ObjectKind::Ability(ref ab) = spell_group.state.kind {
            let targets = spell_group.state.targets.clone();

            // A spell or ability whose targets are all illegal does not resolve; otherwise it
            // does what it can for the legal ones (rule 608.2b).
            let illegal_targets = self.illegal_target_flags(&spell_group);
            if !targets.is_empty() && illegal_targets.iter().all(|illegal| *illegal) {
                self.stack.pop_top_group();
                return;
            }

            let controller = spell_group.state.controller.0;

            // Check intervening "if" clause at resolution time (rule 603.4)
            if let Some(mtg_ir::Ability::Triggered(ref ta)) = ab.ability {
                if let Some(ref cond) = ta.intervening_if {
                    let ctx_ref = ab.trigger_context.as_ref().cloned().unwrap_or_default();
                    if !self.evaluate_condition_from(
                        cond,
                        controller,
                        Some(ab.source_group_id),
                        &ctx_ref,
                    ) {
                        // Fizzles: ceases to exist (rule 603.4)
                        self.stack.pop_top_group();
                        return;
                    }
                }
            }

            // A choice to draw cards that an ability stops cannot be taken (rules 121.2b, 121.3).
            if let Some(mtg_ir::Ability::Triggered(ref ta)) = ab.ability
                && ta.optional
                && self.draw_choice_blocked(controller, &ab.effects)
            {
                self.stack.pop_top_group();
                return;
            }

            // A "you may" ability asks its controller when it resolves (rule 603.5).
            if let Some(mtg_ir::Ability::Triggered(ref ta)) = ab.ability
                && ta.optional
                && self.optional_accepted.take() != Some(spell_group.id)
            {
                let asker = self.stack_object_asker(&spell_group.state);
                self.pending_optional = Some(spell_group.id);
                self.pending_request = Some(DecisionRequest::ChooseOptional {
                    skips_step: false,
                    seat: controller,
                    ability: spell_group.id,
                    source_name: asker.source_name,
                    text: asker.text,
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
            return;
        }

        let card_id = match &spell_group.state.kind {
            ObjectKind::Card(id) => id.clone(),
            _ => {
                self.stack.pop_top_group();
                return;
            }
        };
        let Some(def) = self.catalog.get(&card_id) else {
            self.stack.pop_top_group();
            return;
        };

        let face_name = self.logged_spell_name(
            &card_id,
            spell_group.state.cast_as_adventure,
            spell_group.state.face_down,
        );
        self.log_events.push(LogEvent::ResolveSpell {
            card_id: card_id.clone(),
            face_name,
        });

        // A mutating creature spell merges with its target; with an illegal target it resolves as
        // a creature spell (rules 702.140b and 702.140c).
        let mut spell_group = spell_group;
        if spell_group.state.mutating {
            if self.mutate_target_is_legal(&spell_group) {
                self.ask_mutate_side(&spell_group);
                return;
            }
            spell_group.state.mutating = false;
            spell_group.state.targets.clear();
        }

        // Permanent spells (and face-down creature spells, rule 708.2) enter the battlefield.
        let face = def.active_face(&spell_group.state).clone();
        if spell_group.state.face_down || face.is_permanent() {
            let controller = self.compute_characteristics(&spell_group).controller;
            let is_aura = !spell_group.state.face_down
                && (face.subtypes.iter().any(|s| s.eq_ignore_ascii_case("Aura"))
                    || face.enchant_filter.is_some());

            if is_aura {
                let target = spell_group.state.targets.first().cloned();
                let mut legal_target = None;
                if let Some(TargetChoice::Object(target_gid)) = target {
                    if let Some(target_group) = self.battlefield.find(target_gid) {
                        let ok = if let Some(ref filter) = face.enchant_filter {
                            self.matches_filter_static(target_group, filter, controller)
                        } else {
                            true
                        };
                        // The target must still be a legal target, as with hexproof gained
                        // after the Aura was cast (rule 608.2b).
                        let still_targetable = !self
                            .illegal_target_flags(&spell_group)
                            .first()
                            .copied()
                            .unwrap_or(false);
                        if ok && still_targetable {
                            legal_target = Some(target_gid);
                        }
                    }
                }
                if legal_target.is_none() {
                    // Rule 303.4c: Aura fizzles and goes to graveyard
                    self.stack.pop_top_group();
                    let owner = spell_group.state.owner.0;
                    let new_gid = self.gen_group_id();
                    let mut state = spell_group.state;
                    state.become_new_object();
                    self.note_graveyard_entry(owner, &state, &spell_group.qty);
                    self.players[owner].graveyard.push_top(Group::new(
                        new_gid,
                        spell_group.qty,
                        state,
                    ));
                    return;
                }
            }

            if self.cant_enter_battlefield(&spell_group, spell_group.state.controller.0) {
                // Rule 608.3e: permanent spell resolves, but cannot enter the battlefield.
                self.stack.pop_top_group();
                if !spell_group.state.is_copy {
                    let owner = spell_group.state.owner.0;
                    let new_gid = self.gen_group_id();
                    let mut state = spell_group.state;
                    state.become_new_object();
                    self.players[owner].graveyard.push_top(Group::new(
                        new_gid,
                        spell_group.qty,
                        state,
                    ));
                }
                return;
            }

            self.stack.pop_top_group();
            let mut state = spell_group.state;
            state.controller = PlayerId(controller);
            let aura_target = if is_aura {
                state.targets.first().and_then(|t| match t {
                    TargetChoice::Object(gid) => {
                        Some(self.pin(ZoneId::Battlefield, *gid).unwrap_or(*gid))
                    }
                    _ => None,
                })
            } else {
                None
            };
            state.targets.clear();
            state.summoning_sick = true;
            // A copy of a permanent spell becomes a token as it resolves (rule 707.10f).
            if state.is_copy
                && let Some(token) = self.token_from_spell_copy(&state)
            {
                state = token;
            }
            state.attached_to = aura_target;
            let is_saga = self.prepare_entering_state(&mut state, controller);
            let new_gid = self.gen_group_id();
            // A permanent that a shield watches stays apart from the permanents equal to it.
            let watched = self.shield_watches(spell_group.id);
            let actual_gid =
                self.battlefield
                    .insert(state, spell_group.qty.clone(), watched, new_gid);
            self.transfer_spell_effects_to_permanent(spell_group.id, actual_gid);
            self.follow_exile_link(spell_group.id, actual_gid);
            self.bump_characteristics_generation();
            self.apply_enters_battlefield_replacements(actual_gid, controller);
            self.push_room_entry_events(actual_gid);
            self.game_events.push(GameEvent {
                kind: GameEventKind::ZoneChange {
                    object: actual_gid,
                    from: ZoneId::Stack,
                    to: ZoneId::Battlefield,
                },
                qty: spell_group.qty,
            });
            if is_saga {
                self.push_first_saga_chapter(actual_gid);
            }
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
            return;
        }

        // Instant / Sorcery resolution
        let targets = spell_group.state.targets.clone();

        // A spell whose targets are all illegal does not resolve; otherwise it does what it can
        // for the legal ones (rule 608.2b).
        let illegal_targets = self.illegal_target_flags(&spell_group);
        if !targets.is_empty() && illegal_targets.iter().all(|illegal| *illegal) {
            self.stack.pop_top_group();
            // A copy ceases to exist (rule 707.10a); a flashback card goes to exile (rule 702.34a).
            if !spell_group.state.is_copy {
                let owner = spell_group.state.owner.0;
                let new_gid = self.gen_group_id();
                let mut state = spell_group.state;
                let flashback = state.cast_with_flashback;
                state.become_new_object();
                if flashback {
                    self.exile.insert(state, spell_group.qty, false, new_gid);
                } else {
                    self.players[owner].graveyard.push_top(Group::new(
                        new_gid,
                        spell_group.qty,
                        state,
                    ));
                }
            }
            return;
        }

        // Execute spell effects
        let controller = spell_group.state.controller.0;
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
            effs.extend(def.faces[1].spell_effects().into_iter().cloned());
            effs
        } else {
            def.active_face(&spell_group.state)
                .spell_effects()
                .into_iter()
                .cloned()
                .collect()
        };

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

    /// Carries out the effects a resolving spell has left, in order. An effect that asks its
    /// controller to choose, such as the colors of mana to add, stops the spell until the
    /// choice is made, so no later effect happens first (rule 608.2c). A spell that is done
    /// leaves the stack for its owner's graveyard.
    pub(crate) fn continue_resolution(&mut self) {
        let Some(mut res) = self.pending_resolution.take() else {
            return;
        };
        let effects: Vec<Effect> = if !res.effects.is_empty() {
            res.effects.clone()
        } else if let Some(def) = self.catalog.get(&res.card_id) {
            def.face.spell_effects().into_iter().cloned().collect()
        } else {
            return;
        };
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
                if self.pending_request != asked {
                    self.pending_resolution = Some(res);
                    return;
                }
                continue;
            }
            let Some(eff) = effects.get(res.next) else {
                break;
            };
            res.next += 1;
            self.execute_effect(eff, res.controller, &mut res.context);
            if res.context.stop {
                res.next = effects.len();
            }
            if self.pending_request != asked {
                self.pending_resolution = Some(res);
                return;
            }
        }

        // Spell finishes resolving and goes to graveyard (abilities cease to exist)
        let is_spell_card = !res.card_id.is_empty();
        if let Some(pos) = self.stack.runs.iter().position(|g| g.id == res.spell) {
            let spell_group = self.stack.runs.remove(pos);
            let removed_is_copy = spell_group.state.is_copy;
            let removed_is_ability = matches!(spell_group.state.kind, ObjectKind::Ability(_));
            if !removed_is_copy && !removed_is_ability {
                let owner = spell_group.state.owner.0;
                let new_gid = self.gen_group_id();
                let adventure = spell_group.state.cast_as_adventure;
                let mut state = spell_group.state;
                let flashback = state.cast_with_flashback;
                state.become_new_object();
                let omen =
                    adventure && self.get_card_def(&state.kind).is_some_and(|d| d.has_omen());
                if flashback {
                    self.exile.insert(state, spell_group.qty, false, new_gid);
                } else if omen {
                    // Rule 721.3d: an Omen is shuffled into its owner's library.
                    state.stickers.clear();
                    self.players[owner].library.push_top(Group::new(
                        new_gid,
                        spell_group.qty,
                        state,
                    ));
                    self.shuffle_library(owner);
                } else if adventure {
                    state.on_an_adventure = true;
                    self.exile.insert(state, spell_group.qty, false, new_gid);
                } else {
                    self.players[owner].graveyard.push_top(Group::new(
                        new_gid,
                        spell_group.qty,
                        state,
                    ));
                }
            }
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
            // Spell already left the stack during resolution (rule 608.2m, 608.2p).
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
        // An ability that moves its own granter finds it again where it went (rule 201.5a).
        let mark = self.granter_move_mark(context.granter);
        self.execute_effect_step(eff, controller, context);
        self.follow_granter(&mut context.granter, mark);
    }

    fn execute_effect_step(
        &mut self,
        eff: &Effect,
        controller: usize,
        context: &mut ResolutionContext,
    ) {
        let mut step_res = StepResult::default();

        // An effect that names a target owns the next targets in the list; wrapper effects
        // delegate slot consumption to their inner effect.
        if !matches!(eff, Effect::Modal(_) | Effect::UnlessPays { .. }) {
            let slots = effect_target_slots(eff, self.players.len());
            let start = context.target_cursor.min(context.targets.len());
            let end = (start + slots).min(context.targets.len());
            context.current_targets = (start..end)
                .filter(|position| !context.is_illegal_target(*position))
                .map(|position| context.targets[position])
                .collect();
            context.target_cursor += slots;
        }

        let snap = crate::invariants::EffectSnapshot::take(self, eff, controller, context);

        // Multi-player simultaneous discard in APNAP order (rule 608.2e).
        let handled_special = match eff {
            Effect::Discard { count, player } => {
                let seats = self.eval_context_player(player, controller, context);
                if seats.len() > 1 {
                    let total = &self.eval_context_value(count, context) * &context.batch_qty;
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
                // Resolving spell exiles itself from the stack mid-resolution (rule 608.2m).
                if let Some(pos) = self.stack.runs.iter().position(|g| g.id == context.source) {
                    let removed = self.stack.runs.remove(pos);
                    if !removed.state.is_copy {
                        let new_gid = self.gen_group_id();
                        let mut state = removed.state;
                        state.become_new_object();
                        self.exile.insert(state, removed.qty, false, new_gid);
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
                    let amt = &self.eval_context_value(amount, context) * &context.batch_qty;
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
                // Each legal target takes its own part; a target that became illegal takes
                // none and the others keep theirs (rules 601.2d, 608.2b).
                let slots = target.count.max(1) as usize;
                let start = context.target_cursor.saturating_sub(slots);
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
                // The only other source a text names is the granter of its ability (201.5a).
                let source = match source {
                    ObjRef::Granter => context.granter.map(|g| g.group),
                    _ => Some(context.source_permanent()),
                };
                let Some(source) = source else { return };
                let amt = &self.eval_context_value(amount, context) * &context.batch_qty;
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
                    // Only a card that was drawn is revealed and maybe discarded (rule 614.11b).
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
                        .get(&card_id)
                        .is_some_and(|def| def.face.is_land());
                    if is_land {
                        continue;
                    }
                    let found = self.players[p].hand.groups.iter().find_map(|g| {
                        matches!(&g.state.kind, ObjectKind::Card(id) if *id == card_id)
                            .then(|| g.id)
                    });
                    if let Some(gid) = found {
                        self.apply_and_execute_event(
                            crate::replacement::PendingEvent::ZoneChange {
                                object: gid,
                                from: ZoneId::Hand(p),
                                to: ZoneId::Graveyard(p),
                                qty: Qty::ONE,
                            },
                        );
                        self.game_events.push(GameEvent {
                            kind: GameEventKind::Discard {
                                player: p,
                                card: Some(gid),
                            },
                            qty: Qty::ONE,
                        });
                    }
                }
            }
            Effect::BecomeAura { .. } => {
                // Until the player ends the effect, the source is an Aura enchantment that has
                // lost its activated abilities that tap it (rule 116.2c).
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
                            filter: None,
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
                let amt = &self.eval_context_value(amount, context) * &context.batch_qty;
                let source = context.source_permanent();
                let deathtouch = self.source_has_deathtouch(source);
                context.excess_damage = Qty::ZERO;
                for (target, qty) in self.damage_recipients(target, controller, context) {
                    let excess = self.excess_over_lethal(&target, &amt, deathtouch);
                    context.excess_damage = &context.excess_damage + &excess;
                    // The controller is read before the damage can end the creature.
                    let owner_of_damage = match target {
                        TargetChoice::Object(gid) => self
                            .battlefield
                            .find(gid)
                            .map(|g| self.effective_controller(g)),
                        TargetChoice::Player(_) => None,
                    };
                    let main = &amt - &excess;
                    self.apply_and_execute_event(crate::replacement::PendingEvent::Damage {
                        source,
                        target,
                        amount: main,
                        is_combat: false,
                        qty: qty.clone(),
                    });
                    if let Some(seat) = owner_of_damage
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
                    let cnt = self
                        .eval_context_value(count, context)
                        .to_usize()
                        .unwrap_or(1);
                    let total_cnt = cnt * context.batch_qty.to_usize().unwrap_or(1);
                    let targets = self.eval_context_player(player, controller, context);
                    let targets = self.apnap_order(targets);
                    let several = targets.len() > 1;
                    for p in targets {
                        self.draw_cards(p, total_cnt);
                        // Each player's draw is its own action, so what a draw triggers is
                        // checked before the next player draws (rule 121.2c).
                        if several {
                            self.collect_triggers();
                        }
                    }
                }
            }
            Effect::GainLife { amount, player } => {
                if !self.has_undefined_commander_quality(amount, controller) {
                    let amt = self.eval_context_value(amount, context);
                    let total_amt = &amt * &context.batch_qty;
                    let targets = self.eval_context_player(player, controller, context);
                    // Gaining 0 life is no life gain event at all (rules 119.9, 119.10).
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
                // Only the object that granted the ability returns, never another card of its
                // name (rule 201.5a).
                if let Some(granter) = context.granter
                    && granter.zone.kind() == *from
                    && let Some(group) = self.granter_object(granter)
                {
                    let state = group.state.clone();
                    let destination = match to {
                        mtg_ir::zone::ZoneKind::Battlefield => ZoneId::Battlefield,
                        _ => ZoneId::Hand(state.owner.0),
                    };
                    // Only a permanent card can enter the battlefield (rule 110.4).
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
                        if destination == ZoneId::Battlefield {
                            self.entering_controller = Some(controller);
                        }
                        self.apply_and_execute_event(
                            crate::replacement::PendingEvent::ZoneChange {
                                object: granter.group,
                                from: granter.zone,
                                to: destination,
                                qty: Qty::ONE,
                            },
                        );
                        self.entering_controller = None;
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
                // A card that returns itself moves the source of the ability (rule 113.6m).
                let moved = if matches!(eff, Effect::ReturnSource { .. }) {
                    vec![TargetChoice::Object(context.source_permanent())]
                } else {
                    context.current_targets.clone()
                };
                for t in moved {
                    let TargetChoice::Object(gid) = t else {
                        continue;
                    };
                    let Some((owner, state)) = self
                        .players
                        .iter()
                        .enumerate()
                        .find_map(|(i, p)| p.graveyard.find(gid).map(|g| (i, g.state.clone())))
                    else {
                        continue;
                    };
                    // A card that cannot enter the battlefield as instructed stays where it
                    // is: an instant or sorcery face up, or a card that is not double-faced
                    // told to enter transformed (rules 712.11a and 712.11b).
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
                    // Where the card last was, for what refers to it afterwards (rule 608.2h).
                    self.lki
                        .record(gid, state.clone(), ZoneId::Graveyard(owner));
                    step_res.objects.push(StepResultItem {
                        group_id: gid,
                        qty: Qty::ONE,
                        snapshot: ObjectSnapshot {
                            old_group_id: gid,
                            state,
                            zone: ZoneId::Graveyard(owner),
                            types: None,
                        },
                    });
                    // The permanent enters under the control of the player the effect names, who
                    // is the controller of the spell or ability (rule 110.2a).
                    if destination == ZoneId::Battlefield {
                        self.entering_controller = Some(controller);
                    }
                    self.apply_and_execute_event(crate::replacement::PendingEvent::ZoneChange {
                        object: gid,
                        from: ZoneId::Graveyard(owner),
                        to: destination,
                        qty: Qty::ONE,
                    });
                    if transformed
                        && destination == ZoneId::Battlefield
                        && let Some((ZoneId::Battlefield, landed)) = self.lki.moved_to(gid)
                    {
                        self.modify_battlefield_state(landed, &Qty::ONE, |s| s.current_face = 1);
                    }
                    self.entering_controller = None;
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
                let ids: Vec<GroupId> = self.players[seat]
                    .graveyard
                    .runs
                    .iter()
                    .filter(|g| {
                        matches!(g.state.kind, ObjectKind::Card(_))
                            && self.state_matches_filter(&g.state, filter, seat)
                    })
                    .map(|g| g.id)
                    .collect();
                let destination = match to {
                    mtg_ir::zone::ZoneKind::Battlefield => ZoneId::Battlefield,
                    _ => ZoneId::Hand(seat),
                };
                // The cards enter at the same time: all of them leave the graveyard before any
                // replacement effect asks a question (rules 614.12b and 614.13a).
                self.enter_hold = destination == ZoneId::Battlefield;
                for gid in ids {
                    let Some((qty, state)) = self.players[seat]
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
                    self.apply_and_execute_event(crate::replacement::PendingEvent::ZoneChange {
                        object: gid,
                        from: ZoneId::Graveyard(seat),
                        to: destination,
                        qty,
                    });
                }
                self.enter_hold = false;
                self.resume_entering();
            }
            Effect::PutTopOntoBattlefield { player } => {
                for p in self.eval_context_player(player, controller, context) {
                    let Some(top) = self.players[p].library.runs.first().map(|g| g.id) else {
                        continue;
                    };
                    self.apply_and_execute_event(crate::replacement::PendingEvent::ZoneChange {
                        object: top,
                        from: ZoneId::Library(p),
                        to: ZoneId::Battlefield,
                        qty: Qty::ONE,
                    });
                }
            }
            Effect::LoseLife { amount, player } => {
                if !self.has_undefined_commander_quality(amount, controller) {
                    let amt = self.eval_context_value(amount, context);
                    let total_amt = &amt * &context.batch_qty;
                    let targets = self.eval_context_player(player, controller, context);
                    for p in targets {
                        self.lose_life(p, &total_amt, context.batch_qty.clone());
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
                let amt = &self.eval_context_value(count, context) * &context.batch_qty;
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
                    && let Some(target_run) = self.stack.find(tgid).cloned()
                    && !(matches!(eff, Effect::CopySpell { .. })
                        && self.stack_object_cant_be_copied(&target_run.state))
                {
                    let new_gid = self.gen_group_id();
                    let mut new_state = target_run.state.clone();
                    new_state.controller = PlayerId(controller);
                    new_state.is_copy = true;
                    new_state.commander = None;
                    self.stack
                        .push_top(Group::new(new_gid, target_run.qty.clone(), new_state));
                    self.bump_characteristics_generation();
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
                let cnt = &self.eval_context_value(count, context)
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
            }
            Effect::PayAnyNumberOfTimes { cost } => {
                if self.can_pay_ward_cost(controller, cost) {
                    context.pending_repeat = Some((cost.clone(), 0));
                    let asker = self.stack_group_asker(context.source);
                    self.pending_request = Some(DecisionRequest::PayUnless {
                        seat: controller,
                        source: context.source_permanent(),
                        cost: cost.clone(),
                        source_name: asker.source_name,
                        text: asker.text,
                    });
                } else {
                    context.stop = true;
                }
            }
            Effect::IfElse {
                condition,
                effects,
                otherwise,
            } => {
                let tc = context.trigger_context.clone().unwrap_or_default();
                let branch = if self.evaluate_condition_from(
                    condition,
                    controller,
                    Some(context.source),
                    &tc,
                ) {
                    effects
                } else {
                    otherwise
                };
                // Both branches refer to the target of the replaced effect.
                let after = context.target_cursor;
                let start = after.saturating_sub(effect_target_slots(eff, self.players.len()));
                for sub in branch {
                    context.target_cursor = start;
                    self.execute_effect(sub, controller, context);
                }
                context.target_cursor = after;
            }
            Effect::Conditional { condition, effects } => {
                let tc = context.trigger_context.clone().unwrap_or_default();
                if self.evaluate_condition_from(condition, controller, Some(context.source), &tc) {
                    for sub in effects {
                        self.execute_effect(sub, controller, context);
                    }
                }
            }
            Effect::RemoveCounters {
                target,
                counter,
                count,
            } => {
                let cnt = &self.eval_context_value(count, context) * &context.batch_qty;
                for (gid, qty, _) in self.get_affected_groups(target, controller, context) {
                    self.remove_counters_from(gid, &qty, *counter, &cnt);
                }
            }
            Effect::MoveAllCounters { from, to } => {
                let counters = self.counters_of_ref(from, context);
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
                let cnt = &self.eval_context_value(count, context) * &context.batch_qty;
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
                effect,
                if_paid,
            } => {
                let resolved = self.resolve_effect_costs(cost, context);
                if self.can_pay_ward_cost(controller, &resolved) {
                    context.pending_unless = Some((**effect).clone());
                    context.unless_if_paid = *if_paid;
                    let asker = self.stack_group_asker(context.source);
                    self.pending_request = Some(DecisionRequest::PayUnless {
                        seat: controller,
                        source: context.source_permanent(),
                        cost: resolved,
                        source_name: asker.source_name,
                        text: asker.text,
                    });
                } else if *if_paid {
                    // The player can't pay, so the clause that needs the payment is skipped.
                    context.target_cursor += effect_target_slots(effect, self.players.len());
                } else {
                    self.execute_effect(effect, controller, context);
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
                // Several abilities that resolve in one step all act on the same object.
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
                        filter: None,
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
                        filter: None,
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
                // Rule 611.2b: a "for as long as" duration that is over before the effect
                // would begin means the effect does nothing.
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
                // A grant that names its source is tied to that one object (rule 201.5a).
                let granter = self.granter_of_source(context.source_permanent());
                let source_gid = self
                    .bind_granter(Some(granter), modifications)
                    .map_or(context.source, |g| g.group);
                for m in modifications {
                    let eff_id = self.gen_effect_id();
                    let mod_to_apply = match m {
                        ContinuousModification::ChangeController(_) => {
                            ContinuousModification::ChangeController(controller)
                        }
                        other => other.clone(),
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
                        filter: None,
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
                                let total =
                                    &self.eval_context_value(amount, context) * &context.batch_qty;
                                self.players[p].mana_pool.add_limited(
                                    mana_color,
                                    &total,
                                    restriction,
                                );
                            }
                        }
                        ManaProduction::Circled => {
                            let options = self.circled_colors(context.source);
                            match options.as_slice() {
                                [] => {}
                                [only] => self.players[p].mana_pool.add_limited(
                                    *only,
                                    &Qty::ONE,
                                    restriction,
                                ),
                                _ => {
                                    self.color_choice_restriction = restriction.cloned();
                                    self.pending_request =
                                        Some(DecisionRequest::ChooseColorChoice {
                                            seat: p,
                                            options,
                                            amount: Qty::ONE,
                                            mode: mtg_ir::mana_production::ChoiceMode::Same,
                                        });
                                }
                            }
                        }
                        ManaProduction::CouldProduce { filter, any_type } => {
                            let options =
                                self.mana_types_could_produce(p, context.source, filter, *any_type);
                            match options.as_slice() {
                                [] => {}
                                [only] => self.players[p].mana_pool.add_limited(
                                    *only,
                                    &Qty::ONE,
                                    restriction,
                                ),
                                _ => {
                                    self.color_choice_restriction = restriction.cloned();
                                    self.pending_request =
                                        Some(DecisionRequest::ChooseColorChoice {
                                            seat: p,
                                            options,
                                            amount: Qty::ONE,
                                            mode: mtg_ir::mana_production::ChoiceMode::Same,
                                        });
                                }
                            }
                        }
                        ManaProduction::Flexible {
                            amount,
                            options,
                            mode,
                        } => {
                            let amt = self.eval_context_value(amount, context);
                            if amt > Qty::ZERO {
                                self.color_choice_restriction = restriction.cloned();
                                self.pending_request = Some(DecisionRequest::ChooseColorChoice {
                                    seat: p,
                                    options: options.clone(),
                                    amount: amt,
                                    mode: *mode,
                                });
                            }
                        }
                        ManaProduction::CommanderColorIdentity { amount, mode } => {
                            let options = self.commander_mana_options(p);
                            if !options.is_empty() {
                                let amt = self.eval_context_value(amount, context);
                                if amt > Qty::ZERO {
                                    self.color_choice_restriction = restriction.cloned();
                                    self.pending_request =
                                        Some(DecisionRequest::ChooseColorChoice {
                                            seat: p,
                                            options,
                                            amount: amt,
                                            mode: *mode,
                                        });
                                }
                            }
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
                    TargetChoice::Player(_) => None,
                });
                self.delayed_triggers.push(crate::triggers::DelayedTrigger {
                    object,
                    id,
                    source: context.source,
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
                let granter = self.bind_granter(Some(granter), ability);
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
                    filter: None,
                    condition: None,
                });
                for (gid, qty, _) in &affected {
                    let _ = self.modify_battlefield_state(*gid, qty, |state| {
                        state.applied_effects.push(eff_id);
                    });
                }
                for (gid, _qty, _state) in affected {
                    self.granted_triggers.push(crate::triggers::GrantedTrigger {
                        target: gid,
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
                self.pending_triggers.push(crate::triggers::PendingTrigger {
                    source_group_id,
                    source_card_id,
                    source_snapshot,
                    ability_index: 0,
                    ability: (**ability).clone(),
                    controller,
                    trigger_context: context.trigger_context.clone().unwrap_or_default(),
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
                let initial_shield = match &replacement.kind {
                    mtg_ir::replacement::ReplacementKind::Damage {
                        modification: mtg_ir::replacement::DamageModification::PreventNext(val),
                        ..
                    } => Some(self.eval_context_value(val, context)),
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
                // "Prevent the next N damage that would be dealt to each creature ...": every
                // creature that matches when this resolves gets a shield of its own (rule 615.11).
                if let mtg_ir::replacement::ReplacementKind::Damage {
                    target_filter: Some(mtg_ir::DamageTargetFilter::Creature(Some(filter))),
                    modification: mtg_ir::replacement::DamageModification::PreventNext(_),
                    ..
                } = &replacement.kind
                {
                    let creatures: Vec<GroupId> = self
                        .battlefield
                        .groups
                        .iter()
                        .filter(|g| {
                            let chars = self.compute_characteristics(g);
                            chars.card_types.contains(&mtg_ir::CardType::Creature)
                                && self.chars_match(&chars, g, filter, context.source, controller)
                        })
                        .map(|g| g.id)
                        .collect();
                    for creature in creatures {
                        let id = self.gen_replacement_id();
                        self.shield_targets.push((id, creature));
                        self.add_replacement_effect(crate::replacement::ReplacementEffectRecord {
                            id,
                            source: context.source,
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
                        source: context.source,
                        source_name: src_name,
                        controller,
                        effect: (**replacement).clone(),
                        duration: *duration,
                        remaining_shield: initial_shield,
                    });
                }
            }
            Effect::Modal(modes) => {
                let outer_base = context.target_base;
                for mode_idx in &context.chosen_modes.clone() {
                    if let Some(m) = modes.modes.get(*mode_idx) {
                        // A mode refers to its own targets from the first on.
                        context.target_base = context.target_cursor;
                        for sub_eff in &m.effects {
                            self.execute_effect(sub_eff, controller, context);
                        }
                    }
                }
                context.target_base = outer_base;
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
                let cnt = self
                    .eval_context_value(count, context)
                    .to_usize()
                    .unwrap_or(1);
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
                        // Rule 406.3: no player may look at a face-down exiled card unless an
                        // instruction lets them.
                        state.face_down = *face_down;
                        state.face_down_viewer = look.then_some(PlayerId(controller));
                        state.exile_pile = pile_id;
                        // Rule 406.6: the card is linked to the permanent that exiled it.
                        state.exiled_with = self.new_exile_link(context);
                        let actual = self.exile.insert(state, group.qty.clone(), false, new_gid);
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
                    && let Some(def) = self.catalog.get(cid)
                    && !def.face.is_land()
                {
                    let targets =
                        self.expand_target_slots(controller, def.face.targets_for_modes(&[]));
                    let has_targets = targets.iter().all(|spec| {
                        !self
                            .get_legal_target_choices(controller, &spec.filter)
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
                    context.pending_shield = Some(PendingShield {
                        source_filter: source_filter.clone(),
                        target: target.clone(),
                        amount,
                        source_name: asker.source_name.clone(),
                        creator: context.source,
                    });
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
                        // The creature types the text of the chosen objects uses.
                        for (gid, _, _) in self.get_affected_groups(target, controller, context) {
                            if let Some(g) = self.battlefield.find(gid) {
                                let chars = self.compute_characteristics(g);
                                for t in chars.subtypes.iter() {
                                    if !found.contains(t) {
                                        found.push(t.clone());
                                    }
                                }
                                collect_text_subtypes(&chars.abilities, &mut found);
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
                            filter: None,
                            condition: None,
                        });
                        // The objects it changes are fixed now (rule 611.2c).
                        for (gid, qty, _) in &groups {
                            let _ = self.modify_battlefield_state(*gid, qty, |state| {
                                state.applied_effects.push(id);
                            });
                        }
                        self.bump_characteristics_generation();
                    }
                    _ => {
                        // Ask for the word to replace, then for the word to put in its place.
                        // The answer is written into this effect, which then runs again.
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
                        let slots = effect_target_slots(eff, self.players.len());
                        context.target_cursor = context.target_cursor.saturating_sub(slots);
                        self.pending_request = Some(DecisionRequest::ChooseNamed {
                            seat: controller,
                            object: context.source,
                            options: (0..words.len())
                                .map(|index| mtg_ir::ChosenValue::Word { index })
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
                // Each of two objects gets the other's rules text (rule 612.5). The text of
                // an object is what is printed on it, not what other effects gave it.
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
                            filter: None,
                            condition: None,
                        });
                        let _ = self.modify_battlefield_state(*gid, qty, |state| {
                            state.applied_effects.push(id);
                        });
                    }
                    self.bump_characteristics_generation();
                }
            }
            Effect::NextSpellCostReduction { reduction } => {
                let id = self.gen_effect_id();
                let ts = self.gen_timestamp();
                self.continuous_effects.push(ContinuousEffectRecord {
                    id,
                    timestamp: ts,
                    source: context.source,
                    controller,
                    duration: EffectDuration::UntilEndOfTurn,
                    modification: ContinuousModification::CostReduction(reduction.clone()),
                    // A filter makes the change the controller's alone.
                    filter: Some(mtg_ir::filter::Filter::SelfRef),
                    condition: None,
                });
                self.next_spell_effects.push((controller, id));
            }
            Effect::PumpByValue {
                affected,
                power,
                toughness,
            } => {
                // The amounts are fixed now, on resolution, and stay as they are (rule 611.2d).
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
                // The fixed effect owns the same targets again.
                let slots = effect_target_slots(&fixed, self.players.len());
                context.target_cursor = context.target_cursor.saturating_sub(slots);
                self.execute_effect(&fixed, controller, context);
            }
            Effect::NoteAmount { value } => {
                let amount = self.eval_context_value(value, context);
                let noted = u32::try_from(amount.to_i64().unwrap_or(0).max(0)).unwrap_or(u32::MAX);
                let source = context.source_permanent();
                self.modify_battlefield_state(source, &Qty::ONE, |state| {
                    state.chosen = Some(mtg_ir::ChosenValue::Amount { amount: noted });
                });
            }
            Effect::ChooseColor => {
                let options = self.as_enters_choice_options(
                    &mtg_ir::replacement::AsEntersChoice::Color,
                    controller,
                );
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
                    roller,
                    dice,
                    *modifier,
                    *ignore_lowest,
                    results_table,
                    effects,
                    on_doubles,
                    *store_on_source,
                    0,
                    controller,
                    context,
                );
            }
            Effect::RerollStoredDice { any_number } => {
                self.begin_reroll_stored_dice(controller, *any_number, context);
            }
            _ => debug_assert!(handled, "an effect has no resolver"),
        }

        context.steps.push(step_res);
        if let Err(mismatch) =
            crate::invariants::verify_effect(self, eff, controller, context, &snap)
        {
            self.effect_mismatches.push(mismatch);
        }
    }

    /// Whether the player can pay a ward cost, made of mana and life (rule 702.21a).
    pub(crate) fn can_pay_ward_cost(&self, seat: usize, cost: &[mtg_ir::cost::Cost]) -> bool {
        let mut mana = mtg_ir::mana::ManaCost::default();
        let mut life = Qty::ZERO;
        for c in cost {
            match c {
                mtg_ir::cost::Cost::Mana(mc) => mana = mana.add(mc),
                mtg_ir::cost::Cost::PayLife(Value::Fixed(q)) => life += q,
                _ => return false,
            }
        }
        self.can_afford(seat, &mana) && self.players[seat].life >= life
    }

    /// Pays a ward cost.
    pub(crate) fn pay_ward_cost(
        &mut self,
        seat: usize,
        cost: &[mtg_ir::cost::Cost],
    ) -> Result<(), crate::decision::DecisionError> {
        if !self.can_pay_ward_cost(seat, cost) {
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

    /// Counters a spell or ability on the stack (rule 701.5a).
    pub(crate) fn counter_stack_object(&mut self, gid: GroupId) {
        let Some(pos) = self.stack.runs.iter().position(|r| r.id == gid) else {
            return;
        };
        if let ObjectKind::Ability(ref ab) = self.stack.runs[pos].state.kind
            && let Some(mtg_ir::Ability::Triggered(ref ta)) = ab.ability
            && ta.limit.is_some_and(|l| l.is_cant_be_countered())
        {
            return;
        }
        if self.stack_object_cant_be_countered(&self.stack.runs[pos].state) {
            return;
        }
        let object = self.stack.runs.remove(pos);
        if matches!(object.state.kind, ObjectKind::Ability(_)) {
            return;
        }
        // Abilities that watch for a countered spell trigger from this event (rule 603.10e).
        self.game_events.push(crate::events::GameEvent {
            kind: crate::events::GameEventKind::CounterSpell { spell: gid },
            qty: Qty::ONE,
        });
        if object.state.is_copy {
            return;
        }
        let owner = object.state.owner.0;
        let new_gid = self.gen_group_id();
        let mut state = object.state;
        self.reveal_if_face_down(&state);
        let flashback = state.cast_with_flashback;
        state.become_new_object();
        if flashback {
            // A countered flashback spell is exiled instead (rule 702.34a).
            self.exile.insert(state, object.qty, false, new_gid);
        } else {
            self.note_graveyard_entry(owner, &state, &object.qty);
            self.players[owner]
                .graveyard
                .push_top(Group::new(new_gid, object.qty, state));
        }
    }

    /// Puts the ward triggers of the permanents a new spell or ability targets on the stack,
    /// above it (rule 702.21a).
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
            for ability in &chars.abilities {
                if let mtg_ir::Ability::Ward(cost) = ability {
                    wards.push((gid, chars.controller, source_card_id.clone(), cost.clone()));
                }
            }
        }
        for (source, controller, source_card_id, cost) in wards {
            let ab = crate::object::AbilityOnStack {
                source_group_id: source,
                source_card_id,
                source_snapshot: None,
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
            };
            let mut state = ObjectState::new_ability(ab, PlayerId(controller));
            state.targets = vec![TargetChoice::Object(stack_object)];
            let gid = self.gen_group_id();
            self.stack.push_top(Group::new(gid, Qty::ONE, state));
        }
    }

    /// The target slots of a spell or ability on the stack, one for each target it has.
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
                .get(card_id)
                .map(|def| {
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
                .filter_map(|e| e.target_spec().cloned())
                .collect(),
            ObjectKind::Token(_) => Vec::new(),
        };
        self.expand_target_slots(state.controller.0, specs)
    }

    /// For each target of a spell or ability on the stack, whether it is illegal now: no longer
    /// where it was, or no longer something the spell or ability may target (rule 608.2b).
    pub(crate) fn illegal_target_flags(&self, object: &Group) -> Vec<bool> {
        let targets = &object.state.targets;
        let controller = object.state.controller.0;
        let source = match &object.state.kind {
            ObjectKind::Ability(ab) => ab.source_group_id,
            _ => object.id,
        };
        let slots = self.stack_object_target_slots(&object.state);
        targets
            .iter()
            .enumerate()
            .map(|(i, target)| {
                if slots.len() == targets.len() {
                    return !self
                        .get_legal_target_choices_from(controller, &slots[i].filter, Some(source))
                        .contains(target);
                }
                // The slots are not known, so only check that the target still exists.
                match *target {
                    TargetChoice::Object(gid) => {
                        !(self.battlefield.find(gid).is_some()
                            || (gid != object.id && self.stack.find(gid).is_some())
                            || self.players.iter().any(|p| p.graveyard.find(gid).is_some()))
                    }
                    TargetChoice::Player(p) => self.players[p.0].lost,
                }
            })
            .collect()
    }

    /// Lets the controller of a copy of a spell or ability on the stack choose new targets for
    /// it (rule 707.10c). Each target may be changed to a new legal target for it; a target
    /// that has no legal new choice stays unchanged. Nothing is asked when every slot has at
    /// most one legal choice (the original target).
    pub(crate) fn offer_new_targets(&mut self, copy: GroupId, controller: usize) {
        self.offer_retarget(copy, controller, false, mtg_ir::effect::RetargetLimit::All);
    }

    /// Like [`Self::offer_new_targets`]. With `must_change`, a target that has another legal
    /// choice may not stay as it is (rule 115.7a).
    pub(crate) fn offer_retarget(
        &mut self,
        copy: GroupId,
        controller: usize,
        must_change: bool,
        limit: mtg_ir::effect::RetargetLimit,
    ) {
        use mtg_ir::effect::RetargetLimit;
        // Only the "all or none" change keeps every changed target apart from the original;
        // one or any number of changes leave the choice of each target open (115.7b, 115.7c).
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
        let legal_choices: Vec<Vec<TargetChoice>> = slots
            .iter()
            .enumerate()
            .map(|(i, spec)| {
                let mut choices = self.get_legal_target_choices(controller, &spec.filter);
                // Rule 707.10c: a target that cannot be changed to another legal target
                // stays unchanged, so the original target is always a legal choice here.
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
        // When every slot has at most one legal choice there is nothing to ask. A target that
        // must change moves to the one other choice it has (rule 115.7a).
        if legal_choices.iter().all(|c| c.len() <= 1) {
            if must_change {
                let changed: Vec<TargetChoice> = legal_choices
                    .iter()
                    .zip(&original_targets)
                    .map(|(choices, orig)| choices.first().copied().unwrap_or(*orig))
                    .collect();
                if let Some(run) = self.stack.runs.iter_mut().find(|r| r.id == copy) {
                    run.state.targets = changed;
                }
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

    /// What a permanent gets as it enters, however it enters: a planeswalker its loyalty
    /// counters (rule 306.5b), a battle its defense counters and a protector (rules 310.4b,
    /// 310.11a), and a Saga its first lore counter (rule 715.3a). Returns whether it is a Saga,
    /// whose first chapter then triggers.
    pub(crate) fn prepare_entering_state(
        &self,
        state: &mut ObjectState,
        controller: usize,
    ) -> bool {
        let Some(def) = self.get_card_def(&state.kind) else {
            return false;
        };
        // A face-down permanent has none of the card's characteristics (rule 708.3).
        if state.face_down {
            return false;
        }
        // A Room enters with the half that was cast unlocked, and with neither when it was not
        // cast (rule 709.5d).
        if def.is_room() {
            state.unlocked = crate::object::ROOM_PERMANENT
                | if state.half_chosen && state.current_face < 2 {
                    1 << state.current_face
                } else {
                    0
                };
            state.half_chosen = false;
        }
        // "This creature enters prepared" (rule 723.3a).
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
        if let Some(loyalty) = face.loyalty {
            state
                .counters
                .insert(CounterKind::Loyalty, Qty::Small(loyalty as i64));
        }
        if let Some(defense) = face.defense {
            state
                .counters
                .insert(CounterKind::Defense, Qty::Small(defense as i64));
        }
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
        let is_saga = face.subtypes.iter().any(|s| s.eq_ignore_ascii_case("Saga"));
        if is_saga {
            state.counters.insert(CounterKind::Lore, Qty::ONE);
        }
        is_saga
    }

    /// Whether a card can be put onto the battlefield as told: with an instant or sorcery
    /// face up it cannot, and a card that is not double-faced cannot enter transformed
    /// (rules 712.11a and 712.11b).
    pub(crate) fn card_can_enter_battlefield(
        &self,
        state: &ObjectState,
        transformed: bool,
    ) -> bool {
        let ObjectKind::Card(card_id) = &state.kind else {
            return true;
        };
        let Some(def) = self.catalog.get(card_id) else {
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

    /// The first chapter of a Saga that just entered with its first lore counter (rule 715.2b).
    pub(crate) fn push_first_saga_chapter(&mut self, saga: GroupId) {
        // A Saga with read ahead starts on a chapter its controller chooses (rule 715.3b).
        if self.ask_read_ahead(saga) {
            return;
        }
        self.game_events.push(GameEvent {
            kind: GameEventKind::SagaChapter {
                saga,
                chapter: Some(1),
            },
            qty: Qty::ONE,
        });
    }

    /// The context for an ability of a permanent that resolves at once, such as a mana ability.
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

    /// The player who controls the spell or ability being resolved. An activated ability has
    /// no source snapshot, so its controller comes from the source permanent or the stack
    /// object instead of defaulting to the first seat.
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

    pub(crate) fn eval_context_value(&self, val: &Value, context: &ResolutionContext) -> Qty {
        let prop_lookup = |obj_ref: &ObjRef, prop: ObjProperty| -> i64 {
            match obj_ref {
                ObjRef::Target(i) => {
                    if let Some(TargetChoice::Object(gid)) = context.target_at(*i) {
                        if let Some(g) = self.battlefield.find(*gid) {
                            return self.get_object_property(&g.state, prop);
                        }
                        if let Some(g) = self.stack.find(*gid) {
                            return self.get_object_property(&g.state, prop);
                        }
                        if let Some(snap) = self.lki.get(*gid) {
                            return self.get_object_property(&snap.state, prop);
                        }
                    }
                    0
                }
                ObjRef::Result(step) => {
                    if let Some(res) = context.steps.get(*step) {
                        let mut sum = 0i64;
                        for item in &res.objects {
                            sum += self.get_object_property(&item.snapshot.state, prop.clone());
                        }
                        return sum;
                    }
                    0
                }
                ObjRef::Source => {
                    if let Some(ref snap) = context.source_snapshot {
                        return self.get_object_property(&snap.state, prop);
                    }
                    0
                }
                ObjRef::Triggering => {
                    if let Some(ref tc) = context.trigger_context
                        && let Some(ref snap) = tc.triggering_object
                    {
                        return self.get_object_property(&snap.state, prop);
                    }
                    0
                }
                ObjRef::Granter => context
                    .granter
                    .and_then(|g| self.granter_state(g))
                    .map_or(0, |state| self.get_object_property(&state, prop)),
            }
        };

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
            Value::StickerStat(stat) => self.sticker_stat(*stat, context),
            Value::ColorPairs(filter) => {
                let controller = self.context_controller(context);
                self.count_color_pairs(filter, controller, context.source_permanent())
            }
            Value::Fixed(_)
            | Value::X
            | Value::EventAmount
            | Value::Property { .. }
            | Value::Count(_) => context.eval_value(val, &prop_lookup, 0),
        }
    }

    /// The greatest number of cards one of the named players has drawn this turn.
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
            | PlayerRef::TriggeringPlayer => Vec::new(),
        };
        let most = seats
            .into_iter()
            .map(|s| self.players[s].cards_drawn_this_turn)
            .max()
            .unwrap_or(0);
        Qty::from(most)
    }

    /// Spells cast this turn by every player, minus the spell that is asking (rule 601.2i).
    pub(crate) fn other_spells_cast_this_turn(&self) -> Qty {
        let cast: usize = self.players.iter().map(|p| p.spells_cast_this_turn).sum();
        Qty::from(cast.saturating_sub(1))
    }

    /// Removes one shield counter from a permanent, which replaces damage to it or its
    /// destruction (rule 122.1c). Returns whether a counter was removed.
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

    /// The greatest power among the permanents matching a filter, or 0 when none match.
    pub(crate) fn greatest_power(&self, filter: &Filter, viewer: usize, source: GroupId) -> Qty {
        let best = self
            .battlefield
            .groups
            .iter()
            .filter(|g| self.matches_static_ability_filter(g, filter, source, viewer))
            .filter_map(|g| self.effective_power(g))
            .max()
            .unwrap_or(0);
        Qty::from(i64::from(best.max(0)))
    }

    /// Evaluates a value that depends only on the board, for a cost change: it has no targets
    /// or event to look at.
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
            Value::ExcessDamage | Value::StickerStat(_) => 0,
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

    /// Counts the permanents on the battlefield matching a filter, with counted groups
    /// contributing their whole quantity.
    pub(crate) fn count_matching(&self, filter: &Filter, viewer: usize, source: GroupId) -> Qty {
        let mut total = Qty::ZERO;
        for g in &self.battlefield.groups {
            if self.matches_static_ability_filter(g, filter, source, viewer) {
                total += &g.qty;
            }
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
                    .and_then(|d| d.seen_face(state).mana_cost.as_ref())
                    .map_or(0, |c| c.mana_value_with_x(x_val)) as i64
            }
            ObjProperty::CounterCount(counter) => state
                .counters
                .get(&counter)
                .and_then(|q| q.to_i64())
                .unwrap_or(0),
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
        let controller_lookup = |obj_ref: &ObjRef| -> Vec<usize> {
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
                ObjRef::Result(step) => {
                    if let Some(res) = context.steps.get(*step) {
                        let mut seats = Vec::new();
                        for item in &res.objects {
                            let s = item.snapshot.state.controller.0;
                            if !seats.contains(&s) {
                                seats.push(s);
                            }
                        }
                        return seats;
                    }
                    vec![]
                }
                ObjRef::Source => vec![controller],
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
        };

        let owner_lookup = |obj_ref: &ObjRef| -> Vec<usize> {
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
                ObjRef::Result(step) => {
                    if let Some(res) = context.steps.get(*step) {
                        let mut seats = Vec::new();
                        for item in &res.objects {
                            let s = item.snapshot.state.owner.0;
                            if !seats.contains(&s) {
                                seats.push(s);
                            }
                        }
                        return seats;
                    }
                    vec![]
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
                ObjRef::Granter => context
                    .granter
                    .and_then(|g| self.granter_state(g))
                    .map(|state| vec![state.owner.0])
                    .unwrap_or_default(),
            }
        };

        if let PlayerRef::DefendingPlayer(_) = pref {
            let named = self.defending_player_ref(pref, context);
            return if named.is_empty() {
                self.resolve_defending_player(context)
            } else {
                named
            };
        }

        if let PlayerRef::Each(filter) = pref {
            let n = self.players.len();
            return (0..n)
                .map(|offset| (self.active_player + offset) % n)
                .filter(|&seat| !self.players[seat].lost)
                .filter(|&seat| match filter {
                    Filter::Controller(mtg_ir::filter::TargetController::Opponent) => {
                        seat != controller
                    }
                    Filter::Controller(mtg_ir::filter::TargetController::You) => seat == controller,
                    _ => true,
                })
                .collect();
        }

        context.eval_player(pref, controller, &controller_lookup, &owner_lookup)
    }

    /// Resolves "defending player" for an attacking creature, trigger, or spell (rule 802.2a).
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

    /// Exiles the object a trigger is about after it left the battlefield, such as "exile it" in
    /// a dies trigger. It is the same card in its new zone as long as it is still there
    /// (rule 400.7, 603.10a). Returns whether the object was found off the battlefield.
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
        let held = match zone {
            ZoneId::Graveyard(s) => self.players[s].graveyard.find(gid).map(|g| g.qty.clone()),
            ZoneId::Hand(s) => self.players[s].hand.find(gid).map(|g| g.qty.clone()),
            ZoneId::Library(s) => self.players[s].library.find(gid).map(|g| g.qty.clone()),
            ZoneId::Exile => self.exile.find(gid).map(|g| g.qty.clone()),
            _ => None,
        };
        let Some(held) = held else {
            // The card moved again, so it is a new object this trigger cannot touch.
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
                object: gid,
                from: zone,
                to: ZoneId::Exile,
                qty,
            });
        }
        true
    }

    /// Puts the top cards of a player's library into their graveyard (rule 701.17).
    pub(crate) fn mill_cards(&mut self, seat: usize, count: usize) {
        if count == 0 || self.players[seat].lost {
            return;
        }
        let mut next_gid = self.next_group_id;
        let milled = self.players[seat].library.pop_top(count, || {
            let id = GroupId(next_gid);
            next_gid += 1;
            id
        });
        self.next_group_id = next_gid;
        for group in milled {
            let gid = self.gen_group_id();
            let qty = group.qty.clone();
            self.players[seat]
                .graveyard
                .push_top(Group::new(gid, qty.clone(), group.state));
            self.game_events.push(GameEvent {
                kind: GameEventKind::ZoneChange {
                    object: gid,
                    from: ZoneId::Library(seat),
                    to: ZoneId::Graveyard(seat),
                },
                qty,
            });
        }
    }

    /// The player discards `wanted` cards of their choice. A hand with no more cards than that is
    /// discarded whole; otherwise the player is asked, and the spell waits (rule 701.9).
    pub(crate) fn discard_from_hand(&mut self, seat: usize, wanted: usize) {
        let in_hand = self.players[seat]
            .hand
            .total_count()
            .to_usize()
            .unwrap_or(usize::MAX);
        if wanted == 0 || in_hand == 0 {
            return;
        }
        let groups: Vec<(GroupId, Qty)> = self.players[seat]
            .hand
            .groups
            .iter()
            .map(|g| (g.id, g.qty.clone()))
            .collect();
        if in_hand <= wanted {
            for (gid, qty) in groups {
                self.apply_and_execute_event(crate::replacement::PendingEvent::ZoneChange {
                    object: gid,
                    from: ZoneId::Hand(seat),
                    to: ZoneId::Graveyard(seat),
                    qty: qty.clone(),
                });
                self.game_events.push(GameEvent {
                    kind: GameEventKind::Discard {
                        player: seat,
                        card: Some(gid),
                    },
                    qty,
                });
            }
        } else {
            self.pending_request = Some(DecisionRequest::DiscardToHandSize {
                seat,
                count: wanted,
                cards: groups.into_iter().map(|(gid, _)| gid).collect(),
            });
        }
    }

    /// What damage hits: the chosen targets, the players an effect names, or every permanent that
    /// matches, each with how many identical objects take it.
    /// The part of `amount` damage to `target` that is more than lethal, taking into account
    /// damage already marked on a creature and the loyalty of a planeswalker (rule 120.4a).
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
            Affected::Filtered(_) | Affected::Ref(_) => self
                .get_affected_groups(target, controller, context)
                .into_iter()
                .map(|(gid, qty, _)| (TargetChoice::Object(gid), qty))
                .collect(),
        }
    }

    pub(crate) fn get_affected_groups(
        &self,
        affected: &Affected,
        controller: usize,
        context: &ResolutionContext,
    ) -> Vec<(GroupId, Qty, ObjectState)> {
        match affected {
            Affected::Target(_) => {
                // A target is one object, even when it sits in a counted pile of equal objects.
                // Targets that name one pile several times are that many objects of it, up to
                // what the pile still holds.
                let mut list: Vec<(GroupId, Qty, ObjectState)> = Vec::new();
                for t in &context.current_targets {
                    if let TargetChoice::Object(gid) = t {
                        if let Some(g) = self.battlefield.find(*gid) {
                            if let Some(entry) = list.iter_mut().find(|(id, _, _)| *id == g.id) {
                                if entry.1 < g.qty {
                                    entry.1 = &entry.1 + &Qty::ONE;
                                }
                            } else {
                                list.push((g.id, Qty::ONE, g.state.clone()));
                            }
                        } else if let Some(entry) = self.get_stack_target_group(*gid) {
                            list.push(entry);
                        }
                    }
                }
                list
            }
            Affected::Ref(obj_ref) => {
                // One object an earlier step named.
                let gid = match obj_ref {
                    mtg_ir::obj_ref::ObjRef::Target(i) => match context.target_at(*i) {
                        Some(TargetChoice::Object(gid)) => Some(*gid),
                        _ => None,
                    },
                    mtg_ir::obj_ref::ObjRef::Source => Some(
                        context
                            .source_snapshot
                            .as_ref()
                            .map(|s| s.old_group_id)
                            .unwrap_or(context.source),
                    ),
                    mtg_ir::obj_ref::ObjRef::Result(i) => context
                        .steps
                        .get(*i)
                        .and_then(|r| r.objects.first())
                        .map(|o| o.group_id),
                    mtg_ir::obj_ref::ObjRef::Triggering => context
                        .trigger_context
                        .as_ref()
                        .and_then(|tc| tc.triggering_object.as_ref())
                        .map(|snap| snap.old_group_id),
                    mtg_ir::obj_ref::ObjRef::Granter => self.granter_permanent(context.granter),
                };
                // An object that changed zones is a new object (rule 400.7); "it" follows a
                // card that a step of this ability put onto the battlefield.
                let gid = gid.map(|gid| {
                    if self.battlefield.find(gid).is_none()
                        && let Some((ZoneId::Battlefield, now)) = self.lki.moved_to(gid)
                    {
                        now
                    } else {
                        gid
                    }
                });
                gid.and_then(|gid| {
                    self.battlefield
                        .find(gid)
                        .map(|g| vec![(g.id, context.meant_objects(g.id), g.state.clone())])
                        .or_else(|| self.get_stack_target_group(gid).map(|e| vec![e]))
                })
                .unwrap_or_default()
            }
            // Players are not permanents.
            Affected::Players(_) => Vec::new(),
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

/// How many targets an effect asks for: one per slot (rule 115.1d), and a slot per opponent for
/// a target of each opponent (rule 115.1c).
pub(crate) fn effect_target_slots(eff: &Effect, players: usize) -> usize {
    let Some(spec) = eff.target_spec() else {
        return 0;
    };
    let count = spec.count.max(1) as usize;
    match spec.filter {
        mtg_ir::target::TargetFilter::PerOpponent(_) => count * players.saturating_sub(1),
        _ => count,
    }
}

/// The ability of a predefined artifact token named by its subtype (rules 111.10a to 111.10c).
pub(crate) fn predefined_artifact_token(subtypes: &[String]) -> Option<mtg_ir::Ability> {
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
        });
    }
    None
}

impl Game {
    pub(crate) fn apply_pay_ward(&mut self, pay: bool) -> Result<(), DecisionError> {
        let Some(DecisionRequest::PayWard {
            seat, spell, cost, ..
        }) = self.pending_request.clone()
        else {
            return Err(DecisionError::InvalidDecision(
                "Not paying a ward cost".to_string(),
            ));
        };
        if pay {
            self.pay_ward_cost(seat, &cost)?;
        } else {
            self.counter_stack_object(spell);
        }
        self.decision_log.push(Decision::PayWard { pay });
        self.pending_request = None;
        self.priority_player = Some(self.active_player);
        self.consecutive_passes = 0;
        if self.pending_resolution.is_some() {
            self.continue_resolution();
            self.release_pins();
        }
        Ok(())
    }

    pub(crate) fn apply_pay_unless(&mut self, pay: bool) -> Result<(), DecisionError> {
        let Some(DecisionRequest::PayUnless { seat, cost, .. }) = self.pending_request.clone()
        else {
            return Err(DecisionError::InvalidDecision(
                "Not paying an unless cost".to_string(),
            ));
        };
        if pay {
            self.pay_ward_cost(seat, &cost)?;
        }
        self.decision_log.push(Decision::PayUnless { pay });
        self.pending_request = None;
        if let Some(mut res) = self.pending_resolution.take() {
            // A cost that may be paid any number of times asks again after each payment, and
            // the effects that follow see how many times it was paid (rule 603.12a).
            if let Some((again, times)) = res.context.pending_repeat.take() {
                let times = times + u32::from(pay);
                if pay && self.can_pay_ward_cost(seat, &again) {
                    res.context.pending_repeat = Some((again.clone(), times));
                    let asker = self.stack_group_asker(res.context.source);
                    self.pending_request = Some(DecisionRequest::PayUnless {
                        seat,
                        source: res.context.source_permanent(),
                        cost: again,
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
            // Not paying lets the effect happen, then the ability goes on.
            if let Some(effect) = res.context.pending_unless.take() {
                if pay == res.context.unless_if_paid {
                    self.execute_effect(&effect, res.controller, &mut res.context);
                } else {
                    res.context.target_cursor += effect_target_slots(&effect, self.players.len());
                }
            }
            self.pending_resolution = Some(res);
            self.continue_resolution();
            self.release_pins();
        }
        Ok(())
    }

    pub(crate) fn apply_choose_optional(&mut self, accept: bool) -> Result<(), DecisionError> {
        let Some(DecisionRequest::ChooseOptional { ability, .. }) = self.pending_request.clone()
        else {
            return Err(DecisionError::InvalidDecision(
                "Not expecting ChooseOptional".to_string(),
            ));
        };
        if let Some((seat, exiled_gid, without_paying)) = self.pending_resolution_cast.take() {
            self.pending_request = None;
            self.decision_log.push(Decision::ChooseOptional { accept });
            if accept {
                self.pending_cast = Some(crate::game::PendingCast {
                    alternative_cost: if without_paying {
                        Some(mtg_ir::mana::ManaCost::default())
                    } else {
                        None
                    },
                    face_index: Some(0),
                    ..crate::game::PendingCast::new(seat, exiled_gid)
                });
                self.advance_cast(seat)?;
            } else {
                self.continue_resolution();
            }
            self.release_pins();
            return Ok(());
        }
        if let Some(result) = self.answer_cast_copy(accept) {
            return result;
        }
        if self.answer_step_skip(accept) {
            return Ok(());
        }
        if self.answer_reveal_turn_up(accept) {
            return Ok(());
        }
        self.pending_optional = None;
        self.pending_request = None;
        self.decision_log.push(Decision::ChooseOptional { accept });
        if accept {
            // The ability resolves now; it already waited for the answer.
            self.optional_accepted = Some(ability);
            self.resolve_top_of_stack();
        } else {
            // Declined: the ability does nothing and leaves the stack.
            self.stack.pop_top_group();
        }
        self.release_pins();
        Ok(())
    }

    fn answer_reveal_turn_up(&mut self, accept: bool) -> bool {
        let gid = self
            .pending_resolution
            .as_mut()
            .and_then(|res| res.context.pending_reveal_turn_up.take());
        let Some(gid) = gid else {
            return false;
        };
        self.pending_request = None;
        self.decision_log.push(Decision::ChooseOptional { accept });
        if accept {
            self.turn_face_up(gid, &Qty::ONE, false);
            if self.pending_request.is_some() {
                // The answer to its "as this is turned face up" choice goes on from here.
                return true;
            }
        }
        self.continue_resolution();
        self.release_pins();
        true
    }

    /// Number of creatures `seat` attacked with this turn, looking back through the turn's
    /// attack events even if those creatures left the battlefield or changed types (rule 608.2i).
    pub(crate) fn creatures_attacked_this_turn(&self, seat: usize) -> Qty {
        let mut total = Qty::ZERO;
        let turn_slice: &[GameEvent] = if self.turn_events.0 == self.turn_number {
            &self.turn_events.1
        } else {
            &[]
        };
        for ev in turn_slice.iter().chain(self.game_events.iter()) {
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

    /// Starts collecting discard choices in APNAP order before discarding them simultaneously
    /// (rule 608.2e).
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
            for (gid, qty) in cards {
                self.apply_and_execute_event(crate::replacement::PendingEvent::ZoneChange {
                    object: gid,
                    from: ZoneId::Hand(seat),
                    to: ZoneId::Graveyard(seat),
                    qty: qty.clone(),
                });
                self.game_events.push(GameEvent {
                    kind: GameEventKind::Discard {
                        player: seat,
                        card: Some(gid),
                    },
                    qty,
                });
            }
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
        let mut counts: std::collections::HashMap<GroupId, Qty> = std::collections::HashMap::new();
        for gid in &card_ids {
            let entry = counts.entry(*gid).or_insert(Qty::ZERO);
            *entry += &Qty::ONE;
        }
        pending
            .chosen
            .push((seat, counts.into_iter().collect::<Vec<_>>()));
        self.decision_log.push(Decision::Discard { card_ids });
        self.pending_request = None;
        self.advance_apnap_discard(&mut pending);
        if pending.remaining_seats.is_empty() && self.pending_request.is_none() {
            self.finish_apnap_discard(pending.chosen);
            self.continue_resolution();
            self.release_pins();
        } else {
            self.pending_apnap_discard = Some(pending);
        }
        Ok(())
    }
}

/// The abilities printed on an object, before any effect changed them.
fn printed_abilities(game: &Game, group: &crate::object::Group) -> Vec<mtg_ir::Ability> {
    match game.get_card_def(&group.state.kind) {
        Some(_) => {
            crate::continuous::ComputedCharacteristics::from_base(
                &group.state,
                game.catalog.as_ref(),
            )
            .abilities
        }
        None => game.compute_characteristics(group).abilities,
    }
}

/// Adds the creature types that abilities name, such as the types of a token they create.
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
