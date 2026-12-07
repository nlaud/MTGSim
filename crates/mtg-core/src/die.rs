//! Rolling a die, modifiers, results tables, ignored rolls, and stored results (rule 706).

use crate::decision::{Decision, DecisionError, DecisionRequest, DieModifierOption};
use crate::events::{GameEvent, GameEventKind};
use crate::game::Game;
use crate::qty::Qty;
use crate::replacement::collect_active_replacement_effects;
use crate::resolution::ResolutionContext;
use mtg_ir::cost::Cost;
use mtg_ir::effect::{DieResultRow, DieRollModifier, Effect};
use mtg_ir::replacement::ReplacementKind;

/// Which step of die-roll modification is currently active (rule 706.2b).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DieRollPhase {
    /// Step 1: reroll modifiers (rule 706.2b).
    Reroll,
    /// Step 2: add/subtract modifiers (rule 706.2b).
    AddSub,
    /// Step 3: ignore the lowest roll if requested (rule 706.6).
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
}

impl PendingDieRoll {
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

impl Game {
    /// Starts rolling one or more dice for `roller` (rule 706).
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn begin_die_roll(
        &mut self,
        roller: usize,
        dice: &[u32],
        instruction_modifier: i32,
        ignore_lowest: bool,
        results_table: &[DieResultRow],
        effects: &[Effect],
        on_doubles: &[Effect],
        store_on_source: bool,
        reroll_count: u32,
        controller: usize,
        context: &mut ResolutionContext,
    ) {
        if dice.is_empty() {
            return;
        }
        let rolls = dice
            .iter()
            .map(|&sides| {
                let s = sides.max(1);
                let natural = self.rng.next_roll(s as u64) as u32 + 1;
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
                // Each permanent of a pile offers its own change.
                let copies = crate::replacement::replacement_copies(self, &rec);
                if let ReplacementKind::DieRoll {
                    player,
                    modifier,
                    optional,
                    cost,
                } = rec.effect.kind
                    && self.matches_player_filter(&player, rec.controller, roller)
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
            roller,
            dice_spec: dice.to_vec(),
            instruction_modifier,
            ignore_lowest,
            results_table: results_table.to_vec(),
            effects: effects.to_vec(),
            on_doubles: on_doubles.to_vec(),
            store_on_source,
            rolls,
            modifiers,
            phase: DieRollPhase::Reroll,
            reroll_count,
        };
        context.pending_die_roll = Some(state);
        self.advance_die_roll(controller, context);
    }

    /// Advances the pending die roll through reroll modifiers, +/- modifiers, ignoring, and resolution.
    pub(crate) fn advance_die_roll(&mut self, controller: usize, context: &mut ResolutionContext) {
        let Some(mut state) = context.pending_die_roll.take() else {
            return;
        };

        // Step 1: Reroll modifiers first (rule 706.2b).
        if state.phase == DieRollPhase::Reroll {
            let reroll_indices: Vec<usize> = state
                .modifiers
                .iter()
                .enumerate()
                .filter(|(_, m)| !m.used && matches!(m.modifier, DieRollModifier::Reroll))
                .map(|(i, _)| i)
                .collect();
            if !reroll_indices.is_empty() {
                if self.prompt_die_modifiers(&state, &reroll_indices, context.source) {
                    context.pending_die_roll = Some(state);
                    return;
                }
                // Mandatory free reroll: apply immediately to first die.
                let idx = reroll_indices[0];
                state.modifiers[idx].used = true;
                let s = state.rolls[0].sides;
                state.rolls[0].natural = self.rng.next_roll(s as u64) as u32 + 1;
            }
            state.phase = DieRollPhase::AddSub;
        }

        // Step 2: Add/subtract modifiers second (rule 706.2b).
        if state.phase == DieRollPhase::AddSub {
            // Apply all mandatory free +/- modifiers automatically.
            for m in &mut state.modifiers {
                if !m.used
                    && !m.optional
                    && m.cost.is_empty()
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
            if !add_indices.is_empty()
                && self.prompt_die_modifiers(&state, &add_indices, context.source)
            {
                context.pending_die_roll = Some(state);
                return;
            }
            state.phase = DieRollPhase::IgnoreLowest;
        }

        // Step 3: Ignore the lowest roll if requested (rule 706.6).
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
                    let asker = self.stack_group_asker(context.source);
                    let roller = state.roller;
                    context.pending_die_roll = Some(state);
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

        // Step 4: Finalize kept rolls, emit events, store results, and execute effects.
        self.finalize_die_roll(state, controller, context);
    }

    fn prompt_die_modifiers(
        &mut self,
        state: &PendingDieRoll,
        indices: &[usize],
        source: crate::object::GroupId,
    ) -> bool {
        let mut options = Vec::new();
        for &idx in indices {
            let m = &state.modifiers[idx];
            let can_pay = m.cost.is_empty() || self.can_pay_ward_cost(state.roller, &m.cost);
            options.push(DieModifierOption {
                description: PendingDieRoll::describe_modifier(m.modifier),
                source_name: m.source_name.clone(),
                is_reroll: matches!(m.modifier, DieRollModifier::Reroll),
                cost: m.cost.clone(),
                can_pay,
            });
        }
        // Only skip prompting if a single mandatory free modifier exists (already handled for Add).
        if options.len() == 1 && !state.modifiers[indices[0]].optional && options[0].cost.is_empty()
        {
            return false;
        }
        let rolls: Vec<(u32, i32)> = state
            .rolls
            .iter()
            .map(|r| (r.sides, state.entry_total(r)))
            .collect();
        let asker = self.stack_group_asker(source);
        self.pending_request = Some(DecisionRequest::ModifyDieRoll {
            seat: state.roller,
            rolls,
            options,
            mana_abilities: self.mana_ability_actions(state.roller),
            source_name: asker.source_name,
            text: asker.text,
        });
        true
    }

    /// Re-prompts `ModifyDieRoll` after activating a mana ability while modifying a die roll.
    pub(crate) fn resume_die_roll_after_mana(&mut self) {
        let Some(res) = self.pending_resolution.as_ref() else {
            return;
        };
        let Some(ref state) = res.context.pending_die_roll else {
            return;
        };
        let indices: Vec<usize> = state
            .modifiers
            .iter()
            .enumerate()
            .filter(|(_, m)| {
                !m.used
                    && match state.phase {
                        DieRollPhase::Reroll => matches!(m.modifier, DieRollModifier::Reroll),
                        DieRollPhase::AddSub => matches!(m.modifier, DieRollModifier::Add(_)),
                        DieRollPhase::IgnoreLowest => false,
                    }
            })
            .map(|(i, _)| i)
            .collect();
        let state_clone = state.clone();
        let source = res.context.source;
        self.prompt_die_modifiers(&state_clone, &indices, source);
    }

    /// Applies the player's choice of die roll modifier (or `None` to skip this phase).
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
        let Some(mut res) = self.pending_resolution.take() else {
            return Err(DecisionError::InvalidDecision(
                "No resolution is waiting for a die roll".to_string(),
            ));
        };
        let Some(mut state) = res.context.pending_die_roll.take() else {
            self.pending_resolution = Some(res);
            return Err(DecisionError::InvalidDecision(
                "No die roll is pending".to_string(),
            ));
        };

        let matching_indices: Vec<usize> = state
            .modifiers
            .iter()
            .enumerate()
            .filter(|(_, m)| {
                !m.used
                    && match state.phase {
                        DieRollPhase::Reroll => matches!(m.modifier, DieRollModifier::Reroll),
                        DieRollPhase::AddSub => matches!(m.modifier, DieRollModifier::Add(_)),
                        DieRollPhase::IgnoreLowest => false,
                    }
            })
            .map(|(i, _)| i)
            .collect();

        if let Some(opt_idx) = option_index {
            let Some(&mod_idx) = matching_indices.get(opt_idx) else {
                res.context.pending_die_roll = Some(state);
                self.pending_resolution = Some(res);
                return Err(DecisionError::InvalidDecision(
                    "Invalid die modifier option".to_string(),
                ));
            };
            if die_index >= state.rolls.len() {
                res.context.pending_die_roll = Some(state);
                self.pending_resolution = Some(res);
                return Err(DecisionError::InvalidDecision(
                    "Invalid die index".to_string(),
                ));
            }
            let cost = state.modifiers[mod_idx].cost.clone();
            if !cost.is_empty()
                && let Err(e) = self.pay_ward_cost(state.roller, &cost)
            {
                res.context.pending_die_roll = Some(state);
                self.pending_resolution = Some(res);
                return Err(e);
            }
            state.modifiers[mod_idx].used = true;
            match state.modifiers[mod_idx].modifier {
                DieRollModifier::Reroll => {
                    let s = state.rolls[die_index].sides;
                    state.rolls[die_index].natural = self.rng.next_roll(s as u64) as u32 + 1;
                }
                DieRollModifier::Add(delta) => {
                    state.rolls[die_index].add_mod += delta;
                }
            }
        } else {
            // Skipping this phase marks remaining modifiers in this phase as declined/used.
            for idx in matching_indices {
                state.modifiers[idx].used = true;
            }
        }

        self.decision_log.push(Decision::ModifyDieRoll {
            option_index,
            die_index,
        });
        self.pending_request = None;
        res.context.pending_die_roll = Some(state);
        self.advance_die_roll(res.controller, &mut res.context);
        self.pending_resolution = Some(res);
        if self.pending_request.is_none() {
            self.continue_resolution();
            self.release_pins();
        }
        Ok(())
    }

    /// Applies the player's choice of which tied lowest roll to ignore (rule 706.6).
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
        let Some(mut res) = self.pending_resolution.take() else {
            return Err(DecisionError::InvalidDecision(
                "No resolution is waiting to ignore a die roll".to_string(),
            ));
        };
        let Some(mut state) = res.context.pending_die_roll.take() else {
            self.pending_resolution = Some(res);
            return Err(DecisionError::InvalidDecision(
                "No die roll is pending".to_string(),
            ));
        };
        state.rolls[die_index].ignored = true;
        self.decision_log
            .push(Decision::IgnoreDieRoll { die_index });
        self.pending_request = None;
        self.finalize_die_roll(state, res.controller, &mut res.context);
        self.pending_resolution = Some(res);
        if self.pending_request.is_none() {
            self.continue_resolution();
            self.release_pins();
        }
        Ok(())
    }

