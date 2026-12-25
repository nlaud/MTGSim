use crate::combat::DamageAssignment;
use crate::decision::{BlockAssignment, Decision, DecisionRequest, PriorityAction};
use crate::game::{Game, LogEvent};
use crate::object::{Group, GroupId, TargetChoice};
use crate::qty::Qty;
use crate::resolution::ResolutionContext;
use crate::rng::Rng;
use crate::turn::Step;
use mtg_ir::card_type::CardType;
use mtg_ir::effect::Effect;
use mtg_ir::effect::{Affected, ExileUntil};
use mtg_ir::keyword::KeywordId;
use mtg_ir::mana::ManaColor;
use mtg_ir::obj_ref::CounterKind;
use mtg_ir::{PlayerRef, Value, ZoneKind};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::panic::{AssertUnwindSafe, catch_unwind};
use thiserror::Error;

mod state_effects;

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
    #[error("{kind:?} reference names the pile {id}, which can merge away")]
    UnheldReference {
        kind: crate::references::ReferenceKind,
        id: GroupId,
    },
}

#[derive(Clone, Debug)]
pub struct PermanentSnapshot {
    pub name: String,
    pub is_creature_in_def: bool,
}

#[derive(Clone, Debug, Default)]
pub struct InvariantsChecker {
    pub prev_battlefield: HashMap<GroupId, PermanentSnapshot>,
    pub consecutive_priority_passes: usize,
    pub last_step: Option<Step>,
    pub last_turn: Option<u32>,
    pub last_stack_size: usize,
    pub last_stack_top: Option<(GroupId, Qty)>,
    pub seen_pass_trigger_fingerprints: HashMap<String, usize>,
    pub prev_attachments: HashMap<GroupId, GroupId>,
    pub prev_traits: HashMap<GroupId, (bool, bool)>,
    pub prev_optional_stack: HashMap<GroupId, (usize, String)>,
    pub log_cursor: usize,
}

const ARTIFACT_TOKEN_SUBTYPES: [&str; 10] = [
    "Treasure",
    "Clue",
    "Food",
    "Blood",
    "Gold",
    "Map",
    "Powerstone",
    "Junk",
    "Incubator",
    "Lander",
];

