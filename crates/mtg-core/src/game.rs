use crate::catalog::CardCatalog;
use crate::combat::{AttackDeclaration, BlockDeclaration, CombatDamageEvent, DamageAssignment};
use crate::continuous::{
    AbilitiesInPlay, ComputedCharacteristics, ContinuousEffectRecord, EffectId,
};
use crate::decision::{Decision, DecisionError, DecisionRequest, GameOver};
use crate::events::GameEvent;
use crate::mana_pool::ManaPool;
use crate::object::{Group, GroupId, ObjectKind, ObjectState, PlayerId, TargetChoice};
use crate::qty::Qty;
use crate::replay::{FormatConfig, SeatDeck};
use crate::resolution::ResolutionContext;
use crate::rng::Rng;
use crate::turn::{Phase, Step};
use crate::zone::{LkiStore, ObjectSnapshot, OrderedZone, UnorderedZone, ZoneId};
use mtg_ir::effect::Effect;
use mtg_ir::mana::{ManaColor, ManaCost};
use mtg_ir::mana_production::ChoiceMode;
use mtg_ir::obj_ref::CounterKind;
use mtg_ir::trigger::Condition;
use mtg_ir::{Ability, CardType, KeywordId};
use std::sync::Arc;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GameStage {
    Mulligan,
    Play,
    Over(GameOver),
}

pub(crate) enum DecisionOutcome {
    ClearAnsweredIfUnchanged,
    Handled,
    Ask(DecisionRequest),
    Clear,
}

fn handled(result: Result<(), DecisionError>) -> Result<DecisionOutcome, DecisionError> {
    result.map(|()| DecisionOutcome::Handled)
}

