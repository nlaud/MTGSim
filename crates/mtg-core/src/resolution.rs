use crate::continuous::ContinuousEffectRecord;
use crate::decision::DecisionRequest;
use crate::events::{GameEvent, GameEventKind};
use crate::game::{Game, LogEvent, PendingResolution};
use crate::keywords::*;
use crate::object::{Group, GroupId, ObjectKind, ObjectState, PlayerId, TargetChoice};
use crate::qty::Qty;
use crate::zone::{ObjectSnapshot, ZoneId};
use mtg_ir::Filter;
use mtg_ir::card_type::CardType;
use mtg_ir::continuous::{ContinuousModification, EffectDuration};
use mtg_ir::effect::{Affected, Effect};
use mtg_ir::mana_production::ManaProduction;
use mtg_ir::obj_ref::{CounterKind, ObjProperty, ObjRef, PlayerRef, Value};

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
    /// For each of `targets`, whether it was an illegal target when the spell or ability began
    /// to resolve. Such a target is not affected and gives no information (rule 608.2b).
    pub illegal_targets: Vec<bool>,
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
            target_cursor: 0,
            target_base: 0,
            current_targets: Vec::new(),
            pending_unless: None,
            illegal_targets: Vec::new(),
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
            ObjRef::Source => Qty::ONE,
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
            | Value::GreatestPower(_)
            | Value::CardsDrawnThisTurn(_) => Qty::ZERO,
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
        }
    }
}

impl Game {
    pub fn resolve_top_of_stack(&mut self) {
        // A run of identical objects resolves in one step only when that provably equals
        // resolving them one by one. Otherwise one object is split off the run and resolves
        // alone, and the rest of the run waits below it.
        if let Some(top) = self.stack.runs.first().cloned()
            && top.qty > Qty::ONE
            && !crate::batch::can_batch_resolve(self, &top)
        {
            let single_id = self.gen_group_id();
            if let Some(single) = self.stack.split_off(top.id, &Qty::ONE, single_id) {
                self.stack.runs.insert(0, single);
            }
        }
        // The object stays on the stack while it resolves, so it shows there while its
        // controller makes a choice it asks for (rule 608.2).
        let Some(spell_group) = self.stack.runs.first().cloned() else {
            return;
        };
        self.stack_just_resolved = true;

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

            // A "you may" ability asks its controller when it resolves (rule 603.5).
            if let Some(mtg_ir::Ability::Triggered(ref ta)) = ab.ability
                && ta.optional
                && self.optional_accepted.take() != Some(spell_group.id)
            {
                let asker = self.stack_object_asker(&spell_group.state);
                self.pending_optional = Some(spell_group.id);
                self.pending_request = Some(DecisionRequest::ChooseOptional {
                    seat: controller,
                    ability: spell_group.id,
                    source_name: asker.source_name,
                    text: asker.text,
                });
                return;
            }

            let mut context = ResolutionContext::new(spell_group.id, targets);
            context.illegal_targets = illegal_targets;
            context.source_snapshot = ab.source_snapshot.as_deref().cloned();
            context.trigger_context = ab.trigger_context.clone();
            context.x_value = ab.x_value.clone();
            context.chosen_modes = ab.chosen_modes.clone();
            context.batch_qty = spell_group.qty.clone();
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

        let face_name = self.adventure_face_name(&card_id, spell_group.state.cast_as_adventure);
        self.log_events.push(LogEvent::ResolveSpell {
            card_id: card_id.clone(),
            face_name,
        });

        // Permanent spells enter the battlefield
        let face = def.active_face(&spell_group.state).clone();
        if face.is_permanent() {
            let controller = spell_group.state.controller.0;
            let is_aura = face.subtypes.iter().any(|s| s.eq_ignore_ascii_case("Aura"))
                || face.enchant_filter.is_some();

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
                    self.players[owner].graveyard.push_top(Group::new(
                        new_gid,
                        spell_group.qty,
                        state,
                    ));
                    return;
                }
            }

