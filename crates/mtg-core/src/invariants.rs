//! Invariants checker module for Magic: The Gathering game states.
//!
//! Validates structural and rules invariants of a Game after any decision:
//! - Group IDs are unique across all zones.
//! - Every attached_to reference points to a permanent that exists on the battlefield.
//! - Every permanent has computed characteristics without panic.
//! - No permanent that is not a creature died to zero toughness.
//! - The stack and pending triggers make progress (detects soft locks).
//! - Every DecisionRequest has at least one legal answer.
//! - Counted quantities are never negative.
//! - Seat view and full view build without panic and agree with the game state.

use crate::combat::DamageAssignment;
use crate::decision::{BlockAssignment, Decision, DecisionRequest, PriorityAction};
use crate::game::Game;
use crate::object::{Group, GroupId};
use crate::qty::Qty;
use crate::rng::Rng;
use crate::turn::Step;
use mtg_ir::card_type::CardType;
use mtg_ir::keyword::KeywordId;
use mtg_ir::mana::ManaColor;
use std::collections::{HashMap, HashSet};
use std::panic::{AssertUnwindSafe, catch_unwind};
use thiserror::Error;

/// Violations of game invariants.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum InvariantError {
    #[error("duplicate group id across zones: {id} found in {zone1} and {zone2}")]
    DuplicateGroupId {
        id: GroupId,
        zone1: String,
        zone2: String,
    },
    #[error(
        "attached_to points to non-existent permanent: attachment {attachment}, target {target}"
    )]
    DanglingAttachment {
        attachment: GroupId,
        target: GroupId,
    },
    #[error("computing characteristics panicked for group {0}")]
    CharacteristicsPanic(GroupId),
    #[error("non-creature permanent '{name}' (id {id}) died to zero toughness")]
    NonCreatureDiedToZeroToughness { id: GroupId, name: String },
    #[error("soft lock detected: {trigger_desc} (count {count})")]
    SoftLock { trigger_desc: String, count: usize },
    #[error("decision request has no legal answers: {0}")]
    NoLegalDecision(String),
    #[error("counted quantity is negative: {context}")]
    NegativeQuantity { context: String },
    #[error(
        "attachment {attachment} lost its host after a combat declaration (was attached to {was})"
    )]
    AttachmentLostInCombat { attachment: GroupId, was: GroupId },
    #[error("noncreature artifact token '{name}' (id {id}) is a creature")]
    ArtifactTokenIsCreature { id: GroupId, name: String },
    #[error("effect leaked past its target: {0}")]
    EffectScopeLeak(String),
    #[error("optional ('you may') trigger from {source_name} resolved without asking the player")]
    OptionalTriggerNotAsked { source_name: String },
    #[error("view construction panicked: {0}")]
    ViewPanic(String),
    #[error("view disagrees with game state: {0}")]
    ViewDisagreement(String),
}

/// Snapshot of a battlefield permanent to track across decisions.
#[derive(Clone, Debug)]
pub struct PermanentSnapshot {
    pub name: String,
    pub is_creature_in_def: bool,
}

/// Stateful invariants checker that tracks progress and zone transitions between decisions.
#[derive(Clone, Debug, Default)]
pub struct InvariantsChecker {
    pub prev_battlefield: HashMap<GroupId, PermanentSnapshot>,
    pub consecutive_priority_passes: usize,
    pub last_step: Option<Step>,
    pub last_turn: Option<u32>,
    pub last_stack_size: usize,
    pub seen_pass_trigger_fingerprints: HashMap<String, usize>,
    /// Attachment group id to the group id it was attached to, before the last decision.
    pub prev_attachments: HashMap<GroupId, GroupId>,
    /// Per permanent: (is creature, has haste) before the last decision.
    pub prev_traits: HashMap<GroupId, (bool, bool)>,
    /// Stack objects that are optional triggered abilities, with the source name.
    pub prev_optional_stack: HashMap<GroupId, String>,
    /// Number of log events already inspected.
    pub log_cursor: usize,
}

const ARTIFACT_TOKEN_SUBTYPES: [&str; 9] = [
    "Treasure",
    "Clue",
    "Food",
    "Blood",
    "Gold",
    "Map",
    "Powerstone",
    "Junk",
    "Incubator",
];

impl InvariantsChecker {
    pub fn new() -> Self {
        Self::default()
    }

    /// Seeds the initial battlefield snapshot before the first decision is executed.
    pub fn seed_battlefield(&mut self, game: &Game) {
        self.snapshot_extra(game);
        self.prev_battlefield.clear();
        for g in &game.battlefield.groups {
            let is_creature_in_def = game.get_card_def(&g.state.kind).is_some_and(|d| {
                d.faces
                    .iter()
                    .any(|f| f.card_types.contains(&CardType::Creature))
            });
            let name = game
                .get_card_def(&g.state.kind)
                .map(|d| d.name.clone())
                .unwrap_or_else(|| format!("{}", g.id));
            self.prev_battlefield.insert(
                g.id,
                PermanentSnapshot {
                    name,
                    is_creature_in_def,
                },
            );
        }
    }

