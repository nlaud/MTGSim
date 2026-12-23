use crate::decision::{Decision, DecisionError, DecisionRequest, DieModifierOption};
use crate::events::{GameEvent, GameEventKind};
use crate::game::Game;
use crate::qty::Qty;
use crate::replacement::collect_active_replacement_effects;
use crate::resolution::{PendingResolutionChoice, ResolutionContext};
use mtg_ir::cost::Cost;
use mtg_ir::effect::{DieResultRow, DieRollModifier, Effect};
use mtg_ir::replacement::ReplacementKind;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DieRollPhase {
    Reroll,
    AddSub,
    IgnoreLowest,
}

#[derive(Clone, Debug)]
pub struct DieRollEntry {
    pub sides: u32,
    pub natural: u32,
    pub add_mod: i32,
    pub ignored: bool,
}

#[derive(Clone, Debug)]
pub struct AvailableDieModifier {
    pub source_name: String,
    pub modifier: DieRollModifier,
    pub optional: bool,
    pub cost: Vec<Cost>,
    pub used: bool,
}

#[derive(Clone, Debug)]
pub struct PendingDieRoll {
    pub roller: usize,
    pub dice_spec: Vec<u32>,
    pub instruction_modifier: i32,
    pub ignore_lowest: bool,
    pub results_table: Vec<DieResultRow>,
    pub effects: Vec<Effect>,
    pub on_doubles: Vec<Effect>,
    pub store_on_source: bool,
    pub rolls: Vec<DieRollEntry>,
    pub modifiers: Vec<AvailableDieModifier>,
    pub phase: DieRollPhase,
    pub reroll_count: u32,
    pub is_visit: bool,
    pub activity_branches: Vec<String>,
}

impl PendingDieRoll {
    fn matching_modifier_indices(&self) -> Vec<usize> {
        self.modifiers
            .iter()
            .enumerate()
            .filter(|(_, m)| {
                !m.used
                    && match self.phase {
                        DieRollPhase::Reroll => matches!(m.modifier, DieRollModifier::Reroll),
                        DieRollPhase::AddSub => matches!(m.modifier, DieRollModifier::Add(_)),
                        DieRollPhase::IgnoreLowest => false,
                    }
            })
            .map(|(i, _)| i)
            .collect()
    }

    fn entry_total(&self, e: &DieRollEntry) -> i32 {
        e.natural as i32 + e.add_mod + self.instruction_modifier
    }

    fn describe_modifier(m: DieRollModifier) -> String {
        match m {
            DieRollModifier::Reroll => "Reroll a die".to_string(),
            DieRollModifier::Add(n) if n >= 0 => format!("Add {n} to the result"),
            DieRollModifier::Add(n) => format!("Subtract {} from the result", -n),
        }
    }
}

fn applies_without_asking(modifier: &AvailableDieModifier) -> bool {
    !modifier.optional && modifier.cost.is_empty()
}

fn needs_die_question(state: &PendingDieRoll, indices: &[usize]) -> bool {
    !matches!(indices, [only] if applies_without_asking(&state.modifiers[*only]))
}

#[derive(Default)]
pub(crate) struct DieRollSpec<'a> {
    pub roller: usize,
    pub dice: &'a [u32],
    pub instruction_modifier: i32,
    pub ignore_lowest: bool,
    pub results_table: &'a [DieResultRow],
    pub effects: &'a [Effect],
    pub on_doubles: &'a [Effect],
    pub store_on_source: bool,
    pub reroll_count: u32,
    pub is_visit: bool,
}

impl Game {
    pub(crate) fn has_pending_die_roll(&self) -> bool {
        self.pending_die_roll.is_some()
            || self
                .pending_resolution
                .as_ref()
                .is_some_and(|r| r.context.has_die_roll())
    }

    pub(crate) fn begin_visit_die_roll(&mut self, roller: usize) {
        self.start_die_roll(
            DieRollSpec {
                roller,
                dice: &[6],
                is_visit: true,
                ..Default::default()
            },
            roller,
            None,
        );
    }

