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
use crate::game::{Game, LogEvent};
use crate::object::{Group, GroupId, TargetChoice};
use crate::qty::Qty;
use crate::resolution::ResolutionContext;
use crate::rng::Rng;
use crate::turn::Step;
use mtg_ir::Value;
use mtg_ir::card_type::CardType;
use mtg_ir::effect::Effect;
use mtg_ir::keyword::KeywordId;
use mtg_ir::mana::ManaColor;
use mtg_ir::obj_ref::CounterKind;
use std::collections::{BTreeMap, HashMap, HashSet};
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
    #[error("effect mismatch: {0}")]
    EffectMismatch(String),
    #[error("optional ('you may') trigger from {source_name} resolved without asking the player")]
    OptionalTriggerNotAsked { source_name: String },
    #[error("view construction panicked: {0}")]
    ViewPanic(String),
    #[error("view disagrees with game state: {0}")]
    ViewDisagreement(String),
    #[error("commander designation is broken: {0}")]
    CommanderDesignation(String),
    #[error("a player who left the game still has objects: {0}")]
    LeftPlayerHoldsObjects(String),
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
    /// The top object of the stack after the last decision.
    pub last_stack_top: Option<GroupId>,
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
        // Check for any effect execution mismatches recorded during resolution
        if let Some(err) = game.effect_mismatches.first() {
            return Err(InvariantError::EffectMismatch(err.clone()));
        }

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
            } else if current_stack_size < self.last_stack_size
                || self
                    .last_stack_top
                    .is_some_and(|top| game.stack.find(top).is_none())
            {
                // Something on the stack resolved, which is progress: a stack of several
                // objects takes two passes for each one. The object that resolved may leave
                // triggers behind, so the stack can stay as large or grow.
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
        self.last_stack_top = game.stack.runs.first().map(|r| r.id);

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
    for g in &game.outside_game.groups {
        groups.push((g, "outside the game".to_string()));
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

/// Each commander is exactly one object across the zones of the game, or none when its owner
/// left the game (rules 903.3 and 800.4a), and only a card owned by that seat carries it.
fn check_commander_designations(
    game: &Game,
    all: &[(&Group, String)],
) -> Result<(), InvariantError> {
    let slots = game.commander_slots();
    let mut found = vec![0usize; slots.len()];
    for (g, loc) in all {
        for index in g.state.commander_ids() {
            let Some((owner, card_id)) = slots.get(index) else {
                return Err(InvariantError::CommanderDesignation(format!(
                    "group {} in {loc} is commander {index}, which does not exist",
                    g.id
                )));
            };
            let matches_card = if g.state.commander == Some(index) {
                g.state.kind == crate::object::ObjectKind::Card(card_id.clone())
            } else if g
                .state
                .melded
                .as_ref()
                .is_some_and(|m| m.other_commander == Some(index))
            {
                g.state.melded.as_ref().is_some_and(|m| m.other == *card_id)
            } else {
                g.state.merged.iter().any(|c| {
                    c.commander == Some(index)
                        && c.kind == crate::object::ObjectKind::Card(card_id.clone())
                })
            };
            if g.state.owner.0 != *owner || !matches_card {
                return Err(InvariantError::CommanderDesignation(format!(
                    "group {} in {loc} is commander {index} but is another card or has another owner",
                    g.id
                )));
            }
            if g.qty != Qty::ONE {
                return Err(InvariantError::CommanderDesignation(format!(
                    "commander {index} is a pile of {} objects in {loc}",
                    g.qty
                )));
            }
            found[index] += 1;
        }
    }
    for (index, (owner, _)) in slots.iter().enumerate() {
        let expected = usize::from(!game.players[*owner].lost || !game_continues(game));
        if found[index] != expected {
            return Err(InvariantError::CommanderDesignation(format!(
                "commander {index} is {} objects, expected {expected}",
                found[index]
            )));
        }
    }
    Ok(())
}

/// Whether the game goes on after a player left, so the objects of that player are gone.
fn game_continues(game: &Game) -> bool {
    !matches!(game.stage, crate::game::GameStage::Over(_))
}

/// Once the game went on after a player left, that player owns nothing and controls nothing
/// (rule 800.4a).
fn check_left_players_hold_nothing(
    game: &Game,
    all: &[(&Group, String)],
) -> Result<(), InvariantError> {
    if !game_continues(game) {
        return Ok(());
    }
    for (g, loc) in all {
        let owner = g.state.owner.0;
        let controller = g.state.controller.0;
        for seat in [owner, controller] {
            if game.players.get(seat).is_some_and(|p| p.lost) {
                return Err(InvariantError::LeftPlayerHoldsObjects(format!(
                    "group {} in {loc} belongs to seat {seat}, who left the game",
                    g.id
                )));
            }
        }
    }
    Ok(())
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

    // 2. Every attached_to points to a permanent that exists on the battlefield. While a spell
    // or ability is being cast or activated, no state-based action is checked (rules 117.5,
    // 601.2), so an Aura whose creature was sacrificed for a cost stays attached until it ends.
    let battlefield_ids: HashSet<GroupId> = game.battlefield.groups.iter().map(|g| g.id).collect();
    for (g, _) in all.iter().filter(|_| game.pending_cast.is_none()) {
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

    check_commander_designations(game, &all)?;
    check_left_players_hold_nothing(game, &all)?;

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
        DecisionRequest::OpeningHandActions { .. } => Ok(()),
        DecisionRequest::LondonMulliganBottom { seat, count, cards } => {
            let held = hand_cards_offered(game, *seat, cards);
            if held < *count {
                Err(InvariantError::NoLegalDecision(format!(
                    "LondonMulliganBottom requires {count} cards, but only {held} provided"
                )))
            } else {
                Ok(())
            }
        }
        DecisionRequest::Priority { .. } => Ok(()),
        DecisionRequest::DiscardToHandSize { seat, count, cards } => {
            let held = hand_cards_offered(game, *seat, cards);
            if held < *count {
                Err(InvariantError::NoLegalDecision(format!(
                    "DiscardToHandSize requires {count} cards, but only {held} provided"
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
                if spec.count > 0 && !spec.up_to && legal_choices[i].is_empty() {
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
        DecisionRequest::ChooseDivision { total, targets, .. } => {
            if crate::casting_division::even_division(*total, targets.len()).is_none() {
                Err(InvariantError::NoLegalDecision(format!(
                    "ChooseDivision cannot give {} targets a part of {total}",
                    targets.len()
                )))
            } else {
                Ok(())
            }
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
        | DecisionRequest::RevealDrawnCard { .. }
        | DecisionRequest::PayWard { .. }
        | DecisionRequest::PayUnless { .. }
        | DecisionRequest::ChooseCopy { .. }
        | DecisionRequest::ChooseNamed { .. }
        | DecisionRequest::ChooseGraveyardCards { .. }
        | DecisionRequest::ChooseDamageSource { .. }
        | DecisionRequest::ChooseLegend { .. }
        | DecisionRequest::ChooseSticker { .. }
        | DecisionRequest::ChooseStickerTarget { .. }
        | DecisionRequest::ChooseStickerPosition { .. }
        | DecisionRequest::ChooseAttachment { .. }
        | DecisionRequest::ChooseAttackTarget { .. }
        | DecisionRequest::OrderLibraryCards { .. }
        | DecisionRequest::ChooseDungeon { .. }
        | DecisionRequest::ChooseRoom { .. }
        | DecisionRequest::SeparatePiles { .. }
        | DecisionRequest::ChooseParty { .. }
        | DecisionRequest::ChooseSector { .. }
        | DecisionRequest::ChoosePile { .. }
        | DecisionRequest::ChooseDoor { .. }
        | DecisionRequest::ChooseCommandZone { .. }
        | DecisionRequest::ShortcutProposal { .. }
        | DecisionRequest::CallCoinFlip { .. }
        | DecisionRequest::ModifyDieRoll { .. }
        | DecisionRequest::ChooseStoredDieRolls { .. } => Ok(()),
        DecisionRequest::IgnoreDieRoll { tied_indices, .. } => {
            if tied_indices.is_empty() {
                Err(InvariantError::NoLegalDecision(
                    "IgnoreDieRoll has empty tied_indices".into(),
                ))
            } else {
                Ok(())
            }
        }
        DecisionRequest::ChooseOutsideGameCard { cards, .. } if cards.is_empty() => Err(
            InvariantError::NoLegalDecision("ChooseOutsideGameCard has no cards".into()),
        ),
        DecisionRequest::ChooseOutsideGameCard { .. } => Ok(()),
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

/// The decision when the game accepts it, or else the other one.
fn accepted_or(game: &Game, decision: Decision, other: Decision) -> Option<Decision> {
    if decision == other || game.clone().submit(decision.clone()).is_err() {
        Some(other)
    } else {
        Some(decision)
    }
}

/// Generates a valid legal decision for the pending request, prioritizing active choices.
/// How many cards of the seat's hand the offered groups hold. A group of identical cards counts
/// each card, since an answer may name its group once for each card.
fn hand_cards_offered(game: &Game, seat: usize, cards: &[GroupId]) -> usize {
    cards
        .iter()
        .filter_map(|id| game.players.get(seat)?.hand.find(*id))
        .map(|group| group.qty.to_usize().unwrap_or(usize::MAX))
        .fold(0, usize::saturating_add)
}

/// `count` cards from the offered groups of the seat's hand, naming a group once for each card.
fn hand_picks(game: &Game, seat: usize, cards: &[GroupId], count: usize) -> Option<Vec<GroupId>> {
    let mut picks = Vec::with_capacity(count);
    for id in cards {
        let held = game.players.get(seat)?.hand.find(*id)?.qty.to_usize();
        let held = held.unwrap_or(usize::MAX);
        let take = held.min(count - picks.len());
        picks.extend(std::iter::repeat_n(*id, take));
        if picks.len() == count {
            return Some(picks);
        }
    }
    (picks.len() == count).then_some(picks)
}

pub fn generate_legal_decision(game: &Game, rng: &mut Rng) -> Option<Decision> {
    let req = game.pending_request.as_ref()?;

    match req {
        DecisionRequest::Mulligan { .. } => Some(Decision::Keep),
        DecisionRequest::OpeningHandActions { cards, .. } => {
            if cards.is_empty() || rng.next_bounded(2) == 0 {
                Some(Decision::OpeningHandAction { card_id: None })
            } else {
                let idx = rng.next_bounded(cards.len() as u64) as usize;
                Some(Decision::OpeningHandAction {
                    card_id: Some(cards[idx]),
                })
            }
        }
        DecisionRequest::LondonMulliganBottom { seat, cards, count } => {
            hand_picks(game, *seat, cards, *count)
                .map(|card_ids| Decision::LondonMulliganBottom { card_ids })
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
                    PriorityAction::CastSpell { .. }
                    | PriorityAction::TakeCompanion { .. }
                    | PriorityAction::Special { .. } => casts.push(a),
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
                    PriorityAction::TakeCompanion { group_id } => Some(Decision::TakeCompanion {
                        group_id: *group_id,
                    }),
                    PriorityAction::Special { group_id, action } => Some(Decision::Special {
                        group_id: *group_id,
                        special: *action,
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
        DecisionRequest::DiscardToHandSize { seat, cards, count } => {
            hand_picks(game, *seat, cards, *count).map(|card_ids| Decision::Discard { card_ids })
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
                    if spec.up_to {
                        break;
                    }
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
            } else if let Some(step) = game.next_mana_decision() {
                Some(step)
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
            // What must attack, and some of the other creatures when the game allows it.
            let required = game.required_combat_decision()?;
            let Decision::DeclareAttackers { attacks: base } = &required else {
                return None;
            };
            let mut attacks = base.clone();
            for &att in legal_attackers {
                if !defenders.is_empty()
                    && !base.iter().any(|(id, _, _)| *id == att)
                    && rng.next_bounded(2) == 1
                {
                    let def_idx = rng.next_bounded(defenders.len() as u64) as usize;
                    attacks.push((att, Qty::ONE, defenders[def_idx]));
                }
            }
            accepted_or(game, Decision::DeclareAttackers { attacks }, required)
        }
        DecisionRequest::DeclareBlockers {
            legal_blockers,
            attackers,
            ..
        } => {
            // What must block, and some of the other creatures when the game allows it.
            let required = game.required_combat_decision()?;
            let Decision::DeclareBlockers { blocks: base } = &required else {
                return None;
            };
            let mut blocks = base.clone();
            for &blk in legal_blockers {
                if !attackers.is_empty()
                    && !base.iter().any(|b| b.blocker == blk)
                    && rng.next_bounded(2) == 1
                {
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
            accepted_or(game, Decision::DeclareBlockers { blocks }, required)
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
            allow_repeat,
            ..
        } => {
            let mut pool: Vec<usize> = if legal_modes.is_empty() {
                (0..modes.len()).collect()
            } else {
                legal_modes.clone()
            };
            if *allow_repeat {
                // A mode may be chosen more than once (rule 700.2d).
                if pool.is_empty() {
                    None
                } else {
                    let chosen = (0..(*min_modes).max(1))
                        .map(|_| pool[rng.next_bounded(pool.len() as u64) as usize])
                        .collect();
                    Some(Decision::ChooseModes { modes: chosen })
                }
            } else if pool.len() < *min_modes {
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
        DecisionRequest::ChooseDivision { total, targets, .. } => {
            crate::casting_division::even_division(*total, targets.len())
                .map(|parts| Decision::ChooseDivision { parts })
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
        DecisionRequest::ChooseOutsideGameCard { cards, .. } => {
            if cards.is_empty() {
                None
            } else {
                let idx = rng.next_bounded(cards.len() as u64) as usize;
                Some(Decision::ChooseOutsideGameCard { choice_index: idx })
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
        DecisionRequest::RevealDrawnCard { .. } => Some(Decision::RevealDrawnCard {
            reveal: rng.next_bounded(2) == 0,
        }),
        DecisionRequest::PayWard { .. } => Some(Decision::PayWard {
            pay: rng.next_bounded(2) == 0,
        }),
        DecisionRequest::PayUnless { .. } => Some(Decision::PayUnless {
            pay: rng.next_bounded(2) == 0,
        }),
        DecisionRequest::ChooseNamed { options, .. } => {
            if options.is_empty() {
                return None;
            }
            Some(Decision::ChooseNamed {
                choice: rng.next_bounded(options.len() as u64) as usize,
                name: None,
            })
        }
        DecisionRequest::ChooseGraveyardCards { options, max, .. } => {
            let choices = options
                .iter()
                .copied()
                .filter(|_| rng.next_bounded(2) == 0)
                .take(max.map_or(usize::MAX, |max| max as usize))
                .collect();
            Some(Decision::ChooseGraveyardCards { choices })
        }
        DecisionRequest::ChooseCopy {
            candidates,
            optional,
            ..
        } => {
            if *optional {
                let pick = rng.next_bounded(candidates.len() as u64 + 1) as usize;
                Some(Decision::ChooseCopy {
                    choice: candidates.get(pick).copied(),
                })
            } else {
                let pick = rng.next_bounded(candidates.len() as u64) as usize;
                candidates
                    .get(pick)
                    .copied()
                    .map(|choice| Decision::ChooseCopy {
                        choice: Some(choice),
                    })
            }
        }
        DecisionRequest::ChooseDamageSource { options, .. } => {
            let pick = rng.next_bounded(options.len() as u64) as usize;
            options
                .get(pick)
                .map(|&source| Decision::ChooseDamageSource { source })
        }
        DecisionRequest::ChooseLegend { options, .. } => {
            let pick = rng.next_bounded(options.len() as u64) as usize;
            options
                .get(pick)
                .map(|&keep| Decision::ChooseLegend { keep })
        }
        DecisionRequest::ChooseAttachment {
            options, optional, ..
        } => {
            // One more than the options when declining is allowed.
            let choices = options.len() + usize::from(*optional);
            let pick = rng.next_bounded(choices as u64) as usize;
            Some(Decision::ChooseAttachment {
                target: options.get(pick).copied(),
            })
        }
        DecisionRequest::ChooseAttackTarget { options, .. } => {
            let pick = rng.next_bounded(options.len() as u64) as usize;
            options
                .get(pick)
                .map(|&target| Decision::ChooseAttackTarget { target })
        }
        DecisionRequest::OrderLibraryCards { cards, .. } => {
            let mut order = cards.clone();
            let n = order.len();
            for i in (1..n).rev() {
                let j = rng.next_bounded(i as u64 + 1) as usize;
                order.swap(i, j);
            }
            Some(Decision::OrderLibraryCards { order })
        }
        DecisionRequest::ChooseDungeon { options, .. } => {
            let pick = rng.next_bounded(options.len() as u64) as usize;
            options.get(pick).map(|card_id| Decision::ChooseDungeon {
                card_id: card_id.clone(),
            })
        }
        DecisionRequest::ChooseRoom { options, .. } => {
            let pick = rng.next_bounded(options.len() as u64) as usize;
            options.get(pick).map(|&room| Decision::ChooseRoom { room })
        }
        DecisionRequest::ShortcutProposal { .. } => Some(Decision::AcceptShortcut),
        DecisionRequest::ChooseSticker { options, .. } => options
            .iter()
            .find(|o| o.affordable)
            .map(|o| Decision::ChooseSticker {
                sticker: o.sticker.id,
            }),
        DecisionRequest::ChooseStickerTarget { candidates, .. } => candidates
            .first()
            .map(|&target| Decision::ChooseStickerTarget { target }),
        DecisionRequest::ChooseStickerPosition { .. } => {
            Some(Decision::ChooseStickerPosition { position: 0 })
        }
        DecisionRequest::ChooseCommandZone { .. } => Some(Decision::ChooseCommandZone {
            move_it: rng.next_bounded(2) == 0,
        }),
        DecisionRequest::SeparatePiles { cards, .. } => Some(Decision::SeparatePiles {
            first_pile: (0..cards.len())
                .filter(|_| rng.next_bounded(2) == 0)
                .collect(),
        }),
        DecisionRequest::ChooseSector { creatures, .. } => Some(Decision::ChooseSector {
            sectors: creatures
                .iter()
                .map(|(g, n)| (*g, (0..*n).map(|_| rng.next_bounded(3) as u8).collect()))
                .collect(),
        }),
        DecisionRequest::ChooseParty { .. } => Some(Decision::ChooseParty {
            creatures: Vec::new(),
        }),
        DecisionRequest::ChoosePile { piles, .. } => Some(Decision::ChoosePile {
            pile: rng.next_bounded(piles.len().max(1) as u64) as usize,
        }),
        DecisionRequest::ChooseDoor { doors, .. } => doors
            .get(rng.next_bounded(doors.len().max(1) as u64) as usize)
            .map(|d| Decision::ChooseDoor { door: *d }),
        DecisionRequest::CallCoinFlip { .. } => Some(Decision::CallCoinFlip {
            side: if rng.next_bounded(2) == 0 {
                mtg_ir::CoinSide::Heads
            } else {
                mtg_ir::CoinSide::Tails
            },
        }),
        DecisionRequest::ModifyDieRoll { .. } => Some(Decision::ModifyDieRoll {
            option_index: None,
            die_index: 0,
        }),
        DecisionRequest::IgnoreDieRoll { tied_indices, .. } => tied_indices
            .first()
            .map(|&die_index| Decision::IgnoreDieRoll { die_index }),
        DecisionRequest::ChooseStoredDieRolls { .. } => Some(Decision::ChooseStoredDieRolls {
            indices: Vec::new(),
        }),
        DecisionRequest::GameOver(_) => None,
    }
}

/// Snapshot of a permanent on the battlefield before an effect executes.
#[derive(Clone, Debug)]
pub struct PermanentEffectState {
    pub id: GroupId,
    /// How many equal objects the group holds (a pile).
    pub qty: Qty,
    pub kind: crate::object::ObjectKind,
    pub controller: usize,
    pub tapped: bool,
    pub marked_damage: i32,
    pub counters: BTreeMap<CounterKind, Qty>,
    pub power: Option<i32>,
    pub toughness: Option<i32>,
    pub card_types: Vec<CardType>,
    pub keywords: Vec<KeywordId>,
    pub applied_effects_len: usize,
}

/// Snapshot of a player before an effect executes.
#[derive(Clone, Debug)]
pub struct PlayerEffectState {
    pub seat: usize,
    pub life: Qty,
    pub hand_count: usize,
    pub library_count: usize,
    pub graveyard_count: usize,
}

/// Snapshot taken immediately before an effect executes in `execute_effect`.
#[derive(Clone, Debug)]
pub struct EffectSnapshot {
    pub players: Vec<PlayerEffectState>,
    pub battlefield: HashMap<GroupId, PermanentEffectState>,
    pub affected_groups: Vec<GroupId>,
    /// How many objects of each affected group the effect acts on: a target is one object
    /// of a pile, so the pile splits and only that object is affected.
    pub affected_qty: HashMap<GroupId, Qty>,
    pub token_count: usize,
    /// How many tokens a create-token effect makes per recipient, counted before the effect
    /// runs: a count such as "each Human you control" must not include the tokens it makes.
    pub tokens_per_recipient: Option<usize>,
    pub exile_count: usize,
    pub log_cursor: usize,
}

impl EffectSnapshot {
    pub fn take(game: &Game, eff: &Effect, controller: usize, context: &ResolutionContext) -> Self {
        let players = game
            .players
            .iter()
            .map(|p| PlayerEffectState {
                seat: p.seat,
                life: p.life.clone(),
                hand_count: p.hand.total_count().to_usize().unwrap_or(0),
                library_count: p.library.total_count().to_usize().unwrap_or(0),
                graveyard_count: p.graveyard.total_count().to_usize().unwrap_or(0),
            })
            .collect();

        let mut battlefield = HashMap::new();
        for g in &game.battlefield.groups {
            let chars = catch_unwind(AssertUnwindSafe(|| game.compute_characteristics(g))).ok();
            battlefield.insert(
                g.id,
                PermanentEffectState {
                    id: g.id,
                    qty: g.qty.clone(),
                    kind: g.state.kind.clone(),
                    controller: game.effective_controller(g),
                    tapped: g.state.tapped,
                    marked_damage: g.state.marked_damage,
                    counters: g.state.counters.clone(),
                    power: chars.as_ref().and_then(|c| c.power),
                    toughness: chars.as_ref().and_then(|c| c.toughness),
                    card_types: chars
                        .as_ref()
                        .map(|c| c.card_types.clone())
                        .unwrap_or_default(),
                    keywords: chars
                        .as_ref()
                        .map(|c| c.keywords.clone())
                        .unwrap_or_default(),
                    applied_effects_len: g.state.applied_effects.len(),
                },
            );
        }

        let affected = match eff {
            Effect::Destroy { target }
            | Effect::Exile { target, .. }
            | Effect::ReturnToHand { target }
            | Effect::PutOnTopOfLibrary { target }
            | Effect::Tap { target }
            | Effect::Untap { target }
            | Effect::PutCounters { target, .. }
            | Effect::DealDamage { target, .. }
            | Effect::Sacrifice { target } => game
                .get_affected_groups(target, controller, context)
                .into_iter()
                .map(|(g, q, _)| (g, q))
                .collect::<Vec<_>>(),
            Effect::ContinuousMod { affected, .. } | Effect::Continuous { affected, .. } => game
                .get_affected_groups(affected, controller, context)
                .into_iter()
                .map(|(g, q, _)| (g, q))
                .collect::<Vec<_>>(),
            _ => Vec::new(),
        };
        let affected_groups = affected.iter().map(|(g, _)| *g).collect();
        let affected_qty = affected.into_iter().collect();

        let token_count: usize = game
            .battlefield
            .groups
            .iter()
            .filter(|g| matches!(g.state.kind, crate::object::ObjectKind::Token(_)))
            .map(|g| g.qty.to_usize().unwrap_or(1))
            .sum();

        let tokens_per_recipient = match eff {
            Effect::CreateToken { count, .. } => Some(
                game.eval_context_value(count, context)
                    .to_usize()
                    .unwrap_or(1)
                    * context.batch_qty.to_usize().unwrap_or(1),
            ),
            _ => None,
        };

        Self {
            players,
            battlefield,
            affected_groups,
            affected_qty,
            token_count,
            tokens_per_recipient,
            exile_count: game.exile.total_count().to_usize().unwrap_or(0),
            log_cursor: game.log_events.len(),
        }
    }
}

fn had_replacement_or_prevention(game: &Game, snap: &EffectSnapshot) -> bool {
    for ev in &game.log_events[snap.log_cursor..] {
        if let LogEvent::Note(s) = ev {
            let lower = s.to_ascii_lowercase();
            if lower.contains("prevent") || lower.contains("replace") || lower.contains("shield") {
                return true;
            }
        }
    }
    // A permanent with a static replacement or prevention ability counts as well.
    !crate::replacement::collect_active_replacement_effects(game, None).is_empty()
}

/// Whether the effect acted on only part of a pile at `gid`.
fn is_pile_target(snap: &EffectSnapshot, gid: GroupId) -> bool {
    snap.battlefield.get(&gid).is_some_and(|s| {
        snap.affected_qty
            .get(&gid)
            .is_some_and(|acted_on| *acted_on < s.qty)
    })
}

/// Whether the objects an effect tapped or untapped in the pile `gid` are now `tapped`. When the
/// effect acts on part of a pile, that part splits off, and it may join another pile of the same
/// object. So this counts objects: the same object in the new state grew by at least as many as
/// the effect acted on.
fn tapped_state_reached(game: &Game, snap: &EffectSnapshot, gid: GroupId, tapped: bool) -> bool {
    let (Some(before), Some(acted_on)) = (snap.battlefield.get(&gid), snap.affected_qty.get(&gid))
    else {
        return game
            .battlefield
            .find(gid)
            .is_none_or(|g| g.state.tapped == tapped);
    };
    if before.tapped == tapped {
        return true;
    }
    let count_before = snap
        .battlefield
        .values()
        .filter(|p| p.kind == before.kind && p.tapped == tapped)
        .fold(Qty::ZERO, |sum, p| &sum + &p.qty);
    let count_after = game
        .battlefield
        .groups
        .iter()
        .filter(|g| g.state.kind == before.kind && g.state.tapped == tapped)
        .fold(Qty::ZERO, |sum, g| &sum + &g.qty);
    count_after >= &count_before + acted_on
}

/// Whether a group that did not exist before the effect is a part split off an affected pile:
/// it holds the same kind of object as a pile the effect acted on part of.
fn split_from_affected_pile(snap: &EffectSnapshot, g: &Group) -> bool {
    !snap.battlefield.contains_key(&g.id)
        && snap.affected_groups.iter().any(|gid| {
            snap.battlefield
                .get(gid)
                .is_some_and(|s| s.kind == g.state.kind && s.qty > Qty::ONE)
        })
}

/// How many targets of the effect are the same kind of object as the target `gid`.
fn hits_on_kind(snap: &EffectSnapshot, context: &ResolutionContext, gid: GroupId) -> i64 {
    let kind_of = |id: &GroupId| snap.battlefield.get(id).map(|s| &s.kind);
    let kind = kind_of(&gid);
    context
        .current_targets
        .iter()
        .filter(|t| matches!(t, TargetChoice::Object(id) if *id == gid || kind.is_some() && kind_of(id) == kind))
        .count() as i64
}

/// Compares the expected changes from an IR effect with actual state changes.
pub fn verify_effect(
    game: &Game,
    eff: &Effect,
    controller: usize,
    context: &ResolutionContext,
    snap: &EffectSnapshot,
) -> Result<(), String> {
    // A modal effect only runs the modes that were chosen. Each effect of a mode is verified
    // with its own targets, so the wrapper has no targets of its own to check.
    if matches!(eff, Effect::Modal(_)) {
        return Ok(());
    }

    // A player who can't gain or lose life is not a failure of the effect (rules 119.7, 119.8), and
    // neither is the life that a source with lifelink gives back (rule 702.15b).
    let replaced = had_replacement_or_prevention(game, snap)
        || game.source_has_lifelink(context.source_permanent())
        || (0..game.players.len())
            .any(|s| game.player_cant_gain_life(s) || game.player_cant_lose_life(s));

    match eff {
        Effect::DealDamage { amount, .. } => {
            let expected_amt = match amount {
                Value::Fixed(n) => n.to_i64().unwrap_or(0).max(0),
                _ => game
                    .eval_context_value(amount, context)
                    .to_i64()
                    .unwrap_or(0)
                    .max(0),
            } * context.batch_qty.to_i64().unwrap_or(1);

            let mut target_players = HashSet::new();
            let mut target_objects = HashSet::new();

            for t in &context.current_targets {
                match t {
                    TargetChoice::Player(p) => {
                        target_players.insert(p.0);
                        let snap_life = snap.players[p.0].life.to_i64().unwrap_or(0);
                        let actual_life = game.players[p.0].life.to_i64().unwrap_or(0);
                        let expected_life = snap_life - expected_amt;
                        if actual_life != expected_life && !replaced {
                            return Err(format!(
                                "DealDamage: player {} life expected {}, got {}",
                                p.0, expected_life, actual_life
                            ));
                        }
                    }
                    TargetChoice::Object(gid) => {
                        target_objects.insert(*gid);
                        if let Some(cur_g) = game.battlefield.find(*gid) {
                            let snap_s = snap.battlefield.get(gid);
                            let had_shield = cur_g
                                .state
                                .counters
                                .get(&CounterKind::Shield)
                                .is_some_and(|q| *q > Qty::ZERO)
                                || snap_s
                                    .and_then(|s| s.counters.get(&CounterKind::Shield))
                                    .is_some_and(|q| *q > Qty::ZERO);
                            let is_planeswalker = snap_s
                                .map(|s| s.card_types.contains(&CardType::Planeswalker))
                                .unwrap_or(false);
                            let is_battle = snap_s
                                .map(|s| s.card_types.contains(&CardType::Battle))
                                .unwrap_or(false);

                            if !had_shield && !replaced {
                                if is_planeswalker {
                                    let snap_loyalty = snap_s
                                        .and_then(|s| s.counters.get(&CounterKind::Loyalty))
                                        .and_then(|q| q.to_i64())
                                        .unwrap_or(0);
                                    let actual_loyalty = cur_g
                                        .state
                                        .counters
                                        .get(&CounterKind::Loyalty)
                                        .and_then(|q| q.to_i64())
                                        .unwrap_or(0);
                                    let expected_loyalty = (snap_loyalty - expected_amt).max(0);
                                    if actual_loyalty != expected_loyalty {
                                        return Err(format!(
                                            "DealDamage: planeswalker {} loyalty expected {}, got {}",
                                            gid, expected_loyalty, actual_loyalty
                                        ));
                                    }
                                } else if is_battle {
                                    let snap_defense = snap_s
                                        .and_then(|s| s.counters.get(&CounterKind::Defense))
                                        .and_then(|q| q.to_i64())
                                        .unwrap_or(0);
                                    let actual_defense = cur_g
                                        .state
                                        .counters
                                        .get(&CounterKind::Defense)
                                        .and_then(|q| q.to_i64())
                                        .unwrap_or(0);
                                    let expected_defense = (snap_defense - expected_amt).max(0);
                                    if actual_defense != expected_defense {
                                        return Err(format!(
                                            "DealDamage: battle {} defense expected {}, got {}",
                                            gid, expected_defense, actual_defense
                                        ));
                                    }
                                } else if is_pile_target(snap, *gid)
                                    || hits_on_kind(snap, context, *gid) > 1
                                {
                                    // The damaged object split off the pile: the pile keeps its
                                    // damage, and the damage shows on the part that split off.
                                    // An effect with several targets can hit the pile again.
                                    let kind = &cur_g.state.kind;
                                    let expected_amt =
                                        expected_amt * hits_on_kind(snap, context, *gid);
                                    let before: i64 = snap
                                        .battlefield
                                        .values()
                                        .filter(|s| s.kind == *kind)
                                        .map(|s| {
                                            i64::from(s.marked_damage) * s.qty.to_i64().unwrap_or(1)
                                        })
                                        .sum();
                                    let after: i64 = game
                                        .battlefield
                                        .groups
                                        .iter()
                                        .filter(|g| g.state.kind == *kind)
                                        .map(|g| {
                                            i64::from(g.state.marked_damage)
                                                * g.qty.to_i64().unwrap_or(1)
                                        })
                                        .sum();
                                    if after != before + expected_amt {
                                        return Err(format!(
                                            "DealDamage: pile {} marked damage expected to grow by {}, grew by {}",
                                            gid,
                                            expected_amt,
                                            after - before
                                        ));
                                    }
                                } else {
                                    let snap_dmg = snap_s.map(|s| s.marked_damage).unwrap_or(0);
                                    let actual_dmg = cur_g.state.marked_damage;
                                    let expected_dmg = snap_dmg + expected_amt as i32;
                                    if actual_dmg != expected_dmg {
                                        return Err(format!(
                                            "DealDamage: object {} marked damage expected {}, got {}",
                                            gid, expected_dmg, actual_dmg
                                        ));
                                    }
                                }
                            }
                        }
                    }
                }
            }

            // A redirection effect moves damage to an object that is not the target (rule 614.9).
            if !context.current_targets.is_empty() && !replaced {
                for p in &game.players {
                    if !target_players.contains(&p.seat) && p.seat != controller {
                        let snap_life = snap.players[p.seat].life.to_i64().unwrap_or(0);
                        let actual_life = p.life.to_i64().unwrap_or(0);
                        if actual_life < snap_life {
                            return Err(format!(
                                "DealDamage leaked: non-target player {} lost life (was {}, now {})",
                                p.seat, snap_life, actual_life
                            ));
                        }
                    }
                }
                for g in &game.battlefield.groups {
                    if !target_objects.contains(&g.id) && !split_from_affected_pile(snap, g) {
                        let snap_dmg = snap
                            .battlefield
                            .get(&g.id)
                            .map(|s| s.marked_damage)
                            .unwrap_or(0);
                        if g.state.marked_damage > snap_dmg {
                            return Err(format!(
                                "DealDamage leaked: non-target object {} took damage (was {}, now {})",
                                g.id, snap_dmg, g.state.marked_damage
                            ));
                        }
                    }
                }
            }
        }
        Effect::Draw { count, player } => {
            let expected_cnt = match count {
                Value::Fixed(n) => n.to_usize().unwrap_or(0),
                _ => game
                    .eval_context_value(count, context)
                    .to_usize()
                    .unwrap_or(1),
            } * context.batch_qty.to_usize().unwrap_or(1);

            let target_seats = game.eval_context_player(player, controller, context);
            let target_set: HashSet<_> = target_seats.iter().copied().collect();

            for &seat in &target_seats {
                let snap_lib = snap.players[seat].library_count;
                let expected_drawn = expected_cnt.min(snap_lib);
                let actual_hand = game.players[seat]
                    .hand
                    .total_count()
                    .to_usize()
                    .unwrap_or(0);
                let snap_hand = snap.players[seat].hand_count;
                let actual_drawn = actual_hand.saturating_sub(snap_hand);
                if actual_drawn != expected_drawn
                    && !replaced
                    && game.draws_allowed(seat) == usize::MAX
                {
                    return Err(format!(
                        "Draw: seat {} expected {} cards drawn, got {}",
                        seat, expected_drawn, actual_drawn
                    ));
                }
            }

            for p in &game.players {
                if !target_set.contains(&p.seat) {
                    let snap_hand = snap.players[p.seat].hand_count;
                    let actual_hand = p.hand.total_count().to_usize().unwrap_or(0);
                    if actual_hand != snap_hand {
                        return Err(format!(
                            "Draw leaked: non-target player {} hand changed (was {}, now {})",
                            p.seat, snap_hand, actual_hand
                        ));
                    }
                }
            }
        }
        Effect::Mill { count, player } => {
            let expected_cnt = match count {
                Value::Fixed(n) => n.to_usize().unwrap_or(0),
                _ => game
                    .eval_context_value(count, context)
                    .to_usize()
                    .unwrap_or(1),
            } * context.batch_qty.to_usize().unwrap_or(1);

            let target_seats = game.eval_context_player(player, controller, context);
            let target_set: HashSet<_> = target_seats.iter().copied().collect();

            for &seat in &target_seats {
                let snap_lib = snap.players[seat].library_count;
                let expected_milled = expected_cnt.min(snap_lib);
                let actual_gy = game.players[seat]
                    .graveyard
                    .total_count()
                    .to_usize()
                    .unwrap_or(0);
                let snap_gy = snap.players[seat].graveyard_count;
                let actual_milled = actual_gy.saturating_sub(snap_gy);
                if actual_milled != expected_milled && !replaced {
                    return Err(format!(
                        "Mill: seat {} expected {} cards milled, got {}",
                        seat, expected_milled, actual_milled
                    ));
                }
            }

            for p in &game.players {
                if !target_set.contains(&p.seat) {
                    let snap_gy = snap.players[p.seat].graveyard_count;
                    let actual_gy = p.graveyard.total_count().to_usize().unwrap_or(0);
                    if actual_gy != snap_gy {
                        return Err(format!(
                            "Mill leaked: non-target player {} graveyard changed (was {}, now {})",
                            p.seat, snap_gy, actual_gy
                        ));
                    }
                }
            }
        }
        Effect::Discard { count, player } => {
            if game.pending_request.is_some() {
                return Ok(());
            }
            let expected_cnt = match count {
                Value::Fixed(n) => n.to_usize().unwrap_or(0),
                _ => game
                    .eval_context_value(count, context)
                    .to_usize()
                    .unwrap_or(1),
            } * context.batch_qty.to_usize().unwrap_or(1);

            let target_seats = game.eval_context_player(player, controller, context);
            let target_set: HashSet<_> = target_seats.iter().copied().collect();

            for &seat in &target_seats {
                let snap_hand = snap.players[seat].hand_count;
                let expected_discarded = expected_cnt.min(snap_hand);
                let actual_hand = game.players[seat]
                    .hand
                    .total_count()
                    .to_usize()
                    .unwrap_or(0);
                let actual_discarded = snap_hand.saturating_sub(actual_hand);
                if actual_discarded != expected_discarded {
                    return Err(format!(
                        "Discard: seat {} expected {} discarded, got {}",
                        seat, expected_discarded, actual_discarded
                    ));
                }
            }

            for p in &game.players {
                if !target_set.contains(&p.seat) {
                    let snap_hand = snap.players[p.seat].hand_count;
                    let actual_hand = p.hand.total_count().to_usize().unwrap_or(0);
                    if actual_hand != snap_hand {
                        return Err(format!(
                            "Discard leaked: non-target player {} hand changed (was {}, now {})",
                            p.seat, snap_hand, actual_hand
                        ));
                    }
                }
            }
        }
        Effect::GainLife { amount, player } => {
            let expected_amt = match amount {
                Value::Fixed(n) => n.to_i64().unwrap_or(0).max(0),
                _ => game
                    .eval_context_value(amount, context)
                    .to_i64()
                    .unwrap_or(0)
                    .max(0),
            } * context.batch_qty.to_i64().unwrap_or(1);

            let target_seats = game.eval_context_player(player, controller, context);
            let target_set: HashSet<_> = target_seats.iter().copied().collect();

            for &seat in &target_seats {
                let snap_life = snap.players[seat].life.to_i64().unwrap_or(0);
                let actual_life = game.players[seat].life.to_i64().unwrap_or(0);
                let expected_life = snap_life + expected_amt;
                if actual_life != expected_life && !replaced {
                    return Err(format!(
                        "GainLife: seat {} expected life {}, got {}",
                        seat, expected_life, actual_life
                    ));
                }
            }

            for p in &game.players {
                if !target_set.contains(&p.seat) && p.seat != controller {
                    let snap_life = snap.players[p.seat].life.to_i64().unwrap_or(0);
                    let actual_life = p.life.to_i64().unwrap_or(0);
                    if actual_life != snap_life {
                        return Err(format!(
                            "GainLife leaked: non-target player {} life changed (was {}, now {})",
                            p.seat, snap_life, actual_life
                        ));
                    }
                }
            }
        }
        Effect::LoseLife { amount, player } => {
            let expected_amt = match amount {
                Value::Fixed(n) => n.to_i64().unwrap_or(0).max(0),
                _ => game
                    .eval_context_value(amount, context)
                    .to_i64()
                    .unwrap_or(0)
                    .max(0),
            } * context.batch_qty.to_i64().unwrap_or(1);

            let target_seats = game.eval_context_player(player, controller, context);
            let target_set: HashSet<_> = target_seats.iter().copied().collect();

            for &seat in &target_seats {
                let snap_life = snap.players[seat].life.to_i64().unwrap_or(0);
                let actual_life = game.players[seat].life.to_i64().unwrap_or(0);
                let expected_life = snap_life - expected_amt;
                if actual_life != expected_life && !replaced {
                    return Err(format!(
                        "LoseLife: seat {} expected life {}, got {}",
                        seat, expected_life, actual_life
                    ));
                }
            }

            for p in &game.players {
                if !target_set.contains(&p.seat) {
                    let snap_life = snap.players[p.seat].life.to_i64().unwrap_or(0);
                    let actual_life = p.life.to_i64().unwrap_or(0);
                    if actual_life != snap_life {
                        return Err(format!(
                            "LoseLife leaked: non-target player {} life changed (was {}, now {})",
                            p.seat, snap_life, actual_life
                        ));
                    }
                }
            }
        }
        Effect::PutCounters {
            target,
            counter,
            count,
        } => {
            let expected_cnt = match count {
                Value::Fixed(n) => n.to_i64().unwrap_or(0),
                _ => game
                    .eval_context_value(count, context)
                    .to_i64()
                    .unwrap_or(0),
            } * game.counters_put_factor(controller, *counter);

            let target_groups = game.get_affected_groups(target, controller, context);
            let target_set: HashSet<_> = target_groups.iter().map(|(id, _, _)| *id).collect();

            for &(gid, _, _) in &target_groups {
                if let Some(cur_g) = game.battlefield.find(gid) {
                    let snap_cnt = snap
                        .battlefield
                        .get(&gid)
                        .and_then(|s| s.counters.get(counter))
                        .and_then(|q| q.to_i64())
                        .unwrap_or(0);
                    let actual_cnt = cur_g
                        .state
                        .counters
                        .get(counter)
                        .and_then(|q| q.to_i64())
                        .unwrap_or(0);
                    // An object that can't have counters put on it keeps its count (rule 113.6i).
                    let expected = if game.permanent_blocks_counters(gid, *counter) {
                        snap_cnt
                    } else {
                        let times = context.times_on(gid).to_i64().unwrap_or(1);
                        snap_cnt + expected_cnt * times
                    };
                    // A target that is one object of a pile splits off the pile, and the
                    // counters are on the group that split off.
                    let on_split_off = game.battlefield.groups.iter().any(|g| {
                        split_from_affected_pile(snap, g)
                            && g.state
                                .counters
                                .get(counter)
                                .and_then(|q| q.to_i64())
                                .unwrap_or(0)
                                == expected
                    });
                    if actual_cnt != expected && !replaced && !on_split_off {
                        return Err(format!(
                            "PutCounters: object {} expected {:?} count {}, got {}",
                            gid, counter, expected, actual_cnt
                        ));
                    }
                }
            }

            for g in &game.battlefield.groups {
                if !target_set.contains(&g.id) && !split_from_affected_pile(snap, g) {
                    let snap_cnt = snap
                        .battlefield
                        .get(&g.id)
                        .and_then(|s| s.counters.get(counter))
                        .and_then(|q| q.to_i64())
                        .unwrap_or(0);
                    let actual_cnt = g
                        .state
                        .counters
                        .get(counter)
                        .and_then(|q| q.to_i64())
                        .unwrap_or(0);
                    if actual_cnt != snap_cnt {
                        return Err(format!(
                            "PutCounters leaked: non-target object {} gained {:?} counters",
                            g.id, counter
                        ));
                    }
                }
            }
        }
        Effect::CreateToken { player, .. } => {
            let expected_cnt = snap.tokens_per_recipient.unwrap_or(0);

            let recipients = game.eval_context_player(player, controller, context);
            let total_expected = expected_cnt * recipients.len();

            let cur_token_count: usize = game
                .battlefield
                .groups
                .iter()
                .filter(|g| matches!(g.state.kind, crate::object::ObjectKind::Token(_)))
                .map(|g| g.qty.to_usize().unwrap_or(1))
                .sum();

            let actual_created = cur_token_count.saturating_sub(snap.token_count);

            // A static ability may say the token can't enter the battlefield (rule 111.5).
            let barred = game.battlefield.groups.iter().any(|g| {
                game.compute_characteristics(g).abilities.iter().any(|a| {
                    matches!(a, mtg_ir::Ability::Static(sa) if sa.modifications.iter().any(|m|
                        matches!(m, mtg_ir::continuous::ContinuousModification::CantEnterBattlefield)))
                })
            });
            if actual_created != total_expected && !replaced && !barred {
                return Err(format!(
                    "CreateToken: expected {} tokens, got {}",
                    total_expected, actual_created
                ));
            }
        }
        Effect::Destroy { .. } => {
            let target_set: HashSet<_> = snap.affected_groups.iter().copied().collect();

            for &gid in &snap.affected_groups {
                if let Some(snap_s) = snap.battlefield.get(&gid) {
                    let indestructible = snap_s.keywords.contains(&KeywordId::Indestructible);
                    let had_shield = snap_s
                        .counters
                        .get(&CounterKind::Shield)
                        .is_some_and(|q| *q > Qty::ZERO);
                    if !indestructible && !had_shield {
                        // A target of a pile is one object: the rest of the pile stays.
                        let still_whole =
                            match (game.battlefield.find(gid), snap.battlefield.get(&gid)) {
                                (Some(cur), Some(before)) => {
                                    let acted_on =
                                        snap.affected_qty.get(&gid).unwrap_or(&before.qty);
                                    cur.qty > &before.qty - acted_on
                                }
                                (Some(_), None) => true,
                                (None, _) => false,
                            };
                        if still_whole {
                            return Err(format!("Destroy: permanent {} was not destroyed", gid));
                        }
                    }
                }
            }

            for (gid, snap_state) in &snap.battlefield {
                if !target_set.contains(gid) && game.battlefield.find(*gid).is_none() {
                    let owner = snap_state.controller;
                    if game.players[owner].graveyard.find(*gid).is_some() {
                        return Err(format!(
                            "Destroy leaked: non-target permanent {} was destroyed",
                            gid
                        ));
                    }
                }
            }
        }
        Effect::Exile { until, .. } => {
            let target_set: HashSet<_> = snap.affected_groups.iter().copied().collect();

            // An "exile until" effect whose holder already left does nothing (rule 610.3a).
            for &gid in &snap.affected_groups {
                if until.is_some() {
                    break;
                }
                if let Some(cur) = game.battlefield.find(gid) {
                    // A target of a pile is one object: the rest of the pile stays.
                    let left = snap.battlefield.get(&gid).map(|before| {
                        let acted_on = snap.affected_qty.get(&gid).unwrap_or(&before.qty);
                        &before.qty - acted_on
                    });
                    if left.is_none_or(|left| cur.qty > left) {
                        return Err(format!("Exile: permanent {} was not exiled", gid));
                    }
                }
            }

            for &gid in snap.battlefield.keys() {
                if !target_set.contains(&gid) && game.battlefield.find(gid).is_none() {
                    if game.exile.find(gid).is_some() {
                        return Err(format!(
                            "Exile leaked: non-target permanent {} was exiled",
                            gid
                        ));
                    }
                }
            }
        }
        Effect::ReturnCard {
            to, transformed, ..
        } => {
            // A target that is one card of a pile leaves the pile, which keeps its id with
            // fewer cards: then a graveyard holds fewer cards than before.
            let left_its_pile = snap.players.iter().any(|before| {
                game.players[before.seat]
                    .graveyard
                    .total_count()
                    .to_usize()
                    .unwrap_or(0)
                    < before.graveyard_count
            });
            for t in &context.current_targets {
                if let TargetChoice::Object(gid) = t {
                    match to {
                        mtg_ir::zone::ZoneKind::Battlefield => {
                            // A card that changes zones is a new object (rule 400.7), so it
                            // has a new id: it only must have left the zone it came from.
                            let still_in_graveyard = game
                                .players
                                .iter()
                                .any(|p| p.graveyard.find(*gid).is_some());
                            let still_in_exile = game.exile.find(*gid).is_some();
                            // An instant or sorcery card stays where it is (rule 400.4a), and so
                            // does a card that cannot enter as instructed (rule 712.11).
                            let cannot_enter = game
                                .players
                                .iter()
                                .filter_map(|p| p.graveyard.find(*gid))
                                .chain(game.exile.find(*gid))
                                .any(|g| {
                                    game.card_cannot_enter_battlefield(&g.state)
                                        || !game.card_can_enter_battlefield(&g.state, *transformed)
                                });
                            // A card that is not a permanent card stays where it is (rule 110.4).
                            let is_permanent_card = game
                                .players
                                .iter()
                                .find_map(|p| p.graveyard.find(*gid))
                                .or_else(|| game.exile.find(*gid))
                                .and_then(|g| {
                                    game.get_card_def(&g.state.kind)
                                        .map(|d| d.active_face(&g.state).is_permanent())
                                })
                                .unwrap_or(true);
                            if game.battlefield.find(*gid).is_none()
                                && (still_in_graveyard || still_in_exile)
                                && !left_its_pile
                                && !cannot_enter
                                // A "can't enter" effect keeps the card where it is (rule 614.17d).
                                && !had_replacement_or_prevention(game, snap)
                                && is_permanent_card
                            {
                                return Err(format!(
                                    "ReturnCard: object {} not returned to battlefield",
                                    gid
                                ));
                            }
                        }
                        _ => {
                            let in_hand = game.players.iter().any(|p| p.hand.find(*gid).is_some());
                            let still_in_graveyard = game
                                .players
                                .iter()
                                .any(|p| p.graveyard.find(*gid).is_some());
                            let still_in_exile = game.exile.find(*gid).is_some();
                            // A card that changes zones is a new object (rule 400.7).
                            // A commander's move waits for its owner's answer (rule 903.9b).
                            let waits = game
                                .pending_command_zone
                                .iter()
                                .chain(&game.queued_command_zone)
                                .any(|q| q.object == *gid);
                            if !in_hand
                                && (still_in_graveyard || still_in_exile)
                                && !left_its_pile
                                && !waits
                            {
                                return Err(format!(
                                    "ReturnCard: object {} not returned to hand",
                                    gid
                                ));
                            }
                        }
                    }
                }
            }
        }
        Effect::Tap { target } => {
            let target_groups = game.get_affected_groups(target, controller, context);
            let target_set: HashSet<_> = target_groups.iter().map(|(id, _, _)| *id).collect();

            for &(gid, _, _) in &target_groups {
                if !tapped_state_reached(game, snap, gid, true) {
                    return Err(format!("Tap: permanent {} is not tapped", gid));
                }
            }

            for g in &game.battlefield.groups {
                if !target_set.contains(&g.id) && !split_from_affected_pile(snap, g) {
                    let snap_tapped = snap
                        .battlefield
                        .get(&g.id)
                        .map(|s| s.tapped)
                        .unwrap_or(false);
                    if g.state.tapped != snap_tapped {
                        return Err(format!(
                            "Tap leaked: non-target permanent {} tapped state changed",
                            g.id
                        ));
                    }
                }
            }
        }
        Effect::Untap { target } => {
            let target_groups = game.get_affected_groups(target, controller, context);
            let target_set: HashSet<_> = target_groups.iter().map(|(id, _, _)| *id).collect();

            for &(gid, _, ref state) in &target_groups {
                // A stun counter stops the untap and is removed instead (rule 122.1d); the last
                // one is gone afterwards, so the counters from before the effect count too.
                let stunned = |counters: &BTreeMap<CounterKind, Qty>| {
                    counters
                        .get(&CounterKind::Stun)
                        .is_some_and(|q| *q > Qty::ZERO)
                };
                let had_stun = stunned(&state.counters)
                    || snap
                        .battlefield
                        .get(&gid)
                        .is_some_and(|before| stunned(&before.counters));
                if !had_stun && !tapped_state_reached(game, snap, gid, false) {
                    return Err(format!("Untap: permanent {} was not untapped", gid));
                }
            }

            for g in &game.battlefield.groups {
                if !target_set.contains(&g.id) && !split_from_affected_pile(snap, g) {
                    let snap_tapped = snap
                        .battlefield
                        .get(&g.id)
                        .map(|s| s.tapped)
                        .unwrap_or(false);
                    if g.state.tapped != snap_tapped {
                        return Err(format!(
                            "Untap leaked: non-target permanent {} tapped state changed",
                            g.id
                        ));
                    }
                }
            }
        }
        Effect::ContinuousMod { .. } | Effect::Continuous { .. } => {
            let target_set: HashSet<_> = snap.affected_groups.iter().copied().collect();

            for g in &game.battlefield.groups {
                if !target_set.contains(&g.id) && !split_from_affected_pile(snap, g) {
                    let snap_effects_len = snap
                        .battlefield
                        .get(&g.id)
                        .map(|s| s.applied_effects_len)
                        .unwrap_or(0);
                    if g.state.applied_effects.len() != snap_effects_len {
                        return Err(format!(
                            "Continuous effect leaked: non-matching permanent {} gained applied effect",
                            g.id
                        ));
                    }
                }
            }
        }
        _ => {}
    }

    // Universal targeted isolation check:
    if !context.current_targets.is_empty() {
        let mut target_objs = HashSet::new();
        let mut target_players = HashSet::new();
        for t in &context.current_targets {
            match t {
                TargetChoice::Object(gid) => {
                    target_objs.insert(*gid);
                }
                TargetChoice::Player(p) => {
                    target_players.insert(p.0);
                }
            }
        }

        for g in &game.battlefield.groups {
            if !target_objs.contains(&g.id) && g.state.controller.0 != controller {
                if let Some(snap_s) = snap.battlefield.get(&g.id) {
                    if g.state.marked_damage > snap_s.marked_damage
                        && !had_replacement_or_prevention(game, snap)
                    {
                        return Err(format!(
                            "Targeted effect leaked: non-target permanent {} took damage",
                            g.id
                        ));
                    }
                    if g.state.tapped != snap_s.tapped
                        && !matches!(eff, Effect::Tap { .. } | Effect::Untap { .. })
                    {
                        return Err(format!(
                            "Targeted effect leaked: non-target permanent {} tapped status changed",
                            g.id
                        ));
                    }
                }
            }
        }

        for p in &game.players {
            if !target_players.contains(&p.seat) && p.seat != controller {
                let snap_life = snap.players[p.seat].life.to_i64().unwrap_or(0);
                let actual_life = p.life.to_i64().unwrap_or(0);
                if actual_life != snap_life
                    && !matches!(
                        eff,
                        Effect::DealDamage { .. }
                            | Effect::DealDamageDivided { .. }
                            | Effect::DealDamageExcessToController { .. }
                    )
                {
                    return Err(format!(
                        "Targeted effect leaked: non-target player {} life changed (was {}, now {})",
                        p.seat, snap_life, actual_life
                    ));
                }
            }
        }
    }

    Ok(())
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
            ..Default::default()
        };

        let deck0 = vec!["test-land".to_string(), "test-creature".to_string()];
        let deck1 = vec!["test-land".to_string(), "test-creature".to_string()];

        Game::new(
            config,
            crate::SeatDeck::from_mains(vec![deck0, deck1]),
            42,
            catalog,
        )
        .expect("create game")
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
            enchant: None,
            source: None,
            copy_art: None,
            back: None,
            room: None,
            interchangeable_key: None,
            granter: None,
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

    #[test]
    fn test_verify_effect_deal_damage_and_target_leak() {
        use mtg_ir::{Affected, TargetFilter, TargetSpec};

        let mut game = make_test_game();
        let target_player = PlayerId(1);
        let mut ctx =
            ResolutionContext::new(GroupId(100), vec![TargetChoice::Player(target_player)]);
        ctx.current_targets = ctx.targets.clone();
        let eff = Effect::DealDamage {
            target: Affected::Target(TargetSpec {
                filter: TargetFilter::Opponent,
                count: 1,
                chooser: Default::default(),
                up_to: false,
            }),
            amount: Value::Fixed(Qty::from(3)),
        };

        let snap = EffectSnapshot::take(&game, &eff, 0, &ctx);
        // Apply damage correctly to player 1
        game.players[1].life -= Qty::from(3);
        let res = verify_effect(&game, &eff, 0, &ctx, &snap);
        assert!(res.is_ok(), "correct damage should pass: {res:?}");

        // Now simulate leak to player 0
        let snap2 = EffectSnapshot::take(&game, &eff, 0, &ctx);
        game.players[0].life -= Qty::from(2);
        let leak_res = verify_effect(&game, &eff, 0, &ctx, &snap2);
        assert!(
            leak_res.is_err(),
            "damage to untargeted player should be flagged as leak"
        );
    }

    #[test]
    fn test_verify_effect_draw_cards_count_check() {
        use mtg_ir::PlayerRef;

        let mut game = make_test_game();
        // Give player 0 cards in library so they can draw
        let lib_gid1 = game.gen_group_id();
        let lib_gid2 = game.gen_group_id();
        game.players[0].library.push_top(Group::new(
            lib_gid1,
            Qty::ONE,
            ObjectState::new_card("test-card-x", PlayerId(0)),
        ));
        game.players[0].library.push_top(Group::new(
            lib_gid2,
            Qty::ONE,
            ObjectState::new_card("test-card-y", PlayerId(0)),
        ));

        let ctx = ResolutionContext::new(GroupId(100), Vec::new());
        let eff = Effect::Draw {
            count: Value::Fixed(Qty::from(2)),
            player: PlayerRef::You,
        };

        let snap = EffectSnapshot::take(&game, &eff, 0, &ctx);
        // Player 0 draws 2 cards
        let gid1 = game.gen_group_id();
        let gid2 = game.gen_group_id();
        game.players[0].hand.insert(
            ObjectState::new_card("test-card-a", PlayerId(0)),
            Qty::ONE,
            false,
            gid1,
        );
        game.players[0].hand.insert(
            ObjectState::new_card("test-card-b", PlayerId(0)),
            Qty::ONE,
            false,
            gid2,
        );
        let res = verify_effect(&game, &eff, 0, &ctx, &snap);
        assert!(res.is_ok(), "draw 2 cards should pass: {res:?}");

        // If count is wrong
        let snap2 = EffectSnapshot::take(&game, &eff, 0, &ctx);
        let gid3 = game.gen_group_id();
        game.players[0].hand.insert(
            ObjectState::new_card("test-card-c", PlayerId(0)),
            Qty::ONE,
            false,
            gid3,
        );
        let mismatch_res = verify_effect(&game, &eff, 0, &ctx, &snap2);
        assert!(mismatch_res.is_err(), "draw count mismatch should fail");
    }

    /// A target is one object of a pile: destroying it leaves the rest of the pile, and a destroy
    /// that changed nothing is still caught.
    #[test]
    fn test_verify_effect_destroy_one_object_of_a_pile() {
        use mtg_ir::{Affected, Filter, TargetFilter, TargetSpec};

        let mut game = make_test_game();
        let gid = game.gen_group_id();
        game.battlefield.insert(
            ObjectState::new_card("test-creature", PlayerId(1)),
            Qty::from(3),
            false,
            gid,
        );
        let mut ctx = ResolutionContext::new(GroupId(100), vec![TargetChoice::Object(gid)]);
        ctx.current_targets = ctx.targets.clone();
        let eff = Effect::Destroy {
            target: Affected::Target(TargetSpec {
                filter: TargetFilter::Permanent(Filter::HasType(CardType::Creature)),
                count: 1,
                chooser: Default::default(),
                up_to: false,
            }),
        };

        let snap = EffectSnapshot::take(&game, &eff, 0, &ctx);
        let unchanged = verify_effect(&game, &eff, 0, &ctx, &snap);
        assert!(
            unchanged.is_err(),
            "a destroy that left the pile whole is a mismatch"
        );

        game.battlefield.find_mut(gid).expect("pile").qty = Qty::from(2);
        let res = verify_effect(&game, &eff, 0, &ctx, &snap);
        assert!(res.is_ok(), "one object left the pile: {res:?}");
    }

    #[test]
    fn test_verify_effect_put_counters() {
        use mtg_ir::{Affected, Filter, TargetFilter, TargetSpec};

        let mut game = make_test_game();
        let gid = game.gen_group_id();
        game.battlefield.insert(
            ObjectState::new_card("test-creature", PlayerId(0)),
            Qty::ONE,
            false,
            gid,
        );

        let mut ctx = ResolutionContext::new(GroupId(100), vec![TargetChoice::Object(gid)]);
        ctx.current_targets = ctx.targets.clone();
        let eff = Effect::PutCounters {
            target: Affected::Target(TargetSpec {
                filter: TargetFilter::Permanent(Filter::HasType(CardType::Creature)),
                count: 1,
                chooser: Default::default(),
                up_to: false,
            }),
            counter: CounterKind::P1P1,
            count: Value::Fixed(Qty::from(2)),
        };

        let snap = EffectSnapshot::take(&game, &eff, 0, &ctx);
        let _ = game.modify_battlefield_state(gid, &Qty::ONE, |state| {
            *state.counters.entry(CounterKind::P1P1).or_insert(Qty::ZERO) += Qty::from(2);
        });
        let res = verify_effect(&game, &eff, 0, &ctx, &snap);
        assert!(res.is_ok(), "counters should pass: {res:?}");
    }

    #[test]
    fn test_context_controller_uses_the_source_permanent_without_a_snapshot() {
        let mut game = make_test_game();
        let gid = game.gen_group_id();
        game.battlefield.insert(
            ObjectState::new_card("test-creature", PlayerId(1)),
            Qty::ONE,
            false,
            gid,
        );

        let ctx = ResolutionContext::new(gid, Vec::new());
        assert_eq!(game.context_controller(&ctx), 1);

        let unknown = ResolutionContext::new(GroupId(999), Vec::new());
        assert_eq!(game.context_controller(&unknown), 0);
    }
}