    fn snapshot_extra(&mut self, game: &Game) {
        self.prev_attachments.clear();
        self.prev_traits.clear();
        self.prev_optional_stack.clear();
        self.log_cursor = game.log_events.len();
        for g in &game.battlefield.groups {
            if let Some(host) = g.state.attached_to {
                self.prev_attachments.insert(g.id, host);
            }
            if let Ok(chars) = catch_unwind(AssertUnwindSafe(|| game.compute_characteristics(g))) {
                self.prev_traits.insert(
                    g.id,
                    (
                        chars.card_types.contains(&CardType::Creature),
                        chars.keywords.contains(&KeywordId::Haste),
                    ),
                );
            }
        }
        for g in &game.stack.runs {
            if let crate::object::ObjectKind::Ability(a) = &g.state.kind {
                if let Some(mtg_ir::Ability::Triggered(t)) = &a.ability {
                    if t.optional {
                        let name = game
                            .get_card_def(&crate::object::ObjectKind::Card(
                                a.source_card_id.clone().unwrap_or_default(),
                            ))
                            .map(|d| d.name.clone())
                            .unwrap_or_else(|| format!("{}", a.source_group_id));
                        self.prev_optional_stack.insert(g.id, name);
                    }
                }
            }
        }
    }

    /// Invariants that compare the state before and after a decision.
    fn check_transitions(
        &self,
        game: &Game,
        decision: Option<&Decision>,
    ) -> Result<(), InvariantError> {
        // A noncreature artifact token (Treasure, Clue, Food, ...) is never a creature.
        for g in &game.battlefield.groups {
            let chars = game.compute_characteristics(g);
            if chars.card_types.contains(&CardType::Creature)
                && chars.subtypes.iter().any(|s| {
                    ARTIFACT_TOKEN_SUBTYPES
                        .iter()
                        .any(|t| s.eq_ignore_ascii_case(t))
                })
                && !(matches!(g.state.kind, crate::object::ObjectKind::Card(_))
                    && game
                        .get_card_def(&g.state.kind)
                        .is_some_and(|d| d.face.card_types.contains(&CardType::Creature)))
            {
                return Err(InvariantError::ArtifactTokenIsCreature {
                    id: g.id,
                    name: chars.name,
                });
            }
        }

        // A created artifact token (Treasure, Clue, ...) must still be on the battlefield:
        // a 0/0 creature version dies at once and leaves nothing behind.
        for ev in game.log_events.iter().skip(self.log_cursor) {
            if let crate::game::LogEvent::CreateTokens { name, .. } = ev {
                let first = name.split_whitespace().next().unwrap_or("");
                if let Some(sub) = ARTIFACT_TOKEN_SUBTYPES
                    .iter()
                    .find(|t| t.eq_ignore_ascii_case(first))
                {
                    let present = game.battlefield.groups.iter().any(|g| {
                        game.compute_characteristics(g)
                            .subtypes
                            .iter()
                            .any(|s| s.eq_ignore_ascii_case(sub))
                    });
                    if !present {
                        return Err(InvariantError::ArtifactTokenIsCreature {
                            id: GroupId(0),
                            name: format!("{name} (created but not on the battlefield)"),
                        });
                    }
                }
            }
        }

        // Equipment and Auras stay attached when their creature attacks or blocks.
        if matches!(
            decision,
            Some(Decision::DeclareAttackers { .. } | Decision::DeclareBlockers { .. })
        ) {
            for (att, was) in &self.prev_attachments {
                match game.battlefield.groups.iter().find(|g| g.id == *att) {
                    Some(g) if g.state.attached_to.is_some() => {}
                    _ => {
                        return Err(InvariantError::AttachmentLostInCombat {
                            attachment: *att,
                            was: *was,
                        });
                    }
                }
            }
        }

        // An effect with one target must not change other permanents: many noncreature
        // permanents turning into creatures or gaining haste in one decision is a leak.
        let mut animated = Vec::new();
        let mut hasted = Vec::new();
        for g in &game.battlefield.groups {
            let Some((was_creature, was_haste)) = self.prev_traits.get(&g.id) else {
                continue;
            };
            let printed_creature = game
                .get_card_def(&g.state.kind)
                .is_some_and(|d| d.face.card_types.contains(&CardType::Creature));
            if printed_creature {
                continue;
            }
            let chars = game.compute_characteristics(g);
            if !was_creature && chars.card_types.contains(&CardType::Creature) {
                animated.push(chars.name.clone());
            }
            if !was_haste && chars.keywords.contains(&KeywordId::Haste) {
                hasted.push(chars.name.clone());
            }
        }
        if animated.len() >= 3 {
            return Err(InvariantError::EffectScopeLeak(format!(
                "{} noncreature permanents became creatures at once: {}",
                animated.len(),
                animated.join(", ")
            )));
        }
        if hasted.len() >= 3 {
            return Err(InvariantError::EffectScopeLeak(format!(
                "{} noncreature permanents gained haste at once: {}",
                hasted.len(),
                hasted.join(", ")
            )));
        }

        // A "you may" trigger leaves the stack only after the player was asked.
        if matches!(decision, Some(Decision::PassPriority)) {
            for (id, name) in &self.prev_optional_stack {
                if !game.stack.runs.iter().any(|g| g.id == *id) {
                    return Err(InvariantError::OptionalTriggerNotAsked {
                        source_name: name.clone(),
                    });
                }
            }
        }
        Ok(())
    }