    fn finalize_die_roll(
        &mut self,
        state: PendingDieRoll,
        controller: usize,
        context: &mut ResolutionContext,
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

        context.last_die_result = Some(sum);

        // Rule 706.8a: store kept results on the source permanent.
        if state.store_on_source && !kept_pairs.is_empty() {
            let source_perm = context.source_permanent();
            let _ = self.modify_battlefield_state(source_perm, &Qty::ONE, |s| {
                s.stored_die_rolls.extend(kept_pairs.iter().copied());
            });
        }

        // Rule 706.5: rolled doubles (all kept results equal when >= 2 dice kept).
        if !state.on_doubles.is_empty()
            && kept_results.len() >= 2
            && kept_results.windows(2).all(|w| w[0] == w[1])
        {
            for eff in &state.on_doubles {
                self.execute_effect(eff, controller, context);
            }
        }

        for eff in &state.effects {
            self.execute_effect(eff, controller, context);
        }

        // Rule 706.3: results table lookup and optional "Roll again." (706.3c).
        if !state.results_table.is_empty() {
            let lookup = sum.max(0) as u32;
            let matched = state
                .results_table
                .iter()
                .find(|row| lookup >= row.min && row.max.is_none_or(|m| lookup <= m))
                .cloned();
            if let Some(row) = matched {
                for eff in &row.effects {
                    self.execute_effect(eff, controller, context);
                }
                if row.roll_again && state.reroll_count < 64 {
                    self.begin_die_roll(
                        state.roller,
                        &state.dice_spec,
                        state.instruction_modifier,
                        state.ignore_lowest,
                        &state.results_table,
                        &state.effects,
                        &state.on_doubles,
                        state.store_on_source,
                        state.reroll_count + 1,
                        controller,
                        context,
                    );
                }
            }
        }
    }

    /// Starts rerolling stored die results on the source permanent (rule 706.8b).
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

    /// Applies the player's choice of which stored die rolls to reroll (rule 706.8b).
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
                controller,
                &dice,
                0,
                false,
                &[],
                &[],
                &[],
                true,
                0,
                controller,
                context,
            );
        }
    }
}