            self.stack.pop_top_group();
            let mut state = spell_group.state;
            let aura_target = if is_aura {
                state.targets.first().and_then(|t| match t {
                    TargetChoice::Object(gid) => Some(*gid),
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
            if let Some(target_gid) = aura_target {
                let new_pin_id = self.gen_group_id();
                let actual_target = self
                    .battlefield
                    .pin(target_gid, new_pin_id)
                    .unwrap_or(target_gid);
                state.attached_to = Some(actual_target);
            }
            let is_saga = self.prepare_entering_state(&mut state, controller);
            let new_gid = self.gen_group_id();
            let actual_gid =
                self.battlefield
                    .insert(state, spell_group.qty.clone(), false, new_gid);
            self.bump_characteristics_generation();
            self.apply_enters_battlefield_replacements(actual_gid, controller);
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
            if let Some(target_gid) = aura_target {
                self.game_events.push(GameEvent {
                    kind: GameEventKind::Attached {
                        attachment: actual_gid,
                        target: Some(target_gid),
                    },
                    qty: Qty::ONE,
                });
            }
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
        while let Some(eff) = effects.get(res.next) {
            res.next += 1;
            self.execute_effect(eff, res.controller, &mut res.context);
            if self.pending_request != asked {
                self.pending_resolution = Some(res);
                return;
            }
        }

        // Spell finishes resolving and goes to graveyard (abilities cease to exist)
        let Some(pos) = self.stack.runs.iter().position(|g| g.id == res.spell) else {
            return;
        };
        let spell_group = self.stack.runs.remove(pos);
        if !spell_group.state.is_copy && !matches!(spell_group.state.kind, ObjectKind::Ability(_)) {
            let owner = spell_group.state.owner.0;
            let new_gid = self.gen_group_id();
            let adventure = spell_group.state.cast_as_adventure;
            let mut state = spell_group.state;
            let flashback = state.cast_with_flashback;
            state.become_new_object();
            if flashback {
                self.exile.insert(state, spell_group.qty, false, new_gid);
            } else if adventure {
                state.on_an_adventure = true;
                self.exile.insert(state, spell_group.qty, false, new_gid);
            } else {
                self.players[owner]
                    .graveyard
                    .push_top(Group::new(new_gid, spell_group.qty, state));
            }
        }
    }

    pub(crate) fn execute_effect(
        &mut self,
        eff: &Effect,
        controller: usize,
        context: &mut ResolutionContext,
    ) {
        let mut step_res = StepResult::default();

        // An effect that names a target owns the next targets in the list.
        if !matches!(eff, Effect::Modal(_)) {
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

        match eff {
            Effect::DealDamage { target, amount } => {
                let amt = &self.eval_context_value(amount, context) * &context.batch_qty;
                let source = context.source_permanent();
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
            Effect::Draw { count, player } => {
                let cnt = self
                    .eval_context_value(count, context)
                    .to_usize()
                    .unwrap_or(1);
                let total_cnt = cnt * context.batch_qty.to_usize().unwrap_or(1);
                let targets = self.eval_context_player(player, controller, context);
                for p in targets {
                    self.draw_cards(p, total_cnt);
                }
            }
            Effect::GainLife { amount, player } => {
                let amt = self.eval_context_value(amount, context);
                let total_amt = &amt * &context.batch_qty;
                let targets = self.eval_context_player(player, controller, context);
                for p in targets {
                    self.apply_and_execute_event(crate::replacement::PendingEvent::LifeGain {
                        player: p,
                        amount: total_amt.clone(),
                    });
                }
            }
            Effect::Mill { count, player } => {
                let total = &self.eval_context_value(count, context) * &context.batch_qty;
                let cards = total.to_usize().unwrap_or(usize::MAX);
                for p in self.eval_context_player(player, controller, context) {
                    self.mill_cards(p, cards);
                }
            }
            Effect::Discard { count, player } => {
                let total = &self.eval_context_value(count, context) * &context.batch_qty;
                let wanted = total.to_usize().unwrap_or(usize::MAX);
                // One player chooses at a time, and the spell waits for the answer.
                if let Some(p) = self
                    .eval_context_player(player, controller, context)
                    .into_iter()
                    .next()
                {
                    self.discard_from_hand(p, wanted);
                }
            }
            Effect::ReturnCard { target: _, to } => {
                for t in context.current_targets.clone() {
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
                    let destination = match to {
                        mtg_ir::zone::ZoneKind::Battlefield => ZoneId::Battlefield,
                        _ => ZoneId::Hand(owner),
                    };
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
                    self.apply_and_execute_event(crate::replacement::PendingEvent::ZoneChange {
                        object: gid,
                        from: ZoneId::Graveyard(owner),
                        to: destination,
                        qty: Qty::ONE,
                    });
                }
            }
            Effect::LoseLife { amount, player } => {
                let amt = self.eval_context_value(amount, context);
                let total_amt = &amt * &context.batch_qty;
                let targets = self.eval_context_player(player, controller, context);
                for p in targets {
                    self.players[p].life -= &total_amt;
                    self.game_events.push(GameEvent {
                        kind: GameEventKind::LifeChange {
                            player: p,
                            delta: -total_amt.to_i64().unwrap_or(0),
                        },
                        qty: context.batch_qty.clone(),
                    });
                }
            }
            Effect::Destroy { target } => {
                let affected = self.get_affected_groups(target, controller, context);
                for (gid, qty, state) in affected {
                    // An indestructible permanent can't be destroyed, so it isn't counted as
                    // destroyed this way either (rule 702.12b).
                    if is_indestructible(&self.keywords_of(&state)) {
                        continue;
                    }
                    // A shield counter is removed instead of destroying the permanent.
                    if self.consume_shield_counter(gid) {
                        continue;
                    }
                    self.record_battlefield_lki(gid, state.clone());
                    let snapshot = ObjectSnapshot {
                        old_group_id: gid,
                        state: state.clone(),
                        zone: ZoneId::Battlefield,
                        types: self.types_in_play(gid),
                    };
                    step_res.objects.push(StepResultItem {
                        group_id: gid,
                        qty: qty.clone(),
                        snapshot,
                    });

                    let owner = state.owner.0;
                    self.apply_and_execute_event(crate::replacement::PendingEvent::ZoneChange {
                        object: gid,
                        from: ZoneId::Battlefield,
                        to: ZoneId::Graveyard(owner),
                        qty,
                    });
                }
            }
            Effect::Exile { target } => {
                let followed = matches!(target, Affected::Ref(ObjRef::Triggering))
                    && self.exile_triggering_object_from_its_new_zone(context, &mut step_res);
                let affected = if followed {
                    Vec::new()
                } else {
                    self.get_affected_groups(target, controller, context)
                };
                for (gid, qty, state) in affected {
                    self.record_battlefield_lki(gid, state.clone());
                    let snapshot = ObjectSnapshot {
                        old_group_id: gid,
                        state: state.clone(),
                        zone: ZoneId::Battlefield,
                        types: self.types_in_play(gid),
                    };
                    step_res.objects.push(StepResultItem {
                        group_id: gid,
                        qty: qty.clone(),
                        snapshot,
                    });

                    // The same zone change as any other move (rule 400.7): replacement effects
                    // apply, leaves-the-battlefield triggers see it, and the card is front face
                    // up in exile.
                    self.apply_and_execute_event(crate::replacement::PendingEvent::ZoneChange {
                        object: gid,
                        from: ZoneId::Battlefield,
                        to: ZoneId::Exile,
                        qty,
                    });
                }
            }
            Effect::Tap { target } | Effect::Untap { target } => {
                let tapped = matches!(eff, Effect::Tap { .. });
                let affected = self.get_affected_groups(target, controller, context);
                for (gid, qty, state) in affected {
                    let snapshot = ObjectSnapshot {
                        old_group_id: gid,
                        state,
                        zone: ZoneId::Battlefield,
                        types: self.types_in_play(gid),
                    };
                    step_res.objects.push(StepResultItem {
                        group_id: gid,
                        qty,
                        snapshot,
                    });
                    let tap_qty = step_res
                        .objects
                        .last()
                        .map(|o| o.qty.clone())
                        .unwrap_or(Qty::ONE);
                    let _ = self.modify_battlefield_state(gid, &tap_qty, |state| {
                        // A stun counter is removed instead of untapping (rule 122.1d).
                        let stun = state.counters.get(&CounterKind::Stun).cloned();
                        match stun {
                            Some(n) if !tapped && n > Qty::ZERO => {
                                let next = &n - &Qty::ONE;
                                if next.is_zero() {
                                    state.counters.remove(&CounterKind::Stun);
                                } else {
                                    state.counters.insert(CounterKind::Stun, next);
                                }
                            }
                            _ => state.tapped = tapped,
                        }
                    });
                }
            }
            Effect::CreateToken {
                count,
                power,
                toughness,
                colors,
                subtypes,
                card_types,
                keywords,
                abilities,
                player,
            } => {
                let cnt = &self.eval_context_value(count, context) * &context.batch_qty;
                let recipients = self.eval_context_player(player, controller, context);
                // A Treasure, Food or Clue is a noncreature artifact with its own ability
                // (rules 111.10a to 111.10c), whatever else the effect says about it.
                let predefined = predefined_artifact_token(subtypes);
                for p in recipients {
                    let token_def = crate::catalog::TokenDef {
                        // A token is named for its subtypes (rule 111.4).
                        name: if subtypes.is_empty() {
                            format!("{power}/{toughness}")
                        } else {
                            subtypes.join(" ")
                        },
                        card_types: if predefined.is_some() {
                            vec![CardType::Artifact]
                        } else if card_types.is_empty() {
                            vec![CardType::Creature]
                        } else {
                            card_types.clone()
                        },
                        supertypes: Vec::new(),
                        subtypes: subtypes.clone(),
                        colors: if predefined.is_some() {
                            Vec::new()
                        } else {
                            colors.clone()
                        },
                        power: predefined.is_none().then_some(*power),
                        toughness: predefined.is_none().then_some(*toughness),
                        keywords: keywords.clone(),
                        abilities: match &predefined {
                            Some(ability) => vec![ability.clone()],
                            None => abilities.clone(),
                        },
                        mana_cost: None,
                        source: context.source_snapshot.as_ref().and_then(|snap| {
                            match &snap.state.kind {
                                ObjectKind::Card(card_id) => Some(card_id.clone()),
                                ObjectKind::Token(_) => None,
                                ObjectKind::Ability(ab) => ab.source_card_id.clone(),
                            }
                        }),
                        copy_art: None,
                    };
                    self.apply_and_execute_event(crate::replacement::PendingEvent::CreateTokens {
                        seat: p,
                        definition: token_def,
                        qty: cnt.clone(),
                    });
                }
            }
            Effect::CreateTokenCopy {
                target: _,
                count,
                exceptions,
                player,
            } => {
                let cnt = self.eval_context_value(count, context);
                let total_cnt = &cnt * &context.batch_qty;
                let recipients = self.eval_context_player(player, controller, context);
                let target_gid = context.current_targets.first().and_then(|t| match t {
                    TargetChoice::Object(gid) => Some(*gid),
                    _ => None,
                });
                if let Some(tgid) = target_gid {
                    if let Some(copiable) = self.copiable_values_of(tgid) {
                        let copied_art = self.art_source_of_object(tgid);
                        let mut final_copiable = copiable;
                        for ex in exceptions {
                            match ex {
                                mtg_ir::ContinuousModification::AddKeyword(kw) => {
                                    if !final_copiable.keywords.contains(kw) {
                                        final_copiable.keywords.push(*kw);
                                    }
                                }
                                mtg_ir::ContinuousModification::AddType(t) => {
                                    if !final_copiable.card_types.contains(t) {
                                        final_copiable.card_types.push(*t);
                                    }
                                }
                                mtg_ir::ContinuousModification::SetType(t) => {
                                    final_copiable.card_types = vec![*t];
                                }
                                mtg_ir::ContinuousModification::AddSubtype(st) => {
                                    if !final_copiable.subtypes.contains(st) {
                                        final_copiable.subtypes.push(st.clone());
                                    }
                                }
                                mtg_ir::ContinuousModification::AddAbility(ability) => {
                                    final_copiable.abilities.push((**ability).clone());
                                }
                                mtg_ir::ContinuousModification::SetPt { power, toughness } => {
                                    if let Value::Fixed(p) = power {
                                        final_copiable.power = p.to_i64().map(|v| v as i32);
                                    }
                                    if let Value::Fixed(t) = toughness {
                                        final_copiable.toughness = t.to_i64().map(|v| v as i32);
                                    }
                                }
                                _ => {}
                            }
                        }
                        for p in recipients {
                            let token_def = crate::catalog::TokenDef {
                                name: final_copiable.name.clone(),
                                card_types: final_copiable.card_types.clone(),
                                supertypes: final_copiable.supertypes.clone(),
                                subtypes: final_copiable.subtypes.clone(),
                                colors: final_copiable.colors.clone(),
                                power: final_copiable.power,
                                toughness: final_copiable.toughness,
                                keywords: final_copiable.keywords.clone(),
                                abilities: final_copiable.abilities.clone(),
                                mana_cost: final_copiable.mana_cost.clone(),
                                source: context.source_snapshot.as_ref().and_then(
                                    |snap| match &snap.state.kind {
                                        ObjectKind::Card(card_id) => Some(card_id.clone()),
                                        ObjectKind::Token(_) => None,
                                        ObjectKind::Ability(ab) => ab.source_card_id.clone(),
                                    },
                                ),
                                copy_art: copied_art.clone().map(Box::new),
                            };
                            self.apply_and_execute_event(
                                crate::replacement::PendingEvent::CreateTokens {
                                    seat: p,
                                    definition: token_def,
                                    qty: total_cnt.clone(),
                                },
                            );
                        }
                    }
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
            Effect::Sacrifice { target } => {
                let affected = match target {
                    Affected::Filtered(Filter::SelfRef) => {
                        let source = context
                            .source_snapshot
                            .as_ref()
                            .map(|s| s.old_group_id)
                            .unwrap_or(context.source);
                        self.battlefield
                            .find(source)
                            .map(|g| vec![(g.id, g.qty.clone(), g.state.clone())])
                            .unwrap_or_default()
                    }
                    Affected::Filtered(filter) => self
                        .battlefield
                        .groups
                        .iter()
                        .filter(|g| {
                            self.effective_controller(g) == controller
                                && self.matches_filter_static(g, filter, controller)
                        })
                        .map(|g| (g.id, g.qty.clone(), g.state.clone()))
                        .collect(),
                    Affected::Target(_) | Affected::Ref(_) | Affected::Players(_) => {
                        self.get_affected_groups(target, controller, context)
                    }
                };
                for (gid, qty, state) in affected {
                    self.record_battlefield_lki(gid, state.clone());
                    let owner = state.owner.0;
                    self.apply_and_execute_event(crate::replacement::PendingEvent::ZoneChange {
                        object: gid,
                        from: ZoneId::Battlefield,
                        to: ZoneId::Graveyard(owner),
                        qty,
                    });
                }
            }
            Effect::PutCounters {
                target,
                counter,
                count,
            } => {
                let cnt = &self.eval_context_value(count, context) * &context.batch_qty;
                for (gid, qty, _) in self.get_affected_groups(target, controller, context) {
                    if self
                        .modify_battlefield_state(gid, &qty, |state| {
                            *state.counters.entry(*counter).or_insert(Qty::ZERO) += &cnt;
                        })
                        .is_some()
                    {
                        self.game_events.push(GameEvent {
                            kind: GameEventKind::Counters {
                                object: gid,
                                counter: *counter,
                                count: cnt.clone(),
                            },
                            qty,
                        });
                    }
                }
            }
            Effect::UnlessPays { cost, effect } => {
                if self.can_pay_ward_cost(controller, cost) {
                    context.pending_unless = Some((**effect).clone());
                    let asker = self.stack_group_asker(context.source);
                    self.pending_request = Some(DecisionRequest::PayUnless {
                        seat: controller,
                        source: context.source_permanent(),
                        cost: cost.clone(),
                        source_name: asker.source_name,
                        text: asker.text,
                    });
                } else {
                    self.execute_effect(effect, controller, context);
                }
            }
            Effect::CounterUnlessPays { cost } => {
                if let Some(TargetChoice::Object(spell)) = context.targets.first().copied()
                    && let Some(run) = self.stack.find(spell)
                {
                    let payer = run.state.controller.0;
                    if self.can_pay_ward_cost(payer, cost) {
                        let asker = self.stack_group_asker(context.source);
                        self.pending_request = Some(DecisionRequest::PayWard {
                            seat: payer,
                            spell,
                            ward_source: context.source,
                            cost: cost.clone(),
                            source_name: asker.source_name,
                            text: asker.text,
                        });
                    } else {
                        self.counter_stack_object(spell);
                    }
                }
            }
            Effect::CounterAllSpells { except_source } => {
                let source = context.source_permanent();
                let spells: Vec<GroupId> = self
                    .stack
                    .runs
                    .iter()
                    .filter(|r| matches!(r.state.kind, ObjectKind::Card(_)))
                    .filter(|r| !(*except_source && r.id == source))
                    .map(|r| r.id)
                    .collect();
                for gid in spells {
                    self.counter_stack_object(gid);
                }
            }
            Effect::CounterSpell { target: _ } => {
                if let Some(TargetChoice::Object(gid)) = context.current_targets.first().copied() {
                    self.counter_stack_object(gid);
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
                if *power_mod != 0 || *toughness_mod != 0 {
                    let eff_id = self.gen_effect_id();
                    self.continuous_effects.push(ContinuousEffectRecord {
                        id: eff_id,
                        timestamp: ts,
                        source: source_gid,
                        controller,
                        duration: EffectDuration::UntilEndOfTurn,
                        modification: ContinuousModification::ModifyPt {
                            power: *power_mod,
                            toughness: *toughness_mod,
                        },
                        filter: None,
                        condition: None,
                    });
                    for (gid, qty, _) in &target_groups {
                        let _ = self.modify_battlefield_state(*gid, qty, |state| {
                            state.applied_effects.push(eff_id);
                        });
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
                        let _ = self.modify_battlefield_state(*gid, qty, |state| {
                            state.applied_effects.push(eff_id);
                        });
                    }
                }
            }
            Effect::Continuous {
                affected,
                modifications,
                duration,
            } => {
                let target_groups = self.get_affected_groups(affected, controller, context);
                let ts = self.gen_timestamp();
                let source_gid = context.source;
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
                        let changed = self.modify_battlefield_state(*gid, qty, |state| {
                            state.applied_effects.push(eff_id);
                            if is_control_change {
                                state.summoning_sick = true;
                            }
                        });
                        // The permanents that changed hands stay in a group of their own, which
                        // is the group modifying them returned, not the pile they came from.
                        if is_control_change
                            && let Some(new_gid) = changed
                            && let Some(g) =
                                self.battlefield.groups.iter_mut().find(|g| g.id == new_gid)
                        {
                            g.pinned = true;
                        }
                    }
                }
            }
            Effect::AddMana { player, mana } => {
                let recipients = self.eval_context_player(player, controller, context);
                for p in recipients {
                    match mana {
                        ManaProduction::Fixed(cost) => {
                            self.players[p]
                                .mana_pool
                                .add_cost_times(cost, &context.batch_qty);
                        }
                        ManaProduction::Flexible {
                            amount,
                            options,
                            mode,
                        } => {
                            let amt = self.eval_context_value(amount, context);
                            if amt > Qty::ZERO {
                                self.pending_request = Some(DecisionRequest::ChooseColorChoice {
                                    seat: p,
                                    options: options.clone(),
                                    amount: amt,
                                    mode: *mode,
                                });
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
                self.delayed_triggers.push(crate::triggers::DelayedTrigger {
                    id,
                    source: context.source,
                    controller,
                    ability: (**ability).clone(),
                    one_shot: *one_shot,
                    until_end_of_turn: *until_end_of_turn,
                });
            }
            Effect::GrantTrigger {
                target,
                ability,
                until_end_of_turn,
            } => {
                let affected = self.get_affected_groups(target, controller, context);
                let ts = self.gen_timestamp();
                let source_gid = context.source;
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
                    });
                }
            }
            Effect::ReflexiveTrigger { ability } => {
                self.pending_triggers.push(crate::triggers::PendingTrigger {
                    source_group_id: context.source,
                    source_card_id: None,
                    source_snapshot: None,
                    ability_index: 0,
                    ability: (**ability).clone(),
                    controller,
                    trigger_context: context.trigger_context.clone().unwrap_or_default(),
                    qty: Qty::ONE,
                    ordered: false,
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
            Effect::Attach { target: _ } => {
                if let Some(TargetChoice::Object(target_gid)) =
                    context.current_targets.first().cloned()
                {
                    if let Some(target_group) = self.battlefield.find(target_gid) {
                        let chars = self.compute_characteristics(target_group);
                        if chars.card_types.contains(&CardType::Creature)
                            && chars.controller == controller
                        {
                            let source_gid = context
                                .source_snapshot
                                .as_ref()
                                .map(|s| s.old_group_id)
                                .unwrap_or(context.source);
                            if self.battlefield.groups.iter().any(|g| g.id == source_gid) {
                                let new_pin_id = self.gen_group_id();
                                let actual_target = self
                                    .battlefield
                                    .pin(target_gid, new_pin_id)
                                    .unwrap_or(target_gid);
                                self.modify_battlefield_state(source_gid, &Qty::ONE, |state| {
                                    state.attached_to = Some(actual_target);
                                });
                                self.bump_characteristics_generation();
                                self.game_events.push(GameEvent {
                                    kind: GameEventKind::Attached {
                                        attachment: source_gid,
                                        target: Some(actual_target),
                                    },
                                    qty: Qty::ONE,
                                });
                            }
                        }
                    }
                }
            }
            Effect::Unattach => {
                let source_gid = context
                    .source_snapshot
                    .as_ref()
                    .map(|s| s.old_group_id)
                    .unwrap_or(context.source);
                if self.battlefield.groups.iter().any(|g| g.id == source_gid) {
                    self.modify_battlefield_state(source_gid, &Qty::ONE, |state| {
                        state.attached_to = None;
                    });
                    self.bump_characteristics_generation();
                    self.game_events.push(GameEvent {
                        kind: GameEventKind::Unattached {
                            attachment: source_gid,
                        },
                        qty: Qty::ONE,
                    });
                }
            }
            Effect::Transform { target } => {
                let affected = self.get_affected_groups(target, controller, context);
                for (gid, _qty, _state) in affected {
                    let _ = crate::multiface::transform_permanent(self, gid);
                }
            }
            Effect::Flip { target } => {
                let affected = self.get_affected_groups(target, controller, context);
                for (gid, _qty, _state) in affected {
                    let _ = crate::multiface::flip_permanent(self, gid);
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
                mtg_ir::cost::Cost::PayLife(Value::Fixed(q)) => self.players[seat].life -= q,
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
        let object = self.stack.runs.remove(pos);
        if object.state.is_copy || matches!(object.state.kind, ObjectKind::Ability(_)) {
            return;
        }
        let owner = object.state.owner.0;
        let new_gid = self.gen_group_id();
        let mut state = object.state;
        let flashback = state.cast_with_flashback;
        state.become_new_object();
        if flashback {
            // A countered flashback spell is exiled instead (rule 702.34a).
            self.exile.insert(state, object.qty, false, new_gid);
        } else {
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
            };
            let mut state = ObjectState::new_ability(ab, PlayerId(controller));
            state.targets = vec![TargetChoice::Object(stack_object)];
            let gid = self.gen_group_id();
            self.stack.push_top(Group::new(gid, Qty::ONE, state));
        }
    }

    /// The target slots of a spell or ability on the stack, one for each target it has.
    fn stack_object_target_slots(&self, state: &ObjectState) -> Vec<mtg_ir::target::TargetSpec> {
        let specs = match &state.kind {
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
                    if !choices.contains(orig) {
                        choices.push(*orig);
                    }
                }
                choices
            })
            .collect();
        // When every slot has at most one legal choice there is nothing to change.
        if legal_choices.iter().all(|c| c.len() <= 1) {
            return;
        }
        let asker = self.stack_object_asker(&run.state);
        self.pending_retarget = Some(copy);
        self.pending_request = Some(DecisionRequest::ChooseTargets {
            seat: controller,
            spell_group_id: copy,
            targets: slots,
            legal_choices,
            current: original_targets,
            cancellable: false,
            source_name: asker.source_name,
            text: asker.text,
        });
    }

    /// What a permanent gets as it enters, however it enters: a planeswalker its loyalty
    /// counters (rule 306.5b), a battle its defense counters and a protector (rules 310.4b,
    /// 310.11a), and a Saga its first lore counter (rule 714.3a). Returns whether it is a Saga,
    /// whose first chapter then triggers.
    pub(crate) fn prepare_entering_state(
        &self,
        state: &mut ObjectState,
        controller: usize,
    ) -> bool {
        let Some(def) = self.get_card_def(&state.kind) else {
            return false;
        };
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
            state.protector = Some((controller + 1) % self.players.len());
        }
        let is_saga = face.subtypes.iter().any(|s| s.eq_ignore_ascii_case("Saga"));
        if is_saga {
            state.counters.insert(CounterKind::Lore, Qty::ONE);
        }
        is_saga
    }

    /// The first chapter of a Saga that just entered with its first lore counter (rule 714.3b).
    pub(crate) fn push_first_saga_chapter(&mut self, saga: GroupId) {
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
            Value::CardsDrawnThisTurn(player) => {
                let controller = self.context_controller(context);
                self.most_cards_drawn_this_turn(player, controller)
            }
            Value::GreatestPower(filter) => {
                let controller = self.context_controller(context);
                self.greatest_power(filter, controller, context.source_permanent())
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
    pub(crate) fn consume_shield_counter(&mut self, gid: GroupId) -> bool {
        let has = self.battlefield.find(gid).is_some_and(|g| {
            g.state
                .counters
                .get(&CounterKind::Shield)
                .is_some_and(|q| *q > Qty::ZERO)
        });
        if !has {
            return false;
        }
        self.modify_battlefield_state(gid, &Qty::ONE, |s| {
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
            Value::X | Value::EventAmount | Value::Property { .. } | Value::Count(_) => 0,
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
                    .and_then(|d| d.active_face(state).power)
                    .unwrap_or(0),
            ) as i64,
            ObjProperty::Toughness => state.effective_toughness(
                def.as_ref()
                    .and_then(|d| d.active_face(state).toughness)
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
                    .and_then(|d| d.active_face(state).mana_cost.as_ref())
                    .map_or(0, |c| c.mana_value_with_x(x_val)) as i64
            }
            ObjProperty::CounterCount(counter) => state
                .counters
                .get(&counter)
                .and_then(|q| q.to_i64())
                .unwrap_or(0),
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
            }
        };

        if let PlayerRef::Each(filter) = pref {
            return (0..self.players.len())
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

    /// Exiles the object a trigger is about after it left the battlefield, such as "exile it" in
    /// a dies trigger. It is the same card in its new zone as long as it is still there
    /// (rule 400.7, 603.10a). Returns whether the object was found off the battlefield.
    fn exile_triggering_object_from_its_new_zone(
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
                    if let TargetChoice::Object(gid) = t
                        && let Some(g) = self.battlefield.find(*gid)
                    {
                        if let Some(entry) = list.iter_mut().find(|(id, _, _)| *id == g.id) {
                            if entry.1 < g.qty {
                                entry.1 = &entry.1 + &Qty::ONE;
                            }
                        } else {
                            list.push((g.id, Qty::ONE, g.state.clone()));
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
                };
                gid.and_then(|gid| self.battlefield.find(gid))
                    .map(|g| vec![(g.id, Qty::ONE, g.state.clone())])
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
fn predefined_artifact_token(subtypes: &[String]) -> Option<mtg_ir::Ability> {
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
