use crate::catalog::CardCatalog;
use crate::combat::{AttackDeclaration, BlockDeclaration, CombatDamageEvent, DamageAssignment};
use crate::continuous::{ComputedCharacteristics, ContinuousEffectRecord, EffectId};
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

/// Details of an activated ability while awaiting targets or payment.
#[derive(Clone, Debug)]
pub struct PendingActivation {
    pub source_group_id: GroupId,
    pub ability_index: usize,
    pub qty: Qty,
    pub ability: Ability,
    pub source_snapshot: ObjectSnapshot,
    pub chosen_modes: Vec<usize>,
    pub x_value: Option<Qty>,
    /// The object that granted this ability, when the ability names it (rule 201.5a).
    pub granter: Option<crate::granter::Granter>,
    /// The copy effect that created this ability, if it came from a copy (rule 707.7).
    pub copy_link: Option<u64>,
}

/// An action that goes on once its cost is paid, such as turning a permanent face up, with the
/// request that it answers.
#[derive(Clone, Debug)]
pub struct PaidAction {
    pub decision: Decision,
    pub request: Option<DecisionRequest>,
}

/// Pending spell cast or ability activation while awaiting targets or payment.
#[derive(Clone, Debug)]
pub struct PendingCast {
    pub seat: usize,
    pub spell_group_id: GroupId,
    pub chosen_targets: Vec<TargetChoice>,
    pub chosen_modes: Vec<usize>,
    pub x_value: Option<Qty>,
    pub is_flashback: bool,
    pub kicker_paid: bool,
    pub sacrifice_done: bool,
    /// The graveyard cards chosen to be exiled as a cost, once the player has answered
    /// (rule 607.2q).
    pub exile_cost: Option<Vec<GroupId>>,
    /// Whether the modes of a modal spell or ability have been chosen (rule 601.2b).
    pub modes_chosen: bool,
    /// Whether the player has answered the request for targets (a spell with "up to" targets
    /// may take fewer targets than it has slots, rule 115.6).
    pub targets_chosen: bool,
    pub alternative_cost: Option<ManaCost>,
    /// The mana cost to pay, known once targets are chosen.
    pub cost: ManaCost,
    pub activation: Option<PendingActivation>,
    /// The action that the player pays for, when it is neither a spell nor an ability.
    pub action: Option<Box<PaidAction>>,
    pub face_index: Option<usize>,
    pub is_fused: bool,
    pub is_prototyped: bool,
    /// How the divided amount of the spell is split among its targets (rule 601.2d).
    pub division: Vec<u32>,
    /// The spell is cast face down (rule 708.4).
    pub face_down: bool,
    /// The spell is cast with mutate and targets a creature to merge with (rule 702.140a).
    pub mutate: bool,
}

impl PendingCast {
    /// A cast, or an activation, of `seat` for which nothing is chosen yet.
    pub fn new(seat: usize, spell_group_id: GroupId) -> Self {
        Self {
            seat,
            spell_group_id,
            chosen_targets: Vec::new(),
            chosen_modes: Vec::new(),
            x_value: None,
            is_flashback: false,
            kicker_paid: false,
            sacrifice_done: false,
            exile_cost: None,
            modes_chosen: false,
            targets_chosen: false,
            alternative_cost: None,
            cost: ManaCost::default(),
            activation: None,
            action: None,
            face_index: None,
            is_fused: false,
            is_prototyped: false,
            division: Vec::new(),
            face_down: false,
            mutate: false,
        }
    }
}

/// Events recorded in the game event log.
#[derive(Clone, Debug)]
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
    /// A player revealed a card as they drew it (rule 121.9).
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
        /// The name of the adventure half that was cast, when it was not the whole card.
        face_name: Option<String>,
    },
    ResolveSpell {
        card_id: String,
        /// The name of the adventure half that resolves, when it was not the whole card.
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
    /// A public line of the log, such as an attack, a block, damage, an activation or a trigger.
    Note(String),
}

/// State of an individual seat / player in the game.
#[derive(Clone)]
pub struct PlayerState {
    pub seat: usize,
    pub life: Qty,
    pub mana_pool: ManaPool,
    pub library: OrderedZone,
    pub hand: UnorderedZone,
    pub graveyard: OrderedZone,
    pub lost: bool,
    pub drew_from_empty: bool,
    pub declared_keep: bool,
    pub mulligan_count: u32,
    pub mulligan_pending: bool,
    pub bottom_done: bool,
    /// Whether this seat has finished taking opening-hand actions after mulligans (rule 103.6).
    pub opening_hand_done: bool,
    /// Cards in this seat's opening hand revealed under rule 103.6b until the first turn begins.
    pub revealed_opening_cards: Vec<GroupId>,
    /// Cards of this seat's hand revealed as they were drawn, until the turn ends (rule 121.9).
    pub revealed_draw_cards: Vec<GroupId>,
    pub spells_cast_this_turn: usize,
    pub cards_drawn_this_turn: usize,
    /// The dungeon cards the player's deck lists, by card id (rule 309.2a). A card stays on the
    /// list while it is in the command zone: the player can't bring in another one until it is
    /// outside the game again (rule 309.3).
    pub dungeons_outside: Vec<String>,
    /// How many dungeons the player has completed (rule 309.7).
    pub dungeons_completed: u32,
    /// What the player did this turn that the player stats count (rule 700).
    pub tally: crate::player_stats::TurnTally,
    /// The player's speed; none until a rule sets it (rule 702.179b).
    pub speed: Option<u32>,
    /// The turn in which the inherent ability of the player's speed last triggered; it
    /// triggers only once each turn (rule 702.179d).
    pub speed_triggered_turn: Option<u32>,
    /// Counters the player has, such as poison, energy and rad counters (rule 122.1).
    pub counters: std::collections::BTreeMap<mtg_ir::obj_ref::CounterKind, Qty>,
    /// An effect said that this player wins the game, and the state-based actions have not
    /// settled it yet (rule 104.3f).
    pub won_game: bool,
    /// The cards this player started the game with in their sideboard (rule 108.3b).
    pub sideboard: Vec<String>,
    /// The stickers this player has access to (rule 123.2c).
    pub sticker_sheet: Vec<mtg_ir::sticker::StickerDef>,
    /// The colors the player circled for a card, by card (rule 207.5).
    pub circled: Vec<(String, Vec<mtg_ir::mana::ManaColor>)>,
}