    pub(crate) fn begin_die_roll(
        &mut self,
        spec: DieRollSpec<'_>,
        controller: usize,
        context: &mut ResolutionContext,
    ) {
        self.start_die_roll(spec, controller, Some(context));
    }

    fn start_die_roll(
        &mut self,
        spec: DieRollSpec<'_>,
        controller: usize,
        context: Option<&mut ResolutionContext>,
    ) {
        if spec.dice.is_empty() {
            return;
        }
        let rolls = spec
            .dice
            .iter()
            .map(|&sides| {
                let s = sides.max(1);
                let natural = self.rng.roll_die(s);
                DieRollEntry {
                    sides: s,
                    natural,
                    add_mod: 0,
                    ignored: false,
                }
            })
            .collect();

        let active = collect_active_replacement_effects(self, None);
        let modifiers = active
            .into_iter()
            .flat_map(|rec| {
                let copies = crate::replacement::replacement_copies(self, &rec);
                if let ReplacementKind::DieRoll {
                    player,
                    modifier,
                    optional,
                    cost,
                } = rec.effect.kind
                    && self.matches_player_filter(&player, rec.controller, spec.roller)
                {
                    vec![
                        AvailableDieModifier {
                            source_name: rec.source_name,
                            modifier,
                            optional,
                            cost,
                            used: false,
                        };
                        copies
                    ]
                } else {
                    Vec::new()
                }
            })
            .collect();

        let state = PendingDieRoll {
            roller: spec.roller,
            dice_spec: spec.dice.to_vec(),
            instruction_modifier: spec.instruction_modifier,
            ignore_lowest: spec.ignore_lowest,
            results_table: spec.results_table.to_vec(),
            effects: spec.effects.to_vec(),
            on_doubles: spec.on_doubles.to_vec(),
            store_on_source: spec.store_on_source,
            rolls,
            modifiers,
            phase: DieRollPhase::Reroll,
            reroll_count: spec.reroll_count,
            is_visit: spec.is_visit,
            activity_branches: context
                .as_ref()
                .filter(|ctx| ctx.activity_tracker.is_some())
                .map(|ctx| ctx.activity_branches.clone())
                .unwrap_or_default(),
        };
        self.advance_die_roll(state, controller, context);
    }

    fn store_pending_die_roll(
        &mut self,
        state: PendingDieRoll,
        context: Option<&mut ResolutionContext>,
    ) {
        match context {
            Some(ctx) => ctx.pending = Some(PendingResolutionChoice::DieRoll(state)),
            None => self.pending_die_roll = Some(state),
        }
    }

    fn die_roll_asker(&self, source: Option<crate::object::GroupId>) -> crate::ability_text::Asker {
        match source {
            Some(gid) => self.stack_group_asker(gid),
            None => crate::ability_text::Asker {
                source_name: "Attractions".to_string(),
                text: "Roll a six-sided die to visit your Attractions.".to_string(),
            },
        }
    }