    /// Checks all game invariants after a decision has been submitted.
    pub fn check_after_decision(
        &mut self,
        game: &Game,
        decision: Option<&Decision>,
    ) -> Result<(), InvariantError> {
        // 1. Run all stateless invariants first.
        check_game_invariants(game)?;
        self.check_transitions(game, decision)?;

        // 2. Check that no permanent that is not a creature died to zero toughness.
        // Check current battlefield:
        for g in &game.battlefield.groups {
            let is_creature_in_def = game.get_card_def(&g.state.kind).is_some_and(|d| {
                d.faces
                    .iter()
                    .any(|f| f.card_types.contains(&CardType::Creature))
            });
            if !is_creature_in_def {
                let chars = game.compute_characteristics(g);
                if chars.card_types.contains(&CardType::Creature)
                    && chars.toughness.unwrap_or(0) <= 0
                {
                    let name = game
                        .get_card_def(&g.state.kind)
                        .map(|d| d.name.clone())
                        .unwrap_or_else(|| format!("{}", g.id));
                    return Err(InvariantError::NonCreatureDiedToZeroToughness { id: g.id, name });
                }
            }
        }

        // Update battlefield tracking for next check
        self.seed_battlefield(game);

        // 3. Progress check (detect soft lock on priority passes)
        let current_stack_size: usize = game
            .stack
            .runs
            .iter()
            .map(|g| g.qty.to_i64().unwrap_or(1).max(1) as usize)
            .sum();

        if let Some(Decision::PassPriority) = decision {
            self.consecutive_priority_passes += 1;
            let step_changed =
                self.last_step != Some(game.step) || self.last_turn != Some(game.turn_number);

            if step_changed {
                self.consecutive_priority_passes = 1;
                self.seen_pass_trigger_fingerprints.clear();
            } else if current_stack_size < self.last_stack_size {
                // Something on the stack resolved, which is progress: a stack of several
                // objects takes two passes for each one.
                self.consecutive_priority_passes = 1;
                self.seen_pass_trigger_fingerprints.clear();
            } else {
                if current_stack_size > self.last_stack_size {
                    return Err(InvariantError::SoftLock {
                        trigger_desc: format!(
                            "stack grew from {} to {} on PassPriority",
                            self.last_stack_size, current_stack_size
                        ),
                        count: self.consecutive_priority_passes,
                    });
                }

                for trigger in &game.pending_triggers {
                    let key = format!(
                        "{}:{}:{:?}",
                        trigger.source_group_id, trigger.ability_index, trigger.source_card_id
                    );
                    let count = self
                        .seen_pass_trigger_fingerprints
                        .entry(key.clone())
                        .or_insert(0);
                    *count += 1;
                    if *count >= 3 {
                        return Err(InvariantError::SoftLock {
                            trigger_desc: format!("repeated trigger firing: {key}"),
                            count: *count,
                        });
                    }
                }

                if self.consecutive_priority_passes > 2 * game.players.len()
                    && current_stack_size > 0
                {
                    return Err(InvariantError::SoftLock {
                        trigger_desc:
                            "priority passed repeatedly without stack resolving or step advancing"
                                .to_string(),
                        count: self.consecutive_priority_passes,
                    });
                }
            }
        } else if decision.is_some() {
            self.consecutive_priority_passes = 0;
            self.seen_pass_trigger_fingerprints.clear();
        }

        self.last_step = Some(game.step);
        self.last_turn = Some(game.turn_number);
        self.last_stack_size = current_stack_size;

        Ok(())
    }
}

/// Returns all groups across all zones in the game.
fn all_groups_with_locations(game: &Game) -> Vec<(&Group, String)> {
    let mut groups = Vec::new();

    for g in &game.battlefield.groups {
        groups.push((g, "battlefield".to_string()));
    }
    for g in &game.stack.runs {
        groups.push((g, "stack".to_string()));
    }
    for g in &game.exile.groups {
        groups.push((g, "exile".to_string()));
    }
    for g in &game.command.groups {
        groups.push((g, "command".to_string()));
    }

    for p in &game.players {
        let seat = p.seat;
        for g in &p.hand.groups {
            groups.push((g, format!("hand(seat {seat})")));
        }
        for g in &p.library.runs {
            groups.push((g, format!("library(seat {seat})")));
        }
        for g in &p.graveyard.runs {
            groups.push((g, format!("graveyard(seat {seat})")));
        }
    }

    groups
}