fn clear_answered_if_unchanged(
    result: Result<(), DecisionError>,
) -> Result<DecisionOutcome, DecisionError> {
    result.map(|()| DecisionOutcome::ClearAnsweredIfUnchanged)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ArrivedLands {
    pub card_id: String,
    pub seat: usize,
    pub not_yet_creatures: Qty,
}

#[derive(Clone, Debug)]
pub struct PendingActivation {
    pub source_group_id: GroupId,
    pub ability_index: usize,
    pub qty: Qty,
    pub ability: Ability,
    pub source_snapshot: ObjectSnapshot,
    pub chosen_modes: Vec<usize>,
    pub x_value: Option<Qty>,
    pub granter: Option<crate::granter::Granter>,
    pub copy_link: Option<u64>,
    pub joins_attack: Option<crate::combat::AttackTarget>,
    pub stationed_by: Option<GroupId>,
}

#[derive(Clone, Debug)]
pub struct PaidAction {
    pub decision: Decision,
    pub request: Option<DecisionRequest>,
}

#[derive(Clone, Debug)]
pub struct PendingCast {
    pub seat: usize,
    pub spell_group_id: GroupId,
    pub chosen_targets: Vec<TargetChoice>,
    pub chosen_modes: Vec<usize>,
    pub x_value: Option<Qty>,
    pub from_graveyard: bool,
    pub keyword_cast: Option<crate::card_abilities::KeywordCast>,
    pub optional: Option<Vec<crate::optional_costs::PaidCost>>,
    pub kicker_sticker: Option<crate::stickers::KickerSticker>,
    pub sacrifice_done: bool,
    pub exile_cost: Option<Vec<GroupId>>,
    pub delved: Option<Vec<GroupId>>,
    pub behold: Option<Option<GroupId>>,
    pub keyword_cost: crate::keyword_costs::KeywordCostAnswers,
    pub modes_chosen: bool,
    pub targets_chosen: bool,
    pub alternative_cost: Option<ManaCost>,
    pub cost: ManaCost,
    pub colors_spent: std::collections::BTreeSet<mtg_ir::mana::Color>,
    pub convoke_mark: Option<GroupId>,
    pub phyrexian_paid_with_life: u32,
    pub mana_spent: u64,
    pub offered: Option<GroupId>,
    pub emerged_from: Option<GroupId>,
    pub harmonized: Option<crate::keywords::harmonize::Harmonized>,
    pub gift_to: Option<usize>,
    pub escalated: Vec<mtg_ir::cost::Cost>,
    pub assist: Option<crate::keywords::assist::Assist>,
    pub spliced: Option<Vec<crate::keywords::splice::SplicedCard>>,
    pub activation: Option<PendingActivation>,
    pub action: Option<Box<PaidAction>>,
    pub face_index: Option<usize>,
    pub is_fused: bool,
    pub is_prototyped: bool,
    pub division: Vec<u32>,
    pub face_down: bool,
    pub mutate: bool,
    pub free: bool,
    pub max_mana_value: Option<u32>,
}

impl PendingCast {
    pub fn new(seat: usize, spell_group_id: GroupId) -> Self {
        Self {
            seat,
            spell_group_id,
            chosen_targets: Vec::new(),
            chosen_modes: Vec::new(),
            x_value: None,
            from_graveyard: false,
            keyword_cast: None,
            optional: None,
            kicker_sticker: None,
            sacrifice_done: false,
            exile_cost: None,
            delved: None,
            behold: None,
            keyword_cost: Default::default(),
            modes_chosen: false,
            targets_chosen: false,
            alternative_cost: None,
            cost: ManaCost::default(),
            colors_spent: std::collections::BTreeSet::new(),
            convoke_mark: None,
            phyrexian_paid_with_life: 0,
            mana_spent: 0,
            offered: None,
            emerged_from: None,
            harmonized: None,
            gift_to: None,
            escalated: Vec::new(),
            assist: None,
            spliced: None,
            activation: None,
            action: None,
            face_index: None,
            is_fused: false,
            is_prototyped: false,
            division: Vec::new(),
            face_down: false,
            mutate: false,
            free: false,
            max_mana_value: None,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum LogEvent {
    TurnStart {
        turn_number: u32,
        active_player: usize,
    },
    Draw {
        seat: usize,
        count: usize,
        card_ids: Vec<String>,
    },
    Reveal {
        seat: usize,
        card_id: String,
    },
    PlayLand {
        seat: usize,
        card_id: String,
    },
    CastSpell {
        seat: usize,
        card_id: String,
        face_name: Option<String>,
    },
    ResolveSpell {
        card_id: String,
        face_name: Option<String>,
    },
    Mulligan {
        seat: usize,
        count: u32,
    },
    Keep {
        seat: usize,
    },
    CoinFlip {
        seat: usize,
        result: mtg_ir::CoinSide,
        won: Option<bool>,
    },
    DieRoll {
        seat: usize,
        sides: u32,
        natural: u32,
        result: u32,
    },
    BottomCards {
        seat: usize,
        count: usize,
        card_ids: Vec<String>,
    },
    Discard {
        seat: usize,
        card_ids: Vec<String>,
    },
    CreateTokens {
        seat: usize,
        name: String,
        qty: Qty,
    },
    MoveObjects {
        from_zone: ZoneId,
        to_zone: ZoneId,
        card_name: String,
        qty: Qty,
    },
    SetLife {
        seat: usize,
        life: Qty,
    },
    PlayerLoss {
        seat: usize,
        reason: String,
    },
    Note(String),
}

impl LogEvent {
    pub(crate) fn countered(name: &str) -> Self {
        Self::Note(format!("{name} is countered"))
    }
}

#[derive(Clone)]
pub struct PlayerState {
    pub seat: usize,
    pub life: Qty,
    pub mana_pool: ManaPool,
    pub library: OrderedZone,
    pub library_shuffles: u32,
    pub hand: UnorderedZone,
    pub graveyard: OrderedZone,
    pub lost: bool,
    pub drew_from_empty: bool,
    pub casts_no_more_spells: bool,
    pub citys_blessing: bool,
    pub enduring_story: bool,
    pub declared_keep: bool,
    pub mulligan_count: u32,
    pub mulligan_pending: bool,
    pub bottom_done: bool,
    pub opening_hand_done: bool,
    pub revealed_opening_cards: Vec<GroupId>,
    pub revealed_draw_cards: Vec<GroupId>,
    pub spells_cast_this_turn: usize,
    pub cards_drawn_this_turn: usize,
    /// The dungeon cards the player's deck lists, by card id (rule 309.2a). A card stays on the
    /// list while it is in the command zone: the player can't bring in another one until it is
    /// outside the game again (rule 309.3).
    pub dungeons_outside: Vec<String>,
    pub dungeons_completed: u32,
    pub ring_tempted_count: u32,
    pub tally: crate::player_stats::TurnTally,
    pub speed: Option<u32>,
    pub speed_triggered_turn: Option<u32>,
    pub counters: std::collections::BTreeMap<mtg_ir::obj_ref::CounterKind, Qty>,
    pub won_game: bool,
    pub sideboard: Vec<String>,
    pub sticker_sheet: Vec<mtg_ir::sticker::StickerDef>,
    pub circled: Vec<(String, Vec<mtg_ir::mana::ManaColor>)>,
}

impl PlayerState {
    pub fn new(seat: usize, starting_life: Qty) -> Self {
        Self {
            seat,
            life: starting_life,
            mana_pool: ManaPool::new(),
            library: OrderedZone::new(),
            library_shuffles: 0,
            hand: UnorderedZone::new(),
            graveyard: OrderedZone::new(),
            lost: false,
            drew_from_empty: false,
            casts_no_more_spells: false,
            citys_blessing: false,
            enduring_story: false,
            declared_keep: false,
            mulligan_count: 0,
            mulligan_pending: false,
            bottom_done: false,
            opening_hand_done: false,
            revealed_opening_cards: Vec::new(),
            revealed_draw_cards: Vec::new(),
            spells_cast_this_turn: 0,
            cards_drawn_this_turn: 0,
            dungeons_outside: Vec::new(),
            dungeons_completed: 0,
            ring_tempted_count: 0,
            tally: crate::player_stats::TurnTally::default(),
            speed: None,
            speed_triggered_turn: None,
            counters: std::collections::BTreeMap::new(),
            won_game: false,
            sideboard: Vec::new(),
            sticker_sheet: Vec::new(),
            circled: Vec::new(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct PendingResolution {
    pub spell: GroupId,
    pub card_id: String,
    pub controller: usize,
    pub next: usize,
    pub context: ResolutionContext,
    pub effects: Vec<Effect>,
}

#[derive(Clone, Debug, Default)]
pub struct CharacteristicsCache {
    pub generation: u64,
    pub battlefield_len: usize,
    pub effects_len: usize,
    pub life: Vec<i64>,
    pub active_player: usize,
    /// The hand size of each seat, kept only when a condition on the battlefield read one.
    pub hands: Option<Vec<i64>>,
    pub zone_statics: Vec<GroupId>,
    pub zone_fingerprint: u64,
    /// Whether an ability on the battlefield read the cards of another zone.
    pub zones_read: bool,
    pub entries: std::collections::HashMap<GroupId, Arc<ComputedCharacteristics>>,
}

impl std::ops::Deref for CharacteristicsCache {
    type Target = std::collections::HashMap<GroupId, Arc<ComputedCharacteristics>>;

    fn deref(&self) -> &Self::Target {
        &self.entries
    }
}

pub struct Game {
    pub config: FormatConfig,
    pub decks: Vec<Vec<String>>,
    pub commanders: Vec<Vec<String>>,
    pub attraction_decks: Vec<Vec<ObjectState>>,
    pub companions: Vec<Option<String>>,
    pub sideboards: Vec<Vec<String>>,
    pub stickers: Vec<Vec<String>>,
    pub circles: Vec<Vec<(String, String)>>,
    pub attraction_lights: Vec<Vec<(String, Vec<u32>)>>,
    pub commander_colors: Vec<Vec<Option<mtg_ir::mana::Color>>>,
    pub seed: u64,
    pub rng: Rng,
    pub catalog: Arc<dyn CardCatalog>,
    pub next_group_id: u64,

    pub players: Vec<PlayerState>,
    pub battlefield: UnorderedZone,
    pub phased_out: Vec<crate::phasing::PhasedOut>,
    pub stack: OrderedZone,
    pub exile: UnorderedZone,
    pub command: UnorderedZone,
    pub lki: LkiStore,

    pub starting_player: usize,
    pub active_player: usize,
    pub priority_player: Option<usize>,
    pub turn_number: u32,
    pub phase: Phase,
    pub step: Step,
    pub consecutive_passes: usize,
    pub lands_played_this_turn: usize,
    pub lands_arrived_this_turn: Vec<ArrivedLands>,
    pub has_drawn_this_turn: bool,
    pub has_discarded_in_cleanup: bool,
    pub cleanup_priority: bool,
    pub blocks_limited_to_sectors: bool,

    pub attacks: Vec<AttackDeclaration>,
    pub pending_combat_entries: Vec<crate::combat_entry::PendingCombatEntry>,
    pub attacked_this_turn: Vec<usize>,
    pub combat_progress: crate::combat_timing::CombatProgress,
    /// Defending player each attacking creature attacked this combat, kept even if removed from
    /// combat so effects referring to defending player still find them (rule 802.2a).
    pub combat_defenders_by_attacker: std::collections::HashMap<GroupId, usize>,
    pub players_attacked_this_combat: std::collections::BTreeSet<usize>,
    pub blocks: Vec<BlockDeclaration>,
    pub combat_damage_events: Vec<CombatDamageEvent>,
    /// The changes to life totals since [`Game::clear_life_changes`], for the table to animate.
    pub life_changes: Vec<crate::events::LifeChangeEvent>,
    pub stack_just_resolved: bool,
    pub game_events: Vec<GameEvent>,
    pub turn_events: (u32, Vec<GameEvent>),
    pub controllers_seen: std::collections::HashMap<GroupId, usize>,
    pub exile_hold: Option<GroupId>,
    pub discarding: Option<u32>,
    pub enters_with_counter: Option<mtg_ir::CounterKind>,
    pub enters_transformed: bool,
    pub umbra_armor_choices: Vec<GroupId>,
    pub enlisters: Vec<crate::keywords::enlist::Enlister>,
    pub refused_assists: Vec<(u32, Step, GroupId)>,
    pub text_of_added_tokens: crate::catalog::RulesText,
    pub decks_name_power_up: bool,
    pub next_spell_effects: Vec<(usize, crate::continuous::EffectId)>,
    pub ability_resolutions_this_turn: (u32, std::collections::HashMap<(GroupId, usize), u32>),
    pub declared_attackers_this_step: bool,
    pub declared_blockers_this_step: bool,
    pub blockers_declared_by: Vec<usize>,
    pub first_strike_damage_done: bool,
    pub regular_damage_done: bool,
    pub damage_assignments: Option<Vec<DamageAssignment>>,
    pub damage_divided_by: Vec<usize>,
    pub marks_combat_damage: bool,
    pub pending_resolution: Option<PendingResolution>,
    pub(crate) pending_die_roll: Option<crate::die::PendingDieRoll>,
    pub delayed_triggers: Vec<crate::triggers::DelayedTrigger>,
    pub earthbend_watches: Vec<crate::actions::earthbend::EarthbendWatch>,
    pub granted_triggers: Vec<crate::triggers::GrantedTrigger>,
    pub pending_triggers: Vec<crate::triggers::PendingTrigger>,
    pub pending_trigger: Option<crate::triggers::PendingTrigger>,
    pub continuous_effects: Vec<ContinuousEffectRecord>,
    pub verify_effects: bool,
    pub effect_mismatches: Vec<String>,
    pub turn_plan: crate::turn_extra::TurnPlan,
    pub top_was_revealed: Vec<bool>,
    pub pending_library_order: Option<(usize, Vec<GroupId>)>,
    pub replacement_effects: Vec<crate::replacement::ReplacementEffectRecord>,
    pub next_effect_id: u64,
    pub next_replacement_id: u64,
    pub next_timestamp: u64,
    pub stamping_held: bool,
    pub characteristics_generation: u64,
    pub characteristics_cache: std::cell::RefCell<CharacteristicsCache>,
    pub pending_replacement: Option<crate::replacement::PendingReplacementChoice>,
    pub queued_replacements: Vec<crate::replacement::PendingReplacementChoice>,
    /// The effects of permanents that leave in one event. They still apply to the others that
    /// leave in that event (rule 616.1), although the engine moves the permanents in turn.
    pub(crate) replacements_leaving: Vec<crate::replacement::ReplacementEffectRecord>,
    pub commander_casts: Vec<u32>,
    pub commander_damage: Vec<Vec<Qty>>,
    pub commander_declined: Vec<GroupId>,
    pub commander_color_identity: Vec<Option<Vec<mtg_ir::mana::Color>>>,
    pub outside_game: UnorderedZone,
    pub companion_used: Vec<bool>,
    pub pending_command_zone: Option<crate::commander::PendingCommandZone>,
    pub queued_command_zone: Vec<crate::commander::PendingCommandZone>,
    pub waiting_draws: Vec<crate::keywords::dredge::WaitingDraw>,
    pub pending_reveals: Vec<crate::reveal_draw::PendingReveal>,
    pub pending_enter_copy: Option<crate::replacement::PendingEnterCopy>,
    pub turn_up_choices: Vec<(GroupId, bool)>,
    pub pending_protector: Option<GroupId>,
    pub replacement_exiles: Vec<(GroupId, crate::object::ExileLink)>,
    pub enter_queue: Vec<(GroupId, usize, Option<mtg_ir::CounterKind>)>,
    /// While true, entering permanents wait in `enter_queue`, so that every permanent of an
    /// effect that moves several at once has left its old zone before any choice is asked
    /// (rule 614.13a).
    pub enter_hold: bool,
    pub entering_together: Vec<GroupId>,
    pub shield_sources: Vec<(
        crate::replacement::ReplacementId,
        crate::replacement::ShieldSource,
    )>,
    pub shield_targets: Vec<(crate::replacement::ReplacementId, GroupId)>,
    pub day_night: Option<crate::day_night::DayNight>,
    pub monarch: Option<usize>,
    pub initiative: Option<usize>,
    pub pending_restart: Option<crate::restart::PendingRestart>,
    pub pending_shortcut: Option<crate::loops::PendingShortcut>,
    pub shortcut_barred: bool,
    pub choice_trail: Vec<crate::loops::TrailEntry>,
    pub restart_return: Option<(usize, Vec<GroupId>)>,
    pub pending_modal_trigger: Option<crate::triggers::PendingTrigger>,
    pub pending_read_ahead: Option<crate::read_ahead::PendingReadAhead>,
    pub pending_mutate: Option<GroupId>,
    pub pending_arrangements: Vec<crate::mutate::Arrangement>,
    pub pending_sticker_keepers: Vec<crate::stickers::StickerKeeper>,
    pub last_turn_spells: usize,
    pub pending_sticker: Option<crate::stickers::PendingSticker>,
    pub copy_art: Vec<(EffectId, crate::copy::ArtSource)>,
    pub pending_retarget: Option<GroupId>,
    pub queued_retargets: Vec<(GroupId, usize)>,
    pub target_stage: Option<crate::target_choice::TargetStage>,
    pub pending_retarget_one: bool,
    pub ignored_statics: Vec<(GroupId, usize, usize)>,
    pub blocked_attackers: std::collections::HashSet<GroupId>,

    pub loop_recorder: crate::loops::LoopRecorder,
    pub loop_detector: crate::loops::MandatoryLoopDetector,

    pub stage: GameStage,
    pub decision_log: Vec<Decision>,
    pub pending_request: Option<DecisionRequest>,
    pub pending_cast: Option<PendingCast>,
    pub(crate) cost_prepaid: bool,
    pub(crate) paid_x: Option<Qty>,
    /// The creatures being declared as attackers that the attack taps. They can't be tapped for
    /// the mana that attacking costs (rules 508.1f and 508.1i).
    pub(crate) declaring_attackers: Vec<GroupId>,
    pub cast_checkpoint: Option<Box<Game>>,
    pub(crate) cast_logged_from: usize,
    pub(crate) library_moved_at: Option<usize>,
    pub(crate) color_questions: Vec<crate::triggers::ColorQuestion>,
    pub(crate) combat_effects: crate::combat_damage::CombatEffects,
    pub pending_activation: Option<(Decision, DecisionRequest)>,
    pub activation_sacrifice: Option<Vec<(GroupId, Qty)>>,
    pub activation_crew: Option<Vec<(GroupId, Qty)>>,
    pub activation_keyword_cost: crate::keyword_costs::KeywordCostAnswers,
    pub activation_answers: Vec<Decision>,
    pub player_control: Vec<Option<usize>>,
    pub pending_player_control: Vec<Option<usize>>,
    pub activation_discard: Option<Vec<GroupId>>,
    pub last_created_token: Option<GroupId>,
    pub last_clash_winner: Option<usize>,
    pub upkeeps_begun: u64,
    pub last_votes: Vec<(usize, String)>,
    pub pending_optional: Option<GroupId>,
    pub(crate) legend_moves_left: Vec<(GroupId, Qty)>,
    pub pending_apnap_discard: Option<crate::resolution::PendingApnapDiscard>,
    pub discards_to_place: Vec<crate::discard::CardsToDiscard>,
    pub pending_resolution_cast: Option<(usize, GroupId, bool)>,
    pub pending_after_color: Option<Box<DecisionRequest>>,
    pub color_choice_source: Option<crate::mana_payment::ManaSourceTap>,
    pub color_choice_restriction: Option<mtg_ir::mana_production::ManaRestriction>,
    pub(crate) pending_mana_effects: Option<(
        usize,
        crate::resolution::ResolutionContext,
        Vec<mtg_ir::effect::Effect>,
    )>,
    pub log_events: Vec<LogEvent>,
    pub(crate) eliminations: crate::game_end::EliminationOrder,
    pub activity: Option<Box<std::cell::RefCell<crate::activity::ActivityRecorder>>>,
}

pub use crate::combat::CombatMove;

impl Clone for Game {
    fn clone(&self) -> Self {
        Self {
            config: self.config.clone(),
            decks: self.decks.clone(),
            commanders: self.commanders.clone(),
            attraction_decks: self.attraction_decks.clone(),
            companions: self.companions.clone(),
            sideboards: self.sideboards.clone(),
            stickers: self.stickers.clone(),
            circles: self.circles.clone(),
            attraction_lights: self.attraction_lights.clone(),
            commander_colors: self.commander_colors.clone(),
            seed: self.seed,
            rng: self.rng.clone(),
            catalog: Arc::clone(&self.catalog),
            next_group_id: self.next_group_id,
            players: self.players.clone(),
            battlefield: self.battlefield.clone(),
            phased_out: self.phased_out.clone(),
            stack: self.stack.clone(),
            exile: self.exile.clone(),
            command: self.command.clone(),
            lki: self.lki.clone(),
            starting_player: self.starting_player,
            active_player: self.active_player,
            priority_player: self.priority_player,
            turn_number: self.turn_number,
            phase: self.phase,
            step: self.step,
            consecutive_passes: self.consecutive_passes,
            lands_played_this_turn: self.lands_played_this_turn,
            lands_arrived_this_turn: self.lands_arrived_this_turn.clone(),
            has_drawn_this_turn: self.has_drawn_this_turn,
            has_discarded_in_cleanup: self.has_discarded_in_cleanup,
            cleanup_priority: self.cleanup_priority,
            blocks_limited_to_sectors: self.blocks_limited_to_sectors,
            attacks: self.attacks.clone(),
            pending_combat_entries: self.pending_combat_entries.clone(),
            attacked_this_turn: self.attacked_this_turn.clone(),
            combat_progress: self.combat_progress.clone(),
            combat_defenders_by_attacker: self.combat_defenders_by_attacker.clone(),
            players_attacked_this_combat: self.players_attacked_this_combat.clone(),
            blocks: self.blocks.clone(),
            combat_damage_events: self.combat_damage_events.clone(),
            life_changes: self.life_changes.clone(),
            stack_just_resolved: self.stack_just_resolved,
            game_events: self.game_events.clone(),
            turn_events: self.turn_events.clone(),
            controllers_seen: self.controllers_seen.clone(),
            exile_hold: self.exile_hold,
            discarding: self.discarding,
            enters_with_counter: self.enters_with_counter,
            enters_transformed: self.enters_transformed,
            umbra_armor_choices: self.umbra_armor_choices.clone(),
            enlisters: self.enlisters.clone(),
            refused_assists: self.refused_assists.clone(),
            text_of_added_tokens: self.text_of_added_tokens.clone(),
            decks_name_power_up: self.decks_name_power_up,
            next_spell_effects: self.next_spell_effects.clone(),
            ability_resolutions_this_turn: self.ability_resolutions_this_turn.clone(),
            declared_attackers_this_step: self.declared_attackers_this_step,
            declared_blockers_this_step: self.declared_blockers_this_step,
            blockers_declared_by: self.blockers_declared_by.clone(),
            first_strike_damage_done: self.first_strike_damage_done,
            regular_damage_done: self.regular_damage_done,
            damage_assignments: self.damage_assignments.clone(),
            damage_divided_by: self.damage_divided_by.clone(),
            marks_combat_damage: self.marks_combat_damage,
            pending_resolution: self.pending_resolution.clone(),
            pending_die_roll: self.pending_die_roll.clone(),
            delayed_triggers: self.delayed_triggers.clone(),
            earthbend_watches: self.earthbend_watches.clone(),
            granted_triggers: self.granted_triggers.clone(),
            pending_triggers: self.pending_triggers.clone(),
            pending_trigger: self.pending_trigger.clone(),
            continuous_effects: self.continuous_effects.clone(),
            verify_effects: self.verify_effects,
            effect_mismatches: self.effect_mismatches.clone(),
            turn_plan: self.turn_plan.clone(),
            top_was_revealed: self.top_was_revealed.clone(),
            pending_library_order: self.pending_library_order.clone(),
            replacement_effects: self.replacement_effects.clone(),
            next_effect_id: self.next_effect_id,
            next_replacement_id: self.next_replacement_id,
            next_timestamp: self.next_timestamp,
            stamping_held: self.stamping_held,
            characteristics_generation: self.characteristics_generation,
            characteristics_cache: std::cell::RefCell::new(CharacteristicsCache::default()),
            pending_replacement: self.pending_replacement.clone(),
            queued_replacements: self.queued_replacements.clone(),
            replacements_leaving: self.replacements_leaving.clone(),
            commander_casts: self.commander_casts.clone(),
            commander_damage: self.commander_damage.clone(),
            commander_declined: self.commander_declined.clone(),
            commander_color_identity: self.commander_color_identity.clone(),
            outside_game: self.outside_game.clone(),
            companion_used: self.companion_used.clone(),
            pending_command_zone: self.pending_command_zone.clone(),
            queued_command_zone: self.queued_command_zone.clone(),
            waiting_draws: self.waiting_draws.clone(),
            pending_reveals: self.pending_reveals.clone(),
            pending_enter_copy: self.pending_enter_copy.clone(),
            turn_up_choices: self.turn_up_choices.clone(),
            pending_protector: self.pending_protector,
            replacement_exiles: self.replacement_exiles.clone(),
            enter_queue: self.enter_queue.clone(),
            enter_hold: self.enter_hold,
            entering_together: self.entering_together.clone(),
            shield_sources: self.shield_sources.clone(),
            shield_targets: self.shield_targets.clone(),
            day_night: self.day_night,
            monarch: self.monarch,
            initiative: self.initiative,
            pending_restart: self.pending_restart.clone(),
            pending_shortcut: self.pending_shortcut.clone(),
            shortcut_barred: self.shortcut_barred,
            choice_trail: self.choice_trail.clone(),
            restart_return: self.restart_return.clone(),
            pending_modal_trigger: self.pending_modal_trigger.clone(),
            pending_read_ahead: self.pending_read_ahead.clone(),
            pending_mutate: self.pending_mutate,
            pending_arrangements: self.pending_arrangements.clone(),
            pending_sticker_keepers: self.pending_sticker_keepers.clone(),
            last_turn_spells: self.last_turn_spells,
            pending_sticker: self.pending_sticker.clone(),
            copy_art: self.copy_art.clone(),
            pending_retarget: self.pending_retarget,
            queued_retargets: self.queued_retargets.clone(),
            target_stage: self.target_stage.clone(),
            pending_retarget_one: self.pending_retarget_one,
            ignored_statics: self.ignored_statics.clone(),
            blocked_attackers: self.blocked_attackers.clone(),
            loop_recorder: self.loop_recorder.clone(),
            loop_detector: self.loop_detector.clone(),
            stage: self.stage.clone(),
            decision_log: self.decision_log.clone(),
            pending_request: self.pending_request.clone(),
            pending_cast: self.pending_cast.clone(),
            cost_prepaid: self.cost_prepaid,
            paid_x: self.paid_x.clone(),
            declaring_attackers: self.declaring_attackers.clone(),
            cast_checkpoint: self.cast_checkpoint.clone(),
            cast_logged_from: self.cast_logged_from,
            library_moved_at: self.library_moved_at,
            color_questions: self.color_questions.clone(),
            combat_effects: self.combat_effects.clone(),
            pending_activation: self.pending_activation.clone(),
            activation_sacrifice: self.activation_sacrifice.clone(),
            activation_crew: self.activation_crew.clone(),
            activation_keyword_cost: self.activation_keyword_cost.clone(),
            activation_answers: self.activation_answers.clone(),
            player_control: self.player_control.clone(),
            pending_player_control: self.pending_player_control.clone(),
            activation_discard: self.activation_discard.clone(),
            last_created_token: self.last_created_token,
            last_clash_winner: self.last_clash_winner,
            upkeeps_begun: self.upkeeps_begun,
            last_votes: self.last_votes.clone(),
            pending_optional: self.pending_optional,
            legend_moves_left: self.legend_moves_left.clone(),
            pending_apnap_discard: self.pending_apnap_discard.clone(),
            discards_to_place: self.discards_to_place.clone(),
            pending_resolution_cast: self.pending_resolution_cast,
            pending_after_color: self.pending_after_color.clone(),
            color_choice_source: self.color_choice_source.clone(),
            color_choice_restriction: self.color_choice_restriction.clone(),
            pending_mana_effects: self.pending_mana_effects.clone(),
            log_events: self.log_events.clone(),
            eliminations: self.eliminations.clone(),
            activity: None,
        }
    }
}

impl Game {
    pub fn new(
        mut config: FormatConfig,
        mut seat_decks: Vec<SeatDeck>,
        seed: u64,
        catalog: Arc<dyn CardCatalog>,
    ) -> Result<Self, DecisionError> {
        let player_count = config.player_count;
        if seat_decks.len() != player_count || player_count == 0 {
            return Err(DecisionError::InvalidDecision(
                "Deck count does not match player count".to_string(),
            ));
        }

        if std::mem::take(&mut config.random_seating) {
            let mut seating = Rng::seating_from_game_seed(seed);
            for i in (1..player_count).rev() {
                let j = seating.next_bounded((i + 1) as u64) as usize;
                seat_decks.swap(i, j);
            }
        }
        let mut rng = Rng::seed_from_u64(seed);
        let starting_player = rng.next_bounded(player_count as u64) as usize;
        let mut players = Vec::with_capacity(player_count);
        let mut next_group_id = 1u64;

        let decks_name_power_up = seat_decks
            .iter()
            .flat_map(SeatDeck::all_cards)
            .any(|id| catalog.card_names_keyword(id, KeywordId::PowerUp));

        let mut attraction_decks: Vec<Vec<ObjectState>> = Vec::new();
        for (seat, seat_deck) in seat_decks.iter().enumerate() {
            let deck = &seat_deck.main;
            let mut player = PlayerState::new(seat, config.starting_life.clone());
            (player.dungeons_outside, player.sideboard) = seat_deck
                .sideboard
                .iter()
                .cloned()
                .partition(|id| catalog.peek(id).is_some_and(|d| d.is_dungeon()));

            let mut attractions = Vec::new();
            let mut remaining_lights = seat_deck.attraction_lights.clone();
            let mut counted: Vec<(ObjectState, Qty)> = Vec::new();
            for card_id in deck {
                if catalog.peek(card_id).is_some_and(|d| d.is_attraction()) {
                    let mut state = ObjectState::new_card(card_id.clone(), PlayerId(seat));
                    if let Some(pos) = remaining_lights.iter().position(|(id, _)| id == card_id) {
                        state.attraction_lights = remaining_lights.remove(pos).1;
                    } else if let Some((_, lights)) = seat_deck
                        .attraction_lights
                        .iter()
                        .find(|(id, _)| id == card_id)
                    {
                        state.attraction_lights = lights.clone();
                    }
                    attractions.push(state);
                    continue;
                }
                let state = ObjectState::new_card(card_id.clone(), PlayerId(seat));
                if let Some(entry) = counted.iter_mut().find(|(s, _)| *s == state) {
                    entry.1 += &Qty::ONE;
                } else {
                    counted.push((state, Qty::ONE));
                }
            }

            for (state, qty) in rng.shuffle_multiset(counted) {
                let gid = GroupId(next_group_id);
                next_group_id += 1;
                player.library.push_bottom(Group::new(gid, qty, state));
            }

            if attractions.len() > 1 {
                attractions = rng
                    .shuffle_multiset(
                        attractions
                            .into_iter()
                            .map(|s| (s, Qty::ONE))
                            .collect::<Vec<_>>(),
                    )
                    .into_iter()
                    .map(|(s, _)| s)
                    .collect();
            }
            attraction_decks.push(attractions);
            players.push(player);
        }

        for player in &mut players {
            let count = config.starting_hand_size;
            let drawn = player.library.pop_top(count, || {
                let id = GroupId(next_group_id);
                next_group_id += 1;
                id
            });
            for group in drawn {
                let gid = GroupId(next_group_id);
                next_group_id += 1;
                player
                    .hand
                    .insert(group.state, group.qty, crate::PilePin::Unpinned, gid);
            }
        }

        let mut game = Self {
            config,
            decks: seat_decks.iter().map(|d| d.main.clone()).collect(),
            commanders: seat_decks.iter().map(|d| d.commanders.clone()).collect(),
            attraction_decks: attraction_decks.clone(),
            companions: seat_decks.iter().map(|d| d.companion.clone()).collect(),
            sideboards: seat_decks.iter().map(|d| d.sideboard.clone()).collect(),
            stickers: seat_decks.iter().map(|d| d.stickers.clone()).collect(),
            circles: seat_decks.iter().map(|d| d.circled.clone()).collect(),
            attraction_lights: seat_decks
                .iter()
                .map(|d| d.attraction_lights.clone())
                .collect(),
            commander_colors: seat_decks
                .iter()
                .map(|d| d.commander_colors.clone())
                .collect(),
            seed,
            rng,
            catalog,
            next_group_id,
            players,
            battlefield: UnorderedZone::new(),
            phased_out: Vec::new(),
            stack: OrderedZone::new(),
            exile: UnorderedZone::new(),
            command: UnorderedZone::new(),
            lki: LkiStore::new(),
            starting_player,
            active_player: starting_player,
            priority_player: None,
            turn_number: 0,
            phase: Phase::Beginning,
            step: Step::Untap,
            consecutive_passes: 0,
            lands_played_this_turn: 0,
            lands_arrived_this_turn: Vec::new(),
            has_drawn_this_turn: false,
            has_discarded_in_cleanup: false,
            cleanup_priority: false,
            blocks_limited_to_sectors: false,
            attacks: Vec::new(),
            pending_combat_entries: Vec::new(),
            attacked_this_turn: Vec::new(),
            combat_progress: Default::default(),
            combat_defenders_by_attacker: std::collections::HashMap::new(),
            players_attacked_this_combat: std::collections::BTreeSet::new(),
            blocks: Vec::new(),
            combat_damage_events: Vec::new(),
            life_changes: Vec::new(),
            stack_just_resolved: false,
            game_events: Vec::new(),
            turn_events: (0, Vec::new()),
            controllers_seen: std::collections::HashMap::new(),
            exile_hold: None,
            discarding: None,
            enters_with_counter: None,
            enters_transformed: false,
            umbra_armor_choices: Vec::new(),
            enlisters: Vec::new(),
            refused_assists: Vec::new(),
            text_of_added_tokens: crate::catalog::RulesText::default(),
            decks_name_power_up,
            next_spell_effects: Vec::new(),
            ability_resolutions_this_turn: (0, std::collections::HashMap::new()),
            declared_attackers_this_step: false,
            declared_blockers_this_step: false,
            blockers_declared_by: Vec::new(),
            first_strike_damage_done: false,
            regular_damage_done: false,
            damage_assignments: None,
            damage_divided_by: Vec::new(),
            marks_combat_damage: false,
            pending_resolution: None,
            pending_die_roll: None,
            delayed_triggers: Vec::new(),
            earthbend_watches: Vec::new(),
            granted_triggers: Vec::new(),
            pending_triggers: Vec::new(),
            pending_trigger: None,
            continuous_effects: Vec::new(),
            verify_effects: false,
            effect_mismatches: Vec::new(),
            turn_plan: Default::default(),
            top_was_revealed: Vec::new(),
            pending_library_order: None,
            replacement_effects: Vec::new(),
            next_effect_id: 1,
            next_replacement_id: 1,
            next_timestamp: 1,
            stamping_held: false,
            characteristics_generation: 1,
            characteristics_cache: std::cell::RefCell::new(CharacteristicsCache::default()),
            pending_replacement: None,
            queued_replacements: Vec::new(),
            replacements_leaving: Vec::new(),
            commander_casts: Vec::new(),
            commander_damage: Vec::new(),
            commander_declined: Vec::new(),
            commander_color_identity: vec![None; player_count],
            outside_game: UnorderedZone::new(),
            companion_used: vec![false; player_count],
            pending_command_zone: None,
            queued_command_zone: Vec::new(),
            waiting_draws: Vec::new(),
            pending_reveals: Vec::new(),
            pending_enter_copy: None,
            turn_up_choices: Vec::new(),
            pending_protector: None,
            replacement_exiles: Vec::new(),
            enter_queue: Vec::new(),
            enter_hold: false,
            entering_together: Vec::new(),
            shield_sources: Vec::new(),
            shield_targets: Vec::new(),
            day_night: None,
            monarch: None,
            initiative: None,
            pending_restart: None,
            pending_shortcut: None,
            shortcut_barred: false,
            choice_trail: Vec::new(),
            restart_return: None,
            pending_modal_trigger: None,
            pending_read_ahead: None,
            pending_mutate: None,
            pending_arrangements: Vec::new(),
            pending_sticker_keepers: Vec::new(),
            last_turn_spells: 0,
            pending_sticker: None,
            copy_art: Vec::new(),
            pending_retarget: None,
            queued_retargets: Vec::new(),
            target_stage: None,
            pending_retarget_one: false,
            ignored_statics: Vec::new(),
            blocked_attackers: std::collections::HashSet::new(),
            loop_recorder: crate::loops::LoopRecorder::default(),
            loop_detector: crate::loops::MandatoryLoopDetector::new(),
            stage: GameStage::Mulligan,
            decision_log: Vec::new(),
            pending_request: None,
            pending_cast: None,
            cost_prepaid: false,
            paid_x: None,
            declaring_attackers: Vec::new(),
            cast_checkpoint: None,
            cast_logged_from: 0,
            library_moved_at: None,
            color_questions: Vec::new(),
            combat_effects: Default::default(),
            pending_activation: None,
            activation_sacrifice: None,
            activation_crew: None,
            activation_keyword_cost: Default::default(),
            activation_answers: Vec::new(),
            player_control: Vec::new(),
            pending_player_control: Vec::new(),
            activation_discard: None,
            last_created_token: None,
            last_clash_winner: None,
            upkeeps_begun: 0,
            last_votes: Vec::new(),
            pending_optional: None,
            legend_moves_left: Vec::new(),
            pending_apnap_discard: None,
            discards_to_place: Vec::new(),
            pending_resolution_cast: None,
            pending_after_color: None,
            color_choice_source: None,
            color_choice_restriction: None,
            pending_mana_effects: None,
            log_events: Vec::new(),
            eliminations: crate::game_end::EliminationOrder::new(player_count),
            activity: None,
        };

        game.place_commanders(&seat_decks);
        game.place_companions();
        for (seat, deck) in seat_decks.iter().enumerate() {
            game.players[seat].circled = deck
                .circled
                .iter()
                .map(|(id, letters)| (id.clone(), crate::circled::parse_circled(letters)))
                .collect();
            game.players[seat].sticker_sheet = deck
                .stickers
                .iter()
                .zip(1u32..)
                .filter_map(|(text, id)| mtg_ir::sticker::StickerDef::parse(id, text))
                .collect();
        }

        for seat in 0..player_count {
            let total = game.players[seat]
                .hand
                .total_count()
                .to_usize()
                .unwrap_or(0);
            let card_ids: Vec<String> = game.players[seat]
                .hand
                .groups
                .iter()
                .filter_map(|g| match &g.state.kind {
                    ObjectKind::Card(id) => Some(id.clone()),
                    _ => None,
                })
                .collect();
            game.log_events.push(LogEvent::Draw {
                seat,
                count: total,
                card_ids,
            });
        }

        Ok(game)
    }

    pub fn gen_effect_id(&mut self) -> EffectId {
        let id = EffectId(self.next_effect_id);
        self.next_effect_id += 1;
        id
    }

    pub fn gen_timestamp(&mut self) -> u64 {
        let ts = self.next_timestamp;
        self.next_timestamp += 1;
        ts
    }

    pub(crate) fn as_one_simultaneous_change(&mut self, change: impl FnOnce(&mut Self)) {
        let outer = std::mem::replace(&mut self.stamping_held, true);
        change(self);
        self.stamping_held = outer;
        self.bump_characteristics_generation();
    }

    pub fn bump_characteristics_generation(&mut self) {
        if !self.stamping_held {
            self.stamp_new_permanents();
        }
        self.characteristics_generation = self.characteristics_generation.wrapping_add(1);
        if let Ok(mut cache) = self.characteristics_cache.try_borrow_mut() {
            cache.entries.clear();
        }
    }

    /// Gives each permanent that has no place in the timestamp order yet one (rule 613.7d).
    /// Permanents that arrive at the same time are ordered by the active player first and the
    /// others in turn order (rule 613.7m).
    fn stamp_new_permanents(&mut self) {
        let players = self.players.len().max(1);
        let active = self.active_player;
        let mut fresh: Vec<(usize, usize)> = self
            .battlefield
            .groups
            .iter()
            .enumerate()
            .filter(|(_, g)| g.timestamps.object.is_unstamped())
            .map(|(i, g)| {
                let owner = self.effective_controller(g);
                ((owner + players - active % players) % players, i)
            })
            .collect();
        fresh.sort();
        for (_, index) in fresh {
            let stamp = self.gen_timestamp();
            self.battlefield.groups[index].timestamps.object = crate::object::Stamp(stamp);
        }
        self.stamp_marks();
    }

    pub(crate) fn await_new_timestamp(&mut self, gid: GroupId) {
        if let Some(group) = self.battlefield.find_mut(gid) {
            group.timestamps.await_new();
            self.bump_characteristics_generation();
        }
    }

    fn stamp_marks(&mut self) {
        for index in 0..self.battlefield.groups.len() {
            let group = &self.battlefield.groups[index];
            // A new sticker, or one on an object that has received a newer timestamp, gets one
            // right after it. The stickers keep their order, a new one last.
            let object = group.timestamps.object.0;
            let mut stale: Vec<(u64, usize)> = group
                .state
                .stickers
                .iter()
                .enumerate()
                .filter(|(_, s)| s.stamp.is_unstamped() || s.stamp.0 < object)
                .map(|(i, s)| (s.stamp.0.checked_sub(1).unwrap_or(u64::MAX), i))
                .collect();
            stale.sort_unstable();
            for (_, sticker) in stale {
                let stamp = self.gen_timestamp();
                self.battlefield.groups[index].state.stickers[sticker].stamp =
                    crate::object::Stamp(stamp);
            }

            // A counter put on an object that has some of its kind gives all of them the
            // timestamp of the new one. Removing counters changes no timestamp.
            let group = &self.battlefield.groups[index];
            if group.state.counters.is_empty() && group.timestamps.counters.is_empty() {
                continue;
            }
            let now: Vec<_> = group
                .state
                .counters
                .iter()
                .filter_map(|(kind, count)| match kind {
                    CounterKind::Keyword(kw) if count.is_positive() => Some((*kw, count.clone())),
                    _ => None,
                })
                .collect();
            let mut stamps = Vec::with_capacity(now.len());
            for (kw, count) in now {
                let old = self.battlefield.groups[index]
                    .timestamps
                    .counter(kw)
                    .filter(|old| count <= old.count)
                    .map(|old| old.stamp);
                let stamp = old.unwrap_or_else(|| self.gen_timestamp());
                stamps.push(crate::object::CounterStamp {
                    keyword: kw,
                    count,
                    stamp,
                });
            }
            self.battlefield.groups[index].timestamps.counters = stamps;
        }
    }

    pub fn add_continuous_effect(&mut self, rec: ContinuousEffectRecord) {
        self.continuous_effects.push(rec);
        self.bump_characteristics_generation();
    }

    pub fn gen_replacement_id(&mut self) -> crate::replacement::ReplacementId {
        let id = self.next_replacement_id;
        self.next_replacement_id += 1;
        crate::replacement::ReplacementId::Created(id)
    }

    pub fn add_replacement_effect(&mut self, rec: crate::replacement::ReplacementEffectRecord) {
        self.replacement_effects.push(rec);
    }

    fn cache_is_current(&self, cache: &CharacteristicsCache) -> bool {
        cache.generation == self.characteristics_generation
            && cache.battlefield_len == self.battlefield.groups.len()
            && cache.effects_len == self.continuous_effects.len()
            && cache.active_player == self.active_player
            && self.life_matches(&cache.life)
            && cache
                .hands
                .as_ref()
                .is_none_or(|hands| self.hand_sizes() == *hands)
    }

    fn zone_statics_are_current(&self) -> bool {
        let fingerprint = self.zone_fingerprint();
        let Ok(cache) = self.characteristics_cache.try_borrow() else {
            return false;
        };
        if cache.zone_fingerprint == fingerprint {
            return true;
        }
        let same = !cache.zones_read && cache.zone_statics == self.zone_static_sources();
        drop(cache);
        if same && let Ok(mut cache) = self.characteristics_cache.try_borrow_mut() {
            cache.zone_fingerprint = fingerprint;
        }
        same
    }

    fn zone_fingerprint(&self) -> u64 {
        self.players
            .iter()
            .flat_map(|p| p.hand.groups.iter().chain(p.graveyard.iter_top_to_bottom()))
            .chain(&self.exile.groups)
            .fold(0xcbf2_9ce4_8422_2325, |hash, group| {
                (hash ^ group.id.0).wrapping_mul(0x0100_0000_01b3)
            })
    }

    pub(crate) fn with_characteristics<R>(
        &self,
        group: &Group,
        read: impl FnOnce(&ComputedCharacteristics) -> R,
    ) -> R {
        read(&self.compute_characteristics(group))
    }

    pub fn compute_characteristics(&self, group: &Group) -> Arc<ComputedCharacteristics> {
        if self.battlefield.groups.iter().any(|g| g.id == group.id) {
            if self.zone_statics_are_current()
                && let Ok(cache) = self.characteristics_cache.try_borrow()
                && self.cache_is_current(&cache)
                && let Some(cached) = cache.entries.get(&group.id)
            {
                return Arc::clone(cached);
            }

            let tops: Vec<Option<ComputedCharacteristics>> = self
                .players
                .iter()
                .map(|p| {
                    p.graveyard.top().map(|g| {
                        ComputedCharacteristics::from_base(&g.state, self.catalog.as_ref())
                    })
                })
                .collect();
            let zone_statics = self.zone_static_records();
            let effects: std::borrow::Cow<[ContinuousEffectRecord]> = if zone_statics.is_empty() {
                std::borrow::Cow::Borrowed(&self.continuous_effects)
            } else {
                std::borrow::Cow::Owned([self.continuous_effects.clone(), zone_statics].concat())
            };
            let facts = self.player_facts();
            let all = if self.activity.is_some() {
                let mut layer_act = crate::activity::LayerActivity::default();
                let all = crate::layers::compute_battlefield_characteristics_with_activity(
                    &self.battlefield.groups,
                    &effects,
                    self.catalog.as_ref(),
                    &tops,
                    &facts,
                    Some(&mut layer_act),
                );
                self.record_layer_activity(&layer_act, &all, &facts);
                all
            } else {
                crate::layers::compute_battlefield_characteristics_seeing_graveyard_tops(
                    &self.battlefield.groups,
                    &effects,
                    self.catalog.as_ref(),
                    &tops,
                    &facts,
                )
            };
            let entries: std::collections::HashMap<GroupId, Arc<ComputedCharacteristics>> = all
                .into_iter()
                .map(|(id, computed)| (id, Arc::new(computed)))
                .collect();
            let result = entries.get(&group.id).cloned().unwrap_or_else(|| {
                Arc::new(ComputedCharacteristics::from_base(
                    &group.state,
                    self.catalog.as_ref(),
                ))
            });

            if let Ok(mut cache_mut) = self.characteristics_cache.try_borrow_mut() {
                cache_mut.generation = self.characteristics_generation;
                cache_mut.battlefield_len = self.battlefield.groups.len();
                cache_mut.effects_len = self.continuous_effects.len();
                cache_mut.life = self.life_totals();
                cache_mut.active_player = self.active_player;
                cache_mut.hands = facts.reads.hands.get().then(|| facts.hands.clone());
                cache_mut.zone_statics = self.zone_static_sources();
                cache_mut.zone_fingerprint = self.zone_fingerprint();
                cache_mut.zones_read = facts.reads.zones.get();
                cache_mut.entries = entries;
            }

            result
        } else {
            Arc::new(crate::layers::compute_characteristics(
                group,
                &self.battlefield.groups,
                &self.continuous_effects,
                self.catalog.as_ref(),
                &self.player_facts(),
            ))
        }
    }

    fn life_matches(&self, life: &[i64]) -> bool {
        life.len() == self.players.len()
            && self
                .players
                .iter()
                .zip(life)
                .all(|(p, l)| p.life.to_i64().unwrap_or(0) == *l)
    }

    pub fn player_facts(&self) -> crate::layers::PlayerFacts<'_> {
        crate::layers::PlayerFacts {
            life: self.life_totals(),
            hands: self.hand_sizes(),
            stats: Box::new(|stat, seat| self.plain_player_stat(stat, seat)),
            attacked_this_turn: &self.attacked_this_turn,
            active_player: self.active_player,
            keywords_among: Box::new(|among, seat, source| {
                self.keywords_among(among, seat, source)
            }),
            reads: crate::layers::FactReads::default(),
        }
    }

    fn hand_sizes(&self) -> Vec<i64> {
        self.players
            .iter()
            .map(|p| p.hand.total_count().to_i64().unwrap_or(0))
            .collect()
    }

    pub fn life_totals(&self) -> Vec<i64> {
        self.players
            .iter()
            .map(|p| p.life.to_i64().unwrap_or(0))
            .collect()
    }

    pub fn get_layer_trace(
        &self,
        group_id: GroupId,
    ) -> Option<Vec<crate::continuous::LayerTraceStep>> {
        self.battlefield
            .find(group_id)
            .map(|g| self.compute_characteristics(g).trace.clone())
    }

    pub fn may_have_keyword(&self, kind: KeywordId) -> bool {
        self.catalog.may_have_keyword(kind) || self.text_of_added_tokens.has_keyword(kind)
    }

    pub(crate) fn effect_may_give_cards_abilities(&self) -> bool {
        self.catalog.may_give_cards_abilities() || self.text_of_added_tokens.gives_cards_abilities()
    }

    pub fn effective_controller(&self, group: &Group) -> usize {
        self.with_characteristics(group, |c| c.controller)
    }

    /// The abilities a permanent has now: its printed abilities in order, as a copy effect
    /// sets them, then the abilities effects grant it, and none after it loses all abilities
    /// (rules 613.1a, 613.1f). An activated ability is named by its index in this list.
    pub fn abilities_in_play(&self, group: &Group) -> AbilitiesInPlay {
        AbilitiesInPlay(self.compute_characteristics(group))
    }

    /// The state of a permanent as it is in play, with the player who controls it now: an
    /// effect that changes control changes the controller in play, not the stored one
    /// (rule 613.1b). A snapshot of a permanent and its last known information use this.
    pub fn state_in_play(&self, group: &Group) -> ObjectState {
        let mut state = group.state.clone();
        state.controller = PlayerId(self.effective_controller(group));
        state
    }

    pub fn eval_condition(&self, cond: &Condition, controller: usize) -> bool {
        self.evaluate_condition(cond, controller, &crate::events::TriggerContext::default())
    }

    pub fn effective_power(&self, group: &Group) -> Option<i32> {
        self.compute_characteristics(group).power
    }

    pub fn effective_toughness(&self, group: &Group) -> Option<i32> {
        self.compute_characteristics(group).toughness
    }

    pub fn gen_group_id(&mut self) -> GroupId {
        let id = GroupId(self.next_group_id);
        self.next_group_id += 1;
        id
    }

    /// Whether the untap symbol can be paid: the permanent is tapped, and a creature has been
    /// under its controller's control since their turn began (rules 107.6 and 302.6).
    pub fn can_pay_untap_cost(&self, group: &Group) -> bool {
        if !group.state.tapped {
            return false;
        }
        let chars = self.compute_characteristics(group);
        let is_creature = chars.card_types.contains(&CardType::Creature);
        !(is_creature && group.state.summoning_sick && !chars.keywords.contains(&KeywordId::Haste))
    }

    pub fn can_pay_tap_cost(&self, group: &Group) -> bool {
        if group.state.tapped || self.declaring_attackers.contains(&group.id) {
            return false;
        }
        let chars = self.compute_characteristics(group);
        let is_creature = chars.card_types.contains(&CardType::Creature);
        !(is_creature && group.state.summoning_sick && !chars.keywords.contains(&KeywordId::Haste))
    }

    pub fn keywords_of(&self, state: &ObjectState) -> Vec<KeywordId> {
        if let Some(g) = self.battlefield.groups.iter().find(|g| &g.state == state) {
            return self.compute_characteristics(g).keywords.clone();
        }
        let dummy = Group::new(GroupId(0), Qty::ONE, state.clone());
        self.compute_characteristics(&dummy).keywords.clone()
    }

    pub fn has_keyword(&self, state: &ObjectState, keyword: KeywordId) -> bool {
        self.keywords_of(state).contains(&keyword)
    }

    pub(crate) fn with_card_def<R>(
        &self,
        kind: &ObjectKind,
        read: impl FnOnce(&crate::catalog::CardDef) -> R,
    ) -> Option<R> {
        let card_id = match kind {
            ObjectKind::Card(id) => Some(id),
            ObjectKind::Token(t) => t.room.as_ref(),
            ObjectKind::Ability(ab) => ab.source_card_id.as_ref(),
        };
        let Some(card_id) = card_id else {
            return self.get_card_def(kind).map(|def| read(&def));
        };
        self.catalog.peek(card_id).map(read)
    }

    pub fn get_card_def(&self, kind: &ObjectKind) -> Option<crate::catalog::CardDef> {
        match kind {
            ObjectKind::Card(id) => self.catalog.peek(id).cloned(),
            ObjectKind::Token(t) if t.room.is_some() => t
                .room
                .as_ref()
                .and_then(|id| self.catalog.peek(id))
                .cloned(),
            ObjectKind::Token(t) => {
                let face = mtg_ir::CardFace {
                    name: t.name.clone(),
                    card_types: t.card_types.clone(),
                    supertypes: t.supertypes.clone(),
                    subtypes: t.subtypes.clone(),
                    power: t.power,
                    toughness: t.toughness,
                    keywords: t.keywords.clone(),
                    abilities: t.abilities.clone(),
                    enchant_filter: t.enchant.as_deref().cloned(),
                    ..Default::default()
                };
                Some(crate::catalog::CardDef::from_face(t.name.clone(), face))
            }
            ObjectKind::Ability(ab) => {
                if let Some(ref card_id) = ab.source_card_id {
                    self.catalog.peek(card_id).cloned()
                } else {
                    None
                }
            }
        }
    }

    pub(crate) fn has_card_def(&self, kind: &ObjectKind) -> bool {
        match kind {
            ObjectKind::Card(id) => self.catalog.peek(id).is_some(),
            ObjectKind::Token(t) => t
                .room
                .as_ref()
                .is_none_or(|id| self.catalog.peek(id).is_some()),
            ObjectKind::Ability(ab) => ab
                .source_card_id
                .as_ref()
                .is_some_and(|id| self.catalog.peek(id).is_some()),
        }
    }

    pub fn placements(&self) -> Vec<u8> {
        self.eliminations.placements()
    }

    pub fn advance(&mut self) -> DecisionRequest {
        let req = self.advance_step_loop();
        self.pending_request = Some(req.clone());
        self.eliminations.observe_players(&self.players);
        req
    }

    fn advance_step_loop(&mut self) -> DecisionRequest {
        if let Some(ref req) = self.pending_request {
            return req.clone();
        }
        self.offer_pending_reveal();
        if let Some(ref req) = self.pending_request {
            return req.clone();
        }
        if let Some(question) = self.next_color_question() {
            return question;
        }

        if let GameStage::Over(ref go) = self.stage {
            return DecisionRequest::GameOver(go.clone());
        }

        if self.pending_restart.is_some() {
            self.perform_restart();
        }

        if let Some(req) = self.advance_arrangements() {
            return req;
        }

        if let Some(go) = self.check_state_based_actions() {
            return self.end_game(go);
        }
        if let Some(ref req) = self.pending_request {
            return req.clone();
        }

        if self.stage == GameStage::Mulligan
            && let Some(req) = self.advance_mulligan()
        {
            return req;
        }

        loop {
            if let Some(p) = self.priority_player {
                if self.players[p].lost {
                    self.priority_player = Some(self.next_alive(p));
                    self.consecutive_passes = 0;
                }
            }

            self.note_combat_progress();
            let step_request = match self.step {
                Step::Untap => self.step_untap(),
                Step::Upkeep => self.step_upkeep(),
                Step::Draw => self.step_draw(),
                Step::PreCombatMain | Step::PostCombatMain => self.step_main(),
                Step::BeginningOfCombat => self.step_beginning_of_combat(),
                Step::DeclareAttackers => self.step_declare_attackers(),
                Step::DeclareBlockers => self.step_declare_blockers(),
                Step::FirstStrikeCombatDamage => self.step_first_strike_combat_damage(),
                Step::CombatDamage => self.step_combat_damage(),
                Step::EndOfCombat | Step::EndStep => self.step_end_of_combat_or_end_step(),
                Step::Cleanup => self.step_cleanup(),
            };
            if let Some(req) = step_request {
                return req;
            }
        }
    }

    fn priority_request(&self, seat: usize) -> DecisionRequest {
        let (actions, blocked_abilities) = self.priority_choices(seat);
        let blocked = self.blocked_cards(seat, &actions);
        DecisionRequest::Priority {
            seat,
            actions,
            blocked,
            blocked_abilities,
        }
    }

    /// Offers the player with priority the actions that a change made from outside the rules allows.
    pub fn refresh_priority_request(&mut self) {
        if let Some(DecisionRequest::Priority { seat, .. }) = self.pending_request {
            self.pending_request = Some(self.priority_request(seat));
        }
    }

    /// An ability that is put on the stack can make others trigger, such as one that watches for
    /// targets. Those are on the stack too before a player gets priority (rule 603.3b).
    pub(crate) fn priority_request_or_triggers(&mut self, seat: usize) -> DecisionRequest {
        const MOST_ROUNDS: usize = 64;
        for _ in 0..MOST_ROUNDS {
            self.collect_triggers();
            if let Some(req) = &self.pending_request {
                return req.clone();
            }
            let done = self.pending_triggers.is_empty();
            if let Some(req) = self.process_pending_triggers_apnap() {
                return req;
            }
            if done {
                break;
            }
        }
        self.priority_request(seat)
    }

    pub fn next_alive(&self, seat: usize) -> usize {
        let n = self.players.len();
        (1..=n)
            .map(|step| (seat + step) % n)
            .find(|s| !self.players[*s].lost)
            .unwrap_or(seat)
    }

    pub fn first_priority_player(&self) -> usize {
        if self.players[self.active_player].lost {
            self.next_alive(self.active_player)
        } else {
            self.active_player
        }
    }

    /// The player who cast a spell or activated an ability receives priority again (rule 117.3c).
    /// An action taken while a spell or ability resolves leaves it to the active player, who
    /// receives priority when that resolution is over (rule 117.3b).
    pub(crate) fn give_priority_after_action(&mut self, seat: usize) {
        self.consecutive_passes = 0;
        self.priority_player = Some(if self.pending_resolution.is_some() {
            self.active_player
        } else {
            seat
        });
    }

    pub fn is_over(&self) -> bool {
        matches!(self.stage, GameStage::Over(_))
    }

    pub fn keep_piles_apart(&mut self) {
        self.battlefield.keep_apart = true;
        self.exile.keep_apart = true;
        self.command.keep_apart = true;
        self.outside_game.keep_apart = true;
        self.stack.keep_apart = true;
        for player in &mut self.players {
            player.hand.keep_apart = true;
            player.library.keep_apart = true;
            player.graveyard.keep_apart = true;
        }
    }

    pub fn split_and_pin_one(&mut self, zone: ZoneId, group_id: GroupId) -> Option<GroupId> {
        let new_id = self.gen_group_id();
        let pinned = match zone {
            ZoneId::Battlefield => self.battlefield.split_and_pin_one(group_id, new_id),
            ZoneId::Exile => self.exile.split_and_pin_one(group_id, new_id),
            ZoneId::Command => self.command.split_and_pin_one(group_id, new_id),
            ZoneId::Hand(s) => self
                .players
                .get_mut(s)?
                .hand
                .split_and_pin_one(group_id, new_id),
            _ => None,
        };
        if pinned.is_none() {
            self.next_group_id -= 1;
        }
        if zone == ZoneId::Battlefield
            && let Some(split) = pinned
            && split != group_id
        {
            self.move_combat_members(group_id, CombatMove::To(split), &Qty::ONE);
        }
        pinned
    }

    pub(crate) fn store_decision_outcome(&mut self, outcome: DecisionOutcome) {
        match outcome {
            DecisionOutcome::Ask(req) => self.pending_request = Some(req),
            DecisionOutcome::Clear => self.pending_request = None,
            DecisionOutcome::Handled | DecisionOutcome::ClearAnsweredIfUnchanged => {}
        }
    }

    pub fn submit(&mut self, decision: Decision) -> Result<(), DecisionError> {
        let saved_ids = self.next_group_id;
        let saved_log_len = self.log_events.len();
        let old_req = self.pending_request.clone();
        let keeps_question = matches!(decision, Decision::ActivateAbility { .. })
            && matches!(
                old_req,
                Some(DecisionRequest::PayUnless { .. } | DecisionRequest::PayWard { .. })
            );
        let answers_request = !keeps_question
            && !matches!(
                decision,
                Decision::StartRecording
                    | Decision::StopRecording
                    | Decision::Concede { .. }
                    | Decision::ChooseDungeon { .. }
            );
        match self.apply(decision) {
            Ok(DecisionOutcome::Ask(req)) => {
                self.pending_request = Some(req);
                Ok(())
            }
            Ok(DecisionOutcome::Clear) => {
                self.pending_request = None;
                Ok(())
            }
            Ok(DecisionOutcome::Handled) => Ok(()),
            Ok(DecisionOutcome::ClearAnsweredIfUnchanged) => {
                if answers_request
                    && self.pending_request == old_req
                    && self.pending_enter_copy.is_none()
                    && self.turn_up_choices.is_empty()
                    && self.pending_resolution.as_ref().is_none_or(|r| {
                        !matches!(
                            r.context.pending,
                            Some(crate::resolution::PendingResolutionChoice::Repeat { .. })
                        )
                    })
                {
                    self.pending_request = None;
                }
                Ok(())
            }
            Err(err) => {
                self.next_group_id = saved_ids;
                self.log_events.truncate(saved_log_len);
                Err(err)
            }
        }
    }

    fn apply(&mut self, decision: Decision) -> Result<DecisionOutcome, DecisionError> {
        if self.is_over() {
            return Err(DecisionError::GameAlreadyOver);
        }

        // Only passing priority keeps a chain of automatic steps a mandatory loop (rule 104.4b).
        // Declining to pay for an "unless" effect keeps it a loop too (rule 733.6).
        if !matches!(
            decision,
            Decision::PassPriority | Decision::PayUnless { pay: false }
        ) {
            self.loop_detector.reset();
        }
        let trail = self.trail_entry_for(&decision);
        self.check_shortcut_rules(&decision, trail.as_ref())?;
        if !matches!(
            decision,
            Decision::RepeatRecorded { .. }
                | Decision::StartRecording
                | Decision::StopRecording
                | Decision::AcceptShortcut
                | Decision::ShortenShortcut { .. }
                | Decision::Concede { .. }
        ) {
            self.shortcut_barred = false;
        }
        let conceded = match &decision {
            Decision::Concede { seat } => Some(*seat),
            _ => None,
        };
        let result = self.apply_decision(decision);
        if result.is_ok()
            && let Some(seat) = conceded
        {
            self.shortcut_after_concede(seat);
        }
        if result.is_ok()
            && let Some(entry) = trail
        {
            self.push_trail(entry);
        }
        result
    }

    pub(crate) fn apply_decision(
        &mut self,
        decision: Decision,
    ) -> Result<DecisionOutcome, DecisionError> {
        match decision {
            Decision::Concede { seat } => clear_answered_if_unchanged(self.apply_concede(seat)),
            Decision::StartRecording => clear_answered_if_unchanged(self.start_recording()),
            Decision::StopRecording => clear_answered_if_unchanged(self.stop_recording()),
            Decision::RepeatRecorded { times } => {
                clear_answered_if_unchanged(self.repeat_recorded(times))
            }
            Decision::AcceptShortcut => clear_answered_if_unchanged(self.answer_shortcut(None)),
            Decision::ShortenShortcut { times } => {
                clear_answered_if_unchanged(self.answer_shortcut(Some(times)))
            }
            Decision::Keep => clear_answered_if_unchanged(self.apply_keep()),
            Decision::Mulligan => clear_answered_if_unchanged(self.apply_mulligan()),
            Decision::LondonMulliganBottom { card_ids } => {
                clear_answered_if_unchanged(self.apply_london_mulligan_bottom(card_ids))
            }
            Decision::CancelCast if self.may_harmonize_alone() => self.apply_harmonize(None),
            Decision::CancelCast => self.apply_cancel_cast(),
            Decision::PassPriority => clear_answered_if_unchanged(self.apply_pass_priority()),
            Decision::PlayLand { group_id } => {
                clear_answered_if_unchanged(self.apply_play_land(group_id))
            }
            Decision::CastSpell { group_id } => self.apply_cast_spell(group_id),
            Decision::ChooseTargets { targets } => self.apply_choose_targets(targets),
            Decision::PayMana { auto } => self.apply_pay_mana(auto),
            Decision::ConvokeWith { group_id } => self.apply_convoke_with(group_id),
            Decision::PaySymbolWithLife { color } => self.apply_pay_symbol_with_life(color),
            Decision::ChooseColorChoice { choices } => self.apply_choose_color_choice(choices),
            Decision::ActivateAbility {
                group_id,
                ability_index,
                qty,
                color_choices,
            } => self.apply_activate_ability(group_id, ability_index, qty, color_choices),
            Decision::DeclareAttackers { attacks, bands } => {
                clear_answered_if_unchanged(self.apply_declare_attackers(attacks, bands))
            }
            Decision::DeclareBlockers { blocks } => {
                clear_answered_if_unchanged(self.apply_declare_blockers(blocks))
            }
            Decision::AssignCombatDamage { assignments } => {
                clear_answered_if_unchanged(self.apply_assign_combat_damage(assignments))
            }
            decision if self.answers_keyword_cost(&decision) => {
                self.apply_keyword_cost_answer(decision)
            }
            Decision::Discard { card_ids } => {
                if self.pending_apnap_discard.is_some() {
                    clear_answered_if_unchanged(self.apply_resolution_discard(card_ids))
                } else {
                    clear_answered_if_unchanged(self.apply_discard(card_ids))
                }
            }
            Decision::CreateTokens {
                seat,
                definition,
                qty,
            } => clear_answered_if_unchanged(self.apply_create_tokens(seat, definition, qty)),
            Decision::MoveObjects {
                from_zone,
                to_zone,
                group_id,
                qty,
            } => clear_answered_if_unchanged(
                self.apply_move_objects(from_zone, to_zone, group_id, qty),
            ),
            Decision::SetLife { seat, life } => {
                clear_answered_if_unchanged(self.apply_set_life(seat, life))
            }
            Decision::OrderTriggers { order } => {
                clear_answered_if_unchanged(self.apply_order_triggers(order))
            }
            Decision::ChooseReplacement { option_index } => {
                clear_answered_if_unchanged(self.apply_choose_replacement(option_index))
            }
            Decision::PayWard { pay } => clear_answered_if_unchanged(self.apply_pay_ward(pay)),
            Decision::PayUnless { pay } => clear_answered_if_unchanged(self.apply_pay_unless(pay)),
            Decision::TakeCompanion { group_id } => {
                clear_answered_if_unchanged(self.apply_take_companion(group_id))
            }
            Decision::Special { group_id, special } => {
                clear_answered_if_unchanged(self.apply_special_action(group_id, special))
            }
            Decision::ChooseDoor { door } => {
                clear_answered_if_unchanged(self.apply_choose_door(door))
            }
            Decision::ChooseCommandZone { move_it } => {
                clear_answered_if_unchanged(self.apply_choose_command_zone(move_it))
            }
            Decision::ChooseLegend { keep } => {
                clear_answered_if_unchanged(self.apply_choose_legend(keep))
            }
            Decision::ChooseAttachment { target } => {
                clear_answered_if_unchanged(self.apply_choose_attachment(target))
            }
            Decision::ChooseAttackTarget { target } => {
                clear_answered_if_unchanged(self.apply_choose_attack_target(target))
            }
            Decision::OrderLibraryCards { order } => {
                clear_answered_if_unchanged(self.apply_order_library_cards(order))
            }
            Decision::ArrangeLibraryTop { top, other } => {
                handled(self.apply_arrange_library_top(top, other))
            }
            Decision::ChooseLibraryCards { chosen } => {
                handled(self.apply_choose_library_cards(chosen))
            }
            Decision::ChooseBehold { choice } => self.apply_choose_behold(choice),
            Decision::ChooseHandCards { choices } => self.apply_choose_hand_cards(choices),
            Decision::ChooseProliferate {
                permanents,
                players,
            } => handled(self.apply_choose_proliferate(permanents, players)),
            Decision::ChoosePermanent { choice } if self.is_choosing_a_sacrifice_to_cast() => {
                self.apply_offering(choice)
            }
            Decision::ChoosePermanent { choice } if self.is_choosing_what_harmonizes() => {
                self.apply_harmonize(Some(choice))
            }
            Decision::ChoosePermanent { choice } => handled(self.apply_choose_permanent(choice)),
            Decision::ChooseExert { chosen } => handled(self.apply_choose_exert(chosen)),
            Decision::ChoosePlayer { choice }
                if matches!(
                    self.pending_request,
                    Some(DecisionRequest::ChoosePlayer { assists: true, .. })
                ) =>
            {
                self.choose_assistant(choice)
            }
            Decision::ChoosePlayer { choice }
                if matches!(
                    self.pending_request,
                    Some(DecisionRequest::ChoosePlayer { gift: Some(_), .. })
                ) =>
            {
                self.promise_gift_to(choice)
            }
            Decision::ChoosePlayer { choice } => handled(self.apply_choose_player(choice)),
            Decision::ChooseVote { choice } => handled(self.apply_choose_vote(choice)),
            Decision::ChooseEffectOption { choice } => self.apply_choose_effect_option(choice),
            Decision::ChooseTimeTravel { choices } => self.apply_choose_time_travel(choices),
            Decision::ChooseOptionalCosts { times } => self.apply_choose_optional_costs(times),
            Decision::ChooseWaterbend { .. } => Err(DecisionError::InvalidDecision(
                "Not expecting ChooseWaterbend".into(),
            )),
            Decision::ChooseDungeon { card_id } => {
                clear_answered_if_unchanged(self.apply_choose_dungeon(card_id))
            }
            Decision::ChooseRoom { room } => {
                clear_answered_if_unchanged(self.apply_choose_room(room))
            }
            Decision::ChooseCopy { choice } => {
                clear_answered_if_unchanged(self.apply_choose_copy(choice))
            }
            Decision::ChooseDamageSource { source } => {
                clear_answered_if_unchanged(self.apply_choose_damage_source(source))
            }
            Decision::ChooseNamed { choice, name } => {
                clear_answered_if_unchanged(self.apply_choose_named(choice, name))
            }
            Decision::ChooseGraveyardCards { choices } => {
                if self.is_asked_to_dredge() {
                    self.apply_dredge(choices)
                        .map(|()| DecisionOutcome::Handled)
                } else if self.pending_enter_copy.is_none() && self.pending_cast.is_some() {
                    self.apply_exile_cost(choices)
                } else {
                    clear_answered_if_unchanged(self.apply_choose_graveyard_cards(choices))
                }
            }
            Decision::ChooseModes { modes } => self.apply_choose_modes(modes),
            Decision::SeparatePiles { first_pile } => {
                clear_answered_if_unchanged(self.apply_separate_piles(first_pile))
            }
            Decision::ChoosePile { pile } => {
                clear_answered_if_unchanged(self.apply_choose_pile(pile))
            }
            Decision::ChooseSector { sectors } => {
                clear_answered_if_unchanged(self.apply_choose_sector(sectors))
            }
            Decision::ChooseParty { creatures } => {
                clear_answered_if_unchanged(self.apply_choose_party(creatures))
            }
            Decision::ChooseX { x_value } => self.apply_choose_x(x_value),
            Decision::ChooseDivision { parts } => self.apply_choose_division(parts),
            Decision::ChooseSacrifice { choices } => self.apply_choose_sacrifice(choices),
            Decision::ChooseCrew { choices } => self.apply_choose_crew(choices),
            Decision::ChooseOptional { accept } => self.apply_choose_optional(accept),
            Decision::ChooseFace { choice_index } => self.apply_choose_face(choice_index),
            Decision::CallCoinFlip { side } => {
                clear_answered_if_unchanged(self.apply_call_coin_flip(side))
            }
            Decision::ModifyDieRoll {
                option_index,
                die_index,
            } => clear_answered_if_unchanged(self.apply_modify_die_roll(option_index, die_index)),
            Decision::IgnoreDieRoll { die_index } => {
                clear_answered_if_unchanged(self.apply_ignore_die_roll(die_index))
            }
            Decision::ChooseStoredDieRolls { indices } => {
                clear_answered_if_unchanged(self.apply_choose_stored_die_rolls(indices))
            }
            Decision::RevealDrawnCard { reveal } => {
                clear_answered_if_unchanged(self.apply_reveal_drawn_card(reveal))
            }
            Decision::ChooseSticker { sticker } => {
                clear_answered_if_unchanged(self.apply_choose_sticker(sticker))
            }
            Decision::ChooseStickerTarget { target } => {
                clear_answered_if_unchanged(self.apply_choose_sticker_target(target))
            }
            Decision::ChooseStickerPosition { position } => {
                clear_answered_if_unchanged(self.apply_choose_sticker_position(position))
            }
            Decision::ChooseOutsideGameCard { choice_index } => {
                clear_answered_if_unchanged(self.apply_choose_outside_game_card(choice_index))
            }
            Decision::MulliganExileAndDraw { card_id } => {
                clear_answered_if_unchanged(self.apply_mulligan_exile_and_draw(card_id))
            }
            Decision::OpeningHandAction { card_id } => {
                clear_answered_if_unchanged(self.apply_opening_hand_action(card_id))
            }
        }
    }

    pub fn modify_battlefield_state<F>(
        &mut self,
        gid: GroupId,
        qty: &Qty,
        mutate: F,
    ) -> Option<GroupId>
    where
        F: FnOnce(&mut ObjectState),
    {
        let spare_id = self.gen_group_id();
        let new_gid = self.battlefield.modify_state(gid, qty, mutate, spare_id)?;
        if new_gid != gid {
            self.move_combat_members(gid, CombatMove::To(new_gid), qty);
        }
        self.bump_characteristics_generation();
        Some(new_gid)
    }
}

pub(crate) fn validate_color_choices(
    choices: &[(ManaColor, Qty)],
    options: &[ManaColor],
    amount: &Qty,
    mode: ChoiceMode,
) -> Result<(), DecisionError> {
    let mut sum = Qty::ZERO;
    let mut used = 0;
    for (color, q) in choices {
        if !options.contains(color) {
            return Err(DecisionError::InvalidDecision(
                "Option not available".to_string(),
            ));
        }
        if q.is_positive() {
            used += 1;
        }
        sum += q;
    }
    if &sum != amount {
        return Err(DecisionError::InvalidDecision(
            "Count does not match amount".to_string(),
        ));
    }
    if mode == ChoiceMode::Same && used > 1 {
        return Err(DecisionError::InvalidDecision(
            "All mana must be the same color".to_string(),
        ));
    }
    Ok(())
}