    fn advance_die_roll(
        &mut self,
        mut state: PendingDieRoll,
        controller: usize,
        context: Option<&mut ResolutionContext>,
    ) {
        let source = context.as_ref().map(|c| c.source);

        if state.phase == DieRollPhase::Reroll {
            let reroll_indices: Vec<usize> = state
                .modifiers
                .iter()
                .enumerate()
                .filter(|(_, m)| !m.used && matches!(m.modifier, DieRollModifier::Reroll))
                .map(|(i, _)| i)
                .collect();
            if !reroll_indices.is_empty() {
                if needs_die_question(&state, &reroll_indices) {
                    self.ask_die_modifiers(&state, &reroll_indices, source);
                    self.store_pending_die_roll(state, context);
                    return;
                }
                let idx = reroll_indices[0];
                state.modifiers[idx].used = true;
                let s = state.rolls[0].sides;
                state.rolls[0].natural = self.rng.roll_die(s);
            }
            state.phase = DieRollPhase::AddSub;
        }

        if state.phase == DieRollPhase::AddSub {
            for m in &mut state.modifiers {
                if !m.used
                    && applies_without_asking(m)
                    && let DieRollModifier::Add(delta) = m.modifier
                {
                    m.used = true;
                    for r in &mut state.rolls {
                        r.add_mod += delta;
                    }
                }
            }
            let add_indices: Vec<usize> = state
                .modifiers
                .iter()
                .enumerate()
                .filter(|(_, m)| !m.used && matches!(m.modifier, DieRollModifier::Add(_)))
                .map(|(i, _)| i)
                .collect();
            if !add_indices.is_empty() && needs_die_question(&state, &add_indices) {
                self.ask_die_modifiers(&state, &add_indices, source);
                self.store_pending_die_roll(state, context);
                return;
            }
            state.phase = DieRollPhase::IgnoreLowest;
        }

        if state.phase == DieRollPhase::IgnoreLowest
            && state.ignore_lowest
            && state.rolls.iter().filter(|r| !r.ignored).count() >= 2
        {
            let active_vals: Vec<(usize, i32)> = state
                .rolls
                .iter()
                .enumerate()
                .filter(|(_, r)| !r.ignored)
                .map(|(i, r)| (i, state.entry_total(r)))
                .collect();
            if let Some(min_val) = active_vals.iter().map(|(_, v)| *v).min() {
                let tied: Vec<usize> = active_vals
                    .iter()
                    .filter(|(_, v)| *v == min_val)
                    .map(|(i, _)| *i)
                    .collect();
                if tied.len() > 1 {
                    let rolls: Vec<(u32, i32)> = state
                        .rolls
                        .iter()
                        .map(|r| (r.sides, state.entry_total(r)))
                        .collect();
                    let asker = self.die_roll_asker(source);
                    let roller = state.roller;
                    self.store_pending_die_roll(state, context);
                    self.pending_request = Some(DecisionRequest::IgnoreDieRoll {
                        seat: roller,
                        rolls,
                        tied_indices: tied,
                        source_name: asker.source_name,
                        text: asker.text,
                    });
                    return;
                } else if let Some(&only) = tied.first() {
                    state.rolls[only].ignored = true;
                }
            }
        }

        self.finalize_die_roll(state, controller, context);
    }

    fn ask_die_modifiers(
        &mut self,
        state: &PendingDieRoll,
        indices: &[usize],
        source: Option<crate::object::GroupId>,
    ) {
        let mut options = Vec::new();
        for &idx in indices {
            let m = &state.modifiers[idx];
            let can_pay = m.cost.is_empty() || self.can_pay_without_choices(state.roller, &m.cost);
            options.push(DieModifierOption {
                description: PendingDieRoll::describe_modifier(m.modifier),
                source_name: m.source_name.clone(),
                is_reroll: matches!(m.modifier, DieRollModifier::Reroll),
                cost: m.cost.clone(),
                can_pay,
            });
        }
        let rolls: Vec<(u32, i32)> = state
            .rolls
            .iter()
            .map(|r| (r.sides, state.entry_total(r)))
            .collect();
        let asker = self.die_roll_asker(source);
        self.pending_request = Some(DecisionRequest::ModifyDieRoll {
            seat: state.roller,
            rolls,
            options,
            mana_abilities: self.mana_ability_actions(state.roller),
            source_name: asker.source_name,
            text: asker.text,
        });
    }

    pub(crate) fn resume_die_roll_after_mana(&mut self) {
        let (state_clone, source) = if let Some(ref state) = self.pending_die_roll {
            (state.clone(), None)
        } else if let Some(res) = self.pending_resolution.as_ref()
            && let Some(PendingResolutionChoice::DieRoll(ref state)) = res.context.pending
        {
            (state.clone(), Some(res.context.source))
        } else {
            return;
        };
        let indices = state_clone.matching_modifier_indices();
        self.ask_die_modifiers(&state_clone, &indices, source);
    }