/// Checks all stateless invariants of a game state.
pub fn check_game_invariants(game: &Game) -> Result<(), InvariantError> {
    let all = all_groups_with_locations(game);

    // 1. Group IDs are unique across all zones
    let mut seen_ids: HashMap<GroupId, String> = HashMap::new();
    for (g, loc) in &all {
        if let Some(prev_loc) = seen_ids.insert(g.id, loc.clone()) {
            return Err(InvariantError::DuplicateGroupId {
                id: g.id,
                zone1: prev_loc,
                zone2: loc.clone(),
            });
        }
    }

    // 2. Every attached_to points to a permanent that exists on the battlefield
    let battlefield_ids: HashSet<GroupId> = game.battlefield.groups.iter().map(|g| g.id).collect();
    for (g, _) in &all {
        if let Some(target_id) = g.state.attached_to {
            if !battlefield_ids.contains(&target_id) {
                return Err(InvariantError::DanglingAttachment {
                    attachment: g.id,
                    target: target_id,
                });
            }
        }
    }

    // 3. Every permanent has computed characteristics without panic
    for g in &game.battlefield.groups {
        let id = g.id;
        let res = catch_unwind(AssertUnwindSafe(|| game.compute_characteristics(g)));
        if res.is_err() {
            return Err(InvariantError::CharacteristicsPanic(id));
        }
    }

    // 4. Counted quantities are never negative
    for (g, loc) in &all {
        if g.qty.is_negative() {
            return Err(InvariantError::NegativeQuantity {
                context: format!("group {} in {loc} has negative qty {}", g.id, g.qty),
            });
        }
        for (counter_kind, count) in &g.state.counters {
            if count.is_negative() {
                return Err(InvariantError::NegativeQuantity {
                    context: format!(
                        "group {} in {loc} has negative counter {counter_kind:?}: {count}",
                        g.id
                    ),
                });
            }
        }
        if g.state.marked_damage < 0 {
            return Err(InvariantError::NegativeQuantity {
                context: format!(
                    "group {} in {loc} has negative marked damage {}",
                    g.id, g.state.marked_damage
                ),
            });
        }
    }

    for p in &game.players {
        if p.hand.total_count().is_negative() {
            return Err(InvariantError::NegativeQuantity {
                context: format!("seat {} hand count is negative", p.seat),
            });
        }
        if p.library.total_count().is_negative() {
            return Err(InvariantError::NegativeQuantity {
                context: format!("seat {} library count is negative", p.seat),
            });
        }
        if p.graveyard.total_count().is_negative() {
            return Err(InvariantError::NegativeQuantity {
                context: format!("seat {} graveyard count is negative", p.seat),
            });
        }
        for color in [
            ManaColor::White,
            ManaColor::Blue,
            ManaColor::Black,
            ManaColor::Red,
            ManaColor::Green,
            ManaColor::Colorless,
        ] {
            if p.mana_pool.get(color).is_negative() {
                return Err(InvariantError::NegativeQuantity {
                    context: format!("seat {} mana pool {color:?} is negative", p.seat),
                });
            }
        }
    }

    // 5. Every DecisionRequest has at least one legal answer
    if let Some(req) = &game.pending_request {
        check_decision_request_has_legal_answer(game, req)?;
    }

    // 6. Seat view and full view build without panic and agree with the game state
    let full_res = catch_unwind(AssertUnwindSafe(|| game.full_view()));
    let full_view =
        full_res.map_err(|e| InvariantError::ViewPanic(format!("full_view panicked: {e:?}")))?;

    if full_view.battlefield.len() != game.battlefield.groups.len() {
        return Err(InvariantError::ViewDisagreement(format!(
            "full_view battlefield count {} != game {}",
            full_view.battlefield.len(),
            game.battlefield.groups.len()
        )));
    }
    if full_view.stack.len() != game.stack.runs.len() {
        return Err(InvariantError::ViewDisagreement(format!(
            "full_view stack count {} != game {}",
            full_view.stack.len(),
            game.stack.runs.len()
        )));
    }
    if full_view.turn_number != game.turn_number {
        return Err(InvariantError::ViewDisagreement(format!(
            "full_view turn {} != game {}",
            full_view.turn_number, game.turn_number
        )));
    }
    if full_view.step != game.step {
        return Err(InvariantError::ViewDisagreement(format!(
            "full_view step {:?} != game {:?}",
            full_view.step, game.step
        )));
    }
    if full_view.phase != game.phase {
        return Err(InvariantError::ViewDisagreement(format!(
            "full_view phase {:?} != game {:?}",
            full_view.phase, game.phase
        )));
    }

    for seat in 0..game.players.len() {
        let seat_res = catch_unwind(AssertUnwindSafe(|| game.seat_view(seat)));
        let seat_view = seat_res
            .map_err(|e| InvariantError::ViewPanic(format!("seat_view({seat}) panicked: {e:?}")))?;

        if seat_view.battlefield.len() != game.battlefield.groups.len() {
            return Err(InvariantError::ViewDisagreement(format!(
                "seat_view({seat}) battlefield count {} != game {}",
                seat_view.battlefield.len(),
                game.battlefield.groups.len()
            )));
        }
        if seat_view.stack.len() != game.stack.runs.len() {
            return Err(InvariantError::ViewDisagreement(format!(
                "seat_view({seat}) stack count {} != game {}",
                seat_view.stack.len(),
                game.stack.runs.len()
            )));
        }
        if seat_view.turn_number != game.turn_number {
            return Err(InvariantError::ViewDisagreement(format!(
                "seat_view({seat}) turn {} != game {}",
                seat_view.turn_number, game.turn_number
            )));
        }
        if seat_view.step != game.step {
            return Err(InvariantError::ViewDisagreement(format!(
                "seat_view({seat}) step {:?} != game {:?}",
                seat_view.step, game.step
            )));
        }
        if seat_view.phase != game.phase {
            return Err(InvariantError::ViewDisagreement(format!(
                "seat_view({seat}) phase {:?} != game {:?}",
                seat_view.phase, game.phase
            )));
        }

        for g_view in &seat_view.battlefield {
            // A creature with haste is not shown as summoning sick
            if g_view.state.effective_keywords.contains(&KeywordId::Haste)
                && g_view.state.summoning_sick
            {
                return Err(InvariantError::ViewDisagreement(format!(
                    "permanent {} has haste but is shown as summoning sick in seat_view({seat})",
                    g_view.id
                )));
            }

            if g_view.state.card_types.contains(&CardType::Creature) {
                if let Some(g) = game.battlefield.find(g_view.id) {
                    let chars = game.compute_characteristics(g);
                    if g_view.state.effective_power != chars.power {
                        return Err(InvariantError::ViewDisagreement(format!(
                            "permanent {} power in view ({:?}) != computed ({:?})",
                            g_view.id, g_view.state.effective_power, chars.power
                        )));
                    }
                    if g_view.state.effective_toughness != chars.toughness {
                        return Err(InvariantError::ViewDisagreement(format!(
                            "permanent {} toughness in view ({:?}) != computed ({:?})",
                            g_view.id, g_view.state.effective_toughness, chars.toughness
                        )));
                    }
                }
            }
        }
    }

    Ok(())
}