impl PlayerState {
    pub fn new(seat: usize, starting_life: Qty) -> Self {
        Self {
            seat,
            life: starting_life,
            mana_pool: ManaPool::new(),
            library: OrderedZone::new(),
            hand: UnorderedZone::new(),
            graveyard: OrderedZone::new(),
            lost: false,
            drew_from_empty: false,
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

/// An instant or sorcery that stopped resolving for a choice, with the effects it has left.
/// It stays on the stack until it finishes (rule 608.2).
#[derive(Clone, Debug)]
pub struct PendingResolution {
    pub spell: GroupId,
    pub card_id: String,
    pub controller: usize,
    /// The effect to carry out next.
    pub next: usize,
    pub context: ResolutionContext,
    pub effects: Vec<Effect>,
}

#[derive(Clone, Debug, Default)]
pub struct CharacteristicsCache {
    pub generation: u64,
    pub battlefield_len: usize,
    pub effects_len: usize,
    /// The life totals the entries were computed with, as a life total can switch a static
    /// ability on or off.
    pub life: Vec<i64>,
    pub entries: std::collections::HashMap<GroupId, ComputedCharacteristics>,
}

impl std::ops::Deref for CharacteristicsCache {
    type Target = std::collections::HashMap<GroupId, ComputedCharacteristics>;

    fn deref(&self) -> &Self::Target {
        &self.entries
    }
}

/// Main game engine struct for rules, state, decisions and views.
pub struct Game {
    pub config: FormatConfig,
    pub decks: Vec<Vec<String>>,
    /// The commanders each seat started with (rule 903.6).
    pub commanders: Vec<Vec<String>>,
    /// The Attraction deck of each seat, top card first. It waits in the command zone and is
    /// not part of the library (rule 718.2).
    pub attraction_decks: Vec<Vec<ObjectState>>,
    /// The companion each seat has outside the game (rule 702.139a).
    pub companions: Vec<Option<String>>,
    /// The sideboard each seat started the game with (rule 108.3b).
    pub sideboards: Vec<Vec<String>>,
    /// The stickers each seat started the game with (rule 123.2c).
    pub stickers: Vec<Vec<String>>,
    /// The colors each seat circled, by card, as letters (rule 207.5).
    pub circles: Vec<Vec<(String, String)>>,
    /// The color each seat chose for each of its commanders before the game (rule 903.4b).
    pub commander_colors: Vec<Vec<Option<mtg_ir::mana::Color>>>,
    pub seed: u64,
    pub rng: Rng,
    pub catalog: Arc<dyn CardCatalog>,
    pub next_group_id: u64,

    pub players: Vec<PlayerState>,
    pub battlefield: UnorderedZone,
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
    /// The lands each seat played this turn, by card. They have not been under their controller's
    /// control since the turn began (rule 302.6), but a land is no creature, so it stays in its
    /// pile of identical lands until an effect makes it one: then these members split off
    /// summoning sick.
    pub lands_arrived_this_turn: Vec<(String, usize, Qty)>,
    pub has_drawn_this_turn: bool,
    pub has_discarded_in_cleanup: bool,
    /// Players hold priority in this cleanup step (rule 514.3a).
    pub cleanup_priority: bool,

    pub attacks: Vec<AttackDeclaration>,
    /// Creatures put onto the battlefield attacking, and attackers that reselect, waiting for
    /// their controller to choose what they attack (rules 508.4 and 508.7).
    pub pending_combat_entries: Vec<crate::combat_entry::PendingCombatEntry>,
    /// The seats that declared attackers this turn (rule 508.6).
    pub attacked_this_turn: Vec<usize>,
    /// Which combat steps have begun this turn (rule 506.8).
    pub combat_progress: crate::combat_timing::CombatProgress,
    /// Defending player each attacking creature attacked this combat, kept even if removed from
    /// combat so effects referring to defending player still find them (rule 802.2a).
    pub combat_defenders_by_attacker: std::collections::HashMap<GroupId, usize>,
    pub blocks: Vec<BlockDeclaration>,
    pub combat_damage_events: Vec<CombatDamageEvent>,
    /// Whether the last change to the stack was an object resolving.
    pub stack_just_resolved: bool,
    pub game_events: Vec<GameEvent>,
    /// Events seen during the current turn `(turn_number, events)`, for rule 603.1b.
    pub turn_events: (u32, Vec<GameEvent>),
    /// Who controlled each permanent when triggers were last collected, to notice a change of
    /// control (rule 603.10d).
    pub controllers_seen: std::collections::HashMap<GroupId, usize>,
    /// While an "exile until" effect exiles its objects: the permanent that holds them
    /// (rule 610.3).
    pub exile_hold: Option<GroupId>,
    /// Cost changes that wait for the next spell their player casts: the seat and the
    /// continuous effect (rule 611.2f).
    pub next_spell_effects: Vec<(usize, crate::continuous::EffectId)>,
    /// How many times each ability `(source_group_id, ability_index)` has resolved in the current
    /// turn `(turn_number, counts)`, for rule 603.7h.
    pub ability_resolutions_this_turn: (u32, std::collections::HashMap<(GroupId, usize), u32>),
    pub declared_attackers_this_step: bool,
    pub declared_blockers_this_step: bool,
    /// The defending players who have declared their blockers this combat, in the order they
    /// did (rule 802.4).
    pub blockers_declared_by: Vec<usize>,
    pub first_strike_damage_done: bool,
    pub regular_damage_done: bool,
    /// How the attacking player divided the combat damage of the step being dealt.
    pub damage_assignments: Option<Vec<DamageAssignment>>,
    /// A spell waiting for a choice in the middle of resolving.
    pub pending_resolution: Option<PendingResolution>,
    pub delayed_triggers: Vec<crate::triggers::DelayedTrigger>,
    pub granted_triggers: Vec<crate::triggers::GrantedTrigger>,
    pub pending_triggers: Vec<crate::triggers::PendingTrigger>,
    pub pending_trigger: Option<crate::triggers::PendingTrigger>,
    pub continuous_effects: Vec<ContinuousEffectRecord>,
    pub effect_mismatches: Vec<String>,
    /// Added and skipped turns, phases and steps (rules 500.7 to 500.11).
    pub turn_plan: crate::turn_extra::TurnPlan,
    /// For each seat, whether its top library card was revealed at the last check (rule 401.6).
    pub top_was_revealed: Vec<bool>,
    /// Cards just put into a library as one block, still to be arranged (rule 401.4).
    pub pending_library_order: Option<(usize, Vec<GroupId>)>,
    pub replacement_effects: Vec<crate::replacement::ReplacementEffectRecord>,
    pub next_effect_id: u64,
    pub next_replacement_id: u64,
    pub next_timestamp: u64,
    /// While set, permanents that need a timestamp wait, so that several that get one at the same
    /// moment are ordered together (rule 613.7m).
    pub stamping_held: bool,
    pub characteristics_generation: u64,
    pub characteristics_cache: std::cell::RefCell<CharacteristicsCache>,
    pub pending_replacement: Option<crate::replacement::PendingReplacementChoice>,
    /// Events of the same effect whose replacement effects are ordered after the pending one.
    pub queued_replacements: Vec<crate::replacement::PendingReplacementChoice>,
    /// How many times each commander has been cast from the command zone (rule 903.8), by
    /// commander identity.
    pub commander_casts: Vec<u32>,
    /// The combat damage each commander has dealt to each player, by commander identity and
    /// then seat (rule 903.10a).
    pub commander_damage: Vec<Vec<Qty>>,
    /// Commanders in a graveyard or exile whose owner chose to leave them there (rule 903.9a).
    pub commander_declined: Vec<GroupId>,
    /// Color identity established before the game begins for each seat's commander(s); `None` when
    /// a seat has no commander (rules 903.4, 903.4a, 903.4f).
    pub commander_color_identity: Vec<Option<Vec<mtg_ir::mana::Color>>>,
    /// The companions the seats revealed, which are outside the game until their owner pays
    /// {3} to put one into their hand (rules 702.139a and 116.2g).
    pub outside_game: UnorderedZone,
    /// Whether each seat has already put its companion into its hand this game.
    pub companion_used: Vec<bool>,
    /// A commander that waits for its owner to choose the command zone (rule 903.9).
    pub pending_command_zone: Option<crate::commander::PendingCommandZone>,
    /// More such questions from the same effect, asked one after the other.
    pub queued_command_zone: Vec<crate::commander::PendingCommandZone>,
    /// Drawn cards whose player may reveal them as they were drawn (rule 121.9).
    pub pending_reveals: Vec<crate::reveal_draw::PendingReveal>,
    /// A permanent that waits to learn what it enters as a copy of (rule 614.12).
    pub pending_enter_copy: Option<crate::replacement::PendingEnterCopy>,
    /// Permanents being turned face up that wait to choose their characteristics (rule 208.2b),
    /// with whether each is turned up by its megamorph cost. The first one is being asked.
    pub turn_up_choices: Vec<(GroupId, bool)>,
    /// The battle whose controller is choosing its protector (rules 310.11 and 310.12a).
    pub pending_protector: Option<GroupId>,
    /// Objects that a replacement effect of a permanent is exiling, with the link their cards
    /// get once they are in exile (rule 607.2b).
    pub replacement_exiles: Vec<(GroupId, crate::object::ExileLink)>,
    /// Permanents that have entered at the same time as one that waits for a choice, in the
    /// order their replacement effects are applied (rule 614.12b).
    pub enter_queue: Vec<(GroupId, usize)>,
    /// While true, entering permanents wait in `enter_queue`, so that every permanent of an
    /// effect that moves several at once has left its old zone before any choice is asked
    /// (rule 614.13a).
    pub enter_hold: bool,
    /// The source each prevention shield with a chosen source of damage applies to, by the id of
    /// its replacement record (rule 609.7a).
    pub shield_sources: Vec<(u64, crate::replacement::ShieldSource)>,
    /// The permanent each prevention shield made for one of several untargeted creatures
    /// protects, by the id of its replacement record (rule 615.11).
    pub shield_targets: Vec<(u64, GroupId)>,
    /// The day or night designation, none until a rule gives it (rule 732.1).
    pub day_night: Option<crate::day_night::DayNight>,
    /// The monarch, if an effect has made a player the monarch (rule 726.1).
    pub monarch: Option<usize>,
    /// The player who has the initiative, if any (rule 727.1).
    pub initiative: Option<usize>,
    /// A restart that waits for the effect that started it to finish (rule 728.1).
    pub pending_restart: Option<crate::restart::PendingRestart>,
    /// A shortcut proposal that other players have not all answered yet (rule 733.2).
    pub pending_shortcut: Option<crate::loops::PendingShortcut>,
    /// Set after a shortened shortcut: the same shortcut cannot be proposed again at once.
    pub shortcut_barred: bool,
    /// Recent actions, for fragmented loops (rule 733.3).
    pub choice_trail: Vec<crate::loops::TrailEntry>,
    /// The cards a restart left in exile, and who puts them onto the battlefield as the first
    /// turn begins (rule 728.4).
    pub restart_return: Option<(usize, Vec<GroupId>)>,
    /// A modal triggered ability waiting for the modes to be chosen (rule 700.2b).
    pub pending_modal_trigger: Option<crate::triggers::PendingTrigger>,
    /// A Saga with read ahead whose controller is choosing the chapter to start on
    /// (rule 715.3b).
    pub pending_read_ahead: Option<GroupId>,
    /// A mutating creature spell whose controller is choosing to put it over or under the
    /// creature it merges with (rule 702.140c).
    pub pending_mutate: Option<GroupId>,
    /// Piles of cards from merged permanents that left the battlefield, whose owner arranges
    /// them (rule 731.3a).
    pub pending_arrangements: Vec<crate::mutate::Arrangement>,
    /// Stickers that wait for the card that keeps them (rule 123.5c).
    pub pending_sticker_keepers: Vec<crate::stickers::StickerKeeper>,
    /// Set while an effect moves a card to the battlefield under a player other than its owner.
    pub(crate) entering_controller: Option<usize>,
    /// How many spells the last turn's active player cast in that turn (rule 732.2).
    pub last_turn_spells: usize,
    /// A sticker that waits for the permanent it goes on (rule 123.3).
    pub pending_sticker: Option<crate::stickers::PendingSticker>,
    /// What each copy effect copied, so the table can show the art of the copied object.
    pub copy_art: Vec<(EffectId, crate::copy::ArtSource)>,
    /// A copy of a spell or ability on the stack whose controller may choose new targets for it
    /// (rule 707.10c).
    pub pending_retarget: Option<GroupId>,
    /// A target choice that an opponent finishes (rules 601.7 and 602.3).
    pub target_stage: Option<crate::target_choice::TargetStage>,
    /// The pending retarget changes exactly one target (rule 115.7b).
    pub pending_retarget_one: bool,
    /// Static abilities a player ignores until end of turn, as (source, index of the ability,
    /// player) (rule 116.2d).
    pub ignored_statics: Vec<(GroupId, usize, usize)>,
    pub blocked_attackers: std::collections::HashSet<GroupId>,

    /// Loop recording state for decision shortcuts (rule 733).
    pub loop_recorder: crate::loops::LoopRecorder,
    /// Mandatory loop detector (rule 104.4b).
    pub loop_detector: crate::loops::MandatoryLoopDetector,

    pub stage: GameStage,
    pub decision_log: Vec<Decision>,
    pub pending_request: Option<DecisionRequest>,
    pub pending_cast: Option<PendingCast>,
    /// The cost of the action that is being applied was paid before (rule 116.2).
    pub(crate) cost_prepaid: bool,
    /// The creatures being declared as attackers that the attack taps. They can't be tapped for
    /// the mana that attacking costs (rules 508.1f and 508.1i).
    pub(crate) declaring_attackers: Vec<GroupId>,
    /// The game as it was when the pending cast began, so the cast can be undone.
    pub cast_checkpoint: Option<Box<Game>>,
    /// An activation waiting for the player to choose what to sacrifice for its cost, with the
    /// request that was pending when it began.
    pub pending_activation: Option<(Decision, DecisionRequest)>,
    /// The permanents the player chose to sacrifice for the cost of the activation in progress.
    pub activation_sacrifice: Option<Vec<(GroupId, Qty)>>,
    /// The creatures the player chose to tap to crew in the activation in progress.
    pub activation_crew: Option<Vec<(GroupId, Qty)>>,
    /// Who controls each player during the turn that is under way (rule 724.1).
    pub player_control: Vec<Option<usize>>,
    /// The control of a player that waits for that player's next turn (rule 724.1).
    pub pending_player_control: Vec<Option<usize>>,
    /// The cards the player chose to discard for the cost of the activation in progress.
    pub activation_discard: Option<Vec<GroupId>>,
    /// The token that the latest create effect made, for an effect that attaches it.
    pub last_created_token: Option<GroupId>,
    /// The "you may" ability on the stack that waits for its controller's answer, and the
    /// ability that was answered yes and now resolves.
    pub pending_optional: Option<GroupId>,
    pub optional_accepted: Option<GroupId>,
    /// Multi-player simultaneous discard queued during resolution (rule 608.2e).
    pub pending_apnap_discard: Option<crate::resolution::PendingApnapDiscard>,
    /// An exiled card offered to be cast during resolution (rule 608.2g).
    pub pending_resolution_cast: Option<(usize, GroupId, bool)>,
    /// A pending PayUnless or PayWard request saved while choosing mana colors (rule 608.2g).
    pub pending_after_color: Option<Box<DecisionRequest>>,
    /// The permanent whose mana ability waits for its player to choose colors.
    pub color_choice_source: Option<crate::mana_payment::ManaSourceTap>,
    /// The spending limit of the mana whose colors a player chooses next (rule 106.6).
    pub color_choice_restriction: Option<mtg_ir::mana_production::ManaRestriction>,
    /// Non-mana effects of a mana ability waiting for its color choice (rule 121.8).
    pub(crate) pending_mana_effects: Option<(
        usize,
        crate::resolution::ResolutionContext,
        Vec<mtg_ir::effect::Effect>,
    )>,
    pub log_events: Vec<LogEvent>,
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
            commander_colors: self.commander_colors.clone(),
            seed: self.seed,
            rng: self.rng.clone(),
            catalog: Arc::clone(&self.catalog),
            next_group_id: self.next_group_id,
            players: self.players.clone(),
            battlefield: self.battlefield.clone(),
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
            attacks: self.attacks.clone(),
            pending_combat_entries: self.pending_combat_entries.clone(),
            attacked_this_turn: self.attacked_this_turn.clone(),
            combat_progress: self.combat_progress.clone(),
            combat_defenders_by_attacker: self.combat_defenders_by_attacker.clone(),
            blocks: self.blocks.clone(),
            combat_damage_events: self.combat_damage_events.clone(),
            stack_just_resolved: self.stack_just_resolved,
            game_events: self.game_events.clone(),
            turn_events: self.turn_events.clone(),
            controllers_seen: self.controllers_seen.clone(),
            exile_hold: self.exile_hold,
            next_spell_effects: self.next_spell_effects.clone(),
            ability_resolutions_this_turn: self.ability_resolutions_this_turn.clone(),
            declared_attackers_this_step: self.declared_attackers_this_step,
            declared_blockers_this_step: self.declared_blockers_this_step,
            blockers_declared_by: self.blockers_declared_by.clone(),
            first_strike_damage_done: self.first_strike_damage_done,
            regular_damage_done: self.regular_damage_done,
            damage_assignments: self.damage_assignments.clone(),
            pending_resolution: self.pending_resolution.clone(),
            delayed_triggers: self.delayed_triggers.clone(),
            granted_triggers: self.granted_triggers.clone(),
            pending_triggers: self.pending_triggers.clone(),
            pending_trigger: self.pending_trigger.clone(),
            continuous_effects: self.continuous_effects.clone(),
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
            commander_casts: self.commander_casts.clone(),
            commander_damage: self.commander_damage.clone(),
            commander_declined: self.commander_declined.clone(),
            commander_color_identity: self.commander_color_identity.clone(),
            outside_game: self.outside_game.clone(),
            companion_used: self.companion_used.clone(),
            pending_command_zone: self.pending_command_zone.clone(),
            queued_command_zone: self.queued_command_zone.clone(),
            pending_reveals: self.pending_reveals.clone(),
            pending_enter_copy: self.pending_enter_copy.clone(),
            turn_up_choices: self.turn_up_choices.clone(),
            pending_protector: self.pending_protector,
            replacement_exiles: self.replacement_exiles.clone(),
            enter_queue: self.enter_queue.clone(),
            enter_hold: self.enter_hold,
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
            pending_read_ahead: self.pending_read_ahead,
            pending_mutate: self.pending_mutate,
            pending_arrangements: self.pending_arrangements.clone(),
            pending_sticker_keepers: self.pending_sticker_keepers.clone(),
            entering_controller: self.entering_controller,
            last_turn_spells: self.last_turn_spells,
            pending_sticker: self.pending_sticker.clone(),
            copy_art: self.copy_art.clone(),
            pending_retarget: self.pending_retarget,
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
            declaring_attackers: self.declaring_attackers.clone(),
            cast_checkpoint: self.cast_checkpoint.clone(),
            pending_activation: self.pending_activation.clone(),
            activation_sacrifice: self.activation_sacrifice.clone(),
            activation_crew: self.activation_crew.clone(),
            player_control: self.player_control.clone(),
            pending_player_control: self.pending_player_control.clone(),
            activation_discard: self.activation_discard.clone(),
            last_created_token: self.last_created_token,
            pending_optional: self.pending_optional,
            optional_accepted: self.optional_accepted,
            pending_apnap_discard: self.pending_apnap_discard.clone(),
            pending_resolution_cast: self.pending_resolution_cast,
            pending_after_color: self.pending_after_color.clone(),
            color_choice_source: self.color_choice_source.clone(),
            color_choice_restriction: self.color_choice_restriction.clone(),
            pending_mana_effects: self.pending_mana_effects.clone(),
            log_events: self.log_events.clone(),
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

        // Players sit in random order (rule 806.3). The order has its own random numbers and the
        // game keeps the decks in their new order, so a replay or a restart that starts from this
        // game's decks plays the same game without seating anyone again.
        if std::mem::take(&mut config.random_seating) {
            let mut seating = Rng::seed_from_u64(seed.rotate_left(32) ^ 0x5ea7);
            for i in (1..player_count).rev() {
                let j = seating.next_bounded((i + 1) as u64) as usize;
                seat_decks.swap(i, j);
            }
        }
        let mut rng = Rng::seed_from_u64(seed);
        let starting_player = rng.next_bounded(player_count as u64) as usize;
        let mut players = Vec::with_capacity(player_count);
        let mut next_group_id = 1u64;

        let mut attraction_decks: Vec<Vec<ObjectState>> = Vec::new();
        for (seat, seat_deck) in seat_decks.iter().enumerate() {
            let deck = &seat_deck.main;
            let mut player = PlayerState::new(seat, config.starting_life.clone());
            // Dungeon cards wait outside the game for a venture, apart from the sideboard
            // (rule 309.2a).
            (player.dungeons_outside, player.sideboard) = seat_deck
                .sideboard
                .iter()
                .cloned()
                .partition(|id| catalog.get(id).is_some_and(|d| d.is_dungeon()));

            // Attraction cards do not begin the game in the deck: they form a separate
            // Attraction deck in the command zone (rule 718.2).
            let mut attractions = Vec::new();
            let mut counted: Vec<(ObjectState, Qty)> = Vec::new();
            for card_id in deck {
                if catalog.get(card_id).is_some_and(|d| d.is_attraction()) {
                    attractions.push(ObjectState::new_card(card_id.clone(), PlayerId(seat)));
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

        // Draw opening hands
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
                player.hand.insert(group.state, group.qty, false, gid);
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
            attacks: Vec::new(),
            pending_combat_entries: Vec::new(),
            attacked_this_turn: Vec::new(),
            combat_progress: Default::default(),
            combat_defenders_by_attacker: std::collections::HashMap::new(),
            blocks: Vec::new(),
            combat_damage_events: Vec::new(),
            stack_just_resolved: false,
            game_events: Vec::new(),
            turn_events: (0, Vec::new()),
            controllers_seen: std::collections::HashMap::new(),
            exile_hold: None,
            next_spell_effects: Vec::new(),
            ability_resolutions_this_turn: (0, std::collections::HashMap::new()),
            declared_attackers_this_step: false,
            declared_blockers_this_step: false,
            blockers_declared_by: Vec::new(),
            first_strike_damage_done: false,
            regular_damage_done: false,
            damage_assignments: None,
            pending_resolution: None,
            delayed_triggers: Vec::new(),
            granted_triggers: Vec::new(),
            pending_triggers: Vec::new(),
            pending_trigger: None,
            continuous_effects: Vec::new(),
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
            commander_casts: Vec::new(),
            commander_damage: Vec::new(),
            commander_declined: Vec::new(),
            commander_color_identity: vec![None; player_count],
            outside_game: UnorderedZone::new(),
            companion_used: vec![false; player_count],
            pending_command_zone: None,
            queued_command_zone: Vec::new(),
            pending_reveals: Vec::new(),
            pending_enter_copy: None,
            turn_up_choices: Vec::new(),
            pending_protector: None,
            replacement_exiles: Vec::new(),
            enter_queue: Vec::new(),
            enter_hold: false,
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
            entering_controller: None,
            last_turn_spells: 0,
            pending_sticker: None,
            copy_art: Vec::new(),
            pending_retarget: None,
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
            declaring_attackers: Vec::new(),
            cast_checkpoint: None,
            pending_activation: None,
            activation_sacrifice: None,
            activation_crew: None,
            player_control: Vec::new(),
            pending_player_control: Vec::new(),
            activation_discard: None,
            last_created_token: None,
            pending_optional: None,
            optional_accepted: None,
            pending_apnap_discard: None,
            pending_resolution_cast: None,
            pending_after_color: None,
            color_choice_source: None,
            color_choice_restriction: None,
            pending_mana_effects: None,
            log_events: Vec::new(),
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
            .filter(|(_, g)| g.state.timestamp.0 == 0)
            .map(|(i, g)| {
                let owner = self.effective_controller(g);
                ((owner + players - active % players) % players, i)
            })
            .collect();
        fresh.sort();
        for (_, index) in fresh {
            let stamp = self.gen_timestamp();
            self.battlefield.groups[index].state.timestamp = crate::object::Stamp(stamp);
        }
        self.stamp_marks();
    }

    /// Gives the stickers and keyword counters on permanents their places in the timestamp
    /// order (rules 613.7c and 613.7k).
    fn stamp_marks(&mut self) {
        for index in 0..self.battlefield.groups.len() {
            let state = &self.battlefield.groups[index].state;
            // A new sticker, or one on an object that has received a newer timestamp, gets one
            // right after it. The stickers keep their order, a new one last.
            let object = state.timestamp.0;
            let mut stale: Vec<(u64, usize)> = state
                .stickers
                .iter()
                .enumerate()
                .filter(|(_, s)| s.stamp.0 == 0 || s.stamp.0 < object)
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
            let state = &self.battlefield.groups[index].state;
            if state.counters.is_empty() && state.counter_stamps.0.is_empty() {
                continue;
            }
            let now: Vec<_> = state
                .counters
                .iter()
                .filter_map(|(kind, count)| match kind {
                    CounterKind::Keyword(kw) if count.is_positive() => Some((*kw, count.clone())),
                    _ => None,
                })
                .collect();
            let mut stamps = Vec::with_capacity(now.len());
            for (kw, count) in now {
                let old = self.battlefield.groups[index].state.counter_stamps.get(kw);
                let stamp = match old {
                    Some((had, stamp)) if count <= had => stamp,
                    _ => self.gen_timestamp(),
                };
                stamps.push((kw, count, stamp));
            }
            self.battlefield.groups[index].state.counter_stamps.0 = stamps;
        }
    }

    pub fn add_continuous_effect(&mut self, rec: ContinuousEffectRecord) {
        self.continuous_effects.push(rec);
        self.bump_characteristics_generation();
    }

    pub fn gen_replacement_id(&mut self) -> u64 {
        let id = self.next_replacement_id;
        self.next_replacement_id += 1;
        id
    }

    pub fn add_replacement_effect(&mut self, rec: crate::replacement::ReplacementEffectRecord) {
        self.replacement_effects.push(rec);
    }

    fn cache_is_current(&self, cache: &CharacteristicsCache) -> bool {
        cache.generation == self.characteristics_generation
            && cache.battlefield_len == self.battlefield.groups.len()
            && cache.effects_len == self.continuous_effects.len()
            && self.life_matches(&cache.life)
    }

    /// Computes characteristics for a group applying the Comprehensive Rules layer system (Rule 613).
    /// Uses the characteristics cache for battlefield groups.
    pub fn compute_characteristics(&self, group: &Group) -> ComputedCharacteristics {
        self.with_characteristics(group, ComputedCharacteristics::clone)
    }

    /// Reads the characteristics of a group where the cache holds them, without a copy. Checks
    /// that run over every permanent use this.
    pub(crate) fn with_characteristics<R>(
        &self,
        group: &Group,
        read: impl FnOnce(&ComputedCharacteristics) -> R,
    ) -> R {
        if self.battlefield.groups.iter().any(|g| g.id == group.id) {
            if let Ok(cache) = self.characteristics_cache.try_borrow()
                && self.cache_is_current(&cache)
                && let Some(cached) = cache.entries.get(&group.id)
            {
                return read(cached);
            }

            let tops: Vec<Option<ComputedCharacteristics>> = self
                .players
                .iter()
                .map(|p| {
                    p.graveyard.runs.first().map(|g| {
                        ComputedCharacteristics::from_base(&g.state, self.catalog.as_ref())
                    })
                })
                .collect();
            let all = crate::layers::compute_battlefield_characteristics_with(
                &self.battlefield.groups,
                &self.continuous_effects,
                self.catalog.as_ref(),
                &self.life_totals(),
                &tops,
                self.monarch,
                self.initiative,
            );
            let result = all.get(&group.id).cloned().unwrap_or_else(|| {
                ComputedCharacteristics::from_base(&group.state, self.catalog.as_ref())
            });

            if let Ok(mut cache_mut) = self.characteristics_cache.try_borrow_mut() {
                cache_mut.generation = self.characteristics_generation;
                cache_mut.battlefield_len = self.battlefield.groups.len();
                cache_mut.effects_len = self.continuous_effects.len();
                cache_mut.life = self.life_totals();
                cache_mut.entries = all;
            }

            read(&result)
        } else {
            read(&crate::layers::compute_characteristics(
                group,
                &self.battlefield.groups,
                &self.continuous_effects,
                self.catalog.as_ref(),
                &self.life_totals(),
                self.monarch,
                self.initiative,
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

    /// The life total of each player, in seat order.
    pub fn life_totals(&self) -> Vec<i64> {
        self.players
            .iter()
            .map(|p| p.life.to_i64().unwrap_or(0))
            .collect()
    }

    /// Returns the recorded layer trace for the "why" inspector (Rule 613).
    pub fn get_layer_trace(
        &self,
        group_id: GroupId,
    ) -> Option<Vec<crate::continuous::LayerTraceStep>> {
        self.battlefield
            .find(group_id)
            .map(|g| self.compute_characteristics(g).trace)
    }

    pub fn effective_controller(&self, group: &Group) -> usize {
        self.with_characteristics(group, |c| c.controller)
    }

    /// The abilities a permanent has now: its printed abilities in order, as a copy effect
    /// sets them, then the abilities effects grant it, and none after it loses all abilities
    /// (rules 613.1a, 613.1f). An activated ability is named by its index in this list.
    pub fn abilities_in_play(&self, group: &Group) -> Vec<Ability> {
        self.compute_characteristics(group).abilities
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

    /// Whether a permanent can pay a {T} cost now: it is untapped, and a creature among them
    /// has been under its controller's control since the turn began or has haste (rule 302.6).
    /// Whether the untap symbol can be paid: the permanent is tapped, and a creature has been
    /// under its controller's control since their turn began (rules 107.6 and 302.6).
    pub fn can_pay_untap_cost(&self, group: &Group) -> bool {
        if !group.state.tapped {
            return false;
        }
        let chars = self.compute_characteristics(group);
        let is_creature = chars.card_types.contains(&CardType::Creature);
        !(is_creature && group.state.summoning_sick)
    }

    pub fn can_pay_tap_cost(&self, group: &Group) -> bool {
        if group.state.tapped || self.declaring_attackers.contains(&group.id) {
            return false;
        }
        let chars = self.compute_characteristics(group);
        let is_creature = chars.card_types.contains(&CardType::Creature);
        !(is_creature && group.state.summoning_sick && !chars.keywords.contains(&KeywordId::Haste))
    }

    /// The keywords an object has: printed on its card or token, and granted by effects.
    pub fn keywords_of(&self, state: &ObjectState) -> Vec<KeywordId> {
        if let Some(g) = self.battlefield.groups.iter().find(|g| &g.state == state) {
            return self.compute_characteristics(g).keywords;
        }
        let dummy = Group::new(GroupId(0), Qty::ONE, state.clone());
        self.compute_characteristics(&dummy).keywords
    }

    /// Whether an object has a keyword, printed or granted.
    pub fn has_keyword(&self, state: &ObjectState, keyword: KeywordId) -> bool {
        self.keywords_of(state).contains(&keyword)
    }

    /// Reads the card definition of an object without a copy of a card from the catalog. None
    /// when the object has no definition, as with `get_card_def`.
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
            ObjectKind::Card(id) => self.catalog.get(id),
            ObjectKind::Token(t) if t.room.is_some() => {
                t.room.as_ref().and_then(|id| self.catalog.get(id))
            }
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
                    self.catalog.get(card_id)
                } else {
                    None
                }
            }
        }
    }

    /// Whether [`Self::get_card_def`] finds a definition. It does not build or copy one.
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

    /// Advances the engine until a player decision is required or game is over.
    pub fn advance(&mut self) -> DecisionRequest {
        if let Some(ref req) = self.pending_request {
            return req.clone();
        }
        // A card drawn while a spell was being cast may be revealed once it is cast (rule 121.8).
        self.offer_pending_reveal();
        if let Some(ref req) = self.pending_request {
            return req.clone();
        }

        if let GameStage::Over(ref go) = self.stage {
            let req = DecisionRequest::GameOver(go.clone());
            self.pending_request = Some(req.clone());
            return req;
        }

        // The game restarts as soon as the effect that restarts it has finished (rule 728.4).
        if self.pending_restart.is_some() {
            self.perform_restart();
        }

        // The owner of a merged permanent that left arranges the cards that were put into a
        // graveyard or library (rule 731.3a).
        if let Some(req) = self.advance_arrangements() {
            self.pending_request = Some(req.clone());
            return req;
        }

        if let Some(go) = self.check_state_based_actions() {
            return self.end_game(go);
        }
        // A state-based action may ask a question, such as which legendary permanent to keep.
        if let Some(ref req) = self.pending_request {
            return req.clone();
        }

        // 1. Mulligan phase handling
        if self.stage == GameStage::Mulligan
            && let Some(req) = self.advance_mulligan()
        {
            return req;
        }

        // 2. Play loop
        loop {
            // Rule 800.4j: If priority player left, priority goes to next alive player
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
        let actions = self.legal_priority_actions(seat);
        let blocked = self.blocked_cards(seat, &actions);
        DecisionRequest::Priority {
            seat,
            actions,
            blocked,
            blocked_abilities: self.blocked_abilities(seat),
        }
    }

    pub(crate) fn priority_request_or_triggers(&mut self, seat: usize) -> DecisionRequest {
        self.collect_triggers();
        // A card that came back as its holder left may ask what it needs to enter (rule 614.12a).
        if let Some(req) = &self.pending_request {
            return req.clone();
        }
        if let Some(req) = self.process_pending_triggers_apnap() {
            self.pending_request = Some(req.clone());
            return req;
        }
        let req = self.priority_request(seat);
        self.pending_request = Some(req.clone());
        req
    }

    pub fn next_alive(&self, seat: usize) -> usize {
        let n = self.players.len();
        (1..=n)
            .map(|step| (seat + step) % n)
            .find(|s| !self.players[*s].lost)
            .unwrap_or(seat)
    }

    /// Returns the player who receives priority first in a step or after an object resolves (rules 117.3a, 800.4j).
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

    pub fn pin(&mut self, zone: ZoneId, group_id: GroupId) -> Option<GroupId> {
        let new_id = self.gen_group_id();
        let pinned = match zone {
            ZoneId::Battlefield => self.battlefield.pin(group_id, new_id),
            ZoneId::Exile => self.exile.pin(group_id, new_id),
            ZoneId::Command => self.command.pin(group_id, new_id),
            ZoneId::Hand(s) => self.players.get_mut(s)?.hand.pin(group_id, new_id),
            _ => None,
        };
        if pinned.is_none() {
            self.next_group_id -= 1;
        }
        // A creature split off an attacking or blocking pile stays in the combat.
        if zone == ZoneId::Battlefield
            && let Some(split) = pinned
            && split != group_id
        {
            self.move_combat_members(group_id, CombatMove::To(split), &Qty::ONE);
        }
        pinned
    }

    pub fn submit(&mut self, decision: Decision) -> Result<(), DecisionError> {
        let saved_ids = self.next_group_id;
        let saved_log_len = self.log_events.len();
        let old_req = self.pending_request.clone();
        // Recording decisions and concessions do not answer the pending request.
        // A mana ability activated while a player decides whether to pay leaves that question
        // pending (rule 608.2g).
        let keeps_question = matches!(decision, Decision::ActivateAbility { .. })
            && matches!(
                old_req,
                Some(DecisionRequest::PayUnless { .. } | DecisionRequest::PayWard { .. })
            );
        // A dungeon choice clears its request itself, because the next venture of the same effect
        // can offer the same dungeons again (rule 309.5b).
        let answers_request = !keeps_question
            && !matches!(
                decision,
                Decision::StartRecording
                    | Decision::StopRecording
                    | Decision::Concede { .. }
                    | Decision::ChooseDungeon { .. }
            );
        let result = self.apply(decision);
        match result {
            Ok(()) => {
                // A copy choice that asks again (rule 707.9e) and a cost that can be paid again
                // leave an identical request.
                if answers_request
                    && self.pending_request == old_req
                    && self.pending_enter_copy.is_none()
                    && self.turn_up_choices.is_empty()
                    && self
                        .pending_resolution
                        .as_ref()
                        .is_none_or(|r| r.context.pending_repeat.is_none())
                {
                    self.pending_request = None;
                }
            }
            Err(_) => {
                self.next_group_id = saved_ids;
                self.log_events.truncate(saved_log_len);
            }
        }
        result
    }

    fn apply(&mut self, decision: Decision) -> Result<(), DecisionError> {
        if matches!(self.stage, GameStage::Over(_)) {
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

    pub(crate) fn apply_decision(&mut self, decision: Decision) -> Result<(), DecisionError> {
        match decision {
            Decision::Concede { seat } => self.apply_concede(seat),
            Decision::StartRecording => self.start_recording(),
            Decision::StopRecording => self.stop_recording(),
            Decision::RepeatRecorded { times } => self.repeat_recorded(times),
            Decision::AcceptShortcut => self.answer_shortcut(None),
            Decision::ShortenShortcut { times } => self.answer_shortcut(Some(times)),
            Decision::Keep => self.apply_keep(),
            Decision::Mulligan => self.apply_mulligan(),
            Decision::LondonMulliganBottom { card_ids } => {
                self.apply_london_mulligan_bottom(card_ids)
            }
            Decision::CancelCast => self.apply_cancel_cast(),
            Decision::PassPriority => self.apply_pass_priority(),
            Decision::PlayLand { group_id } => self.apply_play_land(group_id),
            Decision::CastSpell { group_id } => self.apply_cast_spell(group_id),
            Decision::ChooseTargets { targets } => self.apply_choose_targets(targets),
            Decision::PayMana { auto } => self.apply_pay_mana(auto),
            Decision::ChooseColorChoice { choices } => self.apply_choose_color_choice(choices),
            Decision::ActivateAbility {
                group_id,
                ability_index,
                qty,
                color_choices,
            } => self.apply_activate_ability(group_id, ability_index, qty, color_choices),
            Decision::DeclareAttackers { attacks } => self.apply_declare_attackers(attacks),
            Decision::DeclareBlockers { blocks } => self.apply_declare_blockers(blocks),
            Decision::AssignCombatDamage { assignments } => {
                self.apply_assign_combat_damage(assignments)
            }
            Decision::Discard { card_ids } => {
                if self.pending_apnap_discard.is_some() {
                    self.apply_resolution_discard(card_ids)
                } else {
                    self.apply_discard(card_ids)
                }
            }
            Decision::CreateTokens {
                seat,
                definition,
                qty,
            } => self.apply_create_tokens(seat, definition, qty),
            Decision::MoveObjects {
                from_zone,
                to_zone,
                group_id,
                qty,
            } => self.apply_move_objects(from_zone, to_zone, group_id, qty),
            Decision::SetLife { seat, life } => self.apply_set_life(seat, life),
            Decision::OrderTriggers { order } => self.apply_order_triggers(order),
            Decision::ChooseReplacement { option_index } => {
                self.apply_choose_replacement(option_index)
            }
            Decision::PayWard { pay } => self.apply_pay_ward(pay),
            Decision::PayUnless { pay } => self.apply_pay_unless(pay),
            Decision::TakeCompanion { group_id } => self.apply_take_companion(group_id),
            Decision::Special { group_id, special } => self.apply_special_action(group_id, special),
            Decision::ChooseDoor { door } => self.apply_choose_door(door),
            Decision::ChooseCommandZone { move_it } => self.apply_choose_command_zone(move_it),
            Decision::ChooseLegend { keep } => self.apply_choose_legend(keep),
            Decision::ChooseAttachment { target } => self.apply_choose_attachment(target),
            Decision::ChooseAttackTarget { target } => self.apply_choose_attack_target(target),
            Decision::OrderLibraryCards { order } => self.apply_order_library_cards(order),
            Decision::ChooseDungeon { card_id } => self.apply_choose_dungeon(card_id),
            Decision::ChooseRoom { room } => self.apply_choose_room(room),
            Decision::ChooseCopy { choice } => self.apply_choose_copy(choice),
            Decision::ChooseDamageSource { source } => self.apply_choose_damage_source(source),
            Decision::ChooseNamed { choice, name } => self.apply_choose_named(choice, name),
            Decision::ChooseGraveyardCards { choices } => {
                if self.pending_enter_copy.is_none() && self.pending_cast.is_some() {
                    self.apply_exile_cost(choices)
                } else {
                    self.apply_choose_graveyard_cards(choices)
                }
            }
            Decision::ChooseModes { modes } => self.apply_choose_modes(modes),
            Decision::SeparatePiles { first_pile } => self.apply_separate_piles(first_pile),
            Decision::ChoosePile { pile } => self.apply_choose_pile(pile),
            Decision::ChooseSector { sectors } => self.apply_choose_sector(sectors),
            Decision::ChooseParty { creatures } => self.apply_choose_party(creatures),
            Decision::ChooseX { x_value } => self.apply_choose_x(x_value),
            Decision::ChooseDivision { parts } => self.apply_choose_division(parts),
            Decision::ChooseSacrifice { choices } => self.apply_choose_sacrifice(choices),
            Decision::ChooseCrew { choices } => self.apply_choose_crew(choices),
            Decision::ChooseOptional { accept } => self.apply_choose_optional(accept),
            Decision::ChooseFace { choice_index } => self.apply_choose_face(choice_index),
            Decision::CallCoinFlip { side } => self.apply_call_coin_flip(side),
            Decision::ModifyDieRoll {
                option_index,
                die_index,
            } => self.apply_modify_die_roll(option_index, die_index),
            Decision::IgnoreDieRoll { die_index } => self.apply_ignore_die_roll(die_index),
            Decision::ChooseStoredDieRolls { indices } => {
                self.apply_choose_stored_die_rolls(indices)
            }
            Decision::RevealDrawnCard { reveal } => self.apply_reveal_drawn_card(reveal),
            Decision::ChooseSticker { sticker } => self.apply_choose_sticker(sticker),
            Decision::ChooseStickerTarget { target } => self.apply_choose_sticker_target(target),
            Decision::ChooseStickerPosition { position } => {
                self.apply_choose_sticker_position(position)
            }
            Decision::ChooseOutsideGameCard { choice_index } => {
                self.apply_choose_outside_game_card(choice_index)
            }
            Decision::MulliganExileAndDraw { card_id } => {
                self.apply_mulligan_exile_and_draw(card_id)
            }
            Decision::OpeningHandAction { card_id } => self.apply_opening_hand_action(card_id),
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

/// Checks a player's mana color choices against the options, the amount and the choice mode.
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