    pub(crate) fn apply_modify_die_roll(
        &mut self,
        option_index: Option<usize>,
        die_index: usize,
    ) -> Result<(), DecisionError> {
        if !matches!(
            self.pending_request,
            Some(DecisionRequest::ModifyDieRoll { .. })
        ) {
            return Err(DecisionError::InvalidDecision(
                "Not modifying a die roll".to_string(),
            ));
        }

        let (mut res, mut state) = if let Some(state) = self.pending_die_roll.take() {
            (None, state)
        } else {
            let Some(mut res) = self.pending_resolution.take() else {
                return Err(DecisionError::InvalidDecision(
                    "No resolution is waiting for a die roll".to_string(),
                ));
            };
            let Some(state) = res.context.take_die_roll() else {
                self.pending_resolution = Some(res);
                return Err(DecisionError::InvalidDecision(
                    "No die roll is pending".to_string(),
                ));
            };
            (Some(res), state)
        };

        let restore = |game: &mut Game, mut res: Option<crate::game::PendingResolution>, state| {
            if let Some(ref mut r) = res {
                r.context.pending = Some(PendingResolutionChoice::DieRoll(state));
                game.pending_resolution = res;
            } else {
                game.pending_die_roll = Some(state);
            }
        };

        let matching_indices = state.matching_modifier_indices();

        if let Some(opt_idx) = option_index {
            let Some(&mod_idx) = matching_indices.get(opt_idx) else {
                restore(self, res, state);
                return Err(DecisionError::InvalidDecision(
                    "Invalid die modifier option".to_string(),
                ));
            };
            if die_index >= state.rolls.len() {
                restore(self, res, state);
                return Err(DecisionError::InvalidDecision(
                    "Invalid die index".to_string(),
                ));
            }
            let cost = state.modifiers[mod_idx].cost.clone();
            if !cost.is_empty()
                && let Err(e) = self.pay_ward_cost(state.roller, &cost, crate::object::GroupId(0))
            {
                restore(self, res, state);
                return Err(e);
            }
            state.modifiers[mod_idx].used = true;
            match state.modifiers[mod_idx].modifier {
                DieRollModifier::Reroll => {
                    let s = state.rolls[die_index].sides;
                    state.rolls[die_index].natural = self.rng.roll_die(s);
                }
                DieRollModifier::Add(delta) => {
                    state.rolls[die_index].add_mod += delta;
                }
            }
        } else {
            for idx in matching_indices {
                state.modifiers[idx].used = true;
            }
        }

        self.decision_log.push(Decision::ModifyDieRoll {
            option_index,
            die_index,
        });
        self.pending_request = None;
        if let Some(ref mut r) = res {
            let controller = r.controller;
            self.advance_die_roll(state, controller, Some(&mut r.context));
            self.pending_resolution = res;
            if self.pending_request.is_none() {
                self.continue_resolution();
                self.release_pins();
            }
        } else {
            let roller = state.roller;
            self.advance_die_roll(state, roller, None);
            if self.pending_request.is_none() {
                self.collect_triggers();
                if let Some(req) = self.process_pending_triggers_apnap() {
                    self.pending_request = Some(req);
                }
                self.priority_player = Some(self.active_player);
            }
        }
        Ok(())
    }