/// Checks that a DecisionRequest can be answered legally by the player.
pub fn check_decision_request_has_legal_answer(
    game: &Game,
    req: &DecisionRequest,
) -> Result<(), InvariantError> {
    match req {
        DecisionRequest::Mulligan { .. } => Ok(()),
        DecisionRequest::LondonMulliganBottom { count, cards, .. } => {
            if cards.len() < *count {
                Err(InvariantError::NoLegalDecision(format!(
                    "LondonMulliganBottom requires {count} cards, but only {} provided",
                    cards.len()
                )))
            } else {
                Ok(())
            }
        }
        DecisionRequest::Priority { .. } => Ok(()),
        DecisionRequest::DiscardToHandSize { count, cards, .. } => {
            if cards.len() < *count {
                Err(InvariantError::NoLegalDecision(format!(
                    "DiscardToHandSize requires {count} cards, but only {} provided",
                    cards.len()
                )))
            } else {
                Ok(())
            }
        }
        DecisionRequest::ChooseTargets {
            targets,
            legal_choices,
            ..
        } => {
            if targets.len() != legal_choices.len() {
                return Err(InvariantError::NoLegalDecision(
                    "ChooseTargets targets count does not match legal_choices count".into(),
                ));
            }
            for (i, spec) in targets.iter().enumerate() {
                if spec.count > 0 && legal_choices[i].is_empty() {
                    return Err(InvariantError::NoLegalDecision(format!(
                        "ChooseTargets spec {i} requires {} targets, but legal_choices is empty",
                        spec.count
                    )));
                }
            }
            Ok(())
        }
        DecisionRequest::PayMana {
            can_auto_pay,
            mana_abilities,
            remaining,
            mana_pool,
            ..
        } => {
            // A payment that can't be finished can still be backed out of with CancelCast,
            // which puts the game back as it was before the spell or ability was started.
            if *can_auto_pay
                || !mana_abilities.is_empty()
                || mana_pool.can_pay(remaining)
                || game.cast_checkpoint.is_some()
            {
                Ok(())
            } else {
                Err(InvariantError::NoLegalDecision(
                    "PayMana cannot auto-pay, has no mana abilities, and mana pool is empty".into(),
                ))
            }
        }
        DecisionRequest::ChooseColorChoice { options, .. } => {
            if options.is_empty() {
                Err(InvariantError::NoLegalDecision(
                    "ChooseColorChoice has empty options".into(),
                ))
            } else {
                Ok(())
            }
        }
        DecisionRequest::DeclareAttackers { .. } => Ok(()),
        DecisionRequest::DeclareBlockers { .. } => Ok(()),
        DecisionRequest::AssignCombatDamage { choices, .. } => {
            for c in choices {
                if c.power > 0 && c.blockers.is_empty() && !c.trample {
                    return Err(InvariantError::NoLegalDecision(
                        "AssignCombatDamage has damage to assign but no targets".into(),
                    ));
                }
            }
            Ok(())
        }
        DecisionRequest::OrderTriggers { .. } => Ok(()),
        DecisionRequest::ChooseReplacement { options, .. } => {
            if options.is_empty() {
                Err(InvariantError::NoLegalDecision(
                    "ChooseReplacement has empty options".into(),
                ))
            } else {
                Ok(())
            }
        }
        DecisionRequest::ChooseModes {
            min_modes, modes, ..
        } => {
            if modes.len() < *min_modes {
                Err(InvariantError::NoLegalDecision(format!(
                    "ChooseModes requires min {min_modes} modes, but only {} available",
                    modes.len()
                )))
            } else {
                Ok(())
            }
        }
        DecisionRequest::ChooseX { min, max, .. } => {
            if let Some(max) = max {
                if min > max {
                    return Err(InvariantError::NoLegalDecision(format!(
                        "ChooseX min {min} > max {max}"
                    )));
                }
            }
            Ok(())
        }
        DecisionRequest::ChooseSacrifice { count, options, .. } => {
            let total: Qty = options
                .iter()
                .map(|(_, q)| q.clone())
                .fold(Qty::ZERO, |a, b| &a + &b);
            if &total < count {
                Err(InvariantError::NoLegalDecision(format!(
                    "ChooseSacrifice requires {count} permanents, but only {total} available"
                )))
            } else {
                Ok(())
            }
        }
        DecisionRequest::ChooseCrew { power, options, .. } => {
            let total: i64 = options
                .iter()
                .map(|(_, q, p)| q.to_i64().unwrap_or(1) * i64::from(*p))
                .sum();
            if total < i64::from(*power) {
                Err(InvariantError::NoLegalDecision(format!(
                    "ChooseCrew needs power {power}, but only {total} available"
                )))
            } else {
                Ok(())
            }
        }
        DecisionRequest::ChooseOptional { .. }
        | DecisionRequest::PayWard { .. }
        | DecisionRequest::PayUnless { .. }
        | DecisionRequest::ChooseCopy { .. } => Ok(()),
        DecisionRequest::ChooseFace { options, .. } => {
            if options.is_empty() {
                Err(InvariantError::NoLegalDecision(
                    "ChooseFace has empty options".into(),
                ))
            } else {
                Ok(())
            }
        }
        DecisionRequest::GameOver(_) => Ok(()),
    }
}