impl InvariantsChecker {
    pub fn new() -> Self {
        Self::default()
    }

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
        for g in game.stack.iter_top_to_bottom() {
            if let crate::object::ObjectKind::Ability(a) = &g.state.kind {
                if let Some(mtg_ir::Ability::Triggered(t)) = &a.ability {
                    let context = a.trigger_context.clone().unwrap_or_default();
                    let does_something = t.intervening_if.as_ref().is_none_or(|condition| {
                        game.evaluate_condition_from(
                            condition,
                            g.state.controller.0,
                            Some(a.source_group_id),
                            &context,
                        )
                    });
                    let illegal = game.illegal_target_flags(g);
                    let has_target = illegal.is_empty() || illegal.contains(&false);
                    if t.optional && does_something && has_target {
                        let name = game
                            .get_card_def(&crate::object::ObjectKind::Card(
                                a.source_card_id.clone().unwrap_or_default(),
                            ))
                            .map(|d| d.name.clone())
                            .unwrap_or_else(|| format!("{}", a.source_group_id));
                        self.prev_optional_stack
                            .insert(g.id, (g.state.controller.0, name));
                    }
                }
            }
        }
    }

    fn check_transitions(
        &self,
        game: &Game,
        decision: Option<&Decision>,
    ) -> Result<(), InvariantError> {
        check_artifact_tokens_are_not_creatures(game)?;
        self.check_created_artifact_tokens_remain(game)?;
        if matches!(
            decision,
            Some(Decision::DeclareAttackers { .. } | Decision::DeclareBlockers { .. })
        ) {
            self.check_attachments_stay_through_combat(game)?;
        }
        self.check_one_effect_did_not_animate_many(game)?;
        if matches!(decision, Some(Decision::PassPriority)) {
            self.check_optional_triggers_were_asked(game)?;
        }
        Ok(())
    }

    fn check_created_artifact_tokens_remain(&self, game: &Game) -> Result<(), InvariantError> {
        for ev in game.log_events.iter().skip(self.log_cursor) {
            if let crate::game::LogEvent::CreateTokens { name, seat, .. } = ev
                && !game.players[*seat].lost
            {
                if let Some(sub) = ARTIFACT_TOKEN_SUBTYPES
                    .iter()
                    .find(|t| t.eq_ignore_ascii_case(name.trim_end_matches(" Token")))
                {
                    let named =
                        |subtypes: &[String]| subtypes.iter().any(|s| s.eq_ignore_ascii_case(sub));
                    let present = game.battlefield.groups.iter().any(|g| {
                        named(&game.compute_characteristics(g).subtypes)
                            || matches!(&g.state.kind, crate::object::ObjectKind::Token(token)
                                if token.back.is_some() && named(&token.subtypes))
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
        Ok(())
    }

    fn check_attachments_stay_through_combat(&self, game: &Game) -> Result<(), InvariantError> {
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
        Ok(())
    }

    fn check_one_effect_did_not_animate_many(&self, game: &Game) -> Result<(), InvariantError> {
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
            let is_copy = game
                .get_card_def(&g.state.kind)
                .is_some_and(|d| d.active_name(&g.state) != chars.name);
            if is_copy {
                continue;
            }
            let is_vehicle = chars.subtypes.iter().any(|t| t == "Vehicle");
            if !was_creature && !is_vehicle && chars.card_types.contains(&CardType::Creature) {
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
        Ok(())
    }

    fn check_optional_triggers_were_asked(&self, game: &Game) -> Result<(), InvariantError> {
        for (id, (controller, name)) in &self.prev_optional_stack {
            if game.players[*controller].lost {
                continue;
            }
            let was_countered = || {
                let countered = crate::game::LogEvent::countered(name);
                game.log_events[self.log_cursor.min(game.log_events.len())..].contains(&countered)
            };
            if !game.stack.iter_top_to_bottom().any(|g| g.id == *id) && !was_countered() {
                return Err(InvariantError::OptionalTriggerNotAsked {
                    source_name: name.clone(),
                });
            }
        }
        Ok(())
    }

    pub fn check_after_decision(
        &mut self,
        game: &Game,
        decision: Option<&Decision>,
    ) -> Result<(), InvariantError> {
        if let Some(err) = game.effect_mismatches.first() {
            return Err(InvariantError::EffectMismatch(err.clone()));
        }
        check_game_invariants(game)?;
        self.check_transitions(game, decision)?;
        check_animated_permanents_have_toughness(game)?;
        self.seed_battlefield(game);
        self.check_priority_passes_progress(game, decision)
    }

    fn check_priority_passes_progress(
        &mut self,
        game: &Game,
        decision: Option<&Decision>,
    ) -> Result<(), InvariantError> {
        let current_stack_size: usize = game
            .stack
            .iter_top_to_bottom()
            .map(|g| g.qty.to_i64().unwrap_or(1).max(1) as usize)
            .sum();

        if let Some(Decision::PassPriority) = decision {
            self.consecutive_priority_passes += 1;
            let step_changed =
                self.last_step != Some(game.step) || self.last_turn != Some(game.turn_number);

            let stack_progressed = game.pending_resolution.is_some()
                || current_stack_size < self.last_stack_size
                || self.last_stack_top.as_ref().is_some_and(|(top, qty)| {
                    game.stack.find(*top).is_none_or(|group| group.qty < *qty)
                });

            if step_changed || stack_progressed {
                self.consecutive_priority_passes = 1;
                self.seen_pass_trigger_fingerprints.clear();
            } else {
                self.check_passes_without_progress(game, current_stack_size)?;
            }
        } else if decision.is_some() {
            self.consecutive_priority_passes = 0;
            self.seen_pass_trigger_fingerprints.clear();
        }

        self.last_step = Some(game.step);
        self.last_turn = Some(game.turn_number);
        self.last_stack_size = current_stack_size;
        self.last_stack_top = game.stack.top().map(|run| (run.id, run.qty.clone()));

        Ok(())
    }

    fn check_passes_without_progress(
        &mut self,
        game: &Game,
        current_stack_size: usize,
    ) -> Result<(), InvariantError> {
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

        if self.consecutive_priority_passes > 2 * game.players.len() && current_stack_size > 0 {
            return Err(InvariantError::SoftLock {
                trigger_desc:
                    "priority passed repeatedly without stack resolving or step advancing"
                        .to_string(),
                count: self.consecutive_priority_passes,
            });
        }
        Ok(())
    }
}

fn check_animated_permanents_have_toughness(game: &Game) -> Result<(), InvariantError> {
    if state_based_actions_wait(game) {
        return Ok(());
    }
    for g in &game.battlefield.groups {
        let is_creature_in_def = game.get_card_def(&g.state.kind).is_some_and(|d| {
            d.faces
                .iter()
                .any(|f| f.card_types.contains(&CardType::Creature))
        });
        if !is_creature_in_def {
            let chars = game.compute_characteristics(g);
            if chars.card_types.contains(&CardType::Creature) && chars.toughness.unwrap_or(0) <= 0 {
                let name = game
                    .get_card_def(&g.state.kind)
                    .map(|d| d.name.clone())
                    .unwrap_or_else(|| format!("{}", g.id));
                return Err(InvariantError::NonCreatureDiedToZeroToughness { id: g.id, name });
            }
        }
    }
    Ok(())
}

/// A creature token that another permanent gives a type such as Clue.
fn is_plain_creature_token(kind: &crate::object::ObjectKind) -> bool {
    matches!(kind, crate::object::ObjectKind::Token(token)
    if token.card_types.contains(&CardType::Creature)
        && !token.subtypes.iter().any(|own| {
            ARTIFACT_TOKEN_SUBTYPES.iter().any(|t| own.eq_ignore_ascii_case(t))
        }))
}

fn is_card_or_copy(kind: &crate::object::ObjectKind) -> bool {
    match kind {
        crate::object::ObjectKind::Card(_) => true,
        crate::object::ObjectKind::Token(token) => token.copy_art.is_some(),
        crate::object::ObjectKind::Ability(_) => false,
    }
}

fn check_artifact_tokens_are_not_creatures(game: &Game) -> Result<(), InvariantError> {
    for g in &game.battlefield.groups {
        let chars = game.compute_characteristics(g);
        if chars.card_types.contains(&CardType::Creature)
            && chars.subtypes.iter().any(|s| {
                ARTIFACT_TOKEN_SUBTYPES
                    .iter()
                    .any(|t| s.eq_ignore_ascii_case(t))
            })
            && !(is_card_or_copy(&g.state.kind)
                && game
                    .get_card_def(&g.state.kind)
                    .is_some_and(|d| d.face.card_types.contains(&CardType::Creature)))
            && !is_plain_creature_token(&g.state.kind)
        {
            return Err(InvariantError::ArtifactTokenIsCreature {
                id: g.id,
                name: chars.name.clone(),
            });
        }
    }
    Ok(())
}

const PHASED_OUT: &str = "phased out";

fn all_groups_with_locations(game: &Game) -> Vec<(&Group, String)> {
    let mut groups = Vec::new();

    for g in &game.battlefield.groups {
        groups.push((g, "battlefield".to_string()));
    }
    for p in &game.phased_out {
        groups.push((&p.group, PHASED_OUT.to_string()));
    }
    for g in game.stack.iter_top_to_bottom() {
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
        for g in p.library.iter_top_to_bottom() {
            groups.push((g, format!("library(seat {seat})")));
        }
        for g in p.graveyard.iter_top_to_bottom() {
            groups.push((g, format!("graveyard(seat {seat})")));
        }
    }

    groups
}

fn check_commander_designations(
    game: &Game,
    all: &[(&Group, String)],
) -> Result<(), InvariantError> {
    let slots = game.commander_slots();
    let mut found = vec![0usize; slots.len()];
    for (g, loc) in all {
        for id in g.state.commander_ids() {
            let Some((owner, card_id)) = slots.get(id.0) else {
                return Err(InvariantError::CommanderDesignation(format!(
                    "group {} in {loc} is commander {}, which does not exist",
                    g.id, id.0
                )));
            };
            let matches_card = if g.state.commander == Some(id) {
                g.state.kind == crate::object::ObjectKind::Card(card_id.clone())
            } else if g
                .state
                .melded
                .as_ref()
                .is_some_and(|m| m.other_commander == Some(id))
            {
                g.state.melded.as_ref().is_some_and(|m| m.other == *card_id)
            } else {
                g.state.merged.iter().any(|c| {
                    c.commander == Some(id)
                        && c.kind == crate::object::ObjectKind::Card(card_id.clone())
                })
            };
            if g.state.owner.0 != *owner || !matches_card {
                return Err(InvariantError::CommanderDesignation(format!(
                    "group {} in {loc} is commander {} but is another card or has another owner",
                    g.id, id.0
                )));
            }
            if g.qty != Qty::ONE {
                return Err(InvariantError::CommanderDesignation(format!(
                    "commander {} is a pile of {} objects in {loc}",
                    id.0, g.qty
                )));
            }
            found[id.0] += 1;
        }
    }
    for (index, (owner, _)) in slots.iter().enumerate() {
        let expected = usize::from(!game.players[*owner].lost || game.is_over());
        if found[index] != expected {
            return Err(InvariantError::CommanderDesignation(format!(
                "commander {index} is {} objects, expected {expected}",
                found[index]
            )));
        }
    }
    Ok(())
}

fn check_left_players_hold_nothing(
    game: &Game,
    all: &[(&Group, String)],
) -> Result<(), InvariantError> {
    if game.is_over() {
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

pub fn check_game_invariants(game: &Game) -> Result<(), InvariantError> {
    let all = all_groups_with_locations(game);
    check_group_ids_unique(&all)?;
    if !state_based_actions_wait(game) {
        check_attachments_on_battlefield(game, &all)?;
    }
    check_characteristics_compute(game)?;
    check_group_counts_not_negative(&all)?;
    check_player_counts_not_negative(game)?;
    check_commander_designations(game, &all)?;
    check_left_players_hold_nothing(game, &all)?;
    check_references_are_pinned(game)?;
    if let Some(req) = &game.pending_request {
        check_decision_request_has_legal_answer(game, req)?;
    }
    check_full_view_agrees(game)?;
    for seat in 0..game.players.len() {
        check_seat_view_agrees(game, seat)?;
    }
    Ok(())
}

fn check_references_are_pinned(game: &Game) -> Result<(), InvariantError> {
    for (kind, id) in game.held_references() {
        if game.battlefield.find(id).is_some_and(|group| !group.pinned) {
            return Err(InvariantError::UnheldReference { kind, id });
        }
    }
    Ok(())
}

fn state_based_actions_wait(game: &Game) -> bool {
    let choosing_mana = matches!(
        game.pending_request,
        Some(DecisionRequest::ChooseColorChoice { .. })
    );
    game.pending_cast.is_some() || game.pending_resolution.is_some() || choosing_mana
}

fn check_group_ids_unique(all: &[(&Group, String)]) -> Result<(), InvariantError> {
    let mut seen_ids: HashMap<GroupId, String> = HashMap::new();
    for (g, loc) in all {
        if let Some(prev_loc) = seen_ids.insert(g.id, loc.clone()) {
            return Err(InvariantError::DuplicateGroupId {
                id: g.id,
                zone1: prev_loc,
                zone2: loc.clone(),
            });
        }
    }
    Ok(())
}

fn check_attachments_on_battlefield(
    game: &Game,
    all: &[(&Group, String)],
) -> Result<(), InvariantError> {
    let battlefield_ids: HashSet<GroupId> = game.battlefield.groups.iter().map(|g| g.id).collect();
    for (g, _) in all.iter().filter(|(_, place)| place != PHASED_OUT) {
        if let Some(target_id) = g.state.attached_to
            && !battlefield_ids.contains(&target_id)
        {
            return Err(InvariantError::DanglingAttachment {
                attachment: g.id,
                target: target_id,
            });
        }
    }
    Ok(())
}

fn check_characteristics_compute(game: &Game) -> Result<(), InvariantError> {
    for g in &game.battlefield.groups {
        let res = catch_unwind(AssertUnwindSafe(|| game.compute_characteristics(g)));
        if res.is_err() {
            return Err(InvariantError::CharacteristicsPanic(g.id));
        }
    }
    Ok(())
}

fn check_group_counts_not_negative(all: &[(&Group, String)]) -> Result<(), InvariantError> {
    for (g, loc) in all {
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
    Ok(())
}

fn check_player_counts_not_negative(game: &Game) -> Result<(), InvariantError> {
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
    Ok(())
}

struct ViewSummary {
    battlefield: usize,
    stack: usize,
    turn_number: u32,
    step: Step,
    phase: crate::turn::Phase,
}

fn check_view_summary_agrees(
    game: &Game,
    label: &str,
    view: ViewSummary,
) -> Result<(), InvariantError> {
    if view.battlefield != game.battlefield.groups.len() {
        return Err(InvariantError::ViewDisagreement(format!(
            "{label} battlefield count {} != game {}",
            view.battlefield,
            game.battlefield.groups.len()
        )));
    }
    if view.stack != game.stack.len() {
        return Err(InvariantError::ViewDisagreement(format!(
            "{label} stack count {} != game {}",
            view.stack,
            game.stack.len()
        )));
    }
    if view.turn_number != game.turn_number {
        return Err(InvariantError::ViewDisagreement(format!(
            "{label} turn {} != game {}",
            view.turn_number, game.turn_number
        )));
    }
    if view.step != game.step {
        return Err(InvariantError::ViewDisagreement(format!(
            "{label} step {:?} != game {:?}",
            view.step, game.step
        )));
    }
    if view.phase != game.phase {
        return Err(InvariantError::ViewDisagreement(format!(
            "{label} phase {:?} != game {:?}",
            view.phase, game.phase
        )));
    }
    Ok(())
}

fn check_full_view_agrees(game: &Game) -> Result<(), InvariantError> {
    let full_res = catch_unwind(AssertUnwindSafe(|| game.full_view()));
    let full_view =
        full_res.map_err(|e| InvariantError::ViewPanic(format!("full_view panicked: {e:?}")))?;
    check_view_summary_agrees(
        game,
        "full_view",
        ViewSummary {
            battlefield: full_view.battlefield.len(),
            stack: full_view.stack.len(),
            turn_number: full_view.turn_number,
            step: full_view.step,
            phase: full_view.phase,
        },
    )
}

fn check_seat_view_agrees(game: &Game, seat: usize) -> Result<(), InvariantError> {
    let seat_res = catch_unwind(AssertUnwindSafe(|| game.seat_view(seat)));
    let seat_view = seat_res
        .map_err(|e| InvariantError::ViewPanic(format!("seat_view({seat}) panicked: {e:?}")))?;
    check_view_summary_agrees(
        game,
        &format!("seat_view({seat})"),
        ViewSummary {
            battlefield: seat_view.battlefield.len(),
            stack: seat_view.stack.len(),
            turn_number: seat_view.turn_number,
            step: seat_view.step,
            phase: seat_view.phase,
        },
    )?;
    for g_view in &seat_view.battlefield {
        if g_view.state.effective_keywords.contains(&KeywordId::Haste)
            && g_view.state.summoning_sick
        {
            return Err(InvariantError::ViewDisagreement(format!(
                "permanent {} has haste but is shown as summoning sick in seat_view({seat})",
                g_view.id
            )));
        }
        if g_view.state.card_types.contains(&CardType::Creature)
            && let Some(g) = game.battlefield.find(g_view.id)
        {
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
    Ok(())
}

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
            convoke,
            ..
        } => {
            if *can_auto_pay
                || !mana_abilities.is_empty()
                || !convoke.is_empty()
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
                .map(|(_, q, p)| q.to_i64().unwrap_or(1) * i64::from(*p).max(0))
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
        | DecisionRequest::ArrangeLibraryTop { .. }
        | DecisionRequest::ChooseLibraryCards { .. }
        | DecisionRequest::ChooseBehold { .. }
        | DecisionRequest::ChooseHandCards { .. }
        | DecisionRequest::ChooseProliferate { .. }
        | DecisionRequest::ChoosePermanent { .. }
        | DecisionRequest::ChooseExert { .. }
        | DecisionRequest::ChoosePlayer { .. }
        | DecisionRequest::ChooseVote { .. }
        | DecisionRequest::ChooseEffectOption { .. }
        | DecisionRequest::ChooseTimeTravel { .. }
        | DecisionRequest::ChooseWaterbend { .. }
        | DecisionRequest::ChooseOptionalCosts { .. }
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

fn random_band(
    rules: &[crate::keywords::BandRule],
    attacks: &[(GroupId, Qty, crate::combat::AttackTarget)],
    rng: &mut Rng,
) -> Vec<Vec<usize>> {
    if rules.is_empty() || rng.next_bounded(2) == 0 {
        return Vec::new();
    }
    let rule = &rules[rng.next_bounded(rules.len() as u64) as usize];
    let Some(first) = attacks
        .iter()
        .position(|(id, _, _)| rule.starters.contains(id))
    else {
        return Vec::new();
    };
    let with_first = attacks.iter().enumerate().filter(|(i, (id, _, target))| {
        *i != first
            && *target == attacks[first].2
            && (rule.starters.contains(id) || rule.others.contains(id))
    });
    let most = 1 + rng.next_bounded(3) as usize;
    let mut band = vec![first];
    band.extend(with_first.map(|(i, _)| i).take(most));
    if band.len() > 1 {
        vec![band]
    } else {
        Vec::new()
    }
}

fn legal_or_required(game: &Game, wanted: Decision, required: Decision) -> Decision {
    if wanted == required || game.clone().submit(wanted.clone()).is_err() {
        required
    } else {
        wanted
    }
}

fn hand_cards_offered(game: &Game, seat: usize, cards: &[GroupId]) -> usize {
    cards
        .iter()
        .filter_map(|id| game.players.get(seat)?.hand.find(*id))
        .map(|group| group.qty.to_usize().unwrap_or(usize::MAX))
        .fold(0, usize::saturating_add)
}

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

const PASS_PRIORITY_ONE_IN: u64 = 4;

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

            let take_action = rng.next_bounded(PASS_PRIORITY_ONE_IN) != 0;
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
            current,
            ..
        } => {
            if targets.len() != legal_choices.len() {
                return None;
            }
            let retargets = !current.is_empty();
            let mut chosen = Vec::new();
            for (i, spec) in targets.iter().enumerate() {
                if spec.count == 0 {
                    continue;
                }
                if legal_choices[i].is_empty() {
                    if spec.up_to {
                        chosen.push(TargetChoice::Skipped);
                        continue;
                    }
                    return None;
                }
                if spec.up_to && !retargets && rng.next_bounded(4) == 0 {
                    chosen.push(TargetChoice::Skipped);
                    continue;
                }
                let fresh: Vec<_> = legal_choices[i]
                    .iter()
                    .filter(|c| {
                        let picked = chosen.iter().filter(|other| other == c).count();
                        let copies = match c {
                            TargetChoice::Object(id) => game
                                .battlefield
                                .find(*id)
                                .and_then(|group| group.qty.to_usize())
                                .unwrap_or(1),
                            TargetChoice::Player(_) | TargetChoice::Skipped => 1,
                        };
                        picked < copies
                    })
                    .copied()
                    .collect();
                if fresh.is_empty() && spec.up_to {
                    chosen.push(TargetChoice::Skipped);
                    continue;
                }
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
            band_rules,
            ..
        } => {
            let required = game.required_combat_decision()?;
            let Decision::DeclareAttackers { attacks: base, .. } = &required else {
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
            let bands = random_band(band_rules, &attacks, rng);
            Some(legal_or_required(
                game,
                Decision::DeclareAttackers { attacks, bands },
                required,
            ))
        }
        DecisionRequest::DeclareBlockers {
            legal_blockers,
            attackers,
            ..
        } => {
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
            Some(legal_or_required(
                game,
                Decision::DeclareBlockers { blocks },
                required,
            ))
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
                let affordable: Vec<usize> = (0..options.len())
                    .filter(|idx| !options[*idx].unaffordable)
                    .collect();
                let idx = rng.next_bounded(affordable.len().max(1) as u64) as usize;
                Some(Decision::ChooseFace {
                    choice_index: affordable.get(idx).copied().unwrap_or(0),
                })
            }
        }
        DecisionRequest::ChooseCrew {
            keyword,
            power,
            options,
            ..
        } => crate::keywords::crew::fewest_to_tap(*keyword, *power, options)
            .map(|choices| Decision::ChooseCrew { choices }),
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
        DecisionRequest::ChooseGraveyardCards {
            options,
            max,
            min_mana_value,
            min_cards,
            ..
        } => {
            let mut choices = Vec::new();
            let mut mv = 0u32;
            for &id in options {
                let have = game
                    .players
                    .iter()
                    .find_map(|p| p.graveyard.find(id).and_then(|g| g.qty.to_usize()))
                    .unwrap_or(1);
                for _ in 0..have {
                    if choices.len() >= *min_cards as usize && mv >= *min_mana_value {
                        break;
                    }
                    if max.is_some_and(|m| choices.len() >= m as usize) {
                        break;
                    }
                    choices.push(id);
                    mv += game.graveyard_card_mana_value(id);
                }
            }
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
        DecisionRequest::ArrangeLibraryTop {
            cards,
            arrange_kind,
            ..
        } => {
            let mut top = Vec::new();
            let mut other = Vec::new();
            for c in cards {
                if !arrange_kind.keeps_cards_together() && rng.next_bounded(2) == 0 {
                    other.push(c.group_id);
                } else {
                    top.push(c.group_id);
                }
            }
            Some(Decision::ArrangeLibraryTop { top, other })
        }
        DecisionRequest::ChooseHandCards { .. } => Some(Decision::ChooseHandCards {
            choices: game.default_hand_cards(rng.next_bounded(2) == 1),
        }),
        DecisionRequest::ChooseBehold { options, .. } => Some(Decision::ChooseBehold {
            choice: options.first().copied(),
        }),
        DecisionRequest::ChooseProliferate {
            permanent_options,
            player_options,
            ..
        } => Some(Decision::ChooseProliferate {
            permanents: permanent_options.clone(),
            players: player_options.clone(),
        }),
        DecisionRequest::ChoosePermanent { options, .. } => options
            .first()
            .copied()
            .map(|choice| Decision::ChoosePermanent { choice }),
        DecisionRequest::ChooseExert { options, .. } => Some(Decision::ChooseExert {
            chosen: options.iter().map(|gid| (*gid, Qty::ONE)).collect(),
        }),
        DecisionRequest::ChoosePlayer { options, .. } => options
            .first()
            .copied()
            .map(|choice| Decision::ChoosePlayer { choice }),
        DecisionRequest::ChooseVote { options, .. } => (!options.is_empty())
            .then(|| rng.next_bounded(options.len() as u64) as usize)
            .map(|choice| Decision::ChooseVote {
                choice: Some(choice),
            }),
        DecisionRequest::ChooseEffectOption { options, .. } => (!options.is_empty())
            .then(|| rng.next_bounded(options.len() as u64) as usize)
            .map(|choice| Decision::ChooseEffectOption { choice }),
        DecisionRequest::ChooseTimeTravel { .. } => Some(Decision::ChooseTimeTravel {
            choices: Vec::new(),
        }),
        DecisionRequest::ChooseOptionalCosts {
            options,
            may_decline,
            ..
        } => {
            let mut times = vec![0; options.len()];
            let place = rng.next_bounded(options.len().max(1) as u64) as usize;
            if let Some(option) = options.get(place) {
                times[place] = rng.next_bounded(u64::from(option.max) + 1) as u32;
            }
            if !may_decline && times.iter().all(|times| *times == 0) {
                let must = options.iter().position(|option| option.max > 0)?;
                times[must] = 1;
            }
            Some(Decision::ChooseOptionalCosts { times })
        }
        DecisionRequest::ChooseWaterbend { .. } => Some(Decision::ChooseWaterbend {
            choices: Vec::new(),
        }),
        DecisionRequest::ChooseLibraryCards {
            cards, min, max, ..
        } => {
            let mut selectable: Vec<_> = cards
                .iter()
                .filter(|c| c.selectable)
                .map(|c| c.group_id)
                .collect();
            let span = max.saturating_sub(*min);
            let want = min + rng.next_bounded(span as u64 + 1) as usize;
            let take = want.min(selectable.len());
            selectable.truncate(take);
            Some(Decision::ChooseLibraryCards { chosen: selectable })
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
                sticker: Some(o.sticker.id),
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
                .map(|(g, n)| {
                    (
                        *g,
                        (0..*n)
                            .map(|_| crate::sectors::Sector::ALL[rng.next_bounded(3) as usize])
                            .collect(),
                    )
                })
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

#[derive(Clone, Debug)]
pub struct PermanentEffectState {
    pub id: GroupId,
    pub qty: Qty,
    pub kind: crate::object::ObjectKind,
    pub owner: usize,
    pub controller: usize,
    pub tapped: bool,
    pub marked_damage: i32,
    pub regeneration_shields: u32,
    pub static_regenerate: bool,
    pub counters: BTreeMap<CounterKind, Qty>,
    pub power: Option<i32>,
    pub toughness: Option<i32>,
    pub card_types: Vec<CardType>,
    pub keywords: Vec<KeywordId>,
    pub applied_effects_len: usize,
    pub attached_to: Option<GroupId>,
    pub current_face: usize,
    pub face_down: bool,
    pub melded: bool,
    pub merged: bool,
    pub prepared: bool,
}

#[derive(Clone, Debug)]
pub struct PlayerEffectState {
    pub seat: usize,
    pub life: Qty,
    pub hand_count: usize,
    pub library_count: usize,
    pub graveyard_count: usize,
    pub counters: BTreeMap<CounterKind, Qty>,
    pub sideboard_len: usize,
    pub attraction_deck_len: usize,
    pub lost: bool,
}

#[derive(Clone, Debug)]
pub struct StackObjectSnapshot {
    pub id: GroupId,
    pub qty: Qty,
    pub is_card: bool,
    pub is_copy: bool,
    pub cant_be_countered: bool,
    pub controller: usize,
}

#[derive(Clone, Debug)]
pub struct DeferredEffectCheck {
    pub eff: Effect,
    pub controller: usize,
    pub context: ResolutionContext,
    pub snap: EffectSnapshot,
}

pub type ExcessDamageTarget = (TargetChoice, i64, Option<(usize, i64)>);

#[derive(Clone, Debug)]
pub struct EffectSnapshot {
    pub players: Vec<PlayerEffectState>,
    pub battlefield: HashMap<GroupId, PermanentEffectState>,
    pub stack: Vec<StackObjectSnapshot>,
    pub affected_groups: Vec<GroupId>,
    pub affected_qty: HashMap<GroupId, Qty>,
    pub token_count: usize,
    pub tokens_per_recipient: Option<usize>,
    pub token_source_ready: bool,
    pub emblem_count: usize,
    pub continuous_effects_len: usize,
    pub become_copy_targets: Vec<GroupId>,
    pub expected_stack_copies: usize,
    pub stack_copy_count: usize,
    pub meld_pair: Option<(GroupId, GroupId)>,
    pub evaluated_qty: Option<Qty>,
    pub undefined_commander_quality: bool,
    pub exile_count: usize,
    pub exile_ids: Vec<GroupId>,
    pub exile_linked: Vec<(GroupId, usize, bool)>,
    pub graveyard_matching: Vec<GroupId>,
    pub sacrifice_candidates: Vec<(usize, Vec<(GroupId, Qty)>)>,
    pub exiled_matching_count: usize,
    pub outside_matching: HashMap<usize, usize>,
    pub source_on_stack: bool,
    pub source_in_graveyard: Option<(usize, Qty)>,
    pub granter_location: Option<(crate::zone::ZoneId, GroupId, usize, bool)>,
    pub triggering_exile_target: Option<(crate::zone::ZoneId, GroupId, Qty)>,
    pub damage_recipients: Vec<(TargetChoice, Qty)>,
    pub divided_damage_targets: Vec<(TargetChoice, i64)>,
    pub excess_damage_targets: Vec<ExcessDamageTarget>,
    pub has_damage_source: bool,
    pub damage_source_options_empty: bool,
    pub replacement_effects_len: usize,
    pub move_counters_from_to: Option<(GroupId, GroupId)>,
    pub move_all_from_counters: Vec<(CounterKind, Qty)>,
    pub move_all_from_gid: Option<GroupId>,
    pub move_all_to: Option<GroupId>,
    pub log_cursor: usize,
    pub decision_cursor: usize,
    pub game_event_cursor: usize,
    pub state: state_effects::StateSnapshot,
}

pub fn is_control_flow_effect(eff: &Effect) -> bool {
    matches!(
        eff,
        Effect::Modal(_)
            | Effect::ScalePt { .. }
            | Effect::DoubleLife { .. }
            | Effect::DoubleCounters { .. }
            | Effect::DoubleMana { .. }
            | Effect::Fight { .. }
            | Effect::ExchangeControl { .. }
            | Effect::ExchangeLifeTotals { .. }
            | Effect::ExchangeZones { .. }
            | Effect::ExchangeLifeWithToughness { .. }
            | Effect::Conditional { .. }
            | Effect::SelfReplacement { .. }
            | Effect::UnlessPays { .. }
            | Effect::PumpByValue { .. }
            | Effect::StationCounters
    )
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
                counters: p.counters.clone(),
                sideboard_len: p.sideboard.len(),
                attraction_deck_len: game.attraction_decks.get(p.seat).map_or(0, Vec::len),
                lost: p.lost,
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
                    owner: g.state.owner.0,
                    controller: game.effective_controller(g),
                    tapped: g.state.tapped,
                    marked_damage: g.state.marked_damage,
                    regeneration_shields: g.state.regeneration_shields,
                    static_regenerate: chars.as_ref().is_some_and(|c| c.static_regenerate),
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
                    attached_to: g.state.attached_to,
                    current_face: g.state.current_face,
                    face_down: g.state.face_down,
                    melded: g.state.melded.is_some(),
                    merged: !g.state.merged.is_empty(),
                    prepared: g.state.prepared,
                },
            );
        }

        let stack = game
            .stack
            .iter_top_to_bottom()
            .map(|g| {
                let ability_un_counterable = matches!(
                    &g.state.kind,
                    crate::object::ObjectKind::Ability(ab)
                        if matches!(
                            &ab.ability,
                            Some(mtg_ir::Ability::Triggered(ta))
                                if ta.limit.is_some_and(|l| l.is_cant_be_countered())
                        )
                );
                StackObjectSnapshot {
                    id: g.id,
                    qty: g.qty.clone(),
                    is_card: matches!(g.state.kind, crate::object::ObjectKind::Card(_)),
                    is_copy: g.state.is_copy,
                    cant_be_countered: ability_un_counterable
                        || game.stack_object_cant_be_countered(&g.state),
                    controller: g.state.controller.0,
                }
            })
            .collect();

        let affected = match eff {
            Effect::Sacrifice {
                target: mtg_ir::effect::Affected::Filtered(mtg_ir::Filter::SelfRef),
                ..
            } => {
                let source = context.source_permanent();
                game.battlefield
                    .find(source)
                    .map(|g| vec![(g.id, g.qty.clone())])
                    .unwrap_or_default()
            }
            Effect::Sacrifice {
                target: mtg_ir::effect::Affected::Filtered(filter),
                ..
            } => game
                .battlefield
                .groups
                .iter()
                .filter(|g| {
                    game.effective_controller(g) == controller
                        && game.matches_filter_static(g, filter, controller)
                })
                .map(|g| (g.id, g.qty.clone()))
                .collect(),
            Effect::Sacrifice {
                target,
                by_its_controller: false,
            } => game
                .get_affected_groups(target, controller, context)
                .into_iter()
                .filter(|(id, _, _)| {
                    game.battlefield
                        .find(*id)
                        .is_some_and(|group| game.effective_controller(group) == controller)
                })
                .map(|(g, q, _)| (g, q))
                .collect(),
            Effect::Destroy { target, .. }
            | Effect::Regenerate { target }
            | Effect::Exile { target, .. }
            | Effect::ExileFaceDown { target }
            | Effect::Flicker { target, .. }
            | Effect::ReturnToHand { target }
            | Effect::PutOnTopOfLibrary { target }
            | Effect::Tap { target }
            | Effect::Untap { target }
            | Effect::PutCounters { target, .. }
            | Effect::RemoveCounters { target, .. }
            | Effect::DealDamage { target, .. }
            | Effect::Sacrifice { target, .. } => game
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
            Effect::CreateToken { count, .. }
            | Effect::CreateTokenCopy { count, .. }
            | Effect::CreateTokenCopyOfSource { count, .. }
            | Effect::CreateTokenCopyOf { count, .. } => Some(
                game.eval_amount(count, context).to_usize().unwrap_or(1)
                    * context.batch_qty.to_usize().unwrap_or(1),
            ),
            Effect::CreateNamedToken { .. } => Some(context.batch_qty.to_usize().unwrap_or(1)),
            _ => None,
        };

        let token_source_ready = match eff {
            Effect::CreateNamedToken { name, .. } => game.catalog.get_by_name(name).is_some(),
            Effect::CreateTokenCopy { .. } => context
                .current_targets
                .first()
                .and_then(|t| match t {
                    TargetChoice::Object(gid) => game.copiable_values_of(*gid),
                    _ => None,
                })
                .is_some_and(|copied| !game.token_copy_would_enchant_nothing(copied, controller)),
            Effect::CreateTokenCopyOfSource { .. } => game
                .last_copiable_values_of(context.source_permanent())
                .is_some_and(|copied| !game.token_copy_would_enchant_nothing(copied, controller)),
            Effect::CreateTokenCopyOf { object, .. } => game
                .object_named(object, context)
                .and_then(|gid| game.last_copiable_values_of(gid))
                .is_some_and(|copied| !game.token_copy_would_enchant_nothing(copied, controller)),
            _ => true,
        };

        let emblem_count: usize = game
            .command
            .groups
            .iter()
            .filter(|g| game.is_emblem(&g.state))
            .map(|g| g.qty.to_usize().unwrap_or(1))
            .sum();

        let become_copy_targets = match eff {
            Effect::BecomeCopy { becomers, .. } => {
                let target_ready = context
                    .current_targets
                    .first()
                    .and_then(|t| match t {
                        TargetChoice::Object(gid) => game.copiable_values_of(*gid),
                        _ => None,
                    })
                    .is_some();
                if target_ready {
                    match becomers {
                        Some(filter) => game
                            .get_affected_groups(
                                &Affected::Filtered(filter.clone()),
                                controller,
                                context,
                            )
                            .into_iter()
                            .map(|(gid, _, _)| gid)
                            .collect(),
                        None => game
                            .battlefield
                            .find(context.source_permanent())
                            .map(|_| vec![context.source_permanent()])
                            .unwrap_or_default(),
                    }
                } else {
                    Vec::new()
                }
            }
            _ => Vec::new(),
        };

        let stack_copy_count: usize = game
            .stack
            .iter_top_to_bottom()
            .filter(|g| g.state.is_copy)
            .map(|g| g.qty.to_usize().unwrap_or(1))
            .sum();

        let expected_stack_copies = match eff {
            Effect::CopySpell { target, .. } | Effect::CopyAbility { target, .. } => {
                let target_gid = match target {
                    Affected::Ref(mtg_ir::obj_ref::ObjRef::Triggering) => context
                        .trigger_context
                        .as_ref()
                        .and_then(|tc| tc.triggering_object.as_ref())
                        .map(|snap| snap.old_group_id),
                    _ => context.current_targets.first().and_then(|t| match t {
                        TargetChoice::Object(gid) => Some(*gid),
                        _ => None,
                    }),
                };
                target_gid
                    .and_then(|gid| game.stack.find(gid))
                    .filter(|run| {
                        !(matches!(eff, Effect::CopySpell { .. })
                            && game.stack_object_cant_be_copied(&run.state))
                    })
                    .map_or(0, |_| 1)
            }
            Effect::CopySpellTimes { target, count, .. } => game
                .copied_spell_state(target, context)
                .filter(|state| !game.stack_object_cant_be_copied(state))
                .and_then(|_| game.eval_context_value(count, context).to_usize())
                .unwrap_or(0),
            Effect::CopyForEachCouldTarget { spell, candidates } => {
                if let Some(original) = game.copied_stack_object(spell, context)
                    && let Some(run) = game.stack.find(original)
                {
                    let current = &run.state.targets;
                    let mut total = 0usize;
                    for choice in game.get_legal_target_choices(
                        controller,
                        candidates,
                        Some(Game::targeting_source(run)),
                    ) {
                        if !current.contains(&choice)
                            && game.legal_for_every_target(original, controller, &choice)
                        {
                            let objs = match choice {
                                TargetChoice::Object(gid) => game.objects_in_pile(gid, 1000).max(1),
                                TargetChoice::Player(_) | TargetChoice::Skipped => 1,
                            };
                            total += objs;
                        }
                    }
                    total
                } else {
                    0
                }
            }
            Effect::CopyWithTarget { spell, .. } => {
                if let Some(original) = game.copied_stack_object(spell, context)
                    && let Some(choice) = context.current_targets.first()
                    && game.stack.find(original).is_some()
                    && game.legal_for_every_target(original, controller, choice)
                {
                    1
                } else {
                    0
                }
            }
            _ => 0,
        };

        let meld_pair = match eff {
            Effect::Meld { partner, into } => {
                let source = context.source_permanent();
                game.meld_partner(controller, source, partner)
                    .filter(|p| {
                        game.catalog.get_by_name(into).is_some()
                            && [source, *p].iter().all(|id| game.is_printed_as_named(*id))
                    })
                    .map(|p| (source, p))
            }
            _ => None,
        };

        let (evaluated_qty, undefined_commander_quality) = match eff {
            Effect::Draw { count, .. }
            | Effect::Mill { count, .. }
            | Effect::Discard { count, .. }
            | Effect::PutTopIntoHand { count, .. }
            | Effect::ExileTopOfLibrary { count, .. }
            | Effect::SacrificeChoice { count, .. } => (
                Some(&game.eval_context_value(count, context) * &context.batch_qty),
                game.has_undefined_commander_quality(count, controller),
            ),
            Effect::DealDamage { amount, .. }
            | Effect::GainLife { amount, .. }
            | Effect::LoseLife { amount, .. }
            | Effect::DealDamageFrom { amount, .. }
            | Effect::DealDamageExcessToController { amount, .. } => (
                Some(&game.eval_context_value(amount, context) * &context.batch_qty),
                game.has_undefined_commander_quality(amount, controller),
            ),
            Effect::SetLife { value, .. } => (Some(game.eval_context_value(value, context)), false),
            Effect::PutCounters { count, .. } => {
                (Some(game.eval_context_value(count, context)), false)
            }
            Effect::RemoveCounters { count, .. }
            | Effect::MoveCounters { count, .. }
            | Effect::GivePlayerCounters { count, .. } => (
                Some(&game.eval_context_value(count, context) * &context.batch_qty),
                false,
            ),
            _ => (None, false),
        };

        let damage_recipients = match eff {
            Effect::DealDamage { target, .. } | Effect::DealDamageFrom { target, .. } => {
                game.damage_recipients(target, controller, context)
            }
            _ => Vec::new(),
        };

        let divided_damage_targets = match eff {
            Effect::DealDamageDivided { target, .. } => {
                let slots = target.count.max(1) as usize;
                let start = context.claimed_from(slots);
                let batch = context.batch_qty.to_i64().unwrap_or(1);
                let mut list = Vec::new();
                for part in 0..slots {
                    let pos = start + part;
                    if context.is_illegal_target(pos) {
                        continue;
                    }
                    if let (Some(&t), Some(&share)) =
                        (context.targets.get(pos), context.division.get(part))
                    {
                        list.push((t, i64::from(share) * batch));
                    }
                }
                list
            }
            _ => Vec::new(),
        };

        let excess_damage_targets = match eff {
            Effect::DealDamageExcessToController { target, amount } => {
                let amt = &game.eval_context_value(amount, context) * &context.batch_qty;
                let source = context.source_permanent();
                let deathtouch = game.source_has_deathtouch(source);
                let mut list = Vec::new();
                for (t, _qty) in game.damage_recipients(target, controller, context) {
                    let excess = game.excess_over_lethal(&t, &amt, deathtouch);
                    let main = (&amt - &excess).to_i64().unwrap_or(0).max(0);
                    let excess_i64 = excess.to_i64().unwrap_or(0).max(0);
                    let ctrl = match t {
                        TargetChoice::Object(gid) => game
                            .battlefield
                            .find(gid)
                            .map(|g| game.effective_controller(g)),
                        TargetChoice::Player(_) | TargetChoice::Skipped => None,
                    };
                    list.push((
                        t,
                        main,
                        ctrl.filter(|_| excess_i64 > 0).map(|s| (s, excess_i64)),
                    ));
                }
                list
            }
            _ => Vec::new(),
        };

        let has_damage_source = match eff {
            Effect::DealDamageFrom {
                source: mtg_ir::obj_ref::ObjRef::Granter,
                ..
            } => context.granter.is_some(),
            _ => true,
        };

        let damage_source_options_empty = match eff {
            Effect::PreventDamageFromChosenSource { source_filter, .. } => game
                .damage_source_options(source_filter.as_ref())
                .is_empty(),
            _ => false,
        };

        let move_counters_from_to = match eff {
            Effect::MoveCounters { from, to, .. } => {
                let sources = game.get_affected_groups(from, controller, context);
                let destinations = game.get_affected_groups(to, controller, context);
                if let ([(from_gid, _, _)], [(to_gid, _, _)]) =
                    (sources.as_slice(), destinations.as_slice())
                {
                    Some((*from_gid, *to_gid))
                } else {
                    None
                }
            }
            _ => None,
        };

        let (move_all_from_counters, move_all_from_gid, move_all_to) = match eff {
            Effect::MoveAllCounters { from, to } => {
                use mtg_ir::obj_ref::ObjRef;
                let (gid, snapshot) = match from {
                    ObjRef::Source => (Some(context.source), context.source_snapshot.as_ref()),
                    ObjRef::Triggering => (
                        None,
                        context
                            .trigger_context
                            .as_ref()
                            .and_then(|tc| tc.triggering_object.as_deref()),
                    ),
                    ObjRef::Granter => (game.granter_permanent(context.granter), None),
                    _ => (None, None),
                };
                let (counters, live_gid) = if let Some(id) = gid
                    && let Some(group) = game.battlefield.find(id)
                {
                    (
                        group
                            .state
                            .counters
                            .iter()
                            .map(|(k, v)| (*k, v.clone()))
                            .collect(),
                        Some(id),
                    )
                } else {
                    (
                        snapshot
                            .map(|s| {
                                s.state
                                    .counters
                                    .iter()
                                    .map(|(k, v)| (*k, v.clone()))
                                    .collect()
                            })
                            .unwrap_or_default(),
                        None,
                    )
                };
                let dests = game.get_affected_groups(to, controller, context);
                let to_gid = match dests.as_slice() {
                    [(id, _, _)] => Some(*id),
                    _ => None,
                };
                (counters, live_gid, to_gid)
            }
            _ => (Vec::new(), None, None),
        };

        let graveyard_matching = match eff {
            Effect::ReturnAllFromGraveyard { filter, to } => game.players[controller]
                .graveyard
                .iter_top_to_bottom()
                .filter(|g| {
                    matches!(g.state.kind, crate::object::ObjectKind::Card(_))
                        && game.state_matches_filter(
                            &g.state,
                            filter,
                            Some(context.source_permanent()),
                            controller,
                        )
                        && (*to != ZoneKind::Battlefield
                            || !game.card_must_stay_off_the_battlefield(g))
                })
                .map(|g| g.id)
                .collect(),
            _ => Vec::new(),
        };

        let exile_linked = match eff {
            Effect::ReturnExiledWith { to } => game
                .exile_link_of(context)
                .map(|link| {
                    game.linked_exiled(link)
                        .into_iter()
                        .map(|(gid, _, owner)| {
                            let can_enter = game.exile.find(gid).is_none_or(|g| {
                                *to != ZoneKind::Battlefield
                                    || !game.card_must_stay_off_the_battlefield(g)
                            });
                            (gid, owner, can_enter)
                        })
                        .collect()
                })
                .unwrap_or_default(),
            _ => Vec::new(),
        };

        let sacrifice_candidates = match eff {
            Effect::SacrificeChoice { player, filter, .. } => game
                .eval_context_player(player, controller, context)
                .into_iter()
                .map(|seat| {
                    (
                        seat,
                        game.sacrifice_options(seat, context.source_permanent(), filter),
                    )
                })
                .collect(),
            _ => Vec::new(),
        };

        let exiled_matching_count = match eff {
            Effect::PutExiledToGraveyard { owner } => game
                .exile
                .groups
                .iter()
                .filter(|g| {
                    matches!(g.state.kind, crate::object::ObjectKind::Card(_))
                        && game.matches_player_filter(owner, controller, g.state.owner.0)
                })
                .map(|g| g.qty.to_usize().unwrap_or(1))
                .sum(),
            _ => 0,
        };

        let mut outside_matching = HashMap::new();
        if let Effect::TakeFromOutsideGame { filter, player } = eff {
            let source = context.source_permanent();
            for seat in game.eval_context_player(player, controller, context) {
                let count = game.players[seat]
                    .sideboard
                    .iter()
                    .filter(|card_id| {
                        let st = crate::object::ObjectState::new_card(
                            (*card_id).clone(),
                            crate::object::PlayerId(seat),
                        );
                        game.state_matches_filter(&st, filter, Some(source), seat)
                            && game.catalog.peek(card_id).is_some()
                    })
                    .count();
                outside_matching.insert(seat, count);
            }
        }

        let source_on_stack = game
            .stack
            .find(context.source)
            .is_some_and(|g| !matches!(g.state.kind, crate::object::ObjectKind::Ability(_)));

        let source_in_graveyard = match eff {
            Effect::ReturnSource {
                from: ZoneKind::Graveyard,
                to,
                ..
            } => {
                let gid = context.source_permanent();
                game.players.iter().enumerate().find_map(|(seat, p)| {
                    p.graveyard.find(gid).and_then(|g| {
                        (*to != ZoneKind::Battlefield
                            || (game.card_can_enter_battlefield(&g.state, false)
                                && !game.card_must_stay_off_the_battlefield(g)))
                        .then(|| (seat, g.qty.clone()))
                    })
                })
            }
            _ => None,
        };

        let granter_location = match eff {
            Effect::ReturnGranter { from, to } => context.granter.and_then(|granter| {
                (granter.zone.kind() == *from)
                    .then(|| game.granter_object(granter))
                    .flatten()
                    .and_then(|group| {
                        let can_enter = *to != ZoneKind::Battlefield
                            || (game
                                .get_card_def(&group.state.kind)
                                .is_some_and(|d| d.active_face(&group.state).is_permanent())
                                && !game.card_must_stay_off_the_battlefield(group));
                        can_enter.then_some((
                            granter.zone,
                            granter.group,
                            group.state.owner.0,
                            true,
                        ))
                    })
            }),
            _ => None,
        };

        let triggering_exile_target = match eff {
            Effect::Exile {
                target: Affected::Ref(mtg_ir::obj_ref::ObjRef::Triggering),
                ..
            } => context
                .trigger_context
                .as_ref()
                .and_then(|tc| tc.triggering_object.as_ref())
                .and_then(|s| {
                    if game.battlefield.find(s.old_group_id).is_some() {
                        None
                    } else {
                        let (zone, id) = game.lki.moved_to(s.old_group_id)?;
                        Some((zone, id, cards_off_battlefield(game, zone, id)))
                    }
                }),
            _ => None,
        };

        Self {
            players,
            battlefield,
            stack,
            affected_groups,
            affected_qty,
            token_count,
            tokens_per_recipient,
            token_source_ready,
            emblem_count,
            continuous_effects_len: game.continuous_effects.len(),
            become_copy_targets,
            expected_stack_copies,
            stack_copy_count,
            meld_pair,
            evaluated_qty,
            undefined_commander_quality,
            exile_count: game.exile.total_count().to_usize().unwrap_or(0),
            exile_ids: game.exile.groups.iter().map(|g| g.id).collect(),
            exile_linked,
            graveyard_matching,
            sacrifice_candidates,
            exiled_matching_count,
            outside_matching,
            source_on_stack,
            source_in_graveyard,
            granter_location,
            triggering_exile_target,
            damage_recipients,
            divided_damage_targets,
            excess_damage_targets,
            has_damage_source,
            damage_source_options_empty,
            replacement_effects_len: game.replacement_effects.len(),
            move_counters_from_to,
            move_all_from_counters,
            move_all_from_gid,
            move_all_to,
            log_cursor: game.log_events.len(),
            decision_cursor: game.decision_log.len(),
            game_event_cursor: game.game_events.len(),
            state: state_effects::StateSnapshot::take(game, eff, controller, context),
        }
    }
}

fn other_rules_modify_result(
    game: &Game,
    context: &ResolutionContext,
    snap: &EffectSnapshot,
) -> bool {
    // Replacement effects (rule 614), prevention effects (rule 615), lifelink (rule 702.15)
    // and "can't gain life" or "can't lose life" (rules 119.7 and 119.8) change what an
    // effect does, so the plain postcondition does not hold.
    let withers = |source| game.withers_for(source).is_some();
    had_replacement_or_prevention(game, snap)
        || game.source_has_lifelink(context.source_permanent())
        || withers(context.source_permanent())
        || game.battlefield.groups.iter().any(|g| withers(g.id))
        || (0..game.players.len())
            .any(|s| game.player_cant_gain_life_raw(s) || game.player_cant_lose_life_raw(s))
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
    !crate::replacement::collect_active_replacement_effects(game, None).is_empty()
}

fn is_pile_target(snap: &EffectSnapshot, gid: GroupId) -> bool {
    snap.battlefield.get(&gid).is_some_and(|s| {
        snap.affected_qty
            .get(&gid)
            .is_some_and(|acted_on| *acted_on < s.qty)
    })
}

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

fn split_from_affected_pile(snap: &EffectSnapshot, g: &Group) -> bool {
    !snap.battlefield.contains_key(&g.id)
        && snap.affected_groups.iter().any(|gid| {
            snap.battlefield
                .get(gid)
                .is_some_and(|s| s.kind == g.state.kind && s.qty > Qty::ONE)
        })
}

fn hits_on_kind(snap: &EffectSnapshot, context: &ResolutionContext, gid: GroupId) -> i64 {
    let kind_of = |id: &GroupId| snap.battlefield.get(id).map(|s| &s.kind);
    let kind = kind_of(&gid);
    context
        .current_targets
        .iter()
        .filter(|t| matches!(t, TargetChoice::Object(id) if *id == gid || kind.is_some() && kind_of(id) == kind))
        .count() as i64
}

pub fn verify_effect(
    game: &Game,
    eff: &Effect,
    controller: usize,
    context: &ResolutionContext,
    snap: &EffectSnapshot,
) -> Result<(), String> {
    if is_control_flow_effect(eff) {
        return Ok(());
    }

    let check = EffectCheck {
        game,
        controller,
        context,
        snap,
        modified_by_other_rules: other_rules_modify_result(game, context, snap),
    };
    match eff {
        Effect::DealDamage { target, amount } => verify_deal_damage(&check, target, amount)?,
        Effect::DealDamageDivided { .. } => verify_deal_damage_divided(&check)?,
        Effect::DealDamageExcessToController { target, .. } => {
            verify_deal_damage_excess_to_controller(&check, target)?
        }
        Effect::DealDamageFrom { target, amount, .. } => {
            verify_deal_damage_from(&check, target, amount)?
        }
        Effect::Draw { count, player } => verify_draw(&check, count, player)?,
        Effect::DrawRevealDiscardUnlessLand { player } => {
            verify_draw_reveal_discard_unless_land(&check, player)?
        }
        Effect::Mill { count, player } => verify_mill(&check, count, player)?,
        Effect::Discard { count, player } => verify_discard(&check, count, player)?,
        Effect::DiscardHand { player } => verify_discard_hand(&check, player)?,
        Effect::PutTopIntoHand { count, player } => {
            verify_put_top_into_hand(&check, count, player)?
        }
        Effect::GainLife { amount, player } => verify_gain_life(&check, amount, player)?,
        Effect::LoseLife { amount, player } => verify_lose_life(&check, amount, player)?,
        Effect::SetLife { player, value } => verify_set_life(&check, player, value)?,
        Effect::PreventAllDamageFrom { .. } => verify_prevent_all_damage_from(&check)?,
        Effect::PreventDamageFromChosenSource { .. } => {
            verify_prevent_damage_from_chosen_source(&check)?
        }
        Effect::PutCounters {
            target,
            counter,
            count,
        } => verify_put_counters(&check, target, counter, count)?,
        Effect::RemoveCounters {
            target,
            counter,
            count,
        } => verify_remove_counters(&check, target, counter, count)?,
        Effect::MoveCounters { counter, count, .. } => {
            verify_move_counters(&check, counter, count)?
        }
        Effect::MoveAllCounters { .. } => verify_move_all_counters(&check)?,
        Effect::GivePlayerCounters {
            player,
            counter,
            count,
        } => verify_give_player_counters(&check, player, counter, count)?,
        Effect::CreateToken { player, .. } => verify_token_creation(&check, "CreateToken", player)?,
        Effect::CreateNamedToken { player, .. } => {
            verify_token_creation(&check, "CreateNamedToken", player)?
        }
        Effect::CreateTokenCopy { player, .. } => {
            verify_token_creation(&check, "CreateTokenCopy", player)?
        }
        Effect::CreateTokenCopyOfSource { player, .. } => {
            verify_token_creation(&check, "CreateTokenCopyOfSource", player)?
        }
        Effect::CreateTokenCopyOf { player, .. } => {
            verify_token_creation(&check, "CreateTokenCopyOf", player)?
        }
        Effect::CreateEmblem { player, .. } => verify_create_emblem(&check, player)?,
        Effect::BecomeCopy { .. } => verify_become_copy(&check)?,
        Effect::CopySpell { .. } => verify_stack_copies(&check, "CopySpell")?,
        Effect::CopySpellTimes { .. } => verify_stack_copies(&check, "CopySpellTimes")?,
        Effect::CopyAbility { .. } => verify_stack_copies(&check, "CopyAbility")?,
        Effect::CopyForEachCouldTarget { .. } => {
            verify_stack_copies(&check, "CopyForEachCouldTarget")?
        }
        Effect::CopyWithTarget { .. } => verify_stack_copies(&check, "CopyWithTarget")?,
        Effect::CastCopy { .. }
        | Effect::CastNotedCopy { .. }
        | Effect::CastCopyByName { .. }
        | Effect::CastExiled { .. } => verify_cast_copy(&check)?,
        Effect::Meld { .. } => verify_meld(&check)?,
        Effect::Destroy { .. } => verify_destroy(&check)?,
        Effect::Sacrifice { .. } => verify_sacrifice(&check)?,
        Effect::SacrificeChoice { player, count, .. } => {
            verify_sacrifice_choice(&check, player, count)?
        }
        Effect::Exile { target, until } => verify_exile(&check, target, until.as_ref())?,
        Effect::ExileFaceDown { target } => verify_exile_face_down(&check, target)?,
        Effect::ExileTopOfLibrary { count, player, .. } => {
            verify_exile_top_of_library(&check, count, player)?
        }
        Effect::Flicker {
            under_your_control, ..
        } => verify_flicker(&check, *under_your_control)?,
        Effect::ReturnCard {
            to, transformed, ..
        } => verify_return_card(&check, to, *transformed)?,
        Effect::ReturnSource { to, .. } => verify_return_source(&check, to)?,
        Effect::ReturnGranter { to, .. } => verify_return_granter(&check, to)?,
        Effect::ReturnAllFromGraveyard { to, .. } => verify_return_all_from_graveyard(&check, to)?,
        Effect::ReturnExiledWith { to } => verify_return_exiled_with(&check, to)?,
        Effect::ReturnToHand { .. } => verify_return_to_hand(&check)?,
        Effect::PutOnTopOfLibrary { .. } => verify_put_on_top_of_library(&check)?,
        Effect::PutInLibrary { .. } => verify_put_in_library(&check)?,
        Effect::PutTopOntoBattlefield { player } => {
            verify_put_top_onto_battlefield(&check, player)?
        }
        Effect::CounterSpell { .. } => verify_counter_spell(&check)?,
        Effect::CounterAllSpells {
            except_source,
            filter,
        } => verify_counter_all_spells(&check, *except_source, filter.as_ref())?,
        Effect::CounterUnlessPays { .. } => verify_counter_unless_pays(&check)?,
        Effect::SeparateIntoPiles { count, .. } => verify_separate_into_piles(&check, *count)?,
        Effect::EachPlayerChoosesParty => verify_each_player_chooses_party(&check)?,
        Effect::Manifest {
            player,
            kind,
            count,
        } => verify_manifest(&check, player, *kind, count)?,
        Effect::PutExiledToGraveyard { .. } => verify_put_exiled_to_graveyard(&check)?,
        Effect::TakeFromOutsideGame { player, .. } => {
            verify_take_from_outside_game(&check, player)?
        }
        Effect::OpenAttraction => verify_open_attraction(&check)?,
        Effect::Tap { target } => verify_tap(&check, target)?,
        Effect::Untap { target } => verify_untap(&check, target)?,
        Effect::ContinuousMod { .. } | Effect::Continuous { .. } => {
            verify_continuous_scope(&check)?
        }
        _ => {}
    }
    state_effects::verify(&check, eff)?;
    verify_effect_stays_on_targets(&check, eff)
}

#[derive(Clone, Copy)]
struct EffectCheck<'a> {
    game: &'a Game,
    controller: usize,
    context: &'a ResolutionContext,
    snap: &'a EffectSnapshot,
    modified_by_other_rules: bool,
}

fn verify_effect_stays_on_targets(check: &EffectCheck, eff: &Effect) -> Result<(), String> {
    let EffectCheck {
        game,
        controller,
        context,
        snap,
        ..
    } = *check;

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
                TargetChoice::Skipped => {}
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

fn verify_damage_recipient(
    check: &EffectCheck,
    label: &str,
    recipient: TargetChoice,
    expected_amt: i64,
    extra_hits_on_kind: i64,
) -> Result<(), String> {
    let EffectCheck {
        game,
        snap,
        modified_by_other_rules,
        ..
    } = *check;

    if expected_amt <= 0 || modified_by_other_rules || game.has_protection(recipient) {
        return Ok(());
    }

    match recipient {
        TargetChoice::Skipped => {}
        TargetChoice::Player(p) => {
            if snap.players[p.0].lost {
                return Ok(());
            }
            let snap_life = snap.players[p.0].life.to_i64().unwrap_or(0);
            let actual_life = game.players[p.0].life.to_i64().unwrap_or(0);
            let expected_life = snap_life - expected_amt;
            if actual_life != expected_life {
                return Err(format!(
                    "{label}: player {} life expected {}, got {}",
                    p.0, expected_life, actual_life
                ));
            }
        }
        TargetChoice::Object(gid) => {
            if let Some(cur_g) = game.battlefield.find(gid) {
                let snap_s = snap.battlefield.get(&gid);
                let had_shield = cur_g
                    .state
                    .counters
                    .get(&CounterKind::Shield)
                    .is_some_and(|q| *q > Qty::ZERO)
                    || snap_s
                        .and_then(|s| s.counters.get(&CounterKind::Shield))
                        .is_some_and(|q| *q > Qty::ZERO);
                if had_shield {
                    return Ok(());
                }
                let is_planeswalker = snap_s
                    .map(|s| s.card_types.contains(&CardType::Planeswalker))
                    .unwrap_or(false);
                let is_battle = snap_s
                    .map(|s| s.card_types.contains(&CardType::Battle))
                    .unwrap_or(false);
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
                            "{label}: planeswalker {} loyalty expected {}, got {}",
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
                            "{label}: battle {} defense expected {}, got {}",
                            gid, expected_defense, actual_defense
                        ));
                    }
                } else if is_pile_target(snap, gid) || extra_hits_on_kind > 1 {
                    let kind = &cur_g.state.kind;
                    let total_expected = expected_amt * extra_hits_on_kind.max(1);
                    let before: i64 = snap
                        .battlefield
                        .values()
                        .filter(|s| s.kind == *kind)
                        .map(|s| i64::from(s.marked_damage) * s.qty.to_i64().unwrap_or(1))
                        .sum();
                    let after: i64 = game
                        .battlefield
                        .groups
                        .iter()
                        .filter(|g| g.state.kind == *kind)
                        .map(|g| i64::from(g.state.marked_damage) * g.qty.to_i64().unwrap_or(1))
                        .sum();
                    if after != before + total_expected {
                        return Err(format!(
                            "{label}: pile {} marked damage expected to grow by {}, grew by {}",
                            gid,
                            total_expected,
                            after - before
                        ));
                    }
                } else {
                    let snap_dmg = snap_s.map(|s| s.marked_damage).unwrap_or(0);
                    let actual_dmg = cur_g.state.marked_damage;
                    let expected_dmg = snap_dmg + expected_amt as i32;
                    if actual_dmg != expected_dmg {
                        return Err(format!(
                            "{label}: object {} marked damage expected {}, got {}",
                            gid, expected_dmg, actual_dmg
                        ));
                    }
                }
            }
        }
    }
    Ok(())
}

fn check_damage_leaks(
    check: &EffectCheck,
    label: &str,
    target_players: &HashSet<usize>,
    target_objects: &HashSet<GroupId>,
) -> Result<(), String> {
    let EffectCheck {
        game,
        controller,
        snap,
        modified_by_other_rules,
        ..
    } = *check;

    if modified_by_other_rules {
        return Ok(());
    }
    for p in &game.players {
        if !target_players.contains(&p.seat) && p.seat != controller {
            let snap_life = snap.players[p.seat].life.to_i64().unwrap_or(0);
            let actual_life = p.life.to_i64().unwrap_or(0);
            if actual_life < snap_life {
                return Err(format!(
                    "{label} leaked: non-target player {} lost life (was {}, now {})",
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
                    "{label} leaked: non-target object {} took damage (was {}, now {})",
                    g.id, snap_dmg, g.state.marked_damage
                ));
            }
        }
    }
    Ok(())
}

fn check_affected_player_ref_resolved(
    target: &Affected,
    recipients_empty: bool,
    name: &str,
) -> Result<(), String> {
    if recipients_empty
        && let Affected::Players(player) = target
        && matches!(
            player,
            PlayerRef::TriggeringPlayer | PlayerRef::Chosen | PlayerRef::Enchanted
        )
    {
        return Err(format!("{name}: {player:?} resolved to no player"));
    }
    Ok(())
}

fn eval_signed_amount_from_snap(check: &EffectCheck, amount: &Value) -> i64 {
    match &check.snap.evaluated_qty {
        Some(q) => q.to_i64().unwrap_or(0).max(0),
        None => {
            let base = match amount {
                Value::Fixed(n) => n.to_i64().unwrap_or(0).max(0),
                _ => check
                    .game
                    .eval_context_value(amount, check.context)
                    .to_i64()
                    .unwrap_or(0)
                    .max(0),
            };
            base * check.context.batch_qty.to_i64().unwrap_or(1)
        }
    }
}

fn verify_deal_damage(
    check: &EffectCheck,
    target: &Affected,
    amount: &Value,
) -> Result<(), String> {
    let EffectCheck { context, snap, .. } = *check;

    if snap.undefined_commander_quality {
        return Ok(());
    }
    check_affected_player_ref_resolved(target, snap.damage_recipients.is_empty(), "DealDamage")?;

    let expected_amt = eval_signed_amount_from_snap(check, amount);
    let mut target_players = HashSet::new();
    let mut target_objects = HashSet::new();

    if !snap.damage_recipients.is_empty() {
        let mut player_totals: HashMap<usize, i64> = HashMap::new();
        for &(recipient, ref qty) in &snap.damage_recipients {
            let q = qty.to_i64().unwrap_or(1).max(1);
            match recipient {
                TargetChoice::Skipped => {}
                TargetChoice::Player(p) => {
                    target_players.insert(p.0);
                    *player_totals.entry(p.0).or_insert(0) += expected_amt * q;
                }
                TargetChoice::Object(gid) => {
                    target_objects.insert(gid);
                    let hits = hits_on_kind(snap, context, gid);
                    verify_damage_recipient(check, "DealDamage", recipient, expected_amt, hits)?;
                }
            }
        }
        for (seat, total) in player_totals {
            verify_damage_recipient(
                check,
                "DealDamage",
                TargetChoice::Player(crate::object::PlayerId(seat)),
                total,
                1,
            )?;
        }
    }

    if !snap.damage_recipients.is_empty() || !context.current_targets.is_empty() {
        check_damage_leaks(check, "DealDamage", &target_players, &target_objects)?;
    }
    Ok(())
}

fn verify_deal_damage_divided(check: &EffectCheck) -> Result<(), String> {
    let EffectCheck { snap, .. } = *check;

    let mut target_players = HashSet::new();
    let mut target_objects = HashSet::new();
    let mut player_totals: HashMap<usize, i64> = HashMap::new();
    let mut object_totals: HashMap<GroupId, i64> = HashMap::new();

    for &(recipient, amt) in &snap.divided_damage_targets {
        match recipient {
            TargetChoice::Skipped => {}
            TargetChoice::Player(p) => {
                target_players.insert(p.0);
                *player_totals.entry(p.0).or_insert(0) += amt;
            }
            TargetChoice::Object(gid) => {
                target_objects.insert(gid);
                *object_totals.entry(gid).or_insert(0) += amt;
            }
        }
    }

    for (seat, total) in player_totals {
        verify_damage_recipient(
            check,
            "DealDamageDivided",
            TargetChoice::Player(crate::object::PlayerId(seat)),
            total,
            1,
        )?;
    }
    for (gid, total) in object_totals {
        verify_damage_recipient(
            check,
            "DealDamageDivided",
            TargetChoice::Object(gid),
            total,
            1,
        )?;
    }
    check_damage_leaks(check, "DealDamageDivided", &target_players, &target_objects)
}

fn verify_deal_damage_excess_to_controller(
    check: &EffectCheck,
    target: &Affected,
) -> Result<(), String> {
    let EffectCheck {
        game,
        snap,
        modified_by_other_rules,
        ..
    } = *check;

    check_affected_player_ref_resolved(
        target,
        snap.excess_damage_targets.is_empty(),
        "DealDamageExcessToController",
    )?;

    let mut target_players = HashSet::new();
    let mut target_objects = HashSet::new();
    let mut excess_by_player: HashMap<usize, i64> = HashMap::new();

    for &(recipient, main, excess) in &snap.excess_damage_targets {
        match recipient {
            TargetChoice::Skipped => {}
            TargetChoice::Player(p) => {
                target_players.insert(p.0);
                *excess_by_player.entry(p.0).or_insert(0) += main;
            }
            TargetChoice::Object(gid) => {
                target_objects.insert(gid);
                verify_damage_recipient(check, "DealDamageExcessToController", recipient, main, 1)?;
                if let Some((seat, ex)) = excess {
                    target_players.insert(seat);
                    *excess_by_player.entry(seat).or_insert(0) += ex;
                }
            }
        }
    }

    if !modified_by_other_rules {
        for (seat, expected_loss) in excess_by_player {
            if snap.players[seat].lost {
                continue;
            }
            let snap_life = snap.players[seat].life.to_i64().unwrap_or(0);
            let actual_life = game.players[seat].life.to_i64().unwrap_or(0);
            if actual_life != snap_life - expected_loss {
                return Err(format!(
                    "DealDamageExcessToController: player {} life expected {}, got {}",
                    seat,
                    snap_life - expected_loss,
                    actual_life
                ));
            }
        }
    }
    check_damage_leaks(
        check,
        "DealDamageExcessToController",
        &target_players,
        &target_objects,
    )
}

fn verify_deal_damage_from(
    check: &EffectCheck,
    target: &Affected,
    amount: &Value,
) -> Result<(), String> {
    let EffectCheck { snap, .. } = *check;
    if !snap.has_damage_source {
        return Ok(());
    }
    check_affected_player_ref_resolved(
        target,
        snap.damage_recipients.is_empty(),
        "DealDamageFrom",
    )?;

    let expected_amt = eval_signed_amount_from_snap(check, amount);
    let mut target_players = HashSet::new();
    let mut target_objects = HashSet::new();

    for &(recipient, _) in &snap.damage_recipients {
        match recipient {
            TargetChoice::Skipped => {}
            TargetChoice::Player(p) => {
                target_players.insert(p.0);
            }
            TargetChoice::Object(gid) => {
                target_objects.insert(gid);
            }
        }
        verify_damage_recipient(check, "DealDamageFrom", recipient, expected_amt, 1)?;
    }
    check_damage_leaks(check, "DealDamageFrom", &target_players, &target_objects)
}

fn check_player_ref_resolved(
    player: &PlayerRef,
    seats: &[usize],
    name: &str,
) -> Result<(), String> {
    if seats.is_empty()
        && matches!(
            player,
            PlayerRef::TriggeringPlayer | PlayerRef::Chosen | PlayerRef::Enchanted
        )
    {
        return Err(format!("{name}: {player:?} resolved to no player"));
    }
    Ok(())
}

fn eval_count_from_snap(check: &EffectCheck, count: &Value) -> usize {
    match &check.snap.evaluated_qty {
        Some(q) => q.to_usize().unwrap_or(0),
        None => {
            let base = match count {
                Value::Fixed(n) => n.to_usize().unwrap_or(0),
                _ => check
                    .game
                    .eval_context_value(count, check.context)
                    .to_usize()
                    .unwrap_or(1),
            };
            base * check.context.batch_qty.to_usize().unwrap_or(1)
        }
    }
}

fn verify_draw(check: &EffectCheck, count: &Value, player: &PlayerRef) -> Result<(), String> {
    let EffectCheck {
        game,
        controller,
        context,
        snap,
        modified_by_other_rules,
    } = *check;

    if snap.undefined_commander_quality {
        return Ok(());
    }

    let expected_cnt = eval_count_from_snap(check, count);
    let target_seats = game.eval_context_player(player, controller, context);
    check_player_ref_resolved(player, &target_seats, "Draw")?;
    let target_set: HashSet<_> = target_seats.iter().copied().collect();

    for &seat in &target_seats {
        if snap.players[seat].lost {
            continue;
        }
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
            && !modified_by_other_rules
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
    Ok(())
}

fn verify_draw_reveal_discard_unless_land(
    check: &EffectCheck,
    player: &PlayerRef,
) -> Result<(), String> {
    let EffectCheck {
        game,
        controller,
        context,
        snap,
        modified_by_other_rules,
    } = *check;

    let target_seats = game.eval_context_player(player, controller, context);
    check_player_ref_resolved(player, &target_seats, "DrawRevealDiscardUnlessLand")?;
    let target_set: HashSet<_> = target_seats.iter().copied().collect();

    for &seat in &target_seats {
        if snap.players[seat].lost || snap.players[seat].library_count == 0 {
            continue;
        }
        if modified_by_other_rules || game.draws_allowed(seat) != usize::MAX {
            continue;
        }
        let snap_hand = snap.players[seat].hand_count;
        let actual_hand = game.players[seat]
            .hand
            .total_count()
            .to_usize()
            .unwrap_or(0);
        let snap_gy = snap.players[seat].graveyard_count;
        let actual_gy = game.players[seat]
            .graveyard
            .total_count()
            .to_usize()
            .unwrap_or(0);
        let kept_land = actual_hand == snap_hand + 1 && actual_gy == snap_gy;
        let discarded_nonland = actual_hand == snap_hand && actual_gy == snap_gy + 1;
        if !kept_land && !discarded_nonland {
            return Err(format!(
                "DrawRevealDiscardUnlessLand: seat {} hand {}->{}, gy {}->{}",
                seat, snap_hand, actual_hand, snap_gy, actual_gy
            ));
        }
    }

    for p in &game.players {
        if !target_set.contains(&p.seat) {
            let snap_hand = snap.players[p.seat].hand_count;
            let actual_hand = p.hand.total_count().to_usize().unwrap_or(0);
            if actual_hand != snap_hand {
                return Err(format!(
                    "DrawRevealDiscardUnlessLand leaked: non-target player {} hand changed (was {}, now {})",
                    p.seat, snap_hand, actual_hand
                ));
            }
        }
    }
    Ok(())
}

fn verify_mill(check: &EffectCheck, count: &Value, player: &PlayerRef) -> Result<(), String> {
    let EffectCheck {
        game,
        controller,
        context,
        snap,
        modified_by_other_rules,
    } = *check;

    let expected_cnt = eval_count_from_snap(check, count);
    let target_seats = game.eval_context_player(player, controller, context);
    check_player_ref_resolved(player, &target_seats, "Mill")?;
    let target_set: HashSet<_> = target_seats.iter().copied().collect();

    for &seat in &target_seats {
        if snap.players[seat].lost {
            continue;
        }
        let snap_lib = snap.players[seat].library_count;
        let expected_milled = expected_cnt.min(snap_lib);
        let actual_gy = game.players[seat]
            .graveyard
            .total_count()
            .to_usize()
            .unwrap_or(0);
        let snap_gy = snap.players[seat].graveyard_count;
        let actual_milled = actual_gy.saturating_sub(snap_gy);
        if actual_milled != expected_milled && !modified_by_other_rules {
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
    Ok(())
}

fn verify_discard(check: &EffectCheck, count: &Value, player: &PlayerRef) -> Result<(), String> {
    let EffectCheck {
        game,
        controller,
        context,
        snap,
        modified_by_other_rules,
    } = *check;

    let expected_cnt = eval_count_from_snap(check, count);
    let target_seats = game.eval_context_player(player, controller, context);
    check_player_ref_resolved(player, &target_seats, "Discard")?;
    let target_set: HashSet<_> = target_seats.iter().copied().collect();

    for &seat in &target_seats {
        if snap.players[seat].lost {
            continue;
        }
        let snap_hand = snap.players[seat].hand_count;
        let expected_discarded = expected_cnt.min(snap_hand);
        let actual_hand = game.players[seat]
            .hand
            .total_count()
            .to_usize()
            .unwrap_or(0);
        let actual_discarded = snap_hand.saturating_sub(actual_hand);
        if actual_discarded != expected_discarded && !modified_by_other_rules {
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
    Ok(())
}

fn verify_discard_hand(check: &EffectCheck, player: &PlayerRef) -> Result<(), String> {
    let EffectCheck {
        game,
        controller,
        context,
        snap,
        modified_by_other_rules,
    } = *check;

    let target_seats = game.eval_context_player(player, controller, context);
    check_player_ref_resolved(player, &target_seats, "DiscardHand")?;
    let target_set: HashSet<_> = target_seats.iter().copied().collect();

    for &seat in &target_seats {
        if snap.players[seat].lost || modified_by_other_rules {
            continue;
        }
        let actual_hand = game.players[seat]
            .hand
            .total_count()
            .to_usize()
            .unwrap_or(0);
        if actual_hand != 0 {
            return Err(format!(
                "DiscardHand: seat {} still has {} cards in hand",
                seat, actual_hand
            ));
        }
    }

    for p in &game.players {
        if !target_set.contains(&p.seat) {
            let snap_hand = snap.players[p.seat].hand_count;
            let actual_hand = p.hand.total_count().to_usize().unwrap_or(0);
            if actual_hand != snap_hand {
                return Err(format!(
                    "DiscardHand leaked: non-target player {} hand changed (was {}, now {})",
                    p.seat, snap_hand, actual_hand
                ));
            }
        }
    }
    Ok(())
}

fn verify_put_top_into_hand(
    check: &EffectCheck,
    count: &Value,
    player: &PlayerRef,
) -> Result<(), String> {
    let EffectCheck {
        game,
        controller,
        context,
        snap,
        modified_by_other_rules,
    } = *check;

    let expected_cnt = eval_count_from_snap(check, count);
    let target_seats = game.eval_context_player(player, controller, context);
    check_player_ref_resolved(player, &target_seats, "PutTopIntoHand")?;
    let target_set: HashSet<_> = target_seats.iter().copied().collect();

    for &seat in &target_seats {
        if snap.players[seat].lost || modified_by_other_rules {
            continue;
        }
        let snap_lib = snap.players[seat].library_count;
        let expected_moved = expected_cnt.min(snap_lib);
        let actual_hand = game.players[seat]
            .hand
            .total_count()
            .to_usize()
            .unwrap_or(0);
        let actual_moved = actual_hand.saturating_sub(snap.players[seat].hand_count);
        if actual_moved != expected_moved {
            return Err(format!(
                "PutTopIntoHand: seat {} expected {} moved to hand, got {}",
                seat, expected_moved, actual_moved
            ));
        }
    }

    for p in &game.players {
        if !target_set.contains(&p.seat) {
            let snap_hand = snap.players[p.seat].hand_count;
            let actual_hand = p.hand.total_count().to_usize().unwrap_or(0);
            if actual_hand != snap_hand {
                return Err(format!(
                    "PutTopIntoHand leaked: non-target player {} hand changed (was {}, now {})",
                    p.seat, snap_hand, actual_hand
                ));
            }
        }
    }
    Ok(())
}

fn verify_gain_life(check: &EffectCheck, amount: &Value, player: &PlayerRef) -> Result<(), String> {
    let EffectCheck {
        game,
        controller,
        context,
        snap,
        modified_by_other_rules,
    } = *check;

    if snap.undefined_commander_quality {
        return Ok(());
    }

    let expected_amt = eval_signed_amount_from_snap(check, amount);
    let target_seats = game.eval_context_player(player, controller, context);
    check_player_ref_resolved(player, &target_seats, "GainLife")?;
    let target_set: HashSet<_> = target_seats.iter().copied().collect();

    for &seat in &target_seats {
        if snap.players[seat].lost {
            continue;
        }
        let snap_life = snap.players[seat].life.to_i64().unwrap_or(0);
        let actual_life = game.players[seat].life.to_i64().unwrap_or(0);
        let expected_life = snap_life + expected_amt;
        if actual_life != expected_life && !modified_by_other_rules {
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
    Ok(())
}

fn verify_lose_life(check: &EffectCheck, amount: &Value, player: &PlayerRef) -> Result<(), String> {
    let EffectCheck {
        game,
        controller,
        context,
        snap,
        modified_by_other_rules,
    } = *check;

    if snap.undefined_commander_quality {
        return Ok(());
    }

    let expected_amt = eval_signed_amount_from_snap(check, amount);
    let target_seats = game.eval_context_player(player, controller, context);
    check_player_ref_resolved(player, &target_seats, "LoseLife")?;
    let target_set: HashSet<_> = target_seats.iter().copied().collect();

    for &seat in &target_seats {
        if snap.players[seat].lost {
            continue;
        }
        let snap_life = snap.players[seat].life.to_i64().unwrap_or(0);
        let actual_life = game.players[seat].life.to_i64().unwrap_or(0);
        let expected_life = snap_life - expected_amt;
        if actual_life != expected_life && !modified_by_other_rules {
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
    Ok(())
}

fn verify_set_life(check: &EffectCheck, player: &PlayerRef, value: &Value) -> Result<(), String> {
    let EffectCheck {
        game,
        controller,
        context,
        snap,
        modified_by_other_rules,
    } = *check;

    let new_life = snap
        .evaluated_qty
        .clone()
        .unwrap_or_else(|| game.eval_context_value(value, context));
    let target_seats = game.eval_context_player(player, controller, context);
    check_player_ref_resolved(player, &target_seats, "SetLife")?;
    let target_set: HashSet<_> = target_seats.iter().copied().collect();

    for &seat in &target_seats {
        if snap.players[seat].lost || modified_by_other_rules {
            continue;
        }
        let snap_life = &snap.players[seat].life;
        let blocked = (new_life > *snap_life && game.player_cant_gain_life(seat))
            || (new_life < *snap_life && game.player_cant_lose_life(seat));
        if !blocked && game.players[seat].life != new_life {
            return Err(format!(
                "SetLife: seat {} expected life {}, got {}",
                seat, new_life, game.players[seat].life
            ));
        }
    }

    for p in &game.players {
        if !target_set.contains(&p.seat) {
            let snap_life = &snap.players[p.seat].life;
            if p.life != *snap_life {
                return Err(format!(
                    "SetLife leaked: non-target player {} life changed (was {}, now {})",
                    p.seat, snap_life, p.life
                ));
            }
        }
    }
    Ok(())
}

fn verify_prevent_all_damage_from(check: &EffectCheck) -> Result<(), String> {
    let EffectCheck {
        game,
        context,
        snap,
        ..
    } = *check;

    let obj_targets = context
        .current_targets
        .iter()
        .filter(|t| matches!(t, TargetChoice::Object(_)))
        .count();
    if obj_targets > 0
        && game.replacement_effects.len() < snap.replacement_effects_len + obj_targets
    {
        return Err(format!(
            "PreventAllDamageFrom: expected {} replacement shields, added {}",
            obj_targets,
            game.replacement_effects
                .len()
                .saturating_sub(snap.replacement_effects_len)
        ));
    }
    Ok(())
}

fn verify_prevent_damage_from_chosen_source(check: &EffectCheck) -> Result<(), String> {
    let EffectCheck { game, snap, .. } = *check;
    if !snap.damage_source_options_empty
        && game.replacement_effects.len() <= snap.replacement_effects_len
    {
        return Err("PreventDamageFromChosenSource: no replacement shield was created".to_string());
    }
    Ok(())
}

fn verify_put_counters(
    check: &EffectCheck,
    target: &Affected,
    counter: &CounterKind,
    count: &Value,
) -> Result<(), String> {
    let EffectCheck {
        game,
        controller,
        context,
        snap,
        modified_by_other_rules,
    } = *check;

    let base_cnt = snap
        .evaluated_qty
        .as_ref()
        .and_then(|q| q.to_i64())
        .unwrap_or_else(|| match count {
            Value::Fixed(n) => n.to_i64().unwrap_or(0),
            _ => game
                .eval_context_value(count, context)
                .to_i64()
                .unwrap_or(0),
        });
    let expected_cnt = base_cnt * game.counters_put_factor(controller, *counter);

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
            let expected = if game.permanent_blocks_counters(gid, *counter) {
                snap_cnt
            } else {
                let times = context.times_on(gid).to_i64().unwrap_or(1);
                snap_cnt + expected_cnt * times
            };
            let on_split_off = game.battlefield.groups.iter().any(|g| {
                split_from_affected_pile(snap, g)
                    && g.state
                        .counters
                        .get(counter)
                        .and_then(|q| q.to_i64())
                        .unwrap_or(0)
                        == expected
            });
            if actual_cnt != expected && !modified_by_other_rules && !on_split_off {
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
    Ok(())
}

fn verify_remove_counters(
    check: &EffectCheck,
    target: &Affected,
    counter: &CounterKind,
    count: &Value,
) -> Result<(), String> {
    let EffectCheck {
        game,
        controller,
        context,
        snap,
        modified_by_other_rules,
    } = *check;

    let expected_cnt = eval_signed_amount_from_snap(check, count);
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
            let expected = (snap_cnt - expected_cnt).max(0);
            let on_split_off = game.battlefield.groups.iter().any(|g| {
                split_from_affected_pile(snap, g)
                    && g.state
                        .counters
                        .get(counter)
                        .and_then(|q| q.to_i64())
                        .unwrap_or(0)
                        == expected
            });
            if actual_cnt != expected && !modified_by_other_rules && !on_split_off {
                return Err(format!(
                    "RemoveCounters: object {} expected {:?} count {}, got {}",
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
                    "RemoveCounters leaked: non-target object {} {:?} counters changed",
                    g.id, counter
                ));
            }
        }
    }
    Ok(())
}

fn verify_move_counters(
    check: &EffectCheck,
    counter: &CounterKind,
    count: &Value,
) -> Result<(), String> {
    let EffectCheck {
        game,
        snap,
        modified_by_other_rules,
        ..
    } = *check;

    let Some((from_gid, to_gid)) = snap.move_counters_from_to else {
        return Ok(());
    };
    if modified_by_other_rules || from_gid == to_gid {
        return Ok(());
    }
    let cnt = eval_signed_amount_from_snap(check, count);
    let have = snap
        .battlefield
        .get(&from_gid)
        .and_then(|s| s.counters.get(counter))
        .and_then(|q| q.to_i64())
        .unwrap_or(0);
    if cnt <= 0 || have < cnt || game.permanent_blocks_counters(to_gid, *counter) {
        return Ok(());
    }
    if let Some(from_g) = game.battlefield.find(from_gid) {
        let actual_from = from_g
            .state
            .counters
            .get(counter)
            .and_then(|q| q.to_i64())
            .unwrap_or(0);
        let expected_from = have - cnt;
        let on_split_off = game.battlefield.groups.iter().any(|g| {
            split_from_affected_pile(snap, g)
                && g.state
                    .counters
                    .get(counter)
                    .and_then(|q| q.to_i64())
                    .unwrap_or(0)
                    == expected_from
        });
        if actual_from != expected_from && !on_split_off {
            return Err(format!(
                "MoveCounters: source {} expected {:?} count {}, got {}",
                from_gid, counter, expected_from, actual_from
            ));
        }
    }
    if let Some(to_g) = game.battlefield.find(to_gid) {
        let snap_to = snap
            .battlefield
            .get(&to_gid)
            .and_then(|s| s.counters.get(counter))
            .and_then(|q| q.to_i64())
            .unwrap_or(0);
        let actual_to = to_g
            .state
            .counters
            .get(counter)
            .and_then(|q| q.to_i64())
            .unwrap_or(0);
        if actual_to != snap_to + cnt {
            return Err(format!(
                "MoveCounters: destination {} expected {:?} count {}, got {}",
                to_gid,
                counter,
                snap_to + cnt,
                actual_to
            ));
        }
    }
    Ok(())
}

fn verify_move_all_counters(check: &EffectCheck) -> Result<(), String> {
    let EffectCheck {
        game,
        snap,
        modified_by_other_rules,
        ..
    } = *check;

    let Some(to_gid) = snap.move_all_to else {
        return Ok(());
    };
    if modified_by_other_rules {
        return Ok(());
    }
    if let Some(from_gid) = snap.move_all_from_gid
        && let Some(from_g) = game.battlefield.find(from_gid)
        && !snap.move_all_from_counters.is_empty()
        && !from_g.state.counters.is_empty()
    {
        return Err(format!(
            "MoveAllCounters: source {} still has counters",
            from_gid
        ));
    }
    if let Some(to_g) = game.battlefield.find(to_gid) {
        for (kind, cnt) in &snap.move_all_from_counters {
            let add = cnt.to_i64().unwrap_or(0);
            if add <= 0 || game.permanent_blocks_counters(to_gid, *kind) {
                continue;
            }
            let snap_to = snap
                .battlefield
                .get(&to_gid)
                .and_then(|s| s.counters.get(kind))
                .and_then(|q| q.to_i64())
                .unwrap_or(0);
            let actual_to = to_g
                .state
                .counters
                .get(kind)
                .and_then(|q| q.to_i64())
                .unwrap_or(0);
            if actual_to != snap_to + add {
                return Err(format!(
                    "MoveAllCounters: destination {} expected {:?} count {}, got {}",
                    to_gid,
                    kind,
                    snap_to + add,
                    actual_to
                ));
            }
        }
    }
    Ok(())
}

fn verify_give_player_counters(
    check: &EffectCheck,
    player: &PlayerRef,
    counter: &CounterKind,
    count: &Value,
) -> Result<(), String> {
    let EffectCheck {
        game,
        controller,
        context,
        snap,
        modified_by_other_rules,
    } = *check;

    let expected_cnt = eval_signed_amount_from_snap(check, count);
    let target_seats = game.eval_context_player(player, controller, context);
    check_player_ref_resolved(player, &target_seats, "GivePlayerCounters")?;
    let target_set: HashSet<_> = target_seats.iter().copied().collect();

    for &seat in &target_seats {
        if snap.players[seat].lost || modified_by_other_rules {
            continue;
        }
        let snap_cnt = snap.players[seat]
            .counters
            .get(counter)
            .and_then(|q| q.to_i64())
            .unwrap_or(0);
        let actual_cnt = game.players[seat]
            .counters
            .get(counter)
            .and_then(|q| q.to_i64())
            .unwrap_or(0);
        if actual_cnt != snap_cnt + expected_cnt {
            return Err(format!(
                "GivePlayerCounters: seat {} expected {:?} count {}, got {}",
                seat,
                counter,
                snap_cnt + expected_cnt,
                actual_cnt
            ));
        }
    }

    for p in &game.players {
        if !target_set.contains(&p.seat) {
            let snap_cnt = snap.players[p.seat]
                .counters
                .get(counter)
                .and_then(|q| q.to_i64())
                .unwrap_or(0);
            let actual_cnt = p
                .counters
                .get(counter)
                .and_then(|q| q.to_i64())
                .unwrap_or(0);
            if actual_cnt != snap_cnt {
                return Err(format!(
                    "GivePlayerCounters leaked: non-target player {} {:?} changed",
                    p.seat, counter
                ));
            }
        }
    }
    Ok(())
}

fn verify_token_creation(
    check: &EffectCheck,
    label: &str,
    player: &PlayerRef,
) -> Result<(), String> {
    let EffectCheck {
        game,
        controller,
        context,
        snap,
        modified_by_other_rules,
    } = *check;

    if !snap.token_source_ready {
        return Ok(());
    }

    let expected_cnt = snap.tokens_per_recipient.unwrap_or(0);
    let recipients = game.eval_context_player(player, controller, context);
    check_player_ref_resolved(player, &recipients, label)?;
    let alive_recipients = recipients
        .iter()
        .filter(|&&s| !snap.players[s].lost)
        .count();
    let total_expected = expected_cnt * alive_recipients;

    let cur_token_count: usize = game
        .battlefield
        .groups
        .iter()
        .filter(|g| matches!(g.state.kind, crate::object::ObjectKind::Token(_)))
        .map(|g| g.qty.to_usize().unwrap_or(1))
        .sum();

    let actual_created = cur_token_count.saturating_sub(snap.token_count);

    let barred = game.battlefield.groups.iter().any(|g| {
        game.compute_characteristics(g).iter_abilities().any(|a| {
            matches!(a, mtg_ir::Ability::Static(sa) if sa.modifications.iter().any(|m|
                matches!(m, mtg_ir::continuous::ContinuousModification::CantEnterBattlefield)))
        })
    });
    if actual_created != total_expected && !modified_by_other_rules && !barred {
        return Err(format!(
            "{label}: expected {} tokens, got {}",
            total_expected, actual_created
        ));
    }
    Ok(())
}

fn verify_create_emblem(check: &EffectCheck, player: &PlayerRef) -> Result<(), String> {
    let EffectCheck {
        game,
        controller,
        context,
        snap,
        modified_by_other_rules,
    } = *check;

    let recipients = game.eval_context_player(player, controller, context);
    check_player_ref_resolved(player, &recipients, "CreateEmblem")?;
    let alive = recipients
        .iter()
        .filter(|&&s| !snap.players[s].lost)
        .count();

    let cur_emblems: usize = game
        .command
        .groups
        .iter()
        .filter(|g| game.is_emblem(&g.state))
        .map(|g| g.qty.to_usize().unwrap_or(1))
        .sum();

    if cur_emblems != snap.emblem_count + alive && !modified_by_other_rules {
        return Err(format!(
            "CreateEmblem: expected {} emblems, got {}",
            snap.emblem_count + alive,
            cur_emblems
        ));
    }
    Ok(())
}

fn verify_become_copy(check: &EffectCheck) -> Result<(), String> {
    let EffectCheck {
        game,
        snap,
        modified_by_other_rules,
        ..
    } = *check;

    if snap.become_copy_targets.is_empty() || modified_by_other_rules {
        return Ok(());
    }
    if game.continuous_effects.len() <= snap.continuous_effects_len {
        return Err("BecomeCopy: no copy continuous effect was created".to_string());
    }
    for &gid in &snap.become_copy_targets {
        let Some(before) = snap.battlefield.get(&gid) else {
            continue;
        };
        if let Some(cur) = game.battlefield.find(gid)
            && cur.state.applied_effects.len() <= before.applied_effects_len
        {
            return Err(format!(
                "BecomeCopy: permanent {} did not receive copy effect",
                gid
            ));
        }
    }
    Ok(())
}

fn verify_stack_copies(check: &EffectCheck, label: &str) -> Result<(), String> {
    let EffectCheck {
        game,
        snap,
        modified_by_other_rules,
        ..
    } = *check;

    if modified_by_other_rules {
        return Ok(());
    }
    let cur_copies: usize = game
        .stack
        .iter_top_to_bottom()
        .filter(|g| g.state.is_copy)
        .map(|g| g.qty.to_usize().unwrap_or(1))
        .sum();
    if cur_copies != snap.stack_copy_count + snap.expected_stack_copies {
        return Err(format!(
            "{label}: expected {} stack copies, got {}",
            snap.expected_stack_copies,
            cur_copies.saturating_sub(snap.stack_copy_count)
        ));
    }
    Ok(())
}

fn verify_cast_copy(check: &EffectCheck) -> Result<(), String> {
    let EffectCheck { game, snap, .. } = *check;
    let before_exile: HashSet<GroupId> = snap.exile_ids.iter().copied().collect();
    for g in &game.exile.groups {
        if !before_exile.contains(&g.id) && g.state.is_copy && !g.state.prepare_copy {
            return Err(format!(
                "CastCopy: orphaned copy {} remained in exile",
                g.id
            ));
        }
    }
    Ok(())
}

fn verify_meld(check: &EffectCheck) -> Result<(), String> {
    let EffectCheck {
        game,
        snap,
        modified_by_other_rules,
        ..
    } = *check;

    let Some((src, partner)) = snap.meld_pair else {
        return Ok(());
    };
    if modified_by_other_rules {
        return Ok(());
    }
    if game.battlefield.find(partner).is_some() {
        return Err(format!("Meld: partner {} remained on battlefield", partner));
    }
    let mut melded_id = src;
    while let Some((zone, next)) = game.lki.moved_to(melded_id) {
        melded_id = next;
        if zone == crate::zone::ZoneId::Battlefield {
            break;
        }
    }
    let Some(melded) = game.battlefield.find(melded_id) else {
        return Err(format!("Meld: combined permanent for {} missing", src));
    };
    if melded.state.melded.is_none() {
        return Err(format!(
            "Meld: permanent {} is not marked as melded",
            melded_id
        ));
    }
    Ok(())
}

fn verify_destroy(check: &EffectCheck) -> Result<(), String> {
    let EffectCheck {
        game,
        snap,
        modified_by_other_rules,
        ..
    } = *check;

    let target_set: HashSet<_> = snap.affected_groups.iter().copied().collect();

    for &gid in &snap.affected_groups {
        if let Some(snap_s) = snap.battlefield.get(&gid) {
            let indestructible = snap_s.keywords.contains(&KeywordId::Indestructible);
            let had_shield = snap_s
                .counters
                .get(&CounterKind::Shield)
                .is_some_and(|q| *q > Qty::ZERO);
            let had_regen = snap_s.regeneration_shields > 0 || snap_s.static_regenerate;
            let had_umbra_armor = snap
                .battlefield
                .values()
                .any(|s| s.attached_to == Some(gid) && s.keywords.contains(&KeywordId::UmbraArmor));
            if !indestructible
                && !had_shield
                && !had_regen
                && !had_umbra_armor
                && !modified_by_other_rules
            {
                let still_whole = match (game.battlefield.find(gid), snap.battlefield.get(&gid)) {
                    (Some(cur), Some(before)) => {
                        let acted_on = snap.affected_qty.get(&gid).unwrap_or(&before.qty);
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
        let is_umbra_of_a_target = snap_state.keywords.contains(&KeywordId::UmbraArmor)
            && snap_state
                .attached_to
                .is_some_and(|host| target_set.contains(&host));
        if !target_set.contains(gid)
            && !is_umbra_of_a_target
            && game.battlefield.find(*gid).is_none()
        {
            let owner = snap_state.owner;
            if game.players[owner].graveyard.find(*gid).is_some() {
                return Err(format!(
                    "Destroy leaked: non-target permanent {} was destroyed",
                    gid
                ));
            }
        }
    }
    Ok(())
}

fn verify_sacrifice(check: &EffectCheck) -> Result<(), String> {
    let EffectCheck {
        game,
        snap,
        modified_by_other_rules,
        ..
    } = *check;

    let target_set: HashSet<_> = snap.affected_groups.iter().copied().collect();

    for &gid in &snap.affected_groups {
        if !modified_by_other_rules {
            let still_whole = match (game.battlefield.find(gid), snap.battlefield.get(&gid)) {
                (Some(cur), Some(before)) => {
                    let acted_on = snap.affected_qty.get(&gid).unwrap_or(&before.qty);
                    cur.qty > &before.qty - acted_on
                }
                (Some(_), None) => true,
                (None, _) => false,
            };
            if still_whole {
                return Err(format!("Sacrifice: permanent {} was not sacrificed", gid));
            }
        }
    }

    for (gid, snap_state) in &snap.battlefield {
        if !target_set.contains(gid) && game.battlefield.find(*gid).is_none() {
            let owner = snap_state.owner;
            if game.players[owner].graveyard.find(*gid).is_some() {
                return Err(format!(
                    "Sacrifice leaked: non-target permanent {} was sacrificed",
                    gid
                ));
            }
        }
    }
    Ok(())
}

fn verify_sacrifice_choice(
    check: &EffectCheck,
    player: &PlayerRef,
    count: &Value,
) -> Result<(), String> {
    let EffectCheck {
        game,
        controller,
        context,
        snap,
        modified_by_other_rules,
    } = *check;

    let expected_cnt = eval_count_from_snap(check, count);
    let target_seats = game.eval_context_player(player, controller, context);
    check_player_ref_resolved(player, &target_seats, "SacrificeChoice")?;

    let mut all_candidates: HashSet<GroupId> = HashSet::new();
    for (seat, cands) in &snap.sacrifice_candidates {
        let mut before_total = 0usize;
        let mut after_total = 0usize;
        for (gid, qty) in cands {
            all_candidates.insert(*gid);
            let b = qty.to_usize().unwrap_or(0);
            let a = game
                .battlefield
                .find(*gid)
                .map(|g| g.qty.to_usize().unwrap_or(0))
                .unwrap_or(0)
                .min(b);
            before_total += b;
            after_total += a;
        }
        let expected_sac = expected_cnt.min(before_total);
        let actual_sac = before_total.saturating_sub(after_total);
        if actual_sac != expected_sac && !modified_by_other_rules {
            return Err(format!(
                "SacrificeChoice: seat {} expected {} sacrificed, got {}",
                seat, expected_sac, actual_sac
            ));
        }
    }

    for (gid, snap_state) in &snap.battlefield {
        if !all_candidates.contains(gid) && game.battlefield.find(*gid).is_none() {
            let owner = snap_state.owner;
            if game.players[owner].graveyard.find(*gid).is_some() {
                return Err(format!(
                    "SacrificeChoice leaked: non-candidate permanent {} was sacrificed",
                    gid
                ));
            }
        }
    }
    Ok(())
}

fn cards_off_battlefield(game: &Game, zone: crate::zone::ZoneId, card: GroupId) -> Qty {
    let pile = match zone {
        crate::zone::ZoneId::Graveyard(seat) => game.players[seat].graveyard.find(card),
        crate::zone::ZoneId::Hand(seat) => game.players[seat].hand.find(card),
        crate::zone::ZoneId::Library(seat) => game.players[seat].library.find(card),
        _ => None,
    };
    pile.map_or(Qty::ZERO, |pile| pile.qty.clone())
}

fn verify_exile(
    check: &EffectCheck,
    target: &Affected,
    until: Option<&ExileUntil>,
) -> Result<(), String> {
    let EffectCheck {
        game,
        context,
        snap,
        modified_by_other_rules,
        ..
    } = *check;

    if snap.source_on_stack
        && matches!(
            target,
            Affected::Filtered(mtg_ir::Filter::SelfRef)
                | Affected::Ref(mtg_ir::obj_ref::ObjRef::Source)
        )
        && until.is_none()
    {
        if game.stack.find(context.source).is_some() {
            return Err(format!(
                "Exile: source spell {} remained on stack",
                context.source
            ));
        }
        return Ok(());
    }

    if let Some((zone, gid, before)) = snap.triggering_exile_target.clone() {
        if zone != crate::zone::ZoneId::Exile && !modified_by_other_rules {
            let left = cards_off_battlefield(game, zone, gid);
            if left.is_positive() && left >= before {
                return Err(format!(
                    "Exile: triggering object {} remained in {:?}",
                    gid, zone
                ));
            }
        }
        return Ok(());
    }

    let target_set: HashSet<_> = snap.affected_groups.iter().copied().collect();

    let holder_already_left =
        until.is_some() && !snap.battlefield.contains_key(&context.source_permanent());
    if !holder_already_left && !modified_by_other_rules {
        for &gid in &snap.affected_groups {
            if let Some(cur) = game.battlefield.find(gid) {
                let left = snap.battlefield.get(&gid).map(|before| {
                    let acted_on = snap.affected_qty.get(&gid).unwrap_or(&before.qty);
                    &before.qty - acted_on
                });
                if left.is_none_or(|left| cur.qty > left) {
                    return Err(format!("Exile: permanent {} was not exiled", gid));
                }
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
    Ok(())
}

fn verify_exile_face_down(check: &EffectCheck, target: &Affected) -> Result<(), String> {
    verify_exile(check, target, None)?;
    if !check.modified_by_other_rules {
        let before_ids: HashSet<GroupId> = check.snap.exile_ids.iter().copied().collect();
        for &gid in &check.snap.affected_groups {
            if let Some((_, landed)) = check.game.lki.moved_to(gid)
                && let Some(exiled) = check.game.exile.find(landed)
                && !before_ids.contains(&exiled.id)
                && !exiled.state.face_down
            {
                return Err(format!(
                    "ExileFaceDown: exiled object {} is not face down",
                    exiled.id
                ));
            }
        }
    }
    Ok(())
}

fn verify_exile_top_of_library(
    check: &EffectCheck,
    count: &Value,
    player: &PlayerRef,
) -> Result<(), String> {
    let EffectCheck {
        game,
        controller,
        context,
        snap,
        modified_by_other_rules,
    } = *check;

    let expected_cnt = eval_count_from_snap(check, count);
    let target_seats = game.eval_context_player(player, controller, context);
    check_player_ref_resolved(player, &target_seats, "ExileTopOfLibrary")?;
    let target_set: HashSet<_> = target_seats.iter().copied().collect();

    for &seat in &target_seats {
        if snap.players[seat].lost || modified_by_other_rules {
            continue;
        }
        let snap_lib = snap.players[seat].library_count;
        let expected_moved = expected_cnt.min(snap_lib);
        let actual_lib = game.players[seat]
            .library
            .total_count()
            .to_usize()
            .unwrap_or(0);
        let actual_moved = snap_lib.saturating_sub(actual_lib);
        if actual_moved != expected_moved {
            return Err(format!(
                "ExileTopOfLibrary: seat {} expected {} exiled from library, got {}",
                seat, expected_moved, actual_moved
            ));
        }
    }

    for p in &game.players {
        if !target_set.contains(&p.seat) {
            let snap_lib = snap.players[p.seat].library_count;
            let actual_lib = p.library.total_count().to_usize().unwrap_or(0);
            if actual_lib != snap_lib {
                return Err(format!(
                    "ExileTopOfLibrary leaked: non-target player {} library changed (was {}, now {})",
                    p.seat, snap_lib, actual_lib
                ));
            }
        }
    }
    Ok(())
}

fn verify_flicker(check: &EffectCheck, under_your_control: bool) -> Result<(), String> {
    let EffectCheck {
        game,
        controller,
        snap,
        modified_by_other_rules,
        ..
    } = *check;

    if modified_by_other_rules || !game.pending_arrangements.is_empty() {
        return Ok(());
    }

    for &gid in &snap.affected_groups {
        let Some(before) = snap.battlefield.get(&gid) else {
            continue;
        };
        if game.battlefield.find(gid).is_some() {
            return Err(format!(
                "Flicker: original permanent {} did not leave the battlefield",
                gid
            ));
        }
        if matches!(before.kind, crate::object::ObjectKind::Card(_))
            && let Some((crate::zone::ZoneId::Battlefield, new_gid)) = game.lki.moved_to(gid)
            && let Some(returned) = game.battlefield.find(new_gid)
        {
            let expected_ctrl = if under_your_control {
                controller
            } else {
                before.owner
            };
            if game.effective_controller(returned) != expected_ctrl {
                return Err(format!(
                    "Flicker: returned permanent {} controlled by {}, expected {}",
                    new_gid,
                    game.effective_controller(returned),
                    expected_ctrl
                ));
            }
        }
    }
    Ok(())
}

fn verify_return_card(check: &EffectCheck, to: &ZoneKind, transformed: bool) -> Result<(), String> {
    let EffectCheck {
        game,
        context,
        snap,
        ..
    } = *check;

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
                    let still_in_graveyard = game
                        .players
                        .iter()
                        .any(|p| p.graveyard.find(*gid).is_some());
                    let still_in_exile = game.exile.find(*gid).is_some();
                    let cannot_enter = game
                        .players
                        .iter()
                        .filter_map(|p| p.graveyard.find(*gid))
                        .chain(game.exile.find(*gid))
                        .any(|g| {
                            game.card_must_stay_off_the_battlefield(g)
                                || !game.card_can_enter_battlefield(&g.state, transformed)
                        });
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
                        && !had_replacement_or_prevention(game, snap)
                        && is_permanent_card
                    {
                        return Err(format!(
                            "ReturnCard: object {} not returned to battlefield",
                            gid
                        ));
                    }
                }
                mtg_ir::zone::ZoneKind::Exile => {
                    let still_in_graveyard = game
                        .players
                        .iter()
                        .any(|p| p.graveyard.find(*gid).is_some());
                    if still_in_graveyard
                        && !left_its_pile
                        && !had_replacement_or_prevention(game, snap)
                    {
                        return Err(format!(
                            "ReturnCard: object {} not moved from graveyard to exile",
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
                        return Err(format!("ReturnCard: object {} not returned to hand", gid));
                    }
                }
            }
        }
    }
    Ok(())
}

fn verify_return_source(check: &EffectCheck, to: &ZoneKind) -> Result<(), String> {
    let EffectCheck {
        game,
        context,
        snap,
        modified_by_other_rules,
        ..
    } = *check;

    let Some((owner, before)) = &snap.source_in_graveyard else {
        return Ok(());
    };
    if modified_by_other_rules {
        return Ok(());
    }
    let gid = context.source_permanent();
    let left = game.players[*owner].graveyard.find(gid);
    if left.is_some_and(|g| g.qty >= *before) {
        return Err(format!(
            "ReturnSource: source {} remained in graveyard (expected {:?})",
            gid, to
        ));
    }
    Ok(())
}

fn verify_return_granter(check: &EffectCheck, to: &ZoneKind) -> Result<(), String> {
    let EffectCheck {
        game,
        snap,
        modified_by_other_rules,
        ..
    } = *check;

    let Some((from, gid, _, true)) = snap.granter_location else {
        return Ok(());
    };
    if modified_by_other_rules {
        return Ok(());
    }
    let still_in_old = match from {
        crate::zone::ZoneId::Battlefield => game.battlefield.find(gid).is_some(),
        crate::zone::ZoneId::Exile => game.exile.find(gid).is_some(),
        crate::zone::ZoneId::Graveyard(s) => game.players[s].graveyard.find(gid).is_some(),
        crate::zone::ZoneId::Hand(s) => game.players[s].hand.find(gid).is_some(),
        crate::zone::ZoneId::Library(s) => game.players[s].library.find(gid).is_some(),
        crate::zone::ZoneId::Stack => game.stack.find(gid).is_some(),
        crate::zone::ZoneId::Command => game.command.find(gid).is_some(),
    };
    if still_in_old {
        return Err(format!(
            "ReturnGranter: granter {} remained in {:?} (expected {:?})",
            gid, from, to
        ));
    }
    Ok(())
}

fn verify_return_all_from_graveyard(check: &EffectCheck, to: &ZoneKind) -> Result<(), String> {
    let EffectCheck {
        game,
        controller,
        snap,
        modified_by_other_rules,
        ..
    } = *check;

    if modified_by_other_rules {
        return Ok(());
    }
    for &gid in &snap.graveyard_matching {
        if game.players[controller].graveyard.find(gid).is_some() {
            return Err(format!(
                "ReturnAllFromGraveyard: card {} remained in graveyard (expected {:?})",
                gid, to
            ));
        }
    }
    Ok(())
}

fn verify_return_exiled_with(check: &EffectCheck, to: &ZoneKind) -> Result<(), String> {
    let EffectCheck {
        game,
        snap,
        modified_by_other_rules,
        ..
    } = *check;

    if modified_by_other_rules {
        return Ok(());
    }
    for &(gid, _, can_enter) in &snap.exile_linked {
        if !can_enter {
            continue;
        }
        if game.exile.find(gid).is_some() {
            return Err(format!(
                "ReturnExiledWith: exiled card {} remained in exile (expected {:?})",
                gid, to
            ));
        }
    }
    Ok(())
}

fn verify_return_to_hand(check: &EffectCheck) -> Result<(), String> {
    let EffectCheck {
        game,
        snap,
        modified_by_other_rules,
        ..
    } = *check;

    if modified_by_other_rules {
        return Ok(());
    }
    let target_set: HashSet<_> = snap.affected_groups.iter().copied().collect();

    for &gid in &snap.affected_groups {
        if let Some(cur) = game.battlefield.find(gid) {
            let left = snap.battlefield.get(&gid).map(|before| {
                let acted_on = snap.affected_qty.get(&gid).unwrap_or(&before.qty);
                &before.qty - acted_on
            });
            if left.is_none_or(|left| cur.qty > left) {
                return Err(format!(
                    "ReturnToHand: permanent {} stayed on battlefield",
                    gid
                ));
            }
        }
    }

    for (gid, snap_state) in &snap.battlefield {
        if !target_set.contains(gid) && game.battlefield.find(*gid).is_none() {
            let owner = snap_state.owner;
            if game.players[owner].hand.find(*gid).is_some() {
                return Err(format!(
                    "ReturnToHand leaked: non-target permanent {} moved to hand",
                    gid
                ));
            }
        }
    }
    Ok(())
}

fn verify_put_on_top_of_library(check: &EffectCheck) -> Result<(), String> {
    let EffectCheck {
        game,
        snap,
        modified_by_other_rules,
        ..
    } = *check;

    if modified_by_other_rules {
        return Ok(());
    }
    let target_set: HashSet<_> = snap.affected_groups.iter().copied().collect();

    for &gid in &snap.affected_groups {
        if let Some(cur) = game.battlefield.find(gid) {
            let left = snap.battlefield.get(&gid).map(|before| {
                let acted_on = snap.affected_qty.get(&gid).unwrap_or(&before.qty);
                &before.qty - acted_on
            });
            if left.is_none_or(|left| cur.qty > left) {
                return Err(format!(
                    "PutOnTopOfLibrary: permanent {} stayed on battlefield",
                    gid
                ));
            }
        }
    }

    for (gid, snap_state) in &snap.battlefield {
        if !target_set.contains(gid) && game.battlefield.find(*gid).is_none() {
            let owner = snap_state.owner;
            if game.players[owner].library.find(*gid).is_some() {
                return Err(format!(
                    "PutOnTopOfLibrary leaked: non-target permanent {} moved to library",
                    gid
                ));
            }
        }
    }
    Ok(())
}

fn verify_put_in_library(check: &EffectCheck) -> Result<(), String> {
    let EffectCheck {
        game,
        context,
        snap,
        modified_by_other_rules,
        ..
    } = *check;

    if modified_by_other_rules {
        return Ok(());
    }
    for t in &context.current_targets {
        if let TargetChoice::Object(gid) = t {
            let still_in_gy = game
                .players
                .iter()
                .any(|p| p.graveyard.find(*gid).is_some());
            let left_pile = snap.players.iter().any(|before| {
                game.players[before.seat]
                    .graveyard
                    .total_count()
                    .to_usize()
                    .unwrap_or(0)
                    < before.graveyard_count
            });
            if still_in_gy && !left_pile {
                return Err(format!("PutInLibrary: card {} remained in graveyard", gid));
            }
        }
    }
    Ok(())
}

fn verify_put_top_onto_battlefield(check: &EffectCheck, player: &PlayerRef) -> Result<(), String> {
    let EffectCheck {
        game,
        controller,
        context,
        snap,
        modified_by_other_rules,
    } = *check;

    let target_seats = game.eval_context_player(player, controller, context);
    check_player_ref_resolved(player, &target_seats, "PutTopOntoBattlefield")?;

    for &seat in &target_seats {
        if snap.players[seat].lost
            || modified_by_other_rules
            || snap.players[seat].library_count == 0
        {
            continue;
        }
        let cannot_enter = game.players[seat]
            .library
            .top()
            .is_some_and(|g| game.card_must_stay_off_the_battlefield(g));
        let actual_lib = game.players[seat]
            .library
            .total_count()
            .to_usize()
            .unwrap_or(0);
        if actual_lib == snap.players[seat].library_count && !cannot_enter {
            return Err(format!(
                "PutTopOntoBattlefield: seat {} top card remained in library",
                seat
            ));
        }
    }
    Ok(())
}

fn verify_counter_spell(check: &EffectCheck) -> Result<(), String> {
    let EffectCheck {
        game,
        context,
        snap,
        modified_by_other_rules,
        ..
    } = *check;

    if modified_by_other_rules {
        return Ok(());
    }
    for t in &context.current_targets {
        if let TargetChoice::Object(gid) = t
            && let Some(entry) = snap.stack.iter().find(|s| s.id == *gid)
            && !entry.cant_be_countered
            && game.stack.find(*gid).is_some_and(|g| g.qty >= entry.qty)
        {
            return Err(format!("CounterSpell: object {} remained on stack", gid));
        }
    }
    Ok(())
}

fn verify_counter_all_spells(
    check: &EffectCheck,
    except_source: bool,
    filter: Option<&mtg_ir::filter::Filter>,
) -> Result<(), String> {
    let EffectCheck {
        game,
        context,
        controller,
        snap,
        modified_by_other_rules,
        ..
    } = *check;

    if modified_by_other_rules {
        return Ok(());
    }
    let source = context.source_permanent();
    for entry in &snap.stack {
        if !entry.is_card || (except_source && entry.id == source) {
            continue;
        }
        let remains = game.stack.find(entry.id).is_some_and(|spell| {
            filter.is_none_or(|filter| {
                game.state_matches_filter(&spell.state, filter, Some(source), controller)
            })
        });
        if !entry.cant_be_countered && remains {
            return Err(format!(
                "CounterAllSpells: spell {} remained on stack",
                entry.id
            ));
        }
    }
    Ok(())
}

fn verify_counter_unless_pays(check: &EffectCheck) -> Result<(), String> {
    let EffectCheck {
        game,
        context,
        snap,
        modified_by_other_rules,
        ..
    } = *check;

    if modified_by_other_rules {
        return Ok(());
    }
    let paid = game.decision_log[snap.decision_cursor..]
        .iter()
        .any(|d| matches!(d, Decision::PayWard { pay: true }));
    if paid {
        return Ok(());
    }
    if let Some(TargetChoice::Object(gid)) = context.targets.first().copied()
        && let Some(entry) = snap.stack.iter().find(|s| s.id == gid)
        && !entry.cant_be_countered
        && game.stack.find(gid).is_some()
    {
        return Err(format!(
            "CounterUnlessPays: object {} remained on stack when ward cost was not paid",
            gid
        ));
    }
    Ok(())
}

fn verify_separate_into_piles(check: &EffectCheck, count: u32) -> Result<(), String> {
    let EffectCheck {
        game,
        controller,
        snap,
        modified_by_other_rules,
        ..
    } = *check;

    if modified_by_other_rules {
        return Ok(());
    }
    let snap_lib = snap.players[controller].library_count;
    let expected = (count as usize).min(snap_lib);
    let actual_lib = game.players[controller]
        .library
        .total_count()
        .to_usize()
        .unwrap_or(0);
    let lib_moved = snap_lib.saturating_sub(actual_lib);
    if lib_moved != expected {
        return Err(format!(
            "SeparateIntoPiles: expected {} cards moved from library, got {}",
            expected, lib_moved
        ));
    }
    let to_hand = game.players[controller]
        .hand
        .total_count()
        .to_usize()
        .unwrap_or(0)
        .saturating_sub(snap.players[controller].hand_count);
    let to_gy = game.players[controller]
        .graveyard
        .total_count()
        .to_usize()
        .unwrap_or(0)
        .saturating_sub(snap.players[controller].graveyard_count);
    if to_hand + to_gy != expected {
        return Err(format!(
            "SeparateIntoPiles: expected {} cards split between hand and graveyard, got {} + {}",
            expected, to_hand, to_gy
        ));
    }
    Ok(())
}

fn verify_each_player_chooses_party(check: &EffectCheck) -> Result<(), String> {
    let EffectCheck {
        game,
        snap,
        modified_by_other_rules,
        ..
    } = *check;

    if modified_by_other_rules {
        return Ok(());
    }
    for p in &snap.players {
        if p.lost {
            continue;
        }
        let party_candidates = game.party_candidates(p.seat);
        let remaining_creatures: usize = game
            .battlefield
            .groups
            .iter()
            .filter(|g| {
                let chars = game.compute_characteristics(g);
                chars.controller == p.seat && chars.card_types.contains(&CardType::Creature)
            })
            .map(|g| g.qty.to_usize().unwrap_or(1))
            .sum();
        if party_candidates.is_empty() && remaining_creatures > 0 {
            return Err(format!(
                "EachPlayerChoosesParty: seat {} still has {} non-party creatures",
                p.seat, remaining_creatures
            ));
        }
        if remaining_creatures > crate::player_stats::PARTY_TYPES.len() {
            return Err(format!(
                "EachPlayerChoosesParty: seat {} still has {} creatures (max {})",
                p.seat,
                remaining_creatures,
                crate::player_stats::PARTY_TYPES.len()
            ));
        }
    }
    Ok(())
}

fn verify_manifest(
    check: &EffectCheck,
    player: &PlayerRef,
    kind: mtg_ir::effect::ManifestKind,
    count: &Value,
) -> Result<(), String> {
    let EffectCheck {
        game,
        controller,
        context,
        snap,
        modified_by_other_rules,
    } = *check;

    let target_seats = game.eval_context_player(player, controller, context);
    check_player_ref_resolved(player, &target_seats, "Manifest")?;

    for &seat in &target_seats {
        if snap.players[seat].lost
            || modified_by_other_rules
            || snap.players[seat].library_count == 0
        {
            continue;
        }
        let expected_from_lib = if kind == mtg_ir::effect::ManifestKind::ManifestDread
            && snap.players[seat].library_count >= 2
        {
            2
        } else {
            game.eval_context_value(count, context)
                .to_usize()
                .unwrap_or(0)
                .min(snap.players[seat].library_count)
        };
        if game.players[seat]
            .library
            .top()
            .is_some_and(|card| game.cant_manifest(seat, card))
        {
            continue;
        }
        let actual_lib = game.players[seat]
            .library
            .total_count()
            .to_usize()
            .unwrap_or(0);
        let lib_moved = snap.players[seat].library_count.saturating_sub(actual_lib);
        if lib_moved != expected_from_lib {
            return Err(format!(
                "Manifest: seat {} expected {} cards moved from library, got {}",
                seat, expected_from_lib, lib_moved
            ));
        }
    }
    Ok(())
}

fn verify_put_exiled_to_graveyard(check: &EffectCheck) -> Result<(), String> {
    let EffectCheck {
        game,
        snap,
        modified_by_other_rules,
        ..
    } = *check;

    if modified_by_other_rules || snap.exiled_matching_count == 0 {
        return Ok(());
    }
    let cur_exile = game.exile.total_count().to_usize().unwrap_or(0);
    if cur_exile >= snap.exile_count {
        return Err(format!(
            "PutExiledToGraveyard: exile count did not decrease (was {}, now {})",
            snap.exile_count, cur_exile
        ));
    }
    Ok(())
}

fn verify_take_from_outside_game(check: &EffectCheck, player: &PlayerRef) -> Result<(), String> {
    let EffectCheck {
        game,
        controller,
        context,
        snap,
        modified_by_other_rules,
    } = *check;

    let target_seats = game.eval_context_player(player, controller, context);
    check_player_ref_resolved(player, &target_seats, "TakeFromOutsideGame")?;

    for &seat in &target_seats {
        if snap.players[seat].lost || modified_by_other_rules {
            continue;
        }
        if snap.outside_matching.get(&seat).copied().unwrap_or(0) == 0 {
            continue;
        }
        let actual_hand = game.players[seat]
            .hand
            .total_count()
            .to_usize()
            .unwrap_or(0);
        if actual_hand != snap.players[seat].hand_count + 1 {
            return Err(format!(
                "TakeFromOutsideGame: seat {} expected hand count {}, got {}",
                seat,
                snap.players[seat].hand_count + 1,
                actual_hand
            ));
        }
    }
    Ok(())
}

fn verify_open_attraction(check: &EffectCheck) -> Result<(), String> {
    let EffectCheck {
        game,
        controller,
        snap,
        modified_by_other_rules,
        ..
    } = *check;

    if modified_by_other_rules || snap.players[controller].attraction_deck_len == 0 {
        return Ok(());
    }
    if let Some(top) = game
        .attraction_decks
        .get(controller)
        .and_then(|d| d.first())
    {
        let candidate = crate::object::Group::new(crate::object::GroupId(0), Qty::ONE, top.clone());
        if game.cant_enter_battlefield(&candidate, controller) {
            return Ok(());
        }
    }
    let cur_len = game.attraction_decks.get(controller).map_or(0, Vec::len);
    if cur_len != snap.players[controller].attraction_deck_len - 1 {
        return Err(format!(
            "OpenAttraction: attraction deck expected {}, got {}",
            snap.players[controller].attraction_deck_len - 1,
            cur_len
        ));
    }
    Ok(())
}

fn verify_tap(check: &EffectCheck, target: &Affected) -> Result<(), String> {
    let EffectCheck {
        game,
        controller,
        context,
        snap,
        ..
    } = *check;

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
    Ok(())
}

fn verify_untap(check: &EffectCheck, target: &Affected) -> Result<(), String> {
    let EffectCheck {
        game,
        controller,
        context,
        snap,
        ..
    } = *check;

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
    Ok(())
}

fn verify_continuous_scope(check: &EffectCheck) -> Result<(), String> {
    let EffectCheck { game, snap, .. } = *check;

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
            .or_else(|| game.players[0].library.top().map(|g| g.id))
            .expect("should have at least one group in fresh game");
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
        state.attached_to = Some(GroupId(999999));
        let gid = game.gen_group_id();
        game.battlefield
            .insert(state, Qty::ONE, crate::PilePin::Unpinned, gid);

        let res = check_game_invariants(&game);
        assert!(
            matches!(res, Err(InvariantError::DanglingAttachment { .. })),
            "should detect dangling attachment: {res:?}"
        );
    }

    #[test]
    fn test_invariants_detect_unheld_reference() {
        let mut game = make_test_game();
        let creator = game.gen_group_id();
        game.battlefield.insert(
            ObjectState::new_card("test-creature", PlayerId(0)),
            Qty::ONE,
            crate::PilePin::Unpinned,
            creator,
        );
        let token = game.gen_group_id();
        let mut state = ObjectState::new_card("test-land", PlayerId(0));
        state.put_with = Some(creator);
        game.battlefield
            .insert(state, Qty::ONE, crate::PilePin::Unpinned, token);

        let res = check_game_invariants(&game);
        assert!(
            matches!(
                res,
                Err(InvariantError::UnheldReference {
                    kind: crate::references::ReferenceKind::Creator,
                    ..
                })
            ),
            "should detect a creator that can merge away: {res:?}"
        );

        game.hold_pile(creator);
        let res = check_game_invariants(&game);
        assert!(res.is_ok(), "a pinned creator is held: {res:?}");
    }

    #[test]
    fn test_invariants_detect_attachment_lost_in_combat() {
        let mut game = make_test_game();
        let host = game.gen_group_id();
        game.battlefield.insert(
            ObjectState::new_card("test-creature", PlayerId(0)),
            Qty::ONE,
            crate::PilePin::Unpinned,
            host,
        );
        let att = game.gen_group_id();
        let mut state = ObjectState::new_card("test-land", PlayerId(0));
        state.attached_to = Some(host);
        game.battlefield
            .insert(state, Qty::ONE, crate::PilePin::Unpinned, att);
        let mut checker = InvariantsChecker::new();
        checker.seed_battlefield(&game);
        for g in &mut game.battlefield.groups {
            if g.id == att {
                g.state.attached_to = None;
            }
        }
        let decision = Decision::DeclareAttackers {
            attacks: vec![],
            bands: Vec::new(),
        };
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
            loyalty: None,
            defense: None,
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
            is_emblem: false,
        };
        let state = ObjectState::new_token(def, PlayerId(0));
        let gid = game.gen_group_id();
        game.battlefield
            .insert(state, Qty::ONE, crate::PilePin::Unpinned, gid);
        let res = InvariantsChecker::new().check_after_decision(&game, None);
        assert!(
            matches!(res, Err(InvariantError::ArtifactTokenIsCreature { .. })),
            "should detect creature Treasure: {res:?}"
        );
    }

    #[test]
    fn an_incubator_that_transforms_as_it_is_created_is_no_violation() {
        let mut game = make_test_game();
        let token = crate::catalog::TokenDef {
            subtypes: vec!["Incubator".to_string()],
            back: Some(Box::new(crate::catalog::TokenDef::new(
                "Phyrexian Token",
                vec![CardType::Artifact, CardType::Creature],
                Some(0),
                Some(0),
            ))),
            ..crate::catalog::TokenDef::new("Incubator", vec![CardType::Artifact], None, None)
        };
        let mut state = ObjectState::new_token(token, PlayerId(0));
        state.current_face = 1;
        let gid = game.gen_group_id();
        game.battlefield
            .insert(state, Qty::ONE, crate::PilePin::Unpinned, gid);
        game.log_events.push(crate::game::LogEvent::CreateTokens {
            seat: 0,
            name: "Incubator".to_string(),
            qty: Qty::ONE,
        });
        let checker = InvariantsChecker::new();
        assert!(
            !game
                .compute_characteristics(&game.battlefield.groups[0])
                .subtypes
                .contains(&"Incubator".to_string())
        );
        assert!(checker.check_created_artifact_tokens_remain(&game).is_ok());
    }

    #[test]
    fn test_invariants_detect_negative_quantity() {
        let mut game = make_test_game();
        let state = ObjectState::new_card("test-land", PlayerId(0));
        let gid = game.gen_group_id();
        game.battlefield
            .insert(state, Qty::Small(-5), crate::PilePin::Unpinned, gid);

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

        assert!(checker.check_after_decision(&game, None).is_ok());

        game.stack.push_bottom(Group::new(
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
                differs_from: 0,
            }),
            amount: Value::Fixed(Qty::from(3)),
        };

        let snap = EffectSnapshot::take(&game, &eff, 0, &ctx);
        game.players[1].life -= Qty::from(3);
        let res = verify_effect(&game, &eff, 0, &ctx, &snap);
        assert!(res.is_ok(), "correct damage should pass: {res:?}");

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
        let gid1 = game.gen_group_id();
        let gid2 = game.gen_group_id();
        game.players[0].hand.insert(
            ObjectState::new_card("test-card-a", PlayerId(0)),
            Qty::ONE,
            crate::PilePin::Unpinned,
            gid1,
        );
        game.players[0].hand.insert(
            ObjectState::new_card("test-card-b", PlayerId(0)),
            Qty::ONE,
            crate::PilePin::Unpinned,
            gid2,
        );
        let res = verify_effect(&game, &eff, 0, &ctx, &snap);
        assert!(res.is_ok(), "draw 2 cards should pass: {res:?}");

        let snap2 = EffectSnapshot::take(&game, &eff, 0, &ctx);
        let gid3 = game.gen_group_id();
        game.players[0].hand.insert(
            ObjectState::new_card("test-card-c", PlayerId(0)),
            Qty::ONE,
            crate::PilePin::Unpinned,
            gid3,
        );
        let mismatch_res = verify_effect(&game, &eff, 0, &ctx, &snap2);
        assert!(mismatch_res.is_err(), "draw count mismatch should fail");
    }

    #[test]
    fn test_verify_effect_destroy_one_object_of_a_pile() {
        use mtg_ir::{Affected, Filter, TargetFilter, TargetSpec};

        let mut game = make_test_game();
        let gid = game.gen_group_id();
        game.battlefield.insert(
            ObjectState::new_card("test-creature", PlayerId(1)),
            Qty::from(3),
            crate::PilePin::Unpinned,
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
                differs_from: 0,
            }),
            cant_be_regenerated: false,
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
    fn test_verify_effect_exile_until_checks_unless_the_holder_left() {
        use mtg_ir::{Affected, Filter, TargetFilter, TargetSpec};

        let mut game = make_test_game();
        let target = game.gen_group_id();
        game.battlefield.insert(
            ObjectState::new_card("test-creature", PlayerId(1)),
            Qty::ONE,
            crate::PilePin::Unpinned,
            target,
        );
        let holder = game.gen_group_id();
        let mut ctx = ResolutionContext::new(holder, vec![TargetChoice::Object(target)]);
        ctx.current_targets = ctx.targets.clone();
        let eff = Effect::Exile {
            target: Affected::Target(TargetSpec {
                filter: TargetFilter::Permanent(Filter::HasType(CardType::Creature)),
                count: 1,
                chooser: Default::default(),
                up_to: false,
                differs_from: 0,
            }),
            until: Some(ExileUntil::SourceLeaves),
        };

        let gone = EffectSnapshot::take(&game, &eff, 0, &ctx);
        let res = verify_effect(&game, &eff, 0, &ctx, &gone);
        assert!(res.is_ok(), "a holder that left exiles nothing: {res:?}");

        game.battlefield.insert(
            ObjectState::new_card("test-creature", PlayerId(0)),
            Qty::ONE,
            crate::PilePin::Unpinned,
            holder,
        );
        let present = EffectSnapshot::take(&game, &eff, 0, &ctx);
        assert!(
            verify_effect(&game, &eff, 0, &ctx, &present).is_err(),
            "a holder on the battlefield must exile its target"
        );
    }

    #[test]
    fn test_verify_effect_put_counters() {
        use mtg_ir::{Affected, Filter, TargetFilter, TargetSpec};

        let mut game = make_test_game();
        let gid = game.gen_group_id();
        game.battlefield.insert(
            ObjectState::new_card("test-creature", PlayerId(0)),
            Qty::ONE,
            crate::PilePin::Unpinned,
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
                differs_from: 0,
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
            crate::PilePin::Unpinned,
            gid,
        );

        let ctx = ResolutionContext::new(gid, Vec::new());
        assert_eq!(game.context_controller(&ctx), 1);

        let unknown = ResolutionContext::new(GroupId(999), Vec::new());
        assert_eq!(game.context_controller(&unknown), 0);
    }

    #[test]
    fn test_verify_effect_discard_unresolved_triggering_player_fails() {
        let game = make_test_game();
        let ctx = ResolutionContext::new(GroupId(100), Vec::new());
        let eff = Effect::Discard {
            count: Value::Fixed(Qty::from(4)),
            player: PlayerRef::TriggeringPlayer,
        };
        let snap = EffectSnapshot::take(&game, &eff, 0, &ctx);
        let res = verify_effect(&game, &eff, 0, &ctx, &snap);
        assert!(res.is_err(), "unresolved TriggeringPlayer must fail");
    }

    #[test]
    fn test_deferred_discard_verified_after_choice_completes() {
        let mut game = make_test_game();
        game.verify_effects = true;
        game.stage = crate::game::GameStage::Play;
        for i in 0..3 {
            let gid = game.gen_group_id();
            game.players[1].hand.insert(
                ObjectState::new_card(format!("c-{i}"), PlayerId(1)),
                Qty::ONE,
                crate::PilePin::Unpinned,
                gid,
            );
        }
        let hand_ids: Vec<GroupId> = game.players[1].hand.groups.iter().map(|g| g.id).collect();
        let spell = game.gen_group_id();
        game.stack.push_top(Group::new(
            spell,
            Qty::ONE,
            ObjectState::new_card("test-land", PlayerId(0)),
        ));
        let eff = Effect::Discard {
            count: Value::Fixed(Qty::from(2)),
            player: PlayerRef::Target(mtg_ir::TargetSpec {
                filter: mtg_ir::TargetFilter::Player,
                count: 1,
                chooser: Default::default(),
                up_to: false,
                differs_from: 0,
            }),
        };
        let ctx = ResolutionContext::new(spell, vec![TargetChoice::Player(PlayerId(1))]);
        game.pending_resolution = Some(crate::game::PendingResolution {
            spell,
            card_id: String::new(),
            controller: 0,
            next: 0,
            context: ctx,
            effects: vec![eff],
        });
        game.continue_resolution();
        assert!(
            matches!(
                game.pending_request,
                Some(DecisionRequest::DiscardToHandSize {
                    seat: 1,
                    count: 2,
                    ..
                })
            ),
            "should pause for discard choice"
        );
        assert!(
            game.effect_mismatches.is_empty(),
            "no premature mismatch while waiting: {:?}",
            game.effect_mismatches
        );

        game.submit(Decision::Discard {
            card_ids: vec![hand_ids[0], hand_ids[1]],
        })
        .expect("submit discard");
        assert!(
            game.effect_mismatches.is_empty(),
            "completed discard should verify clean: {:?}",
            game.effect_mismatches
        );
        assert_eq!(
            game.players[1].hand.total_count(),
            Qty::from((hand_ids.len() - 2) as i64)
        );
    }

    #[test]
    fn test_verify_effect_sacrifice_and_counter_spell() {
        let mut game = make_test_game();
        let perm = game.gen_group_id();
        game.battlefield.insert(
            ObjectState::new_card("test-creature", PlayerId(0)),
            Qty::ONE,
            crate::PilePin::Unpinned,
            perm,
        );
        let mut ctx = ResolutionContext::new(perm, Vec::new());
        let sac = Effect::Sacrifice {
            target: Affected::Filtered(mtg_ir::Filter::SelfRef),
            by_its_controller: false,
        };
        let snap = EffectSnapshot::take(&game, &sac, 0, &ctx);
        assert!(verify_effect(&game, &sac, 0, &ctx, &snap).is_err());

        let removed = game
            .battlefield
            .split_off(perm, &Qty::ONE, GroupId(998))
            .expect("removed");
        game.players[0].graveyard.push_top(removed);
        assert!(verify_effect(&game, &sac, 0, &ctx, &snap).is_ok());

        let spell = game.gen_group_id();
        game.stack.push_top(Group::new(
            spell,
            Qty::ONE,
            ObjectState::new_card("test-creature", PlayerId(1)),
        ));
        ctx.current_targets = vec![TargetChoice::Object(spell)];
        let counter = Effect::CounterSpell {
            target: mtg_ir::TargetSpec {
                filter: mtg_ir::TargetFilter::Spell(mtg_ir::Filter::And(Vec::new())),
                count: 1,
                chooser: Default::default(),
                up_to: false,
                differs_from: 0,
            },
        };
        let snap_c = EffectSnapshot::take(&game, &counter, 0, &ctx);
        assert!(verify_effect(&game, &counter, 0, &ctx, &snap_c).is_err());
        game.stack.remove_group(spell);
        assert!(verify_effect(&game, &counter, 0, &ctx, &snap_c).is_ok());
    }

    #[test]
    fn test_verify_effect_discard_hand_and_put_top_into_hand() {
        let mut game = make_test_game();
        for i in 0..2 {
            let gid = game.gen_group_id();
            game.players[1].hand.insert(
                ObjectState::new_card(format!("h-{i}"), PlayerId(1)),
                Qty::ONE,
                crate::PilePin::Unpinned,
                gid,
            );
            let lib_gid = game.gen_group_id();
            game.players[0].library.push_top(Group::new(
                lib_gid,
                Qty::ONE,
                ObjectState::new_card(format!("l-{i}"), PlayerId(0)),
            ));
        }
        let mut ctx = ResolutionContext::new(GroupId(1), vec![TargetChoice::Player(PlayerId(1))]);
        ctx.current_targets = ctx.targets.clone();
        let dh = Effect::DiscardHand {
            player: PlayerRef::Target(mtg_ir::TargetSpec {
                filter: mtg_ir::TargetFilter::Player,
                count: 1,
                chooser: Default::default(),
                up_to: false,
                differs_from: 0,
            }),
        };
        let snap_dh = EffectSnapshot::take(&game, &dh, 0, &ctx);
        assert!(verify_effect(&game, &dh, 0, &ctx, &snap_dh).is_err());
        game.players[1].hand.groups.clear();
        assert!(verify_effect(&game, &dh, 0, &ctx, &snap_dh).is_ok());

        let pt = Effect::PutTopIntoHand {
            count: Value::Fixed(Qty::from(2)),
            player: PlayerRef::You,
        };
        let snap_pt = EffectSnapshot::take(&game, &pt, 0, &ctx);
        assert!(verify_effect(&game, &pt, 0, &ctx, &snap_pt).is_err());
        let popped = game.players[0].library.pop_top(2, || GroupId(999));
        for g in popped {
            let id = game.gen_group_id();
            game.players[0]
                .hand
                .insert(g.state, g.qty, crate::PilePin::Unpinned, id);
        }
        assert!(verify_effect(&game, &pt, 0, &ctx, &snap_pt).is_ok());
    }

    #[test]
    fn test_verify_effect_life_and_damage_variants() {
        let mut game = make_test_game();
        let creature = game.gen_group_id();
        game.battlefield.insert(
            ObjectState::new_card("test-creature", PlayerId(1)),
            Qty::ONE,
            crate::PilePin::Unpinned,
            creature,
        );

        let mut ctx = ResolutionContext::new(GroupId(100), vec![TargetChoice::Object(creature)]);
        ctx.current_targets = ctx.targets.clone();

        let dmg_players = Effect::DealDamage {
            target: Affected::Players(PlayerRef::Each(mtg_ir::Filter::Controller(
                mtg_ir::TargetController::Opponent,
            ))),
            amount: Value::Fixed(Qty::from(3)),
        };
        let snap_dp = EffectSnapshot::take(&game, &dmg_players, 0, &ctx);
        assert!(verify_effect(&game, &dmg_players, 0, &ctx, &snap_dp).is_err());
        game.players[1].life -= Qty::from(3);
        assert!(verify_effect(&game, &dmg_players, 0, &ctx, &snap_dp).is_ok());

        let set_life = Effect::SetLife {
            player: PlayerRef::You,
            value: Value::Fixed(Qty::from(10)),
        };
        let snap_sl = EffectSnapshot::take(&game, &set_life, 0, &ctx);
        assert!(verify_effect(&game, &set_life, 0, &ctx, &snap_sl).is_err());
        game.players[0].life = Qty::from(10);
        assert!(verify_effect(&game, &set_life, 0, &ctx, &snap_sl).is_ok());
    }

    #[test]
    fn test_verify_effect_counter_variants() {
        let mut game = make_test_game();
        let c1 = game.gen_group_id();
        let c2 = game.gen_group_id();
        let mut st1 = ObjectState::new_card("test-creature", PlayerId(0));
        st1.counters.insert(CounterKind::P1P1, Qty::from(3));
        game.battlefield
            .insert(st1, Qty::ONE, crate::PilePin::Unpinned, c1);
        game.battlefield.insert(
            ObjectState::new_card("test-creature", PlayerId(1)),
            Qty::ONE,
            crate::PilePin::Unpinned,
            c2,
        );

        let mut ctx = ResolutionContext::new(GroupId(100), vec![TargetChoice::Object(c1)]);
        ctx.current_targets = ctx.targets.clone();
        let spec1 = mtg_ir::TargetSpec {
            filter: mtg_ir::TargetFilter::Permanent(mtg_ir::Filter::HasType(CardType::Creature)),
            count: 1,
            chooser: Default::default(),
            up_to: false,
            differs_from: 0,
        };
        let rem = Effect::RemoveCounters {
            target: Affected::Target(spec1),
            counter: CounterKind::P1P1,
            count: Value::Fixed(Qty::from(2)),
        };
        let snap_r = EffectSnapshot::take(&game, &rem, 0, &ctx);
        assert!(verify_effect(&game, &rem, 0, &ctx, &snap_r).is_err());
        let _ = game.modify_battlefield_state(c1, &Qty::ONE, |s| {
            s.counters.insert(CounterKind::P1P1, Qty::ONE);
        });
        assert!(verify_effect(&game, &rem, 0, &ctx, &snap_r).is_ok());

        let mv = Effect::MoveCounters {
            from: Affected::Ref(mtg_ir::obj_ref::ObjRef::Target(0)),
            to: Affected::Ref(mtg_ir::obj_ref::ObjRef::Source),
            counter: CounterKind::P1P1,
            count: Value::Fixed(Qty::ONE),
        };
        ctx.source = c2;
        let snap_m = EffectSnapshot::take(&game, &mv, 0, &ctx);
        assert!(verify_effect(&game, &mv, 0, &ctx, &snap_m).is_err());
        let _ = game.modify_battlefield_state(c1, &Qty::ONE, |s| {
            s.counters.remove(&CounterKind::P1P1);
        });
        let _ = game.modify_battlefield_state(c2, &Qty::ONE, |s| {
            s.counters.insert(CounterKind::P1P1, Qty::ONE);
        });
        assert!(verify_effect(&game, &mv, 0, &ctx, &snap_m).is_ok());

        let gp = Effect::GivePlayerCounters {
            player: PlayerRef::You,
            counter: CounterKind::Poison,
            count: Value::Fixed(Qty::from(2)),
        };
        let snap_gp = EffectSnapshot::take(&game, &gp, 0, &ctx);
        assert!(verify_effect(&game, &gp, 0, &ctx, &snap_gp).is_err());
        game.give_player_counters(0, CounterKind::Poison, &Qty::from(2));
        assert!(verify_effect(&game, &gp, 0, &ctx, &snap_gp).is_ok());
    }

    #[test]
    fn test_verify_effect_tokens_and_copies() {
        let mut game = make_test_game();
        let creature = game.gen_group_id();
        game.battlefield.insert(
            ObjectState::new_card("test-creature", PlayerId(0)),
            Qty::ONE,
            crate::PilePin::Unpinned,
            creature,
        );
        let ctx = ResolutionContext::new(creature, Vec::new());

        let emblem = Effect::CreateEmblem {
            player: PlayerRef::You,
            abilities: Vec::new(),
        };
        let snap_e = EffectSnapshot::take(&game, &emblem, 0, &ctx);
        assert!(verify_effect(&game, &emblem, 0, &ctx, &snap_e).is_err());
        game.put_emblem_in_command_zone(0, Vec::new(), None);
        assert!(verify_effect(&game, &emblem, 0, &ctx, &snap_e).is_ok());

        let spell = game.gen_group_id();
        game.stack.push_top(Group::new(
            spell,
            Qty::ONE,
            ObjectState::new_card("test-creature", PlayerId(0)),
        ));
        let mut copy_ctx = ResolutionContext::new(GroupId(100), vec![TargetChoice::Object(spell)]);
        copy_ctx.current_targets = copy_ctx.targets.clone();
        let copy_spell = Effect::CopySpell {
            target: Affected::Target(mtg_ir::TargetSpec {
                filter: mtg_ir::TargetFilter::Spell(mtg_ir::Filter::And(Vec::new())),
                count: 1,
                chooser: Default::default(),
                up_to: false,
                differs_from: 0,
            }),
            choose_new_targets: false,
        };
        let snap_cs = EffectSnapshot::take(&game, &copy_spell, 0, &copy_ctx);
        assert!(verify_effect(&game, &copy_spell, 0, &copy_ctx, &snap_cs).is_err());
        let mut copy_state = ObjectState::new_card("test-creature", PlayerId(0));
        copy_state.is_copy = true;
        let copy_id = game.gen_group_id();
        game.stack
            .push_top(Group::new(copy_id, Qty::ONE, copy_state));
        assert!(verify_effect(&game, &copy_spell, 0, &copy_ctx, &snap_cs).is_ok());

        let token_copy = Effect::CreateTokenCopy {
            target: mtg_ir::TargetSpec {
                filter: mtg_ir::TargetFilter::Permanent(mtg_ir::Filter::HasType(
                    CardType::Creature,
                )),
                count: 1,
                chooser: Default::default(),
                up_to: false,
                differs_from: 0,
            },
            count: Value::Fixed(Qty::from(2)),
            exceptions: Vec::new(),
            player: PlayerRef::You,
        };
        copy_ctx.current_targets = vec![TargetChoice::Object(creature)];
        let snap_tc = EffectSnapshot::take(&game, &token_copy, 0, &copy_ctx);
        assert!(verify_effect(&game, &token_copy, 0, &copy_ctx, &snap_tc).is_err());
        let tok_def =
            crate::catalog::TokenDef::new("Copy", vec![CardType::Creature], Some(2), Some(2));
        let tok_id = game.gen_group_id();
        game.battlefield.insert(
            ObjectState::new_token(tok_def, PlayerId(0)),
            Qty::from(2),
            crate::PilePin::Unpinned,
            tok_id,
        );
        assert!(verify_effect(&game, &token_copy, 0, &copy_ctx, &snap_tc).is_ok());
    }

    fn opponent_ref() -> PlayerRef {
        PlayerRef::Target(mtg_ir::TargetSpec {
            filter: mtg_ir::TargetFilter::Player,
            count: 1,
            chooser: Default::default(),
            up_to: false,
            differs_from: 0,
        })
    }

    fn effect_check_error(
        game: &Game,
        eff: &Effect,
        ctx: &ResolutionContext,
        snap: &EffectSnapshot,
    ) -> bool {
        verify_effect(game, eff, 0, ctx, snap).is_err()
    }

    #[test]
    fn test_verify_effect_player_state_variants() {
        let mut game = make_test_game();
        let ctx = ResolutionContext::new(GroupId(100), Vec::new());

        let add = Effect::AddMana {
            player: PlayerRef::You,
            mana: mtg_ir::ManaProduction::Fixed(mtg_ir::mana::ManaCost {
                red: 2,
                ..Default::default()
            }),
        };
        let snap = EffectSnapshot::take(&game, &add, 0, &ctx);
        assert!(effect_check_error(&game, &add, &ctx, &snap));
        game.players[0]
            .mana_pool
            .add(mtg_ir::mana::ManaColor::Red, &Qty::from(2));
        assert!(!effect_check_error(&game, &add, &ctx, &snap));
        game.players[1]
            .mana_pool
            .add(mtg_ir::mana::ManaColor::Red, &Qty::ONE);
        assert!(effect_check_error(&game, &add, &ctx, &snap));

        let monarch = Effect::BecomeMonarch {
            player: PlayerRef::You,
        };
        let snap = EffectSnapshot::take(&game, &monarch, 0, &ctx);
        assert!(effect_check_error(&game, &monarch, &ctx, &snap));
        game.become_monarch(0);
        assert!(!effect_check_error(&game, &monarch, &ctx, &snap));

        let initiative = Effect::TakeInitiative {
            player: PlayerRef::You,
        };
        let snap = EffectSnapshot::take(&game, &initiative, 0, &ctx);
        assert!(effect_check_error(&game, &initiative, &ctx, &snap));
        game.initiative = Some(0);
        assert!(!effect_check_error(&game, &initiative, &ctx, &snap));

        let night = Effect::BecomeDayNight {
            night: true,
            from_other: false,
        };
        let snap = EffectSnapshot::take(&game, &night, 0, &ctx);
        assert!(effect_check_error(&game, &night, &ctx, &snap));
        game.day_night = Some(crate::day_night::DayNight::Night);
        assert!(!effect_check_error(&game, &night, &ctx, &snap));

        let speed = Effect::IncreaseSpeed {
            player: PlayerRef::You,
        };
        let snap = EffectSnapshot::take(&game, &speed, 0, &ctx);
        assert!(effect_check_error(&game, &speed, &ctx, &snap));
        game.players[0].speed = Some(1);
        assert!(!effect_check_error(&game, &speed, &ctx, &snap));

        let mut ctx = ResolutionContext::new(GroupId(100), vec![TargetChoice::Player(PlayerId(1))]);
        ctx.current_targets = ctx.targets.clone();
        let control = Effect::ControlPlayer {
            player: opponent_ref(),
        };
        let snap = EffectSnapshot::take(&game, &control, 0, &ctx);
        assert!(effect_check_error(&game, &control, &ctx, &snap));
        game.pending_player_control = vec![None, Some(0)];
        assert!(!effect_check_error(&game, &control, &ctx, &snap));

        let extra = Effect::TurnStructure {
            change: mtg_ir::effect::TurnChange::ExtraTurn,
        };
        let snap = EffectSnapshot::take(&game, &extra, 0, &ctx);
        assert!(effect_check_error(&game, &extra, &ctx, &snap));
        game.turn_plan.extra_turns.push(0);
        assert!(!effect_check_error(&game, &extra, &ctx, &snap));

        let lose = Effect::GameResult {
            player: opponent_ref(),
            result: mtg_ir::effect::GameResultKind::Lose,
        };
        let snap = EffectSnapshot::take(&game, &lose, 0, &ctx);
        assert!(effect_check_error(&game, &lose, &ctx, &snap));
        game.players[1].lost = true;
        assert!(!effect_check_error(&game, &lose, &ctx, &snap));
    }

    #[test]
    fn test_verify_effect_permanent_state_variants() {
        let mut game = make_test_game();
        let class = game.gen_group_id();
        game.battlefield.insert(
            ObjectState::new_card("test-creature", PlayerId(0)),
            Qty::ONE,
            crate::PilePin::Unpinned,
            class,
        );
        let ctx = ResolutionContext::new(class, Vec::new());

        let level = Effect::SetClassLevel { level: 2 };
        let snap = EffectSnapshot::take(&game, &level, 0, &ctx);
        assert!(effect_check_error(&game, &level, &ctx, &snap));
        let _ = game.modify_battlefield_state(class, &Qty::ONE, |s| s.class_level = 2);
        assert!(!effect_check_error(&game, &level, &ctx, &snap));

        let solved = Effect::BecomeSolved;
        let snap = EffectSnapshot::take(&game, &solved, 0, &ctx);
        assert!(effect_check_error(&game, &solved, &ctx, &snap));
        let _ = game.modify_battlefield_state(class, &Qty::ONE, |s| s.solved = true);
        assert!(!effect_check_error(&game, &solved, &ctx, &snap));

        let target = TargetChoice::Object(class);
        let mut target_ctx = ResolutionContext::new(class, vec![target]);
        target_ctx.current_targets = target_ctx.targets.clone();
        let prepared = Effect::SetPrepared {
            target: Affected::Ref(mtg_ir::obj_ref::ObjRef::Source),
            prepared: false,
        };
        let snap = EffectSnapshot::take(&game, &prepared, 0, &target_ctx);
        assert!(!effect_check_error(&game, &prepared, &target_ctx, &snap));
    }

    #[test]
    fn test_verify_effect_bookkeeping_variants() {
        let mut game = make_test_game();
        let ctx = ResolutionContext::new(GroupId(100), Vec::new());

        let restart = Effect::RestartGame {
            leave_in_exile: None,
            then_battlefield: false,
        };
        let snap = EffectSnapshot::take(&game, &restart, 0, &ctx);
        assert!(effect_check_error(&game, &restart, &ctx, &snap));
        game.pending_restart = Some(crate::restart::PendingRestart {
            controller: 0,
            exempt: Vec::new(),
            then_battlefield: false,
        });
        assert!(!effect_check_error(&game, &restart, &ctx, &snap));

        let change = Effect::ChangeText {
            target: Affected::Ref(mtg_ir::obj_ref::ObjRef::Source),
            kind: mtg_ir::effect::TextWordKind::Color,
            from: Some("red".to_string()),
            to: Some("blue".to_string()),
        };
        let snap = EffectSnapshot::take(&game, &change, 0, &ctx);
        assert!(effect_check_error(&game, &change, &ctx, &snap));
        let (id, timestamp) = (game.gen_effect_id(), game.gen_timestamp());
        game.continuous_effects
            .push(crate::continuous::ContinuousEffectRecord {
                id,
                timestamp,
                source: GroupId(100),
                controller: 0,
                duration: mtg_ir::continuous::EffectDuration::Indefinite,
                modification: mtg_ir::continuous::ContinuousModification::TextChange {
                    from: "red".to_string(),
                    to: "blue".to_string(),
                },
                filter: crate::continuous::EffectFilter::AppliedObjects,
                condition: None,
            });
        assert!(!effect_check_error(&game, &change, &ctx, &snap));

        let roll = Effect::RollDie {
            player: PlayerRef::You,
            dice: vec![6],
            modifier: 0,
            ignore_lowest: false,
            results_table: Vec::new(),
            effects: Vec::new(),
            on_doubles: Vec::new(),
            store_on_source: false,
        };
        let snap = EffectSnapshot::take(&game, &roll, 0, &ctx);
        assert!(effect_check_error(&game, &roll, &ctx, &snap));
        game.log_events.push(LogEvent::DieRoll {
            seat: 0,
            sides: 6,
            natural: 3,
            result: 3,
        });
        assert!(!effect_check_error(&game, &roll, &ctx, &snap));
    }
}