    pub(crate) fn apply_ignore_die_roll(&mut self, die_index: usize) -> Result<(), DecisionError> {
        let Some(DecisionRequest::IgnoreDieRoll { tied_indices, .. }) =
            self.pending_request.clone()
        else {
            return Err(DecisionError::InvalidDecision(
                "Not choosing a die roll to ignore".to_string(),
            ));
        };
        if !tied_indices.contains(&die_index) {
            return Err(DecisionError::InvalidDecision(
                "Chosen die is not tied for lowest".to_string(),
            ));
        }
        let (mut res, mut state) = if let Some(state) = self.pending_die_roll.take() {
            (None, state)
        } else {
            let Some(mut res) = self.pending_resolution.take() else {
                return Err(DecisionError::InvalidDecision(
                    "No resolution is waiting to ignore a die roll".to_string(),
                ));
            };
            let Some(state) = res.context.take_die_roll() else {
                self.pending_resolution = Some(res);
                return Err(DecisionError::InvalidDecision(
                    "No die roll is pending".to_string(),
                ));
            };
            (Some(res), state)
        };
        state.rolls[die_index].ignored = true;
        self.decision_log
            .push(Decision::IgnoreDieRoll { die_index });
        self.pending_request = None;
        if let Some(ref mut r) = res {
            let controller = r.controller;
            self.finalize_die_roll(state, controller, Some(&mut r.context));
            self.pending_resolution = res;
            if self.pending_request.is_none() {
                self.continue_resolution();
                self.release_pins();
            }
        } else {
            let roller = state.roller;
            self.finalize_die_roll(state, roller, None);
            self.collect_triggers();
            if let Some(req) = self.process_pending_triggers_apnap() {
                self.pending_request = Some(req);
            }
            self.priority_player = Some(self.active_player);
        }
        Ok(())
    }

    fn finalize_die_roll(
        &mut self,
        state: PendingDieRoll,
        controller: usize,
        context: Option<&mut ResolutionContext>,
    ) {
        let mut kept_results: Vec<u32> = Vec::new();
        let mut kept_pairs: Vec<(u32, u32)> = Vec::new();
        let mut sum: i64 = 0;

        for entry in &state.rolls {
            if entry.ignored {
                continue;
            }
            let total = state.entry_total(entry);
            let final_u32 = total.max(0) as u32;
            sum += total as i64;
            kept_results.push(final_u32);
            kept_pairs.push((entry.sides, final_u32));
            self.log_events.push(crate::game::LogEvent::DieRoll {
                seat: state.roller,
                sides: entry.sides,
                natural: entry.natural,
                result: final_u32,
            });
            self.game_events.push(GameEvent {
                kind: GameEventKind::RollsDie {
                    player: state.roller,
                    sides: entry.sides,
                    natural: entry.natural,
                    result: final_u32,
                },
                qty: Qty::ONE,
            });
        }

        if state.is_visit {
            self.game_events.push(GameEvent {
                kind: GameEventKind::RollsToVisit {
                    player: state.roller,
                    result: sum.max(0) as u32,
                },
                qty: Qty::ONE,
            });
        }

        let Some(ctx) = context else {
            return;
        };

        ctx.last_die_result = Some(sum);

        if state.store_on_source && !kept_pairs.is_empty() {
            let source_perm = ctx.source_permanent();
            let _ = self.modify_battlefield_state(source_perm, &Qty::ONE, |s| {
                s.stored_die_rolls.extend(kept_pairs.iter().copied());
            });
        }

        let track = ctx.activity_tracker.is_some();
        let saved_branches = track.then(|| {
            std::mem::replace(&mut ctx.activity_branches, state.activity_branches.clone())
        });
        if !state.on_doubles.is_empty()
            && kept_results.len() >= 2
            && kept_results.windows(2).all(|w| w[0] == w[1])
        {
            if track {
                ctx.activity_branches.push("die(doubles)".to_string());
            }
            for eff in &state.on_doubles {
                self.execute_effect(eff, controller, ctx);
            }
            if track {
                ctx.activity_branches.pop();
            }
        }

        if track && !state.effects.is_empty() {
            ctx.activity_branches.push("die(effects)".to_string());
        }
        for eff in &state.effects {
            self.execute_effect(eff, controller, ctx);
        }
        if track && !state.effects.is_empty() {
            ctx.activity_branches.pop();
        }

        if !state.results_table.is_empty() {
            let lookup = sum.max(0) as u32;
            let matched = state
                .results_table
                .iter()
                .find(|row| lookup >= row.min && row.max.is_none_or(|m| lookup <= m))
                .cloned();
            if let Some(row) = matched {
                if track && !row.effects.is_empty() {
                    let max_s = row.max.map_or("+".to_string(), |m| format!("-{m}"));
                    ctx.activity_branches
                        .push(format!("die({}{max_s})", row.min));
                }
                for eff in &row.effects {
                    self.execute_effect(eff, controller, ctx);
                }
                if track && !row.effects.is_empty() {
                    ctx.activity_branches.pop();
                }
                if row.roll_again && state.reroll_count < 64 {
                    self.begin_die_roll(
                        DieRollSpec {
                            roller: state.roller,
                            dice: &state.dice_spec,
                            instruction_modifier: state.instruction_modifier,
                            ignore_lowest: state.ignore_lowest,
                            results_table: &state.results_table,
                            effects: &state.effects,
                            on_doubles: &state.on_doubles,
                            store_on_source: state.store_on_source,
                            reroll_count: state.reroll_count + 1,
                            is_visit: false,
                        },
                        controller,
                        ctx,
                    );
                }
            }
        }
        if let Some(prev) = saved_branches {
            ctx.activity_branches = prev;
        }
    }