/// Generates a valid legal decision for the pending request, prioritizing active choices.
pub fn generate_legal_decision(game: &Game, rng: &mut Rng) -> Option<Decision> {
    let req = game.pending_request.as_ref()?;

    match req {
        DecisionRequest::Mulligan { .. } => Some(Decision::Keep),
        DecisionRequest::LondonMulliganBottom { cards, count, .. } => {
            if cards.len() < *count {
                None
            } else {
                let card_ids: Vec<GroupId> = cards.iter().take(*count).copied().collect();
                Some(Decision::LondonMulliganBottom { card_ids })
            }
        }
        DecisionRequest::Priority { actions, .. } => {
            if actions.is_empty() {
                return Some(Decision::PassPriority);
            }

            let mut casts = Vec::new();
            let mut activates = Vec::new();
            let mut lands = Vec::new();

            for a in actions {
                match a {
                    PriorityAction::CastSpell { .. } => casts.push(a),
                    PriorityAction::ActivateAbility { .. } => activates.push(a),
                    PriorityAction::PlayLand { .. } => lands.push(a),
                }
            }

            // Weighted random selection: 75% action, 25% pass
            let take_action = rng.next_bounded(4) != 0;
            if take_action {
                let chosen = if !casts.is_empty() && rng.next_bounded(2) == 0 {
                    let idx = rng.next_bounded(casts.len() as u64) as usize;
                    casts[idx]
                } else if !activates.is_empty() && rng.next_bounded(2) == 0 {
                    let idx = rng.next_bounded(activates.len() as u64) as usize;
                    activates[idx]
                } else if !lands.is_empty() {
                    let idx = rng.next_bounded(lands.len() as u64) as usize;
                    lands[idx]
                } else {
                    let idx = rng.next_bounded(actions.len() as u64) as usize;
                    &actions[idx]
                };

                match chosen {
                    PriorityAction::PlayLand { group_id } => Some(Decision::PlayLand {
                        group_id: *group_id,
                    }),
                    PriorityAction::CastSpell { group_id } => Some(Decision::CastSpell {
                        group_id: *group_id,
                    }),
                    PriorityAction::ActivateAbility {
                        group_id,
                        ability_index,
                        ..
                    } => Some(Decision::ActivateAbility {
                        group_id: *group_id,
                        ability_index: *ability_index,
                        qty: Qty::ONE,
                        color_choices: None,
                    }),
                }
            } else {
                Some(Decision::PassPriority)
            }
        }
        DecisionRequest::DiscardToHandSize { cards, count, .. } => {
            if cards.len() < *count {
                None
            } else {
                let card_ids: Vec<GroupId> = cards.iter().take(*count).copied().collect();
                Some(Decision::Discard { card_ids })
            }
        }
        DecisionRequest::ChooseTargets {
            targets,
            legal_choices,
            ..
        } => {
            if targets.len() != legal_choices.len() {
                return None;
            }
            let mut chosen = Vec::new();
            for (i, spec) in targets.iter().enumerate() {
                if spec.count == 0 {
                    continue;
                }
                if legal_choices[i].is_empty() {
                    return None;
                }
                // Each slot of a "two target" spell wants a different object (rule 115.3).
                let fresh: Vec<_> = legal_choices[i]
                    .iter()
                    .filter(|c| !chosen.contains(*c))
                    .copied()
                    .collect();
                let pool = if fresh.is_empty() {
                    &legal_choices[i]
                } else {
                    &fresh
                };
                let idx = rng.next_bounded(pool.len() as u64) as usize;
                chosen.push(pool[idx]);
            }
            Some(Decision::ChooseTargets { targets: chosen })
        }
        DecisionRequest::PayMana {
            can_auto_pay,
            mana_abilities,
            ..
        } => {
            if *can_auto_pay {
                Some(Decision::PayMana { auto: true })
            } else if !mana_abilities.is_empty() {
                let idx = rng.next_bounded(mana_abilities.len() as u64) as usize;
                match &mana_abilities[idx] {
                    PriorityAction::ActivateAbility {
                        group_id,
                        ability_index,
                        ..
                    } => Some(Decision::ActivateAbility {
                        group_id: *group_id,
                        ability_index: *ability_index,
                        qty: Qty::ONE,
                        color_choices: None,
                    }),
                    _ => Some(Decision::CancelCast),
                }
            } else {
                Some(Decision::CancelCast)
            }
        }
        DecisionRequest::ChooseColorChoice {
            options, amount, ..
        } => {
            if options.is_empty() {
                None
            } else {
                // While paying, pick a color the cost still needs, as a player would: a random
                // color can leave the cost unpayable.
                let needed = game.pending_cast.as_ref().map(|p| {
                    crate::mana_payment::unpaid_part(&game.players[p.seat].mana_pool, &p.cost)
                });
                let wanted = needed.and_then(|rem| {
                    options.iter().position(|c| match c {
                        ManaColor::White => rem.white > 0,
                        ManaColor::Blue => rem.blue > 0,
                        ManaColor::Black => rem.black > 0,
                        ManaColor::Red => rem.red > 0,
                        ManaColor::Green => rem.green > 0,
                        ManaColor::Colorless => rem.colorless > 0,
                    })
                });
                let idx = wanted.unwrap_or_else(|| rng.next_bounded(options.len() as u64) as usize);
                Some(Decision::ChooseColorChoice {
                    choices: vec![(options[idx], amount.clone())],
                })
            }
        }
        DecisionRequest::DeclareAttackers {
            legal_attackers,
            defenders,
            ..
        } => {
            let mut attacks = Vec::new();
            if !legal_attackers.is_empty() && !defenders.is_empty() {
                for &att in legal_attackers {
                    if rng.next_bounded(2) == 1 {
                        let def_idx = rng.next_bounded(defenders.len() as u64) as usize;
                        attacks.push((att, Qty::ONE, defenders[def_idx]));
                    }
                }
            }
            Some(Decision::DeclareAttackers { attacks })
        }
        DecisionRequest::DeclareBlockers {
            legal_blockers,
            attackers,
            ..
        } => {
            let mut blocks = Vec::new();
            if !legal_blockers.is_empty() && !attackers.is_empty() {
                for &blk in legal_blockers {
                    if rng.next_bounded(2) == 1 {
                        let att_idx = rng.next_bounded(attackers.len() as u64) as usize;
                        blocks.push(BlockAssignment {
                            blocker: blk,
                            blockers: Qty::ONE,
                            attacker: attackers[att_idx],
                            attackers: Qty::ONE,
                            with_block: None,
                        });
                    }
                }
            }
            Some(Decision::DeclareBlockers { blocks })
        }
        DecisionRequest::AssignCombatDamage { choices, .. } => {
            let assignments: Vec<DamageAssignment> =
                choices.iter().map(|c| c.suggested.clone()).collect();
            Some(Decision::AssignCombatDamage { assignments })
        }
        DecisionRequest::OrderTriggers { groups, .. } => {
            let order: Vec<usize> = (0..groups.len()).collect();
            Some(Decision::OrderTriggers { order })
        }
        DecisionRequest::ChooseReplacement { options, .. } => {
            if options.is_empty() {
                None
            } else {
                let idx = rng.next_bounded(options.len() as u64) as usize;
                Some(Decision::ChooseReplacement { option_index: idx })
            }
        }
        DecisionRequest::ChooseModes {
            min_modes,
            modes,
            legal_modes,
            ..
        } => {
            let mut pool: Vec<usize> = if legal_modes.is_empty() {
                (0..modes.len()).collect()
            } else {
                legal_modes.clone()
            };
            if pool.len() < *min_modes {
                None
            } else {
                let mut chosen = Vec::new();
                let needed = (*min_modes).max(1);
                for _ in 0..needed {
                    if pool.is_empty() {
                        break;
                    }
                    let pick = rng.next_bounded(pool.len() as u64) as usize;
                    chosen.push(pool.remove(pick));
                }
                Some(Decision::ChooseModes { modes: chosen })
            }
        }
        DecisionRequest::ChooseX { min, max, .. } => {
            let min_val = min.to_i64().unwrap_or(0);
            let max_val = max.as_ref().and_then(|m| m.to_i64()).unwrap_or(min_val + 2);
            let val = if max_val >= min_val {
                min_val + (rng.next_bounded((max_val - min_val + 1) as u64) as i64)
            } else {
                min_val
            };
            Some(Decision::ChooseX {
                x_value: Qty::from(val),
            })
        }
        DecisionRequest::ChooseSacrifice { count, options, .. } => {
            let needed = count.to_i64().unwrap_or(1);
            let mut choices = Vec::new();
            let mut so_far = 0i64;
            for (gid, qty) in options {
                if so_far >= needed {
                    break;
                }
                let q = qty.to_i64().unwrap_or(1);
                let take = (needed - so_far).min(q);
                choices.push((*gid, Qty::from(take)));
                so_far += take;
            }
            if so_far < needed {
                None
            } else {
                Some(Decision::ChooseSacrifice { choices })
            }
        }
        DecisionRequest::ChooseFace { options, .. } => {
            if options.is_empty() {
                None
            } else {
                let idx = rng.next_bounded(options.len() as u64) as usize;
                Some(Decision::ChooseFace { choice_index: idx })
            }
        }
        DecisionRequest::ChooseCrew { power, options, .. } => {
            let mut choices = Vec::new();
            let mut total = 0i64;
            for (gid, qty, p) in options {
                if total >= i64::from(*power) {
                    break;
                }
                let per = i64::from(*p).max(1);
                let have = qty.to_i64().unwrap_or(1);
                let need = (i64::from(*power) - total + per - 1) / per;
                let take = need.min(have);
                choices.push((*gid, Qty::from(take)));
                total += take * i64::from(*p);
            }
            if total < i64::from(*power) {
                None
            } else {
                Some(Decision::ChooseCrew { choices })
            }
        }
        DecisionRequest::ChooseOptional { .. } => Some(Decision::ChooseOptional {
            accept: rng.next_bounded(2) == 0,
        }),
        DecisionRequest::PayWard { .. } => Some(Decision::PayWard {
            pay: rng.next_bounded(2) == 0,
        }),
        DecisionRequest::PayUnless { .. } => Some(Decision::PayUnless {
            pay: rng.next_bounded(2) == 0,
        }),
        DecisionRequest::ChooseCopy { candidates, .. } => {
            let pick = rng.next_bounded(candidates.len() as u64 + 1) as usize;
            Some(Decision::ChooseCopy {
                choice: candidates.get(pick).copied(),
            })
        }
        DecisionRequest::GameOver(_) => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::SimpleCatalog;
    use crate::object::{ObjectState, PlayerId};
    use crate::replay::FormatConfig;
    use std::sync::Arc;

    fn make_test_game() -> Game {
        let mut catalog = SimpleCatalog::new();
        catalog.add(crate::CardDef::new(
            "test-land",
            "Test Land",
            vec![CardType::Land],
        ));
        catalog.add(crate::CardDef::new(
            "test-creature",
            "Test Creature",
            vec![CardType::Creature],
        ));
        let catalog = Arc::new(catalog);

        let config = FormatConfig {
            player_count: 2,
            starting_life: Qty::from(20),
            starting_hand_size: 7,
            max_hand_size: 7,
        };

        let deck0 = vec!["test-land".to_string(), "test-creature".to_string()];
        let deck1 = vec!["test-land".to_string(), "test-creature".to_string()];

        Game::new(config, vec![deck0, deck1], 42, catalog).expect("create game")
    }

    #[test]
    fn test_invariants_pass_on_fresh_game() {
        let game = make_test_game();
        let res = check_game_invariants(&game);
        assert!(res.is_ok(), "fresh game should pass invariants: {res:?}");
    }

    #[test]
    fn test_invariants_detect_duplicate_group_id() {
        let mut game = make_test_game();
        let existing_id = game.players[0]
            .hand
            .groups
            .first()
            .map(|g| g.id)
            .or_else(|| game.players[0].library.runs.first().map(|g| g.id))
            .expect("should have at least one group in fresh game");
        // Force a duplicate group id into exile
        game.exile.groups.push(Group::new(
            existing_id,
            Qty::ONE,
            ObjectState::new_card("test-land", PlayerId(0)),
        ));

        let res = check_game_invariants(&game);
        assert!(
            matches!(res, Err(InvariantError::DuplicateGroupId { .. })),
            "should detect duplicate group id: {res:?}"
        );
    }

    #[test]
    fn test_invariants_detect_dangling_attachment() {
        let mut game = make_test_game();
        let mut state = ObjectState::new_card("test-creature", PlayerId(0));
        state.attached_to = Some(GroupId(999999)); // Non-existent target
        let gid = game.gen_group_id();
        game.battlefield.insert(state, Qty::ONE, false, gid);

        let res = check_game_invariants(&game);
        assert!(
            matches!(res, Err(InvariantError::DanglingAttachment { .. })),
            "should detect dangling attachment: {res:?}"
        );
    }

    #[test]
    fn test_invariants_detect_attachment_lost_in_combat() {
        let mut game = make_test_game();
        let host = game.gen_group_id();
        game.battlefield.insert(
            ObjectState::new_card("test-creature", PlayerId(0)),
            Qty::ONE,
            false,
            host,
        );
        let att = game.gen_group_id();
        let mut state = ObjectState::new_card("test-land", PlayerId(0));
        state.attached_to = Some(host);
        game.battlefield.insert(state, Qty::ONE, false, att);
        let mut checker = InvariantsChecker::new();
        checker.seed_battlefield(&game);
        // The attachment becomes unattached while attackers are declared.
        for g in &mut game.battlefield.groups {
            if g.id == att {
                g.state.attached_to = None;
            }
        }
        let decision = Decision::DeclareAttackers { attacks: vec![] };
        let res = checker.check_after_decision(&game, Some(&decision));
        assert!(
            matches!(res, Err(InvariantError::AttachmentLostInCombat { .. })),
            "should detect lost attachment: {res:?}"
        );
    }

    #[test]
    fn test_invariants_detect_artifact_token_creature() {
        let mut game = make_test_game();
        let def = crate::catalog::TokenDef {
            name: "Test Gem".to_string(),
            card_types: vec![CardType::Creature],
            subtypes: vec!["Treasure".to_string()],
            power: Some(0),
            toughness: Some(1),
            supertypes: vec![],
            colors: vec![],
            keywords: vec![],
            abilities: vec![],
            mana_cost: None,
            source: None,
        };
        let state = ObjectState::new_token(def, PlayerId(0));
        let gid = game.gen_group_id();
        game.battlefield.insert(state, Qty::ONE, false, gid);
        let res = InvariantsChecker::new().check_after_decision(&game, None);
        assert!(
            matches!(res, Err(InvariantError::ArtifactTokenIsCreature { .. })),
            "should detect creature Treasure: {res:?}"
        );
    }

    #[test]
    fn test_invariants_detect_negative_quantity() {
        let mut game = make_test_game();
        let state = ObjectState::new_card("test-land", PlayerId(0));
        let gid = game.gen_group_id();
        game.battlefield.insert(state, Qty::Small(-5), false, gid);

        let res = check_game_invariants(&game);
        assert!(
            matches!(res, Err(InvariantError::NegativeQuantity { .. })),
            "should detect negative quantity: {res:?}"
        );
    }

    #[test]
    fn test_invariants_detect_soft_lock_on_growing_stack() {
        let mut game = make_test_game();
        let mut checker = InvariantsChecker::new();
        checker.seed_battlefield(&game);

        // Initial check
        assert!(checker.check_after_decision(&game, None).is_ok());

        // Player passes priority, but stack size grew
        game.stack.runs.push(Group::new(
            GroupId(500),
            Qty::ONE,
            ObjectState::new_card("test-land", PlayerId(0)),
        ));

        let res = checker.check_after_decision(&game, Some(&Decision::PassPriority));
        assert!(
            matches!(res, Err(InvariantError::SoftLock { .. })),
            "should detect soft lock on growing stack during pass: {res:?}"
        );
    }
}
