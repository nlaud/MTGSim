#![allow(clippy::collapsible_if, clippy::large_enum_variant)]

mod ability_piles;
pub mod ability_text;
pub mod actions;
pub mod activation;
mod activation_conditions;
pub mod activity;
pub mod attachments;
pub mod attractions;
pub mod aura_attach;
pub mod card_abilities;
pub mod cast_permissions;
pub mod casting;
pub mod casting_division;
pub mod catalog;
pub mod circled;
mod class;
pub mod coin;
pub mod combat;
pub mod combat_damage;
pub mod combat_decisions;
pub mod combat_entry;
pub mod combat_requirements;
pub mod combat_timing;
pub mod commander;
pub mod continuous;
mod control;
pub mod copy;
pub mod counter_restrictions;
pub mod day_night;
pub mod decision;
pub mod determinize;
pub mod die;
pub mod direct;
mod discard;
pub mod draw;
pub mod dungeon;
pub mod emblem;
pub mod events;
mod exiled_cards;
pub mod facedown;
pub mod game;
pub mod game_end;
pub mod granter;
pub mod hand_cards;
pub mod initiative;
pub mod invariants;
pub mod ir_facts;
pub mod keyword_costs;
pub mod keywords;
pub mod land;
pub mod layers;
mod library_actions;
mod library_order;
mod library_put;
pub mod linked;
mod linked_exile;
pub mod mana_by_hand;
pub mod mana_could_produce;
pub mod mana_payment;
pub mod mana_pool;
pub mod mana_restriction;
mod meld;
pub mod modal;
pub mod monarch;
pub mod mulligan;
pub mod multiface;
pub mod mutate;
pub mod object;
pub mod optional_costs;
pub mod outside_game;
pub mod party;
pub mod phasing;
pub mod pile_check;
mod piles;
mod play_permission;
pub mod player_abilities;
pub mod player_counters;
pub mod player_stats;
mod prepared;
pub mod priority;
mod protector;
pub mod protocol;
pub mod queued_choices;
mod read_ahead;
pub mod restart;
pub mod sectors;
pub mod special_actions;
pub mod speed;
mod spell_gains;
pub mod stickers;
mod turn_extra;
pub mod qty {
    pub use mtg_ir::Qty;
}
mod alternative_casts;
pub mod batch;
pub mod loops;
pub mod references;
pub mod replacement;
pub mod replay;
pub mod resolution;
pub mod reveal_draw;
pub mod revealed_view;
pub mod rng;
pub mod room;
pub mod sba;
pub mod support;
mod tap_costs;
pub mod target_choice;
pub mod targeting;
pub mod trigger_extra;
pub mod triggers;
pub mod turn;
pub mod turn_steps;
pub mod view;
pub mod zone;
pub mod zone_abilities;
pub mod zone_activation;
mod zone_continuity;

pub use activity::{
    AbilityCounts, AbilityKey, ActivityRecorder, ActivityReport, ActivityReportEntry,
    ActivitySummary, RecordedAbilityKind, format_activity_summary,
};
pub use catalog::{CardCatalog, CardDef, CardType, SimpleCatalog, TokenDef};
pub use combat::{
    AttackDeclaration, AttackTarget, BlockDeclaration, CombatDamageEvent, CombatDamageTarget,
};
pub use commander::CommanderView;
pub use continuous::{
    ComputedAbility, ComputedCharacteristics, ContinuousEffectRecord, EffectFilter, EffectId,
    LayerTraceStep,
};
pub use decision::{
    AbilityBlock, BlockAssignment, BlockedAbility, BlockedCard, CastBlock, Decision, DecisionError,
    DecisionRequest, GameOver, PriorityAction,
};
pub use events::{GameEvent, GameEventKind, TriggerCollector, TriggerGroup};
pub use game::{Game, GameStage, PlayerState};
pub use game_end::calculate_placements;
pub use invariants::{
    InvariantError, InvariantsChecker, PermanentSnapshot, check_decision_request_has_legal_answer,
    check_game_invariants, generate_legal_decision,
};
pub use mana_pool::ManaPool;
pub use mtg_ir::Qty;
pub use object::{CommanderId, Group, GroupId, ObjectKind, ObjectState, PlayerId, TargetChoice};
pub use optional_costs::{OptionalCost, PaidCost};
pub use replacement::{PendingEvent, ReplacementEffectRecord};
pub use replay::{CommanderRules, FormatConfig, FreeMulligan, ReplayFile, SeatDeck, replay};
pub use resolution::{
    CastCopyState, PendingResolutionChoice, ResolutionContext, StepResult, StepResultItem,
};
pub use rng::Rng;
pub use support::{Unsupported, engine_supports};
pub use triggers::{DelayedTrigger, GrantedTrigger, PendingTrigger};
pub use turn::{Phase, Step};
pub use view::{
    FullView, GroupView, LogViewer, ObjectViewState, PlayerFullView, PlayerSeatView, SeatView,
};
pub use zone::{
    LkiStore, ObjectSnapshot, OrderedZone, PilePin, TableSlot, UnorderedZone, ZoneId, ZoneKind,
};

pub const ENGINE_VERSION: &str = env!("CARGO_PKG_VERSION");

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn engine_version_not_empty() {
        assert!(!ENGINE_VERSION.is_empty());
    }
}