    pub(crate) fn begin_reroll_stored_dice(
        &mut self,
        controller: usize,
        any_number: bool,
        context: &mut ResolutionContext,
    ) {
        let source_perm = context.source_permanent();
        let Some(group) = self.battlefield.find(source_perm) else {
            return;
        };
        let rolls = group.state.stored_die_rolls.clone();
        if rolls.is_empty() {
            return;
        }
        if !any_number {
            let indices: Vec<usize> = (0..rolls.len()).collect();
            self.reroll_stored_indices(source_perm, &indices, controller, context);
            return;
        }
        let asker = self.stack_group_asker(context.source);
        self.pending_request = Some(DecisionRequest::ChooseStoredDieRolls {
            seat: controller,
            object: source_perm,
            rolls,
            source_name: asker.source_name,
            text: asker.text,
        });
    }

    pub(crate) fn apply_choose_stored_die_rolls(
        &mut self,
        indices: Vec<usize>,
    ) -> Result<(), DecisionError> {
        let Some(DecisionRequest::ChooseStoredDieRolls { object, rolls, .. }) =
            self.pending_request.clone()
        else {
            return Err(DecisionError::InvalidDecision(
                "Not choosing stored die rolls".to_string(),
            ));
        };
        for (i, &idx) in indices.iter().enumerate() {
            if idx >= rolls.len() || indices[..i].contains(&idx) {
                return Err(DecisionError::InvalidDecision(
                    "Invalid stored die roll index".to_string(),
                ));
            }
        }
        let Some(mut res) = self.pending_resolution.take() else {
            return Err(DecisionError::InvalidDecision(
                "No resolution is waiting for stored die rolls".to_string(),
            ));
        };
        self.decision_log.push(Decision::ChooseStoredDieRolls {
            indices: indices.clone(),
        });
        self.pending_request = None;
        self.reroll_stored_indices(object, &indices, res.controller, &mut res.context);
        self.pending_resolution = Some(res);
        if self.pending_request.is_none() {
            self.continue_resolution();
            self.release_pins();
        }
        Ok(())
    }

    fn reroll_stored_indices(
        &mut self,
        object: crate::object::GroupId,
        indices: &[usize],
        controller: usize,
        context: &mut ResolutionContext,
    ) {
        if indices.is_empty() {
            return;
        }
        let mut sorted = indices.to_vec();
        sorted.sort_unstable();
        sorted.dedup();
        let mut dice = Vec::with_capacity(sorted.len());
        let _ = self.modify_battlefield_state(object, &Qty::ONE, |s| {
            for &idx in sorted.iter().rev() {
                if idx < s.stored_die_rolls.len() {
                    let (sides, _) = s.stored_die_rolls.remove(idx);
                    dice.push(sides);
                }
            }
        });
        dice.reverse();
        if !dice.is_empty() {
            self.begin_die_roll(
                DieRollSpec {
                    roller: controller,
                    dice: &dice,
                    store_on_source: true,
                    ..Default::default()
                },
                controller,
                context,
            );
        }
    }
}
