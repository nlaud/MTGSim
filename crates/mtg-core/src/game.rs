use crate::catalog::CardCatalog;
use crate::combat::{
    AttackDeclaration, BlockDeclaration, CombatDamageEvent, DamageAssignment, check_assignment,
    damage_choice,
};
use crate::continuous::{ComputedCharacteristics, ContinuousEffectRecord, EffectId};
use crate::decision::{
    BlockAssignment, Decision, DecisionError, DecisionRequest, GameOver, PriorityAction,
};
use crate::events::{GameEvent, GameEventKind};
use crate::keywords::*;
use crate::mana_pool::ManaPool;
use crate::object::{AbilityKind, Group, GroupId, ObjectKind, ObjectState, PlayerId, TargetChoice};
use crate::qty::Qty;
use crate::replacement::PendingEvent;
use crate::replay::{FormatConfig, FreeMulligan, SeatDeck};
use crate::resolution::ResolutionContext;
use crate::rng::Rng;
use crate::turn::{Phase, Step};
use crate::zone::{LkiStore, ObjectSnapshot, OrderedZone, UnorderedZone, ZoneId};
use mtg_ir::cost::Cost;
use mtg_ir::effect::Effect;
use mtg_ir::mana::{ManaColor, ManaCost};
use mtg_ir::mana_production::{ChoiceMode, ManaProduction};
use mtg_ir::obj_ref::Value;
use mtg_ir::target::TargetFilter;
use mtg_ir::trigger::Condition;
use mtg_ir::{Ability, CardType, Filter, KeywordId};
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
    /// Whether the modes of a modal spell or ability have been chosen (rule 601.2b).
    pub modes_chosen: bool,
    pub alternative_cost: Option<ManaCost>,
    /// The mana cost to pay, known once targets are chosen.
    pub cost: ManaCost,
    pub activation: Option<PendingActivation>,
    pub face_index: Option<usize>,
    pub is_fused: bool,
    pub is_prototyped: bool,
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
    pub spells_cast_this_turn: usize,
    pub cards_drawn_this_turn: usize,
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
            spells_cast_this_turn: 0,
            cards_drawn_this_turn: 0,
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
    /// The companion each seat has outside the game (rule 702.139a).
    pub companions: Vec<Option<String>>,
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

    pub attacks: Vec<AttackDeclaration>,
    pub blocks: Vec<BlockDeclaration>,
    pub combat_damage_events: Vec<CombatDamageEvent>,
    /// Whether the last change to the stack was an object resolving.
    pub stack_just_resolved: bool,
    pub game_events: Vec<GameEvent>,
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
    pub replacement_effects: Vec<crate::replacement::ReplacementEffectRecord>,
    pub next_effect_id: u64,
    pub next_replacement_id: u64,
    pub next_timestamp: u64,
    pub characteristics_generation: u64,
    pub characteristics_cache: std::cell::RefCell<CharacteristicsCache>,
    pub pending_replacement: Option<crate::replacement::PendingReplacementChoice>,
    /// How many times each commander has been cast from the command zone (rule 903.8), by
    /// commander identity.
    pub commander_casts: Vec<u32>,
    /// The combat damage each commander has dealt to each player, by commander identity and
    /// then seat (rule 903.10a).
    pub commander_damage: Vec<Vec<Qty>>,
    /// Commanders in a graveyard or exile whose owner chose to leave them there (rule 903.9a).
    pub commander_declined: Vec<GroupId>,
    /// The companions the seats revealed, which are outside the game until their owner pays
    /// {3} to put one into their hand (rules 702.139a and 116.2g).
    pub outside_game: UnorderedZone,
    /// Whether each seat has already put its companion into its hand this game.
    pub companion_used: Vec<bool>,
    /// A commander that waits for its owner to choose the command zone (rule 903.9).
    pub pending_command_zone: Option<crate::commander::PendingCommandZone>,
    /// A permanent that waits to learn what it enters as a copy of (rule 614.12).
    pub pending_enter_copy: Option<crate::replacement::PendingEnterCopy>,
    /// What each copy effect copied, so the table can show the art of the copied object.
    pub copy_art: Vec<(EffectId, crate::copy::ArtSource)>,
    /// A copy of a spell or ability on the stack whose controller may choose new targets for it
    /// (rule 707.10c).
    pub pending_retarget: Option<GroupId>,
    pub blocked_attackers: std::collections::HashSet<GroupId>,

    /// Loop recording state for decision shortcuts (rule 733).
    pub loop_recorder: crate::loops::LoopRecorder,
    /// Mandatory loop detector (rule 104.4b).
    pub loop_detector: crate::loops::MandatoryLoopDetector,

    pub stage: GameStage,
    pub decision_log: Vec<Decision>,
    pub pending_request: Option<DecisionRequest>,
    pub pending_cast: Option<PendingCast>,
    /// The game as it was when the pending cast began, so the cast can be undone.
    pub cast_checkpoint: Option<Box<Game>>,
    /// An activation waiting for the player to choose what to sacrifice for its cost, with the
    /// request that was pending when it began.
    pub pending_activation: Option<(Decision, DecisionRequest)>,
    /// The permanents the player chose to sacrifice for the cost of the activation in progress.
    pub activation_sacrifice: Option<Vec<(GroupId, Qty)>>,
    /// The creatures the player chose to tap to crew in the activation in progress.
    pub activation_crew: Option<Vec<(GroupId, Qty)>>,
    /// The "you may" ability on the stack that waits for its controller's answer, and the
    /// ability that was answered yes and now resolves.
    pub pending_optional: Option<GroupId>,
    pub optional_accepted: Option<GroupId>,
    pub log_events: Vec<LogEvent>,
}

pub use crate::combat::CombatMove;

impl Clone for Game {
    fn clone(&self) -> Self {
        Self {
            config: self.config.clone(),
            decks: self.decks.clone(),
            commanders: self.commanders.clone(),
            companions: self.companions.clone(),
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
            attacks: self.attacks.clone(),
            blocks: self.blocks.clone(),
            combat_damage_events: self.combat_damage_events.clone(),
            stack_just_resolved: self.stack_just_resolved,
            game_events: self.game_events.clone(),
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
            replacement_effects: self.replacement_effects.clone(),
            next_effect_id: self.next_effect_id,
            next_replacement_id: self.next_replacement_id,
            next_timestamp: self.next_timestamp,
            characteristics_generation: self.characteristics_generation,
            characteristics_cache: std::cell::RefCell::new(CharacteristicsCache::default()),
            pending_replacement: self.pending_replacement.clone(),
            commander_casts: self.commander_casts.clone(),
            commander_damage: self.commander_damage.clone(),
            commander_declined: self.commander_declined.clone(),
            outside_game: self.outside_game.clone(),
            companion_used: self.companion_used.clone(),
            pending_command_zone: self.pending_command_zone.clone(),
            pending_enter_copy: self.pending_enter_copy.clone(),
            copy_art: self.copy_art.clone(),
            pending_retarget: self.pending_retarget,
            blocked_attackers: self.blocked_attackers.clone(),
            loop_recorder: self.loop_recorder.clone(),
            loop_detector: self.loop_detector.clone(),
            stage: self.stage.clone(),
            decision_log: self.decision_log.clone(),
            pending_request: self.pending_request.clone(),
            pending_cast: self.pending_cast.clone(),
            cast_checkpoint: self.cast_checkpoint.clone(),
            pending_activation: self.pending_activation.clone(),
            activation_sacrifice: self.activation_sacrifice.clone(),
            activation_crew: self.activation_crew.clone(),
            pending_optional: self.pending_optional,
            optional_accepted: self.optional_accepted,
            log_events: self.log_events.clone(),
        }
    }
}

impl Game {
    pub fn new(
        config: FormatConfig,
        seat_decks: Vec<SeatDeck>,
        seed: u64,
        catalog: Arc<dyn CardCatalog>,
    ) -> Result<Self, DecisionError> {
        let player_count = config.player_count;
        if seat_decks.len() != player_count || player_count == 0 {
            return Err(DecisionError::InvalidDecision(
                "Deck count does not match player count".to_string(),
            ));
        }

        let mut rng = Rng::seed_from_u64(seed);
        let starting_player = rng.next_bounded(player_count as u64) as usize;
        let mut players = Vec::with_capacity(player_count);
        let mut next_group_id = 1u64;

        for (seat, seat_deck) in seat_decks.iter().enumerate() {
            let deck = &seat_deck.main;
            let mut player = PlayerState::new(seat, config.starting_life.clone());

            let mut counted: Vec<(ObjectState, Qty)> = Vec::new();
            for card_id in deck {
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
            companions: seat_decks.iter().map(|d| d.companion.clone()).collect(),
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
            attacks: Vec::new(),
            blocks: Vec::new(),
            combat_damage_events: Vec::new(),
            stack_just_resolved: false,
            game_events: Vec::new(),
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
            replacement_effects: Vec::new(),
            next_effect_id: 1,
            next_replacement_id: 1,
            next_timestamp: 1,
            characteristics_generation: 1,
            characteristics_cache: std::cell::RefCell::new(CharacteristicsCache::default()),
            pending_replacement: None,
            commander_casts: Vec::new(),
            commander_damage: Vec::new(),
            commander_declined: Vec::new(),
            outside_game: UnorderedZone::new(),
            companion_used: vec![false; player_count],
            pending_command_zone: None,
            pending_enter_copy: None,
            copy_art: Vec::new(),
            pending_retarget: None,
            blocked_attackers: std::collections::HashSet::new(),
            loop_recorder: crate::loops::LoopRecorder::default(),
            loop_detector: crate::loops::MandatoryLoopDetector::new(),
            stage: GameStage::Mulligan,
            decision_log: Vec::new(),
            pending_request: None,
            pending_cast: None,
            cast_checkpoint: None,
            pending_activation: None,
            activation_sacrifice: None,
            activation_crew: None,
            pending_optional: None,
            optional_accepted: None,
            log_events: Vec::new(),
        };

        game.place_commanders();
        game.place_companions();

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
        self.characteristics_generation = self.characteristics_generation.wrapping_add(1);
        if let Ok(mut cache) = self.characteristics_cache.try_borrow_mut() {
            cache.entries.clear();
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

    /// Computes characteristics for a group applying the Comprehensive Rules layer system (Rule 613).
    /// Uses the characteristics cache for battlefield groups.
    pub fn compute_characteristics(&self, group: &Group) -> ComputedCharacteristics {
        if self.battlefield.groups.iter().any(|g| g.id == group.id) {
            if let Ok(cache) = self.characteristics_cache.try_borrow() {
                if cache.generation == self.characteristics_generation
                    && cache.battlefield_len == self.battlefield.groups.len()
                    && cache.effects_len == self.continuous_effects.len()
                    && self.life_matches(&cache.life)
                {
                    if let Some(cached) = cache.entries.get(&group.id) {
                        return cached.clone();
                    }
                }
            }

            let all = crate::layers::compute_battlefield_characteristics(
                &self.battlefield.groups,
                &self.continuous_effects,
                self.catalog.as_ref(),
                &self.life_totals(),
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

            result
        } else {
            crate::layers::compute_characteristics(
                group,
                &self.battlefield.groups,
                &self.continuous_effects,
                self.catalog.as_ref(),
                &self.life_totals(),
            )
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
        self.compute_characteristics(group).controller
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

    pub fn draw_cards(&mut self, seat: usize, count: usize) {
        let step_pattern = match self.step {
            Step::Upkeep => Some(mtg_ir::trigger::StepPattern::BeginningOfUpkeep),
            Step::Draw => Some(mtg_ir::trigger::StepPattern::BeginningOfDraw),
            Step::PreCombatMain => Some(mtg_ir::trigger::StepPattern::BeginningOfPreCombatMain),
            Step::PostCombatMain => Some(mtg_ir::trigger::StepPattern::BeginningOfPostCombatMain),
            Step::EndStep => Some(mtg_ir::trigger::StepPattern::BeginningOfEndStep),
            _ => None,
        };
        self.apply_and_execute_event(PendingEvent::Draw {
            player: seat,
            count,
            step: step_pattern,
            action: None,
        });
    }

    pub fn raw_draw_cards(&mut self, seat: usize, count: usize) {
        if count == 0 || self.players[seat].lost {
            return;
        }
        let mut remaining = count;
        while remaining > 0 {
            // A commander that would be drawn into its owner's hand may go to the command zone
            // instead, which its owner chooses (rule 903.9b). The rest of the draw waits.
            let Some((above, commander)) = self.commander_in_top_of_library(seat, remaining) else {
                break;
            };
            self.draw_plain(seat, above);
            remaining -= above;
            let event = PendingEvent::ZoneChange {
                object: commander,
                from: ZoneId::Library(seat),
                to: ZoneId::Hand(seat),
                qty: Qty::ONE,
            };
            if self.intercept_commander_zone_change(event).is_some() {
                self.draw_plain(seat, 1);
            } else {
                if let Some(pending) = self.pending_command_zone.as_mut() {
                    pending.draw_remaining = Some(remaining - 1);
                }
                return;
            }
            remaining -= 1;
        }
        self.draw_plain(seat, remaining);
    }

    /// Draws cards from the top of a library into a hand, with no commander question.
    fn draw_plain(&mut self, seat: usize, count: usize) {
        if count == 0 {
            return;
        }
        let mut next_gid = self.next_group_id;
        let drawn = self.players[seat].library.pop_top(count, || {
            let id = GroupId(next_gid);
            next_gid += 1;
            id
        });
        self.next_group_id = next_gid;
        let total_drawn = drawn.iter().fold(Qty::ZERO, |acc, g| acc + &g.qty);
        if total_drawn < Qty::from(count) {
            self.players[seat].drew_from_empty = true;
        }

        let mut card_ids = Vec::new();
        for group in drawn {
            let gid = self.gen_group_id();
            if let ObjectKind::Card(ref cid) = group.state.kind {
                card_ids.push(cid.clone());
            }
            self.players[seat]
                .hand
                .insert(group.state, group.qty, false, gid);
        }

        // A counted group of equal cards still counts every card in it.
        let total = total_drawn.to_usize().unwrap_or(card_ids.len());
        self.note_drawn(seat, card_ids, total);
    }

    /// Records that cards were drawn: the count of the turn, the log and the draw event.
    pub(crate) fn note_drawn(&mut self, seat: usize, card_ids: Vec<String>, total: usize) {
        if total > 0 {
            self.players[seat].cards_drawn_this_turn += total;
            self.log_events.push(LogEvent::Draw {
                seat,
                count: total,
                card_ids,
            });
            self.game_events.push(GameEvent {
                kind: GameEventKind::DrawCard { player: seat },
                qty: Qty::from(total),
            });
        }
    }

    /// Whether a permanent can pay a {T} cost now: it is untapped, and a creature among them
    /// has been under its controller's control since the turn began or has haste (rule 302.6).
    pub fn can_pay_tap_cost(&self, group: &Group) -> bool {
        if group.state.tapped {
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

    pub fn get_card_def(&self, kind: &ObjectKind) -> Option<crate::catalog::CardDef> {
        match kind {
            ObjectKind::Card(id) => self.catalog.get(id),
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

    /// Advances the engine until a player decision is required or game is over.
    pub fn advance(&mut self) -> DecisionRequest {
        if let Some(ref req) = self.pending_request {
            return req.clone();
        }

        if let GameStage::Over(ref go) = self.stage {
            let req = DecisionRequest::GameOver(go.clone());
            self.pending_request = Some(req.clone());
            return req;
        }

        if let Some(go) = self.check_state_based_actions() {
            self.stage = GameStage::Over(go.clone());
            let req = DecisionRequest::GameOver(go);
            self.pending_request = Some(req.clone());
            return req;
        }
        // A state-based action may ask a question, such as which legendary permanent to keep.
        if let Some(ref req) = self.pending_request {
            return req.clone();
        }

        let player_count = self.players.len();

        // 1. Mulligan phase handling
        if self.stage == GameStage::Mulligan {
            loop {
                for i in 0..player_count {
                    let seat = (self.starting_player + i) % player_count;
                    let player = &self.players[seat];
                    if !player.lost && !player.declared_keep && !player.mulligan_pending {
                        let req = DecisionRequest::Mulligan {
                            seat,
                            mulligan_count: player.mulligan_count,
                        };
                        self.pending_request = Some(req.clone());
                        return req;
                    }
                }

                let redraw: Vec<usize> = (0..player_count)
                    .map(|i| (self.starting_player + i) % player_count)
                    .filter(|&seat| self.players[seat].mulligan_pending)
                    .collect();
                if redraw.is_empty() {
                    break;
                }
                for seat in redraw {
                    self.redraw_opening_hand(seat);
                    self.players[seat].mulligan_pending = false;
                }
            }

            for i in 0..player_count {
                let seat = (self.starting_player + i) % player_count;
                let owed = self.mulligans_owed(seat);

                if !self.players[seat].lost && owed > 0 && !self.players[seat].bottom_done {
                    let cards = self.players[seat]
                        .hand
                        .groups
                        .iter()
                        .map(|g| g.id)
                        .collect();
                    let req = DecisionRequest::LondonMulliganBottom {
                        seat,
                        count: owed,
                        cards,
                    };
                    self.pending_request = Some(req.clone());
                    return req;
                }
            }

            self.stage = GameStage::Play;
            self.turn_number = 1;
            self.active_player = self.starting_player;
            self.step = Step::Untap;
            self.phase = Phase::Beginning;
            self.lands_played_this_turn = 0;
            self.lands_arrived_this_turn.clear();
            self.has_drawn_this_turn = false;
            self.has_discarded_in_cleanup = false;
            self.consecutive_passes = 0;
            self.priority_player = None;
            for g in &mut self.battlefield.groups {
                g.state.activations_this_turn.clear();
                g.state.loyalty_activated_this_turn = false;
                g.state.triggers_this_turn.clear();
            }
            self.log_events.push(LogEvent::TurnStart {
                turn_number: 1,
                active_player: self.starting_player,
            });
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

            match self.step {
                Step::Untap => {
                    let active = self.active_player;
                    let matching_ids: Vec<GroupId> = self
                        .battlefield
                        .groups
                        .iter()
                        .filter(|g| self.effective_controller(g) == active)
                        .map(|g| g.id)
                        .collect();
                    for group in &mut self.battlefield.groups {
                        if matching_ids.contains(&group.id) {
                            // A stun counter is removed instead of untapping (rule 122.1d).
                            let stun = group
                                .state
                                .counters
                                .get(&mtg_ir::obj_ref::CounterKind::Stun)
                                .cloned();
                            match stun {
                                Some(n) if n > Qty::ZERO && group.state.tapped => {
                                    let next = &n - &Qty::ONE;
                                    if next.is_zero() {
                                        group
                                            .state
                                            .counters
                                            .remove(&mtg_ir::obj_ref::CounterKind::Stun);
                                    } else {
                                        group
                                            .state
                                            .counters
                                            .insert(mtg_ir::obj_ref::CounterKind::Stun, next);
                                    }
                                }
                                _ => group.state.tapped = false,
                            }
                            group.state.summoning_sick = false;
                        }
                    }
                    self.battlefield.merge_equal_unpinned();
                    self.step = Step::Upkeep;
                    self.phase = Phase::Beginning;
                    self.check_step_triggers(Step::Upkeep);
                    self.priority_player = Some(self.active_player);
                    self.consecutive_passes = 0;
                    continue;
                }
                Step::Upkeep => {
                    let seat = self.priority_player.unwrap_or(self.active_player);
                    return self.priority_request_or_triggers(seat);
                }
                Step::Draw => {
                    let skips_draw = self.turn_number == 1
                        && self.active_player == self.starting_player
                        && player_count == 2;

                    if !skips_draw
                        && !self.has_drawn_this_turn
                        && !self.players[self.active_player].lost
                    {
                        self.draw_cards(self.active_player, 1);
                        self.has_drawn_this_turn = true;
                    }

                    if let Some(go) = self.check_state_based_actions() {
                        self.stage = GameStage::Over(go.clone());
                        let req = DecisionRequest::GameOver(go);
                        self.pending_request = Some(req.clone());
                        return req;
                    }
                    if let Some(ref req) = self.pending_request {
                        return req.clone();
                    }

                    let seat = self.priority_player.unwrap_or(self.active_player);
                    return self.priority_request_or_triggers(seat);
                }
                Step::PreCombatMain | Step::PostCombatMain => {
                    let seat = self.priority_player.unwrap_or(self.active_player);
                    return self.priority_request_or_triggers(seat);
                }
                Step::BeginningOfCombat => {
                    self.declared_attackers_this_step = false;
                    self.declared_blockers_this_step = false;
                    self.blockers_declared_by.clear();
                    self.first_strike_damage_done = false;
                    self.regular_damage_done = false;
                    self.damage_assignments = None;
                    let seat = self.priority_player.unwrap_or(self.active_player);
                    return self.priority_request_or_triggers(seat);
                }
                Step::DeclareAttackers => {
                    if self.players[self.active_player].lost {
                        // Rule 800.4j: No declare attackers step occurs during a combat phase with no active player.
                        self.declared_attackers_this_step = true;
                        self.step = Step::EndOfCombat;
                        self.priority_player = None;
                        continue;
                    }
                    if !self.declared_attackers_this_step {
                        let active = self.active_player;
                        let mut legal_attackers = Vec::new();
                        for g in &self.battlefield.groups {
                            let chars = self.compute_characteristics(g);
                            if chars.controller == active && !g.state.tapped {
                                if chars
                                    .card_types
                                    .contains(&mtg_ir::card_type::CardType::Creature)
                                    && !chars.cant_attack
                                    && can_attack(g.state.summoning_sick, &chars.keywords)
                                {
                                    legal_attackers.push(g.id);
                                }
                            }
                        }

                        if legal_attackers.is_empty() {
                            // Rule 508.8: If no creatures are declared as attackers, skip the declare blockers
                            // and combat damage steps, and proceed to the end of combat step.
                            self.declared_attackers_this_step = true;
                            self.step = Step::EndOfCombat;
                            self.priority_player = None;
                            continue;
                        }

                        let mut defenders: Vec<crate::combat::AttackTarget> = (0..player_count)
                            .filter(|&s| s != self.active_player && !self.players[s].lost)
                            .map(crate::combat::AttackTarget::Player)
                            .collect();

                        for g in &self.battlefield.groups {
                            let chars = self.compute_characteristics(g);
                            if chars.card_types.contains(&CardType::Planeswalker) {
                                let ctrl = self.effective_controller(g);
                                if ctrl != self.active_player && !self.players[ctrl].lost {
                                    defenders.push(crate::combat::AttackTarget::Planeswalker(g.id));
                                }
                            }
                            if chars.card_types.contains(&CardType::Battle) {
                                if let Some(protector) = g.state.protector {
                                    if protector != self.active_player
                                        && !self.players[protector].lost
                                    {
                                        defenders.push(crate::combat::AttackTarget::Battle(g.id));
                                    }
                                }
                            }
                        }

                        let req = DecisionRequest::DeclareAttackers {
                            seat: self.active_player,
                            legal_attackers,
                            defenders,
                        };
                        self.pending_request = Some(req.clone());
                        return req;
                    }

                    let seat = self.priority_player.unwrap_or(self.active_player);
                    return self.priority_request_or_triggers(seat);
                }
                Step::DeclareBlockers => {
                    if !self.declared_blockers_this_step {
                        // Each player being attacked declares blockers in turn, starting after
                        // the active player (rules 509.1 and 802.4).
                        if let Some(req) = self.next_block_request() {
                            self.pending_request = Some(req.clone());
                            return req;
                        }
                        self.declared_blockers_this_step = true;
                        self.priority_player = Some(self.active_player);
                        continue;
                    }

                    let seat = self.priority_player.unwrap_or(self.active_player);
                    return self.priority_request_or_triggers(seat);
                }
                Step::FirstStrikeCombatDamage => {
                    if !self.first_strike_damage_done {
                        if let Some(req) = self.damage_assignment_request(true) {
                            self.pending_request = Some(req.clone());
                            return req;
                        }
                        self.perform_combat_damage(true);
                        self.first_strike_damage_done = true;
                        if let Some(go) = self.check_state_based_actions() {
                            self.stage = GameStage::Over(go.clone());
                            let req = DecisionRequest::GameOver(go);
                            self.pending_request = Some(req.clone());
                            return req;
                        }
                        if let Some(ref req) = self.pending_request {
                            return req.clone();
                        }
                    }
                    let seat = self.priority_player.unwrap_or(self.active_player);
                    return self.priority_request_or_triggers(seat);
                }
                Step::CombatDamage => {
                    if !self.regular_damage_done {
                        if let Some(req) = self.damage_assignment_request(false) {
                            self.pending_request = Some(req.clone());
                            return req;
                        }
                        self.perform_combat_damage(false);
                        self.regular_damage_done = true;
                        if let Some(go) = self.check_state_based_actions() {
                            self.stage = GameStage::Over(go.clone());
                            let req = DecisionRequest::GameOver(go);
                            self.pending_request = Some(req.clone());
                            return req;
                        }
                        if let Some(ref req) = self.pending_request {
                            return req.clone();
                        }
                    }
                    let seat = self.priority_player.unwrap_or(self.active_player);
                    return self.priority_request_or_triggers(seat);
                }
                Step::EndOfCombat | Step::EndStep => {
                    let seat = self.priority_player.unwrap_or(self.active_player);
                    return self.priority_request_or_triggers(seat);
                }
                Step::Cleanup => {
                    let hand_count = if self.players[self.active_player].lost {
                        0
                    } else {
                        self.players[self.active_player]
                            .hand
                            .total_count()
                            .to_usize()
                            .unwrap_or(0)
                    };
                    // Rule 402.2: the maximum hand size comes from the game configuration.
                    let max_hand = self.config.max_hand_size;
                    if hand_count > max_hand && !self.has_discarded_in_cleanup {
                        let excess = hand_count - max_hand;
                        let cards = self.players[self.active_player]
                            .hand
                            .groups
                            .iter()
                            .map(|g| g.id)
                            .collect();
                        let req = DecisionRequest::DiscardToHandSize {
                            seat: self.active_player,
                            count: excess,
                            cards,
                        };
                        self.pending_request = Some(req.clone());
                        return req;
                    }

                    // Rule 514.2: Damage wears off and until end of turn effects end
                    let expired_control_effects: std::collections::HashSet<
                        crate::continuous::EffectId,
                    > = self
                        .continuous_effects
                        .iter()
                        .filter(|e| {
                            e.duration == mtg_ir::continuous::EffectDuration::UntilEndOfTurn
                                && matches!(
                                    e.modification,
                                    mtg_ir::continuous::ContinuousModification::ChangeController(_)
                                )
                        })
                        .map(|e| e.id)
                        .collect();
                    let expired_ids: std::collections::HashSet<crate::continuous::EffectId> = self
                        .continuous_effects
                        .iter()
                        .filter(|e| {
                            e.duration == mtg_ir::continuous::EffectDuration::UntilEndOfTurn
                        })
                        .map(|e| e.id)
                        .collect();
                    self.continuous_effects.retain(|e| {
                        e.duration != mtg_ir::continuous::EffectDuration::UntilEndOfTurn
                    });
                    self.replacement_effects.retain(|e| {
                        e.duration != mtg_ir::continuous::EffectDuration::UntilEndOfTurn
                    });
                    if !expired_ids.is_empty() {
                        self.bump_characteristics_generation();
                    }

                    // Rule 800.4c: when a control effect ends and the default controller left, the object is exiled.
                    let exiled_ids: Vec<GroupId> = self
                        .battlefield
                        .groups
                        .iter()
                        .filter(|g| self.players[self.effective_controller(g)].lost)
                        .map(|g| g.id)
                        .collect();
                    for gid in exiled_ids {
                        if let Some(pos) = self.battlefield.groups.iter().position(|g| g.id == gid)
                        {
                            let g = self.battlefield.groups.remove(pos);
                            let mut state = g.state;
                            state.become_new_object();
                            self.exile.insert(state, g.qty, false, gid);
                        }
                    }

                    for g in &mut self.battlefield.groups {
                        g.state.marked_damage = 0;
                        g.state.deathtouch_damage = false;
                        if g.state
                            .applied_effects
                            .iter()
                            .any(|id| expired_control_effects.contains(id))
                        {
                            g.state.summoning_sick = true;
                        }
                        g.state
                            .applied_effects
                            .retain(|id| !expired_ids.contains(id));
                        g.state.attacking = None;
                        g.state.blocking = None;
                        g.state.triggers_this_turn.clear();
                    }
                    self.delayed_triggers.retain(|dt| !dt.until_end_of_turn);
                    self.granted_triggers.retain(|gt| !gt.until_end_of_turn);
                    self.battlefield.merge_equal_unpinned();
                    self.attacks.clear();
                    self.blocks.clear();
                    self.blocked_attackers.clear();

                    // Empty all mana pools and reset per-turn counters
                    for p in &mut self.players {
                        p.mana_pool.empty();
                        p.spells_cast_this_turn = 0;
                        p.cards_drawn_this_turn = 0;
                    }

                    // Turn transition
                    let old_active = self.active_player;
                    let new_active = self.next_alive(old_active);
                    self.active_player = new_active;

                    // Rule 800.4m: Expire UntilYourNextTurn effects for skipped players who left, and for the new active player
                    let mut expired_seats = Vec::new();
                    let player_count = self.players.len();
                    let mut curr = (old_active + 1) % player_count;
                    while curr != new_active {
                        if self.players[curr].lost {
                            expired_seats.push(curr);
                        }
                        curr = (curr + 1) % player_count;
                    }
                    expired_seats.push(new_active);

                    let expired_turn_ids: std::collections::HashSet<crate::continuous::EffectId> =
                        self.continuous_effects
                            .iter()
                            .filter(|e| {
                                e.duration == mtg_ir::continuous::EffectDuration::UntilYourNextTurn
                                    && expired_seats.contains(&e.controller)
                            })
                            .map(|e| e.id)
                            .collect();
                    self.continuous_effects.retain(|e| {
                        !(e.duration == mtg_ir::continuous::EffectDuration::UntilYourNextTurn
                            && expired_seats.contains(&e.controller))
                    });
                    self.replacement_effects.retain(|e| {
                        !(e.duration == mtg_ir::continuous::EffectDuration::UntilYourNextTurn
                            && expired_seats.contains(&e.controller))
                    });
                    if !expired_turn_ids.is_empty() {
                        self.bump_characteristics_generation();
                    }
                    // Every turn has its own number (rule 500.1), not every round.
                    self.turn_number += 1;
                    self.step = Step::Untap;
                    self.phase = Phase::Beginning;
                    self.lands_played_this_turn = 0;
                    self.lands_arrived_this_turn.clear();
                    self.has_drawn_this_turn = false;
                    self.has_discarded_in_cleanup = false;
                    self.consecutive_passes = 0;
                    self.priority_player = None;
                    for g in &mut self.battlefield.groups {
                        g.state.activations_this_turn.clear();
                        g.state.loyalty_activated_this_turn = false;
                        g.state.triggers_this_turn.clear();
                    }
                    self.log_events.push(LogEvent::TurnStart {
                        turn_number: self.turn_number,
                        active_player: self.active_player,
                    });
                    continue;
                }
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
        }
    }

    pub(crate) fn priority_request_or_triggers(&mut self, seat: usize) -> DecisionRequest {
        self.collect_triggers();
        if let Some(req) = self.process_pending_triggers_apnap() {
            self.pending_request = Some(req.clone());
            return req;
        }
        let req = self.priority_request(seat);
        self.pending_request = Some(req.clone());
        req
    }

    pub fn matches_filter_static(&self, group: &Group, filter: &Filter, viewer: usize) -> bool {
        let chars = self.compute_characteristics(group);
        crate::layers::chars_match_filter(
            &chars,
            group,
            filter,
            group.id,
            viewer,
            &self.battlefield.groups,
        )
    }

    pub fn matches_static_ability_filter(
        &self,
        group: &Group,
        filter: &Filter,
        source_id: GroupId,
        viewer: usize,
    ) -> bool {
        let chars = self.compute_characteristics(group);
        crate::layers::chars_match_filter(
            &chars,
            group,
            filter,
            source_id,
            viewer,
            &self.battlefield.groups,
        )
    }

    /// Evaluates a filter against one object, including mana value, power and toughness
    /// comparisons. `viewer` is the seat that "you control" refers to.
    pub fn state_matches_filter(
        &self,
        state: &ObjectState,
        filter: &Filter,
        viewer: usize,
    ) -> bool {
        match filter {
            Filter::SelfRef => true,
            Filter::DealtDamageThisTurn => state.marked_damage > 0,
            Filter::ControlledByPlayer(p) => state.controller.0 == *p,
            Filter::And(filters) => filters
                .iter()
                .all(|f| self.state_matches_filter(state, f, viewer)),
            Filter::Or(filters) => filters
                .iter()
                .any(|f| self.state_matches_filter(state, f, viewer)),
            Filter::Not(inner) => !self.state_matches_filter(state, inner, viewer),
            Filter::PropertyCompare { prop, cmp, value } => {
                let Value::Fixed(wanted) = &**value else {
                    return false;
                };
                let wanted = wanted.to_i64().unwrap_or(0);
                cmp.compare_i64(self.get_object_property(state, prop.clone()), wanted)
            }
            leaf => {
                let Some(def) = self.get_card_def(&state.kind) else {
                    return false;
                };
                let colors = match &state.kind {
                    ObjectKind::Token(t) => t.colors.clone(),
                    ObjectKind::Card(_) => def
                        .active_face(state)
                        .mana_cost
                        .as_ref()
                        .map(|c| c.colors())
                        .unwrap_or_default(),
                    ObjectKind::Ability(_) => Vec::new(),
                };
                leaf.matches_static(
                    &def.active_face(state).card_types,
                    &def.active_face(state).supertypes,
                    &def.active_face(state).subtypes,
                    &colors,
                    state.tapped,
                    state.controller.0 == viewer,
                )
            }
        }
    }

    /// Whether an ability on the stack matches a filter. "Triggered ability" and "activated
    /// ability" are told apart here, because they depend on how the ability got on the stack.
    fn stack_ability_matches(&self, state: &ObjectState, filter: &Filter, viewer: usize) -> bool {
        match filter {
            Filter::TriggeredAbility | Filter::ActivatedAbility => {
                let ObjectKind::Ability(ab) = &state.kind else {
                    return false;
                };
                let triggered = ab.kind == AbilityKind::Triggered;
                triggered == matches!(filter, Filter::TriggeredAbility)
            }
            Filter::And(parts) => parts
                .iter()
                .all(|f| self.stack_ability_matches(state, f, viewer)),
            Filter::Or(parts) => parts
                .iter()
                .any(|f| self.stack_ability_matches(state, f, viewer)),
            Filter::Not(inner) => !self.stack_ability_matches(state, inner, viewer),
            other => self.state_matches_filter(state, other, viewer),
        }
    }

    pub fn get_legal_target_choices(
        &self,
        seat: usize,
        filter: &TargetFilter,
    ) -> Vec<TargetChoice> {
        self.get_legal_target_choices_from(seat, filter, None)
    }

    /// Legal targets for a spell or ability. `source` is the object the target is chosen for,
    /// which "another" in the filter excludes; without it every object is its own source.
    pub fn get_legal_target_choices_from(
        &self,
        seat: usize,
        filter: &TargetFilter,
        source: Option<GroupId>,
    ) -> Vec<TargetChoice> {
        let mut choices = Vec::new();
        match filter {
            TargetFilter::AnyTarget => {
                for g in &self.battlefield.groups {
                    let chars = self.compute_characteristics(g);
                    if chars.card_types.contains(&CardType::Creature)
                        || chars.card_types.contains(&CardType::Planeswalker)
                        || chars.card_types.contains(&CardType::Battle)
                    {
                        let is_opp = chars.controller != seat;
                        if !is_untargetable_by(&chars.keywords, is_opp) {
                            choices.push(TargetChoice::Object(g.id));
                        }
                    }
                }
                for s in 0..self.players.len() {
                    if !self.players[s].lost {
                        choices.push(TargetChoice::Player(PlayerId(s)));
                    }
                }
            }
            TargetFilter::Player => {
                for s in 0..self.players.len() {
                    if !self.players[s].lost {
                        choices.push(TargetChoice::Player(PlayerId(s)));
                    }
                }
            }
            TargetFilter::Opponent => {
                for s in 0..self.players.len() {
                    if s != seat && !self.players[s].lost {
                        choices.push(TargetChoice::Player(PlayerId(s)));
                    }
                }
            }
            TargetFilter::Permanent(f) => {
                for g in &self.battlefield.groups {
                    if self.matches_static_ability_filter(g, f, source.unwrap_or(g.id), seat) {
                        let chars = self.compute_characteristics(g);
                        let is_opp = chars.controller != seat;
                        if !is_untargetable_by(&chars.keywords, is_opp) {
                            choices.push(TargetChoice::Object(g.id));
                        }
                    }
                }
            }
            TargetFilter::CardInYourGraveyard(f) => {
                for g in &self.players[seat].graveyard.runs {
                    if matches!(g.state.kind, ObjectKind::Card(_))
                        && self.state_matches_filter(&g.state, f, seat)
                    {
                        choices.push(TargetChoice::Object(g.id));
                    }
                }
            }
            TargetFilter::Spell(f) => {
                // A spell on the stack, not an ability, and never the spell that targets
                // (rule 115.5).
                for r in &self.stack.runs {
                    if Some(r.id) != source
                        && !matches!(r.state.kind, ObjectKind::Ability(_))
                        && self.state_matches_filter(&r.state, f, seat)
                    {
                        choices.push(TargetChoice::Object(r.id));
                    }
                }
            }
            TargetFilter::Ability(f) => {
                for r in &self.stack.runs {
                    if Some(r.id) != source
                        && matches!(r.state.kind, ObjectKind::Ability(_))
                        && self.stack_ability_matches(&r.state, f, seat)
                    {
                        choices.push(TargetChoice::Object(r.id));
                    }
                }
            }
            TargetFilter::PerOpponent(inner) => {
                for (other_seat, _) in self.players.iter().enumerate() {
                    if other_seat != seat {
                        let opp_filter = match &**inner {
                            TargetFilter::Permanent(f) => {
                                TargetFilter::Permanent(Filter::And(vec![
                                    f.clone(),
                                    Filter::ControlledByPlayer(other_seat),
                                ]))
                            }
                            other => other.clone(),
                        };
                        choices.extend(self.get_legal_target_choices_from(
                            seat,
                            &opp_filter,
                            source,
                        ));
                    }
                }
            }
        }
        choices
    }

    fn redraw_opening_hand(&mut self, seat: usize) {
        let hand_groups = std::mem::take(&mut self.players[seat].hand.groups);
        let library_runs = std::mem::take(&mut self.players[seat].library.runs);
        let mut counted: Vec<(ObjectState, Qty)> = Vec::new();
        let all = hand_groups
            .into_iter()
            .map(|g| (g.state, g.qty))
            .chain(library_runs.into_iter().map(|g| (g.state, g.qty)));
        for (state, qty) in all {
            if let Some(entry) = counted.iter_mut().find(|(s, _)| *s == state) {
                entry.1 += &qty;
            } else {
                counted.push((state, qty));
            }
        }

        for (state, qty) in self.rng.shuffle_multiset(counted) {
            let gid = self.gen_group_id();
            self.players[seat]
                .library
                .push_bottom(Group::new(gid, qty, state));
        }

        self.draw_cards(seat, self.config.starting_hand_size);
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

    fn mulligans_owed(&self, seat: usize) -> usize {
        let taken = self.players[seat].mulligan_count as usize;
        let is_first_free = match self.config.free_mulligan {
            FreeMulligan::Never => false,
            FreeMulligan::Multiplayer => self.players.len() > 2,
            FreeMulligan::Always => true,
        };
        let owed = if is_first_free {
            taken.saturating_sub(1)
        } else {
            taken
        };
        let hand = self.players[seat]
            .hand
            .total_count()
            .to_usize()
            .unwrap_or(0);
        owed.min(hand)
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
        pinned
    }

    fn validate_hand_picks(
        &self,
        seat: usize,
        ids: &[GroupId],
        allowed: &[GroupId],
        expected: usize,
    ) -> Result<(), DecisionError> {
        if ids.len() != expected {
            return Err(DecisionError::InvalidDecision(format!(
                "Expected {expected} cards, got {}",
                ids.len()
            )));
        }
        let mut wanted: std::collections::BTreeMap<GroupId, usize> =
            std::collections::BTreeMap::new();
        for id in ids {
            if !allowed.contains(id) {
                return Err(DecisionError::ObjectNotFound(id.0));
            }
            *wanted.entry(*id).or_insert(0) += 1;
        }
        for (id, n) in wanted {
            let group = self.players[seat]
                .hand
                .find(id)
                .ok_or(DecisionError::ObjectNotFound(id.0))?;
            if group.qty < Qty::from(n) {
                return Err(DecisionError::InsufficientQuantity);
            }
        }
        Ok(())
    }

    pub fn submit(&mut self, decision: Decision) -> Result<(), DecisionError> {
        let saved_ids = self.next_group_id;
        let saved_log_len = self.log_events.len();
        let old_req = self.pending_request.clone();
        // Recording decisions and concessions do not answer the pending request.
        let answers_request = !matches!(
            decision,
            Decision::StartRecording | Decision::StopRecording | Decision::Concede { .. }
        );
        let result = self.apply(decision);
        match result {
            Ok(()) => {
                if answers_request && self.pending_request == old_req {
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
        if !matches!(decision, Decision::PassPriority) {
            self.loop_detector.reset();
        }

        match decision {
            Decision::Concede { seat } => {
                if seat >= self.players.len() || self.players[seat].lost {
                    return Err(DecisionError::InvalidDecision(
                        "Player has already lost or seat is invalid".to_string(),
                    ));
                }
                self.players[seat].lost = true;
                self.log_events.push(LogEvent::PlayerLoss {
                    seat,
                    reason: "Conceded".to_string(),
                });
                self.decision_log.push(Decision::Concede { seat });

                self.player_leaves_game(seat);

                // Check victory condition
                let alive: Vec<usize> = self
                    .players
                    .iter()
                    .enumerate()
                    .filter(|(_, p)| !p.lost)
                    .map(|(i, _)| i)
                    .collect();

                if alive.len() == 1 && self.players.len() > 1 {
                    let winner = alive[0];
                    let go = GameOver {
                        winner: Some(winner),
                        reason: format!("Seat {} won: all other players lost.", winner + 1),
                    };
                    self.stage = GameStage::Over(go.clone());
                    self.pending_request = Some(DecisionRequest::GameOver(go));
                } else if alive.is_empty() {
                    let go = GameOver {
                        winner: None,
                        reason: "Game drawn: all players lost simultaneously.".to_string(),
                    };
                    self.stage = GameStage::Over(go.clone());
                    self.pending_request = Some(DecisionRequest::GameOver(go));
                }
                Ok(())
            }
            Decision::StartRecording => self.start_recording(),
            Decision::StopRecording => self.stop_recording(),
            Decision::RepeatRecorded { times } => self.repeat_recorded(times),
            Decision::Keep => {
                let req = self.pending_request.as_ref().ok_or_else(|| {
                    DecisionError::InvalidDecision("No pending request".to_string())
                })?;
                match req {
                    DecisionRequest::Mulligan { seat, .. } => {
                        let seat = *seat;
                        self.players[seat].declared_keep = true;
                        self.decision_log.push(Decision::Keep);
                        self.log_events.push(LogEvent::Keep { seat });
                        Ok(())
                    }
                    _ => Err(DecisionError::InvalidDecision(
                        "Keep is only valid during mulligan declaration".to_string(),
                    )),
                }
            }
            Decision::Mulligan => {
                let req = self.pending_request.as_ref().ok_or_else(|| {
                    DecisionError::InvalidDecision("No pending request".to_string())
                })?;
                match req {
                    DecisionRequest::Mulligan { seat, .. } => {
                        let seat = *seat;
                        if self.players[seat].mulligan_count as usize
                            >= self.config.starting_hand_size
                        {
                            return Err(DecisionError::InvalidDecision(
                                "No cards left to mulligan".to_string(),
                            ));
                        }
                        self.players[seat].mulligan_count += 1;
                        self.players[seat].mulligan_pending = true;

                        self.decision_log.push(Decision::Mulligan);
                        self.log_events.push(LogEvent::Mulligan {
                            seat,
                            count: self.players[seat].mulligan_count,
                        });
                        Ok(())
                    }
                    _ => Err(DecisionError::InvalidDecision(
                        "Mulligan is only valid during mulligan declaration".to_string(),
                    )),
                }
            }
            Decision::LondonMulliganBottom { card_ids } => {
                let req = self.pending_request.as_ref().ok_or_else(|| {
                    DecisionError::InvalidDecision("No pending request".to_string())
                })?;
                match req {
                    DecisionRequest::LondonMulliganBottom { seat, count, cards } => {
                        let seat = *seat;
                        let count = *count;
                        let cards = cards.clone();
                        self.validate_hand_picks(seat, &card_ids, &cards, count)?;

                        let mut card_identifiers = Vec::new();
                        for &gid in &card_ids {
                            let g = self.players[seat]
                                .hand
                                .find(gid)
                                .ok_or(DecisionError::ObjectNotFound(gid.0))?;
                            let cid = match &g.state.kind {
                                ObjectKind::Card(id) => id.clone(),
                                ObjectKind::Token(t) => t.name.clone(),
                                ObjectKind::Ability(ab) => ab
                                    .source_card_id
                                    .clone()
                                    .unwrap_or_else(|| "Ability".to_string()),
                            };
                            card_identifiers.push(cid);
                        }

                        for &gid in &card_ids {
                            let new_split_id = self.gen_group_id();
                            let split_group = self.players[seat]
                                .hand
                                .split_off(gid, &Qty::ONE, new_split_id)
                                .ok_or(DecisionError::ObjectNotFound(gid.0))?;

                            self.lki
                                .record(gid, split_group.state.clone(), ZoneId::Hand(seat));
                            let new_gid = self.gen_group_id();
                            self.players[seat].library.push_bottom(Group::new(
                                new_gid,
                                Qty::ONE,
                                split_group.state,
                            ));
                        }

                        self.players[seat].bottom_done = true;
                        self.decision_log
                            .push(Decision::LondonMulliganBottom { card_ids });
                        self.log_events.push(LogEvent::BottomCards {
                            seat,
                            count,
                            card_ids: card_identifiers,
                        });
                        Ok(())
                    }
                    _ => Err(DecisionError::InvalidDecision(
                        "LondonMulliganBottom is only valid during mulligan bottoming".to_string(),
                    )),
                }
            }
            Decision::CancelCast => {
                let req = self.pending_request.as_ref().ok_or_else(|| {
                    DecisionError::InvalidDecision("No pending request".to_string())
                })?;
                if !req.cancellable() {
                    return Err(DecisionError::InvalidDecision(
                        "Cannot cancel a mandatory choice".to_string(),
                    ));
                }
                // Backing out of a question about an activation's cost: nothing was paid.
                if let Some((_, prior_request)) = self.pending_activation.take() {
                    self.pending_request = Some(prior_request);
                    self.activation_sacrifice = None;
                    self.activation_crew = None;
                    self.decision_log.push(Decision::CancelCast);
                    return Ok(());
                }
                if self.pending_cast.is_none() {
                    return Err(DecisionError::InvalidDecision(
                        "No spell is being cast".to_string(),
                    ));
                }
                let checkpoint = self.cast_checkpoint.take().ok_or_else(|| {
                    DecisionError::InvalidDecision("This cast cannot be undone".to_string())
                })?;
                let log = std::mem::take(&mut self.decision_log);
                *self = *checkpoint;
                self.decision_log = log;
                self.pending_activation = None;
                self.activation_sacrifice = None;
                self.activation_crew = None;
                self.decision_log.push(Decision::CancelCast);
                Ok(())
            }
            Decision::PassPriority => {
                let req = self.pending_request.as_ref().ok_or_else(|| {
                    DecisionError::InvalidDecision("No pending request".to_string())
                })?;
                match req {
                    DecisionRequest::Priority { seat, .. } => {
                        let current_seat = *seat;
                        self.pending_request = None;
                        let alive = self.players.iter().filter(|p| !p.lost).count();
                        self.consecutive_passes += 1;
                        self.decision_log.push(Decision::PassPriority);

                        if self.consecutive_passes >= alive {
                            self.consecutive_passes = 0;

                            // Rule 117.4: If the stack is not empty, the top object resolves!
                            if !self.stack.runs.is_empty() {
                                self.resolve_top_of_stack();
                                self.release_pins();
                                if let Some(go) = self.check_state_based_actions() {
                                    self.stage = GameStage::Over(go.clone());
                                    self.pending_request = Some(DecisionRequest::GameOver(go));
                                    return Ok(());
                                }
                                if self.pending_request.is_some() {
                                    return Ok(());
                                }
                                self.collect_triggers();
                                if let Some(req) = self.process_pending_triggers_apnap() {
                                    self.pending_request = Some(req);
                                    self.priority_player = Some(self.active_player);
                                    return Ok(());
                                }
                                self.priority_player = Some(self.active_player);
                                if self.check_mandatory_loop() {
                                    return Ok(());
                                }
                            } else {
                                // Stack is empty: advance to next step
                                for p in &mut self.players {
                                    p.mana_pool.empty();
                                }

                                if self.step == Step::DeclareBlockers {
                                    if self.has_first_strike_combatants() {
                                        self.step = Step::FirstStrikeCombatDamage;
                                    } else {
                                        self.step = Step::CombatDamage;
                                    }
                                    self.phase = self.step.phase();
                                    self.check_step_triggers(self.step);
                                    self.priority_player = Some(self.active_player);
                                } else if let Some(next_step) = self.step.next() {
                                    if self.step == Step::EndOfCombat {
                                        self.end_combat();
                                    }
                                    self.step = next_step;
                                    self.phase = self.step.phase();
                                    if self.step == Step::PreCombatMain {
                                        self.advance_sagas();
                                    }
                                    self.check_step_triggers(self.step);
                                    if self.step.receives_priority() {
                                        self.priority_player = Some(self.active_player);
                                    } else {
                                        self.priority_player = None;
                                    }
                                } else {
                                    self.step = Step::Cleanup;
                                    self.priority_player = None;
                                }
                            }
                        } else {
                            self.priority_player = Some(self.next_alive(current_seat));
                        }

                        Ok(())
                    }
                    _ => Err(DecisionError::InvalidDecision(
                        "PassPriority is only valid when holding priority".to_string(),
                    )),
                }
            }
            Decision::PlayLand { group_id } => {
                let req = self.pending_request.as_ref().ok_or_else(|| {
                    DecisionError::InvalidDecision("No pending request".to_string())
                })?;
                match req {
                    DecisionRequest::Priority { seat, actions, .. } => {
                        if !actions.contains(&PriorityAction::PlayLand { group_id }) {
                            return Err(DecisionError::InvalidDecision(
                                "Cannot play land right now or illegal land choice".to_string(),
                            ));
                        }
                        let seat = *seat;
                        let face_index = self.players[seat]
                            .hand
                            .find(group_id)
                            .and_then(|g| match &g.state.kind {
                                ObjectKind::Card(id) => self.catalog.get(id),
                                _ => None,
                            })
                            .and_then(|def| {
                                if def.layout == mtg_ir::CardLayout::ModalDfc {
                                    def.faces.iter().position(|f| f.is_land())
                                } else {
                                    None
                                }
                            })
                            .unwrap_or(0);
                        self.execute_play_land(seat, group_id, face_index)?;
                        self.decision_log.push(Decision::PlayLand { group_id });
                        Ok(())
                    }
                    _ => Err(DecisionError::InvalidDecision(
                        "PlayLand is only valid when priority permits land play".to_string(),
                    )),
                }
            }
            Decision::CastSpell { group_id } => {
                let req = self.pending_request.as_ref().ok_or_else(|| {
                    DecisionError::InvalidDecision("No pending request".to_string())
                })?;
                let DecisionRequest::Priority { seat, actions, .. } = req else {
                    return Err(DecisionError::InvalidDecision(
                        "CastSpell only valid with priority".to_string(),
                    ));
                };
                if !actions.contains(&PriorityAction::CastSpell { group_id }) {
                    return Err(DecisionError::InvalidDecision(
                        "Cannot cast spell right now".to_string(),
                    ));
                }

                let seat = *seat;
                let is_flashback = self.players[seat].graveyard.find(group_id).is_some();
                let card_id = if is_flashback {
                    self.players[seat]
                        .graveyard
                        .find(group_id)
                        .and_then(|g| match &g.state.kind {
                            ObjectKind::Card(id) => Some(id.clone()),
                            _ => None,
                        })
                } else {
                    // A card on an adventure is cast from exile (rule 715.3d).
                    self.players[seat]
                        .hand
                        .find(group_id)
                        .or_else(|| {
                            self.exile.find(group_id).filter(|g| {
                                g.state.on_an_adventure && g.state.owner == PlayerId(seat)
                            })
                        })
                        // A commander is cast from the command zone (rule 903.8).
                        .or_else(|| {
                            self.command.find(group_id).filter(|g| {
                                g.state.commander.is_some() && g.state.owner == PlayerId(seat)
                            })
                        })
                        .and_then(|g| match &g.state.kind {
                            ObjectKind::Card(id) => Some(id.clone()),
                            _ => None,
                        })
                }
                .ok_or(DecisionError::ObjectNotFound(group_id.0))?;

                let _def = self
                    .catalog
                    .get(&card_id)
                    .ok_or(DecisionError::ObjectNotFound(group_id.0))?;

                // The cast can be cancelled until the spell is on the stack: keep the game as
                // it is now, without its own log, which stays with the game.
                let mut checkpoint = self.clone();
                checkpoint.cast_checkpoint = None;
                checkpoint.decision_log = Vec::new();
                self.cast_checkpoint = Some(Box::new(checkpoint));

                self.pending_cast = Some(PendingCast {
                    seat,
                    spell_group_id: group_id,
                    chosen_targets: Vec::new(),
                    chosen_modes: Vec::new(),
                    x_value: None,
                    is_flashback,
                    kicker_paid: false,
                    sacrifice_done: false,
                    modes_chosen: false,
                    alternative_cost: None,
                    cost: ManaCost::default(),
                    activation: None,
                    face_index: None,
                    is_fused: false,
                    is_prototyped: false,
                });
                self.advance_cast(seat)?;
                self.decision_log.push(Decision::CastSpell { group_id });
                Ok(())
            }
            Decision::ChooseTargets { targets } => {
                let req = self.pending_request.as_ref().ok_or_else(|| {
                    DecisionError::InvalidDecision("No pending request".to_string())
                })?;
                let DecisionRequest::ChooseTargets {
                    seat,
                    spell_group_id,
                    targets: specs,
                    legal_choices,
                    ..
                } = req
                else {
                    return Err(DecisionError::InvalidDecision(
                        "Not choosing targets".to_string(),
                    ));
                };
                let seat = *seat;
                let spell_group_id = *spell_group_id;

                if targets.len() != specs.len() {
                    return Err(DecisionError::InvalidDecision(
                        "Wrong target count".to_string(),
                    ));
                }
                for (idx, target) in targets.iter().enumerate() {
                    if !legal_choices[idx].contains(target) {
                        return Err(DecisionError::InvalidDecision(
                            "Illegal target choice".to_string(),
                        ));
                    }
                }
                // One use of the word "target" cannot take the same object or player twice,
                // though two uses can (rule 601.2c). A counted pile holds several equal
                // objects, so one use may name it once for each object in it.
                let groups = mtg_ir::target::TargetSpec::slot_groups(specs);
                for (index, target) in targets.iter().enumerate() {
                    let times = (0..targets.len())
                        .filter(|&other| {
                            groups[other] == groups[index] && targets[other] == *target
                        })
                        .count();
                    let allowed = match target {
                        TargetChoice::Player(_) => 1,
                        TargetChoice::Object(gid) => self.objects_in_pile(*gid, times),
                    };
                    if times > allowed {
                        return Err(DecisionError::InvalidDecision(
                            "The same target cannot be chosen twice for one target".to_string(),
                        ));
                    }
                }

                self.decision_log.push(Decision::ChooseTargets {
                    targets: targets.clone(),
                });
                if let Some(copy) = self.pending_retarget.take() {
                    // New targets for a copy of a spell or ability (rule 707.10c).
                    if let Some(run) = self.stack.runs.iter_mut().find(|r| r.id == copy) {
                        run.state.targets = targets;
                    }
                    self.pending_request = None;
                    self.priority_player = Some(self.active_player);
                    self.consecutive_passes = 0;
                    if self.pending_resolution.is_some() {
                        self.continue_resolution();
                        self.release_pins();
                    }
                    return Ok(());
                }
                if let Some(pt) = self.pending_trigger.take() {
                    self.put_triggered_ability_on_stack_with_targets(pt, targets);
                    if let Some(req) = self.process_pending_triggers_apnap() {
                        self.pending_request = Some(req);
                    }
                    return Ok(());
                }
                if let Some(ref pending) = self.pending_cast
                    && let Some(ref act) = pending.activation
                {
                    let (act_gid, act_idx, act_qty) =
                        (act.source_group_id, act.ability_index, act.qty.clone());
                    self.finish_activation(seat, act_gid, act_idx, act_qty, targets)?;
                    return Ok(());
                }
                self.finish_cast(seat, spell_group_id, targets)?;
                Ok(())
            }
            Decision::PayMana { auto } => {
                let (seat, cost) = match &self.pending_request {
                    Some(DecisionRequest::PayMana { seat, cost, .. }) => (*seat, cost.clone()),
                    _ => {
                        return Err(DecisionError::InvalidDecision(
                            "Not paying mana".to_string(),
                        ));
                    }
                };
                let pending = self
                    .pending_cast
                    .clone()
                    .ok_or_else(|| DecisionError::InvalidDecision("No pending cast".to_string()))?;

                if auto {
                    self.auto_pay_mana(seat, &cost, &pending.chosen_targets)?;
                } else if !self.players[seat].mana_pool.pay(&cost) {
                    return Err(DecisionError::InvalidDecision(
                        "Insufficient mana in pool".to_string(),
                    ));
                }

                self.decision_log.push(Decision::PayMana { auto });
                if let Some(activation) = pending.activation {
                    self.put_ability_on_stack(seat, activation, pending.chosen_targets)?;
                } else {
                    self.put_spell_on_stack(seat, pending.spell_group_id, pending.chosen_targets)?;
                }
                self.pending_cast = None;
                self.pending_request = None;
                Ok(())
            }
            Decision::ChooseColorChoice { choices } => {
                let req = self.pending_request.as_ref().ok_or_else(|| {
                    DecisionError::InvalidDecision("No pending request".to_string())
                })?;
                let DecisionRequest::ChooseColorChoice {
                    seat,
                    options,
                    amount,
                    mode,
                } = req
                else {
                    return Err(DecisionError::InvalidDecision(
                        "Not choosing colors".to_string(),
                    ));
                };
                let seat = *seat;
                let (options, amount, mode) = (options.clone(), amount.clone(), *mode);
                validate_color_choices(&choices, &options, &amount, mode)?;
                for (color, q) in &choices {
                    self.players[seat].mana_pool.add(*color, q);
                }
                self.decision_log
                    .push(Decision::ChooseColorChoice { choices });
                self.pending_request = None;
                if self.pending_cast.is_some() {
                    self.continue_payment()?;
                } else if self.pending_resolution.is_some() {
                    // The spell that asked goes on with its next effect.
                    self.continue_resolution();
                    self.release_pins();
                }
                Ok(())
            }
            Decision::ActivateAbility {
                group_id,
                ability_index,
                qty,
                color_choices,
            } => {
                let req = self.pending_request.as_ref().ok_or_else(|| {
                    DecisionError::InvalidDecision("No pending request".to_string())
                })?;
                let seat = match req {
                    DecisionRequest::Priority { seat, actions, .. } => {
                        if !actions.iter().any(|a| matches!(a, PriorityAction::ActivateAbility { group_id: g, ability_index: idx, .. } if *g == group_id && *idx == ability_index)) {
                            return Err(DecisionError::InvalidDecision("Cannot activate ability".to_string()));
                        }
                        *seat
                    }
                    DecisionRequest::PayMana {
                        seat,
                        mana_abilities,
                        ..
                    } => {
                        if !mana_abilities.iter().any(|a| matches!(a, PriorityAction::ActivateAbility { group_id: g, ability_index: idx, .. } if *g == group_id && *idx == ability_index)) {
                            return Err(DecisionError::InvalidDecision("Cannot activate ability".to_string()));
                        }
                        *seat
                    }
                    _ => {
                        return Err(DecisionError::InvalidDecision(
                            "Cannot activate ability now".to_string(),
                        ));
                    }
                };

                let group = self
                    .battlefield
                    .find(group_id)
                    .ok_or(DecisionError::ObjectNotFound(group_id.0))?
                    .clone();
                if group.qty < qty {
                    return Err(DecisionError::InsufficientQuantity);
                }

                if self.get_card_def(&group.state.kind).is_none() {
                    return Err(DecisionError::ObjectNotFound(group_id.0));
                }
                let abilities = self.abilities_in_play(&group);
                let ability = abilities.get(ability_index).ok_or_else(|| {
                    DecisionError::InvalidDecision("Ability not found".to_string())
                })?;
                let Ability::Activated {
                    costs,
                    effects,
                    is_mana_ability,
                    ..
                } = ability.clone()
                else {
                    return Err(DecisionError::InvalidDecision(
                        "Not an activated ability".to_string(),
                    ));
                };
                // A loyalty ability is never a mana ability (rule 605.1a).
                let is_mana_ability =
                    is_mana_ability && !costs.iter().any(|c| matches!(c, Cost::Loyalty(_)));

                // A sacrifice cost asks which permanent to sacrifice before anything is paid.
                let again = Decision::ActivateAbility {
                    group_id,
                    ability_index,
                    qty: qty.clone(),
                    color_choices: color_choices.clone(),
                };
                let asker = self.ability_asker(&group.state, ability, &[]);
                if self.begin_activation_sacrifice(seat, group_id, &costs, again.clone(), asker)? {
                    return Ok(());
                }
                if self.begin_activation_crew(seat, group_id, &costs, again)? {
                    return Ok(());
                }

                if !is_mana_ability {
                    let mut checkpoint = self.clone();
                    checkpoint.cast_checkpoint = None;
                    checkpoint.decision_log = Vec::new();
                    self.cast_checkpoint = Some(Box::new(checkpoint));

                    let mut targets = Vec::new();
                    for eff in &effects {
                        if let Some(spec) = eff.target_spec() {
                            targets.push(spec.clone());
                        }
                    }
                    let targets = self.expand_target_slots(seat, targets);

                    if !targets.is_empty() {
                        let mut legal_choices = Vec::new();
                        for spec in &targets {
                            legal_choices.push(self.get_legal_target_choices_from(
                                seat,
                                &spec.filter,
                                Some(group_id),
                            ));
                        }
                        let pending_act = PendingActivation {
                            source_group_id: group_id,
                            ability_index,
                            qty: qty.clone(),
                            ability: ability.clone(),
                            source_snapshot: ObjectSnapshot {
                                old_group_id: group_id,
                                state: group.state.clone(),
                                zone: ZoneId::Battlefield,
                                types: None,
                            },
                            chosen_modes: Vec::new(),
                            x_value: None,
                        };
                        let asker = self.ability_asker(
                            &pending_act.source_snapshot.state,
                            &pending_act.ability,
                            &[],
                        );
                        self.pending_cast = Some(PendingCast {
                            seat,
                            spell_group_id: group_id,
                            chosen_targets: Vec::new(),
                            chosen_modes: Vec::new(),
                            x_value: None,
                            is_flashback: false,
                            kicker_paid: false,
                            sacrifice_done: false,
                            modes_chosen: false,
                            alternative_cost: None,
                            cost: ManaCost::default(),
                            activation: Some(pending_act),
                            face_index: None,
                            is_fused: false,
                            is_prototyped: false,
                        });
                        self.pending_request = Some(DecisionRequest::ChooseTargets {
                            seat,
                            spell_group_id: group_id,
                            targets,
                            legal_choices,
                            current: Vec::new(),
                            cancellable: true,
                            source_name: asker.source_name,
                            text: asker.text,
                        });
                        self.decision_log.push(Decision::ActivateAbility {
                            group_id,
                            ability_index,
                            qty,
                            color_choices,
                        });
                        return Ok(());
                    }

                    // No targets: pay cost and move to stack
                    let pending_act = PendingActivation {
                        source_group_id: group_id,
                        ability_index,
                        qty: qty.clone(),
                        ability: ability.clone(),
                        source_snapshot: ObjectSnapshot {
                            old_group_id: group_id,
                            state: group.state.clone(),
                            zone: ZoneId::Battlefield,
                            types: None,
                        },
                        chosen_modes: Vec::new(),
                        x_value: None,
                    };
                    self.pending_cast = Some(PendingCast {
                        seat,
                        spell_group_id: group_id,
                        chosen_targets: Vec::new(),
                        chosen_modes: Vec::new(),
                        x_value: None,
                        is_flashback: false,
                        kicker_paid: false,
                        sacrifice_done: false,
                        modes_chosen: false,
                        alternative_cost: None,
                        cost: ManaCost::default(),
                        activation: Some(pending_act),
                        face_index: None,
                        is_fused: false,
                        is_prototyped: false,
                    });
                    self.finish_activation(seat, group_id, ability_index, qty.clone(), Vec::new())?;
                    self.decision_log.push(Decision::ActivateAbility {
                        group_id,
                        ability_index,
                        qty,
                        color_choices,
                    });
                    return Ok(());
                }

                // Check the player's color choices before anything is paid or moved.
                if is_mana_ability && let Some(choices) = &color_choices {
                    for eff in &effects {
                        if let Effect::AddMana {
                            mana:
                                ManaProduction::Flexible {
                                    amount,
                                    options,
                                    mode,
                                },
                            ..
                        } = eff
                        {
                            let context = self.ability_context(group_id, &group.state);
                            let total = &self.eval_context_value(amount, &context) * &qty;
                            validate_color_choices(choices, options, &total, *mode)?;
                        }
                    }
                }

                // Split off qty
                let new_split_id = self.gen_group_id();
                let mut split_group = self
                    .battlefield
                    .split_off(group_id, &qty, new_split_id)
                    .ok_or(DecisionError::ObjectNotFound(group_id.0))?;
                let source_state = split_group.state.clone();

                // Pay costs
                let mut sacrificed = false;
                let mut sacrifices: Vec<(GroupId, Qty)> = Vec::new();
                for cost in costs {
                    match cost {
                        Cost::Tap => {
                            split_group.state.tapped = true;
                        }
                        Cost::SacrificeSelf => {
                            sacrificed = true;
                        }
                        Cost::Sacrifice { filter, count } => {
                            let chosen =
                                self.take_sacrifice_choice(seat, group_id, &filter, &count)?;
                            sacrifices.extend(chosen);
                        }
                        Cost::PayLife(val) => {
                            if let Value::Fixed(q) = val {
                                self.players[seat].life -= q;
                            }
                        }
                        Cost::Mana(mc) => {
                            if !self.players[seat].mana_pool.pay(&mc) {
                                return Err(DecisionError::InvalidDecision(
                                    "Cannot pay mana cost".to_string(),
                                ));
                            }
                        }
                        Cost::Loyalty(_) => {}
                        Cost::Crew(power) => {
                            let mut needed = power as i32;
                            let mut to_tap: Vec<(GroupId, Qty)> = Vec::new();
                            for g in &self.battlefield.groups {
                                if needed <= 0 {
                                    break;
                                }
                                let chars = self.compute_characteristics(g);
                                if chars.controller == seat && !g.state.tapped {
                                    if chars.card_types.contains(&CardType::Creature) {
                                        if let Some(p) = chars.power {
                                            if p > 0 {
                                                let count = ((needed + p - 1) / p) as i64;
                                                let avail = g.qty.to_i64().unwrap_or(1);
                                                let take = count.min(avail);
                                                to_tap.push((g.id, Qty::Small(take)));
                                                needed -= p * (take as i32);
                                            }
                                        }
                                    }
                                }
                            }
                            for (gid, q) in to_tap {
                                self.modify_battlefield_state(gid, &q, |s| s.tapped = true);
                                self.game_events.push(crate::events::GameEvent {
                                    kind: crate::events::GameEventKind::BecomesTapped {
                                        object: gid,
                                    },
                                    qty: q,
                                });
                            }
                            self.game_events.push(crate::events::GameEvent {
                                kind: crate::events::GameEventKind::Crew { vehicle: group_id },
                                qty: Qty::ONE,
                            });
                        }
                        Cost::DiscardCard(_) | Cost::Kicker(_) | Cost::Flashback(_) => {}
                    }
                }

                let keep_id = split_group.id;
                let source_now =
                    self.battlefield
                        .insert(split_group.state, qty.clone(), false, keep_id);
                for (gid, q) in sacrifices {
                    self.sacrifice_permanent(gid, &q);
                }
                if sacrificed {
                    self.sacrifice_permanent(source_now, &qty);
                }

                // If mana ability: resolve immediately
                let mut color_request = None;
                if is_mana_ability {
                    let context = self.ability_context(group_id, &source_state);
                    for eff in &effects {
                        if let Effect::AddMana { mana, .. } = eff {
                            match mana {
                                ManaProduction::Fixed(cost) => {
                                    self.players[seat].mana_pool.add_cost_times(cost, &qty);
                                }
                                ManaProduction::Flexible {
                                    amount,
                                    options,
                                    mode,
                                } => {
                                    let total = &self.eval_context_value(amount, &context) * &qty;
                                    if let Some(ref choices) = color_choices {
                                        for (col, q) in choices {
                                            self.players[seat].mana_pool.add(*col, q);
                                        }
                                    } else if let [only] = options.as_slice() {
                                        self.players[seat].mana_pool.add(*only, &total);
                                    } else {
                                        // Several colors to choose from: ask the player next.
                                        color_request = Some(DecisionRequest::ChooseColorChoice {
                                            seat,
                                            options: options.clone(),
                                            amount: total,
                                            mode: *mode,
                                        });
                                    }
                                }
                            }
                        }
                    }
                }

                self.decision_log.push(Decision::ActivateAbility {
                    group_id,
                    ability_index,
                    qty,
                    color_choices,
                });
                self.pending_request = color_request;
                // Mana added while paying counts toward the spell.
                if self.pending_request.is_none() && self.pending_cast.is_some() {
                    self.continue_payment()?;
                }
                Ok(())
            }
            Decision::DeclareAttackers { attacks } => {
                let req = self.pending_request.as_ref().ok_or_else(|| {
                    DecisionError::InvalidDecision("No pending request".to_string())
                })?;
                let DecisionRequest::DeclareAttackers {
                    seat: _,
                    legal_attackers,
                    defenders,
                } = req
                else {
                    return Err(DecisionError::InvalidDecision(
                        "Not declaring attackers".to_string(),
                    ));
                };

                for (gid, qty, def_seat) in &attacks {
                    if !legal_attackers.contains(gid) || !defenders.contains(def_seat) {
                        return Err(DecisionError::InvalidDecision(
                            "Illegal attacker or defender".to_string(),
                        ));
                    }
                    let group = self
                        .battlefield
                        .find(*gid)
                        .ok_or(DecisionError::ObjectNotFound(gid.0))?;
                    if group.qty < *qty {
                        return Err(DecisionError::InsufficientQuantity);
                    }
                }

                if !self.config.attack_multiple_players && !attacks.is_empty() {
                    let mut chosen_defender: Option<usize> = None;
                    for (_gid, _qty, target) in &attacks {
                        let def_seat = match *target {
                            crate::combat::AttackTarget::Player(seat) => seat,
                            crate::combat::AttackTarget::Planeswalker(pw_gid) => self
                                .battlefield
                                .find(pw_gid)
                                .map(|g| self.effective_controller(g))
                                .unwrap_or(0),
                            crate::combat::AttackTarget::Battle(b_gid) => self
                                .battlefield
                                .find(b_gid)
                                .and_then(|g| g.state.protector)
                                .unwrap_or(0),
                        };
                        if let Some(chosen) = chosen_defender {
                            if chosen != def_seat {
                                return Err(DecisionError::InvalidDecision(
                                    "Attacking multiple players is not allowed in this format"
                                        .to_string(),
                                ));
                            }
                        } else {
                            chosen_defender = Some(def_seat);
                        }
                    }
                }

                for (gid, qty, target) in &attacks {
                    let def_seat = match *target {
                        crate::combat::AttackTarget::Player(seat) => seat,
                        crate::combat::AttackTarget::Planeswalker(pw_gid) => self
                            .battlefield
                            .find(pw_gid)
                            .map(|g| self.effective_controller(g))
                            .unwrap_or(0),
                        crate::combat::AttackTarget::Battle(b_gid) => self
                            .battlefield
                            .find(b_gid)
                            .and_then(|g| g.state.protector)
                            .unwrap_or(0),
                    };
                    let new_split_id = self.gen_group_id();
                    let mut split = self
                        .battlefield
                        .split_off(*gid, qty, new_split_id)
                        .ok_or(DecisionError::ObjectNotFound(gid.0))?;
                    if taps_on_attack(&self.keywords_of(&split.state)) {
                        split.state.tapped = true;
                    }
                    split.state.attacking = Some(*target);
                    // The attackers keep their group id when the whole group attacks, so the
                    // Auras and Equipment attached to it stay attached.
                    let (keep_id, was_pinned) = (split.id, split.pinned);
                    let new_gid =
                        self.battlefield
                            .insert(split.state, qty.clone(), was_pinned, keep_id);
                    self.attacks.push(AttackDeclaration {
                        attacker_group: new_gid,
                        qty: qty.clone(),
                        target: *target,
                        defender_seat: def_seat,
                    });
                    let attacker_name = self.group_name(new_gid);
                    self.log_events.push(LogEvent::Note(format!(
                        "Seat {} attacks Seat {} with {}",
                        self.active_player + 1,
                        def_seat + 1,
                        self.pile_text(&attacker_name, qty)
                    )));
                    self.game_events.push(crate::events::GameEvent {
                        kind: crate::events::GameEventKind::Attacks {
                            attacker: new_gid,
                            defender_seat: def_seat,
                        },
                        qty: qty.clone(),
                    });
                }

                self.declared_attackers_this_step = true;
                self.decision_log
                    .push(Decision::DeclareAttackers { attacks });

                if self.attacks.is_empty() {
                    self.step = Step::EndOfCombat;
                }
                self.priority_player = Some(self.active_player);
                Ok(())
            }
            Decision::DeclareBlockers { blocks } => {
                let req = self.pending_request.as_ref().ok_or_else(|| {
                    DecisionError::InvalidDecision("No pending request".to_string())
                })?;
                let DecisionRequest::DeclareBlockers {
                    seat: block_seat,
                    legal_blockers,
                    attackers,
                } = req
                else {
                    return Err(DecisionError::InvalidDecision(
                        "Not declaring blockers".to_string(),
                    ));
                };
                let block_seat = *block_seat;

                for (i, block) in blocks.iter().enumerate() {
                    // A block that joins another blocks that block's attackers.
                    if let Some(k) = block.with_block {
                        let joined = usize::try_from(k)
                            .ok()
                            .filter(|&k| k < i)
                            .and_then(|k| blocks.get(k));
                        let fits = joined.is_some_and(|j| {
                            j.with_block.is_none()
                                && j.attacker == block.attacker
                                && j.attackers == block.attackers
                        });
                        if !fits {
                            return Err(DecisionError::InvalidDecision(
                                "A block can only join an earlier block on the same attackers"
                                    .to_string(),
                            ));
                        }
                    }
                    if !legal_blockers.contains(&block.blocker)
                        || !attackers.contains(&block.attacker)
                    {
                        return Err(DecisionError::InvalidDecision(
                            "Illegal blocker or attacker".to_string(),
                        ));
                    }
                    let group = self
                        .battlefield
                        .find(block.blocker)
                        .ok_or(DecisionError::ObjectNotFound(block.blocker.0))?;
                    let attacker = self
                        .battlefield
                        .find(block.attacker)
                        .ok_or(DecisionError::ObjectNotFound(block.attacker.0))?;
                    // Together the blocks use no more of a pile than it holds: each blocker
                    // blocks once, and each attacker of a pile is taken by one block (rule
                    // 509.1a). A single attacker can take any number of blocks.
                    let used = blocks
                        .iter()
                        .filter(|b| b.blocker == block.blocker)
                        .fold(Qty::ZERO, |sum, b| &sum + &b.blockers);
                    let taken = blocks
                        .iter()
                        .filter(|b| b.attacker == block.attacker && b.with_block.is_none())
                        .fold(Qty::ZERO, |sum, b| &sum + &b.attackers);
                    if group.qty < used
                        || attacker.qty < block.attackers
                        || (attacker.qty > Qty::ONE && attacker.qty < taken)
                    {
                        return Err(DecisionError::InsufficientQuantity);
                    }
                    // Each blocked attacker gets the same number of blockers.
                    let even = match (block.blockers.to_i64(), block.attackers.to_i64()) {
                        (Some(b), Some(a)) => a > 0 && b >= a && b % a == 0,
                        _ => block.blockers == block.attackers,
                    };
                    if !even {
                        return Err(DecisionError::InvalidDecision(
                            "Each blocked attacker needs the same number of blockers".to_string(),
                        ));
                    }
                    if !can_block(
                        &self.keywords_of(&attacker.state),
                        &self.keywords_of(&group.state),
                    ) {
                        return Err(DecisionError::InvalidDecision(
                            "That creature cannot block that attacker".to_string(),
                        ));
                    }
                    // Rule 702.111b: an attacker with menace is blocked by two or more creatures.
                    // A single attacker takes the blockers of every block on it; the attackers
                    // of a pile each take their share of one block and of the blocks joining it.
                    let needed = min_blockers(&self.keywords_of(&attacker.state)) as i64;
                    let share =
                        |b: &BlockAssignment| match (b.blockers.to_i64(), b.attackers.to_i64()) {
                            (Some(b), Some(a)) if a > 0 => b / a,
                            _ => i64::MAX,
                        };
                    let root = block.with_block.map_or(i, |k| k as usize);
                    let per_attacker = if attacker.qty == Qty::ONE {
                        blocks
                            .iter()
                            .filter(|b| b.attacker == block.attacker)
                            .fold(0i64, |sum, b| sum.saturating_add(share(b)))
                    } else {
                        blocks
                            .iter()
                            .enumerate()
                            .filter(|(j, b)| *j == root || b.with_block == Some(root as u32))
                            .fold(0i64, |sum, (_, b)| sum.saturating_add(share(b)))
                    };
                    if per_attacker < needed {
                        return Err(DecisionError::InvalidDecision(
                            "A creature with menace needs two or more blockers".to_string(),
                        ));
                    }
                    // Rule 509.1b: an attacker that can't be blocked by more than one creature
                    // takes at most one blocker.
                    if per_attacker > 1
                        && self
                            .compute_characteristics(attacker)
                            .cant_be_blocked_by_more_than_one
                    {
                        return Err(DecisionError::InvalidDecision(
                            "That creature can't be blocked by more than one creature".to_string(),
                        ));
                    }
                }

                // The attackers each block took, by its index in the declaration.
                let mut blocked_groups: Vec<GroupId> = Vec::with_capacity(blocks.len());
                for block in &blocks {
                    // The blocked attackers leave their pile for a group of their own, unless
                    // the pile is exactly those attackers. A joining block takes the attackers
                    // of the block it joins.
                    let mut target_att_gid = block.attacker;
                    if let Some(k) = block.with_block {
                        target_att_gid = blocked_groups[k as usize];
                    } else if let Some(att_group) = self.battlefield.find(block.attacker)
                        && att_group.qty > block.attackers
                    {
                        let new_att_split_id = self.gen_group_id();
                        let split_att = self
                            .battlefield
                            .split_off(block.attacker, &block.attackers, new_att_split_id)
                            .ok_or(DecisionError::ObjectNotFound(block.attacker.0))?;
                        let new_att_gid = split_att.id;
                        self.battlefield.insert(
                            split_att.state,
                            block.attackers.clone(),
                            true,
                            new_att_gid,
                        );
                        self.bump_characteristics_generation();

                        if let Some(pos) = self
                            .attacks
                            .iter()
                            .position(|a| a.attacker_group == block.attacker)
                        {
                            self.attacks[pos].qty = &self.attacks[pos].qty - &block.attackers;
                            let target = self.attacks[pos].target;
                            let def_seat = self.attacks[pos].defender_seat;
                            self.attacks.push(AttackDeclaration {
                                attacker_group: new_att_gid,
                                qty: block.attackers.clone(),
                                target,
                                defender_seat: def_seat,
                            });
                        }
                        target_att_gid = new_att_gid;
                    }

                    let new_split_id = self.gen_group_id();
                    let mut split = self
                        .battlefield
                        .split_off(block.blocker, &block.blockers, new_split_id)
                        .ok_or(DecisionError::ObjectNotFound(block.blocker.0))?;
                    split.state.blocking = Some(target_att_gid);
                    let new_gid = split.id;
                    self.battlefield
                        .insert(split.state, block.blockers.clone(), true, new_gid);
                    self.blocks.push(BlockDeclaration {
                        blocker_group: new_gid,
                        qty: block.blockers.clone(),
                        attacker_group: target_att_gid,
                    });
                    self.blocked_attackers.insert(target_att_gid);
                    let (blocker_name, attacker_name) =
                        (self.group_name(new_gid), self.group_name(target_att_gid));
                    self.log_events.push(LogEvent::Note(format!(
                        "Seat {} blocks {} with {}",
                        block_seat + 1,
                        attacker_name,
                        self.pile_text(&blocker_name, &block.blockers)
                    )));
                    self.game_events.push(crate::events::GameEvent {
                        kind: crate::events::GameEventKind::Blocks {
                            blocker: new_gid,
                            attacker: target_att_gid,
                        },
                        qty: block.blockers.clone(),
                    });
                    blocked_groups.push(target_att_gid);
                }

                // The next defending player declares next. Once all have, the active player
                // gets priority.
                self.blockers_declared_by.push(block_seat);
                if self.next_block_request().is_none() {
                    self.declared_blockers_this_step = true;
                    self.priority_player = Some(self.active_player);
                }
                self.decision_log.push(Decision::DeclareBlockers { blocks });
                Ok(())
            }
            Decision::AssignCombatDamage { assignments } => {
                let Some(DecisionRequest::AssignCombatDamage {
                    choices,
                    first_strike,
                    ..
                }) = self.pending_request.clone()
                else {
                    return Err(DecisionError::InvalidDecision(
                        "Not assigning combat damage".to_string(),
                    ));
                };
                // The board may have changed since the request, so the choices are taken again.
                let now: Vec<_> = self
                    .combat_attackers()
                    .iter()
                    .filter_map(|a| damage_choice(a, first_strike))
                    .collect();
                if now != choices || assignments.len() != choices.len() {
                    return Err(DecisionError::InvalidDecision(
                        "Divide the damage of each attacker the request lists once".to_string(),
                    ));
                }
                for choice in &choices {
                    let mut given = assignments.iter().filter(|a| a.attacker == choice.attacker);
                    let (Some(assignment), None) = (given.next(), given.next()) else {
                        return Err(DecisionError::InvalidDecision(
                            "Divide the damage of each attacker the request lists once".to_string(),
                        ));
                    };
                    check_assignment(choice, assignment).map_err(DecisionError::InvalidDecision)?;
                }
                self.damage_assignments = Some(assignments.clone());
                self.decision_log
                    .push(Decision::AssignCombatDamage { assignments });
                Ok(())
            }
            Decision::Discard { card_ids } => {
                let req = self.pending_request.as_ref().ok_or_else(|| {
                    DecisionError::InvalidDecision("No pending request".to_string())
                })?;
                match req {
                    DecisionRequest::DiscardToHandSize { seat, count, cards } => {
                        let seat = *seat;
                        let count = *count;
                        let cards = cards.clone();
                        self.validate_hand_picks(seat, &card_ids, &cards, count)?;

                        let mut card_identifiers = Vec::new();
                        for &gid in &card_ids {
                            let g = self.players[seat]
                                .hand
                                .find(gid)
                                .ok_or(DecisionError::ObjectNotFound(gid.0))?;
                            let cid = match &g.state.kind {
                                ObjectKind::Card(id) => id.clone(),
                                ObjectKind::Token(t) => t.name.clone(),
                                ObjectKind::Ability(ab) => ab
                                    .source_card_id
                                    .clone()
                                    .unwrap_or_else(|| "Ability".to_string()),
                            };
                            card_identifiers.push(cid);
                        }

                        for &gid in &card_ids {
                            let new_split_id = self.gen_group_id();
                            let split_group = self.players[seat]
                                .hand
                                .split_off(gid, &Qty::ONE, new_split_id)
                                .ok_or(DecisionError::ObjectNotFound(gid.0))?;

                            self.lki
                                .record(gid, split_group.state.clone(), ZoneId::Hand(seat));
                            let new_gid = self.gen_group_id();
                            self.players[seat].graveyard.push_top(Group::new(
                                new_gid,
                                Qty::ONE,
                                split_group.state,
                            ));
                        }

                        for &gid in &card_ids {
                            self.game_events.push(GameEvent {
                                kind: GameEventKind::Discard {
                                    player: seat,
                                    card: Some(gid),
                                },
                                qty: Qty::ONE,
                            });
                        }
                        self.decision_log.push(Decision::Discard { card_ids });
                        self.log_events.push(LogEvent::Discard {
                            seat,
                            card_ids: card_identifiers,
                        });
                        if self.pending_resolution.is_some() {
                            // The spell or ability that made the player discard goes on.
                            self.pending_request = None;
                            self.continue_resolution();
                            self.release_pins();
                        } else {
                            self.has_discarded_in_cleanup = true;
                        }
                        Ok(())
                    }
                    _ => Err(DecisionError::InvalidDecision(
                        "Discard is only valid when discarding to hand size".to_string(),
                    )),
                }
            }
            Decision::CreateTokens {
                seat,
                definition,
                qty,
            } => {
                if seat >= self.players.len() || self.players[seat].lost {
                    return Err(DecisionError::WrongSeat);
                }
                if !qty.is_positive() {
                    return Err(DecisionError::InsufficientQuantity);
                }
                let mut state = ObjectState::new_token(definition.clone(), PlayerId(seat));
                state.summoning_sick = false;
                let gid = self.gen_group_id();
                self.battlefield.insert(state, qty.clone(), false, gid);
                self.bump_characteristics_generation();
                self.decision_log.push(Decision::CreateTokens {
                    seat,
                    definition: definition.clone(),
                    qty: qty.clone(),
                });
                self.log_events.push(LogEvent::CreateTokens {
                    seat,
                    name: definition.name,
                    qty,
                });
                Ok(())
            }
            Decision::MoveObjects {
                from_zone,
                to_zone,
                group_id,
                qty,
            } => {
                match to_zone {
                    ZoneId::Hand(s) | ZoneId::Graveyard(s) | ZoneId::Library(s)
                        if s >= self.players.len() =>
                    {
                        return Err(DecisionError::WrongSeat);
                    }
                    _ => {}
                }
                let new_split_id = self.gen_group_id();
                let split = match from_zone {
                    ZoneId::Battlefield => self.battlefield.split_off(group_id, &qty, new_split_id),
                    ZoneId::Exile => self.exile.split_off(group_id, &qty, new_split_id),
                    ZoneId::Command => self.command.split_off(group_id, &qty, new_split_id),
                    ZoneId::Hand(s) => {
                        if s >= self.players.len() {
                            return Err(DecisionError::WrongSeat);
                        }
                        self.players[s].hand.split_off(group_id, &qty, new_split_id)
                    }
                    _ => {
                        return Err(DecisionError::ZoneError(
                            "Arbitrary move from ordered zone not supported in sandbox".to_string(),
                        ));
                    }
                };

                let mut group = split.ok_or(DecisionError::ObjectNotFound(group_id.0))?;
                if from_zone == ZoneId::Battlefield {
                    self.move_combat_members(
                        group_id,
                        crate::combat::CombatMove::Left(new_split_id),
                        &qty,
                    );
                }
                if from_zone == ZoneId::Battlefield || to_zone == ZoneId::Battlefield {
                    self.bump_characteristics_generation();
                }
                let mut lki_state = group.state.clone();
                let lki_types = (from_zone == ZoneId::Battlefield).then(|| {
                    let chars = self.compute_characteristics(&group);
                    lki_state.controller = PlayerId(chars.controller);
                    crate::zone::SnapshotTypes {
                        card_types: chars.card_types,
                        supertypes: chars.supertypes,
                        subtypes: chars.subtypes,
                        colors: chars.colors,
                    }
                });
                self.lki
                    .record_with_types(group_id, lki_state, from_zone, lki_types);

                let card_name = match &group.state.kind {
                    ObjectKind::Card(id) => self.card_name(id),
                    ObjectKind::Token(t) => t.name.clone(),
                    ObjectKind::Ability(ab) => ab
                        .source_card_id
                        .as_deref()
                        .map(|id| self.card_name(id))
                        .unwrap_or_else(|| "Ability".to_string()),
                };

                // A card put in another zone by hand is a new object there too (rule 400.7).
                if from_zone != to_zone && to_zone != ZoneId::Stack {
                    group.state.become_new_object();
                }
                let new_gid = self.gen_group_id();
                match to_zone {
                    ZoneId::Battlefield => {
                        // It enters like any permanent: with its loyalty, defense or lore.
                        let controller = group.state.controller.0;
                        let is_saga = from_zone != ZoneId::Battlefield
                            && self.prepare_entering_state(&mut group.state, controller);
                        let landed =
                            self.battlefield
                                .insert(group.state, qty.clone(), false, new_gid);
                        if is_saga {
                            self.push_first_saga_chapter(landed);
                        }
                    }
                    ZoneId::Exile => {
                        self.exile.insert(group.state, qty.clone(), false, new_gid);
                    }
                    ZoneId::Command => {
                        self.command
                            .insert(group.state, qty.clone(), false, new_gid);
                    }
                    ZoneId::Hand(s) => {
                        self.players[s]
                            .hand
                            .insert(group.state, qty.clone(), false, new_gid);
                    }
                    ZoneId::Graveyard(s) => {
                        self.players[s].graveyard.push_top(Group::new(
                            new_gid,
                            qty.clone(),
                            group.state,
                        ));
                    }
                    ZoneId::Library(s) => {
                        self.players[s].library.push_top(Group::new(
                            new_gid,
                            qty.clone(),
                            group.state,
                        ));
                    }
                    ZoneId::Stack => {
                        self.stack
                            .push_top(Group::new(new_gid, qty.clone(), group.state));
                    }
                }

                self.decision_log.push(Decision::MoveObjects {
                    from_zone,
                    to_zone,
                    group_id,
                    qty: qty.clone(),
                });
                self.log_events.push(LogEvent::MoveObjects {
                    from_zone,
                    to_zone,
                    card_name,
                    qty,
                });
                Ok(())
            }
            Decision::SetLife { seat, life } => {
                if seat >= self.players.len() || self.players[seat].lost {
                    return Err(DecisionError::WrongSeat);
                }
                self.players[seat].life = life.clone();
                self.decision_log.push(Decision::SetLife {
                    seat,
                    life: life.clone(),
                });
                self.log_events.push(LogEvent::SetLife { seat, life });
                Ok(())
            }
            Decision::OrderTriggers { order } => {
                let req = self.pending_request.as_ref().ok_or_else(|| {
                    DecisionError::InvalidDecision("No pending request".to_string())
                })?;
                let (seat, groups_len) = match req {
                    DecisionRequest::OrderTriggers { seat, groups } => (*seat, groups.len()),
                    _ => {
                        return Err(DecisionError::InvalidDecision(
                            "OrderTriggers is only valid when ordering triggers".to_string(),
                        ));
                    }
                };

                if order.len() != groups_len {
                    return Err(DecisionError::InvalidDecision(
                        "Order list length must match trigger groups length".to_string(),
                    ));
                }
                let mut seen = std::collections::BTreeSet::new();
                for &idx in &order {
                    if idx >= groups_len || !seen.insert(idx) {
                        return Err(DecisionError::InvalidDecision(
                            "Order must be a valid permutation of trigger indices".to_string(),
                        ));
                    }
                }

                let mut player_triggers: Vec<crate::triggers::PendingTrigger> = Vec::new();
                let mut other_triggers: Vec<crate::triggers::PendingTrigger> = Vec::new();
                for pt in self.pending_triggers.drain(..) {
                    if pt.controller == seat {
                        player_triggers.push(pt);
                    } else {
                        other_triggers.push(pt);
                    }
                }
                let mut ordered_triggers: Vec<crate::triggers::PendingTrigger> = Vec::new();
                for &idx in &order {
                    let mut pt = player_triggers[idx].clone();
                    pt.ordered = true;
                    ordered_triggers.push(pt);
                }
                ordered_triggers.extend(other_triggers);
                self.pending_triggers = ordered_triggers;

                self.decision_log.push(Decision::OrderTriggers { order });
                if let Some(req) = self.process_pending_triggers_apnap() {
                    self.pending_request = Some(req);
                }
                Ok(())
            }
            Decision::ChooseReplacement { option_index } => {
                let Some(pending) = self.pending_replacement.take() else {
                    return Err(DecisionError::InvalidDecision(
                        "No pending replacement choice".to_string(),
                    ));
                };
                if option_index >= pending.candidate_ids.len() {
                    self.pending_replacement = Some(pending);
                    return Err(DecisionError::InvalidReplacementChoice);
                }
                let chosen_id = pending.candidate_ids[option_index];
                let mut applied_ids = pending.applied_ids;
                applied_ids.push(chosen_id);
                let mut ev = pending.event;
                crate::replacement::apply_replacement_to_event(self, chosen_id, &mut ev);

                match crate::replacement::apply_replacement_chain(self, ev, applied_ids) {
                    Ok(final_ev) => {
                        self.execute_final_event(final_ev);
                        self.pending_request = None;
                        self.decision_log
                            .push(Decision::ChooseReplacement { option_index });
                        Ok(())
                    }
                    Err(next_choice) => {
                        let active =
                            crate::replacement::collect_active_replacement_effects(self, None);
                        let options = next_choice
                            .candidate_ids
                            .iter()
                            .map(|&cid| {
                                let rec = active.iter().find(|r| r.id == cid);
                                crate::decision::ReplacementOption {
                                    effect_id: cid,
                                    description: rec
                                        .map(|r| format!("{:?}", r.effect.kind))
                                        .unwrap_or_default(),
                                    source_name: rec
                                        .map(|r| r.source_name.clone())
                                        .unwrap_or_default(),
                                }
                            })
                            .collect();
                        let seat = next_choice.seat;
                        let game_ev = next_choice.event.to_game_event();
                        self.pending_replacement = Some(*next_choice);
                        self.pending_request = Some(DecisionRequest::ChooseReplacement {
                            seat,
                            event: game_ev,
                            options,
                        });
                        self.decision_log
                            .push(Decision::ChooseReplacement { option_index });
                        Ok(())
                    }
                }
            }
            Decision::PayWard { pay } => {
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
            Decision::PayUnless { pay } => {
                let Some(DecisionRequest::PayUnless { seat, cost, .. }) =
                    self.pending_request.clone()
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
                    // Not paying lets the effect happen, then the ability goes on.
                    if let Some(effect) = res.context.pending_unless.take()
                        && !pay
                    {
                        self.execute_effect(&effect, res.controller, &mut res.context);
                    }
                    self.pending_resolution = Some(res);
                    self.continue_resolution();
                    self.release_pins();
                }
                Ok(())
            }
            Decision::TakeCompanion { group_id } => {
                let Some(DecisionRequest::Priority { seat, actions, .. }) =
                    self.pending_request.clone()
                else {
                    return Err(DecisionError::InvalidDecision(
                        "A companion can only be taken with priority".to_string(),
                    ));
                };
                if !actions.contains(&PriorityAction::TakeCompanion { group_id }) {
                    return Err(DecisionError::InvalidDecision(
                        "Cannot take the companion right now".to_string(),
                    ));
                }
                self.take_companion(seat, group_id)?;
                self.decision_log.push(Decision::TakeCompanion { group_id });
                Ok(())
            }
            Decision::ChooseCommandZone { move_it } => {
                self.answer_command_zone(move_it)?;
                self.decision_log
                    .push(Decision::ChooseCommandZone { move_it });
                Ok(())
            }
            Decision::ChooseLegend { keep } => {
                let Some(DecisionRequest::ChooseLegend { options, .. }) =
                    self.pending_request.clone()
                else {
                    return Err(DecisionError::InvalidDecision(
                        "Not choosing a legendary permanent to keep".to_string(),
                    ));
                };
                if !options.contains(&keep) {
                    return Err(DecisionError::InvalidDecision(
                        "That permanent is not one of the choices".to_string(),
                    ));
                }
                self.pending_request = None;
                self.apply_legend_rule(&options, keep);
                self.decision_log.push(Decision::ChooseLegend { keep });
                Ok(())
            }
            Decision::ChooseCopy { choice } => {
                if !matches!(
                    self.pending_request,
                    Some(DecisionRequest::ChooseCopy { .. })
                ) {
                    return Err(DecisionError::InvalidDecision(
                        "Not choosing what to copy".to_string(),
                    ));
                }
                self.finish_enter_copy(choice)?;
                self.decision_log.push(Decision::ChooseCopy { choice });
                Ok(())
            }
            Decision::ChooseModes { modes } => {
                let req = self.pending_request.as_ref().ok_or_else(|| {
                    DecisionError::InvalidDecision("No pending request".to_string())
                })?;
                let seat = req.seat().ok_or_else(|| {
                    DecisionError::InvalidDecision("Request has no seat".to_string())
                })?;
                let DecisionRequest::ChooseModes {
                    min_modes,
                    max_modes,
                    legal_modes,
                    modes: mode_names,
                    ..
                } = req
                else {
                    return Err(DecisionError::InvalidDecision(
                        "Not expecting ChooseModes".to_string(),
                    ));
                };
                if modes.len() < *min_modes || modes.len() > *max_modes {
                    return Err(DecisionError::InvalidDecision(format!(
                        "Invalid number of modes: got {}, expected between {} and {}",
                        modes.len(),
                        min_modes,
                        max_modes
                    )));
                }
                for (i, m) in modes.iter().enumerate() {
                    if *m >= mode_names.len() || modes[..i].contains(m) {
                        return Err(DecisionError::InvalidDecision(format!(
                            "Mode {m} does not exist or is chosen twice"
                        )));
                    }
                    if !legal_modes.contains(m) {
                        return Err(DecisionError::InvalidDecision(format!(
                            "Mode {m} has no legal target"
                        )));
                    }
                }
                if let Some(ref mut pending) = self.pending_cast {
                    pending.chosen_modes = modes.clone();
                    pending.modes_chosen = true;
                }
                self.decision_log.push(Decision::ChooseModes { modes });
                self.advance_cast(seat)?;
                Ok(())
            }
            Decision::ChooseX { x_value } => {
                let req = self.pending_request.as_ref().ok_or_else(|| {
                    DecisionError::InvalidDecision("No pending request".to_string())
                })?;
                let seat = req.seat().ok_or_else(|| {
                    DecisionError::InvalidDecision("Request has no seat".to_string())
                })?;
                let DecisionRequest::ChooseX { min, max, .. } = req else {
                    return Err(DecisionError::InvalidDecision(
                        "Not expecting ChooseX".to_string(),
                    ));
                };
                if &x_value < min || max.as_ref().is_some_and(|m| &x_value > m) {
                    return Err(DecisionError::InvalidDecision(
                        "X value out of bounds".to_string(),
                    ));
                }
                if let Some(ref mut pending) = self.pending_cast {
                    pending.x_value = Some(x_value.clone());
                }
                self.decision_log.push(Decision::ChooseX { x_value });
                self.advance_cast(seat)?;
                Ok(())
            }
            Decision::ChooseSacrifice { choices } => {
                let req = self.pending_request.as_ref().ok_or_else(|| {
                    DecisionError::InvalidDecision("No pending request".to_string())
                })?;
                let seat = req.seat().ok_or_else(|| {
                    DecisionError::InvalidDecision("Request has no seat".to_string())
                })?;
                let DecisionRequest::ChooseSacrifice { count, options, .. } = req else {
                    return Err(DecisionError::InvalidDecision(
                        "Not expecting ChooseSacrifice".to_string(),
                    ));
                };
                let mut total_qty = Qty::ZERO;
                for (gid, qty) in &choices {
                    total_qty += qty;
                    let avail = options
                        .iter()
                        .find(|(ogid, _)| ogid == gid)
                        .map(|(_, q)| q)
                        .ok_or_else(|| {
                            DecisionError::InvalidDecision(
                                "Chosen permanent not in sacrifice options".to_string(),
                            )
                        })?;
                    if qty > avail {
                        return Err(DecisionError::InvalidDecision(
                            "Sacrificing more than available".to_string(),
                        ));
                    }
                }
                if &total_qty != count {
                    return Err(DecisionError::InvalidDecision(
                        "Sacrificed quantity does not match required count".to_string(),
                    ));
                }

                // The sacrifice is the cost of an ability: pay it with the activation, which
                // goes on with the permanents chosen.
                if let Some((activation, prior_request)) = self.pending_activation.take() {
                    self.activation_sacrifice = Some(choices.clone());
                    self.pending_request = Some(prior_request);
                    let result = self.submit(activation);
                    if result.is_err() {
                        self.activation_sacrifice = None;
                        return result;
                    }
                    self.decision_log
                        .push(Decision::ChooseSacrifice { choices });
                    return Ok(());
                }

                for (gid, qty) in &choices {
                    self.sacrifice_permanent(*gid, qty);
                }

                if let Some(ref mut pending) = self.pending_cast {
                    pending.sacrifice_done = true;
                }
                self.decision_log
                    .push(Decision::ChooseSacrifice { choices });
                self.advance_cast(seat)?;
                Ok(())
            }
            Decision::ChooseCrew { choices } => {
                let Some(DecisionRequest::ChooseCrew { power, options, .. }) =
                    self.pending_request.clone()
                else {
                    return Err(DecisionError::InvalidDecision(
                        "Not expecting ChooseCrew".to_string(),
                    ));
                };
                let mut total = 0i64;
                for (gid, qty) in &choices {
                    let (_, avail, each) = options
                        .iter()
                        .find(|(ogid, _, _)| ogid == gid)
                        .ok_or_else(|| {
                            DecisionError::InvalidDecision(
                                "Chosen creature cannot crew".to_string(),
                            )
                        })?;
                    if qty > avail || !qty.is_positive() {
                        return Err(DecisionError::InvalidDecision(
                            "Crewing with more creatures than there are".to_string(),
                        ));
                    }
                    total = total.saturating_add(
                        qty.to_i64()
                            .unwrap_or(i64::MAX)
                            .saturating_mul(*each as i64),
                    );
                }
                if total < power as i64 {
                    return Err(DecisionError::InvalidDecision(
                        "The creatures do not have enough power to crew".to_string(),
                    ));
                }
                let Some((activation, prior_request)) = self.pending_activation.take() else {
                    return Err(DecisionError::InvalidDecision(
                        "No activation is waiting for a crew".to_string(),
                    ));
                };
                self.activation_crew = Some(choices.clone());
                self.pending_request = Some(prior_request);
                let result = self.submit(activation);
                if result.is_err() {
                    self.activation_crew = None;
                    return result;
                }
                self.decision_log.push(Decision::ChooseCrew { choices });
                Ok(())
            }
            Decision::ChooseOptional { accept } => {
                let Some(DecisionRequest::ChooseOptional { ability, .. }) =
                    self.pending_request.clone()
                else {
                    return Err(DecisionError::InvalidDecision(
                        "Not expecting ChooseOptional".to_string(),
                    ));
                };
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
            Decision::ChooseFace { choice_index } => {
                let (seat, opt) = {
                    let req = self.pending_request.as_ref().ok_or_else(|| {
                        DecisionError::InvalidDecision("No pending request".to_string())
                    })?;
                    let seat = req.seat().ok_or_else(|| {
                        DecisionError::InvalidDecision("Request has no seat".to_string())
                    })?;
                    let DecisionRequest::ChooseFace { options, .. } = req else {
                        return Err(DecisionError::InvalidDecision(
                            "Not expecting ChooseFace".to_string(),
                        ));
                    };
                    let opt = options.get(choice_index).cloned().ok_or_else(|| {
                        DecisionError::InvalidDecision(
                            "Face choice index out of bounds".to_string(),
                        )
                    })?;
                    (seat, opt)
                };
                if opt.is_land {
                    let group_id = self
                        .pending_cast
                        .as_ref()
                        .map(|p| p.spell_group_id)
                        .ok_or_else(|| {
                            DecisionError::InvalidDecision(
                                "No pending cast for land play".to_string(),
                            )
                        })?;
                    self.pending_cast = None;
                    self.cast_checkpoint = None;
                    self.release_pins();
                    self.execute_play_land(seat, group_id, opt.face_index)?;
                    self.decision_log
                        .push(Decision::ChooseFace { choice_index });
                    return Ok(());
                }
                if let Some(ref mut pending) = self.pending_cast {
                    pending.face_index = Some(opt.face_index);
                    pending.is_fused = opt.is_fused;
                    pending.is_prototyped = opt.is_prototyped;
                    pending.kicker_paid = opt.is_kicked;
                    if opt.is_alternative {
                        pending.alternative_cost = opt.mana_cost.clone();
                    }
                }
                self.decision_log
                    .push(Decision::ChooseFace { choice_index });
                self.advance_cast(seat)?;
                Ok(())
            }
        }
    }

    pub(crate) fn execute_play_land(
        &mut self,
        seat: usize,
        group_id: GroupId,
        face_index: usize,
    ) -> Result<(), DecisionError> {
        let new_split_id = self.gen_group_id();
        let split_group = self.players[seat]
            .hand
            .split_off(group_id, &Qty::ONE, new_split_id)
            .ok_or(DecisionError::ObjectNotFound(group_id.0))?;

        let card_id = match &split_group.state.kind {
            ObjectKind::Card(id) => id.clone(),
            ObjectKind::Token(t) => t.name.clone(),
            ObjectKind::Ability(ab) => ab
                .source_card_id
                .clone()
                .unwrap_or_else(|| "Ability".to_string()),
        };

        self.lki
            .record(group_id, split_group.state.clone(), ZoneId::Hand(seat));

        let mut battlefield_state = split_group.state;
        battlefield_state.current_face = face_index;

        // A land that is also a creature, such as a land creature, has summoning sickness like
        // any creature (rule 302.6). Any other land keeps its pile, and is noted as new this
        // turn: if an effect makes it a creature, it splits off summoning sick.
        let enters_as_creature = self
            .catalog
            .get(&card_id)
            .is_some_and(|d| d.active_face(&battlefield_state).is_creature());
        battlefield_state.summoning_sick = enters_as_creature;
        if !enters_as_creature {
            self.note_land_arrival(&card_id, seat);
        }

        let new_gid = self.gen_group_id();
        let actual_gid = self
            .battlefield
            .insert(battlefield_state, Qty::ONE, false, new_gid);
        self.bump_characteristics_generation();
        self.apply_enters_battlefield_replacements(actual_gid, seat);

        self.game_events.push(GameEvent {
            kind: GameEventKind::ZoneChange {
                object: new_gid,
                from: ZoneId::Hand(seat),
                to: ZoneId::Battlefield,
            },
            qty: Qty::ONE,
        });
        self.game_events.push(GameEvent {
            kind: GameEventKind::LandPlayed {
                player: seat,
                land: new_gid,
            },
            qty: Qty::ONE,
        });

        self.lands_played_this_turn += 1;
        self.consecutive_passes = 0;
        self.priority_player = Some(self.active_player);
        self.log_events.push(LogEvent::PlayLand { seat, card_id });
        Ok(())
    }

    /// Changes the state of `qty` members of a battlefield group, merges the result by state,
    /// and keeps the combat declarations pointing at the groups the creatures are now in.
    /// Notes that a land of this card entered under this seat's control this turn.
    fn note_land_arrival(&mut self, card_id: &str, seat: usize) {
        if let Some((_, _, n)) = self
            .lands_arrived_this_turn
            .iter_mut()
            .find(|(id, s, _)| id == card_id && *s == seat)
        {
            *n += &Qty::ONE;
        } else {
            self.lands_arrived_this_turn
                .push((card_id.to_string(), seat, Qty::ONE));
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

    /// Determinizes the game state from the perspective of `seat`:
    /// keeps everything visible in `seat_view(seat)`, and redeals every hidden card
    /// (other seats' hands, all library orders) from the pool of unseen cards for that seat's owner,
    /// preserving the exact count of each zone.
    pub fn determinize(&self, seat: usize, rng: &mut Rng) -> Game {
        let mut det = self.clone();
        if seat >= det.players.len() {
            return det;
        }

        for p_idx in 0..det.players.len() {
            let mut remaining_cards: Vec<String> =
                det.decks.get(p_idx).cloned().unwrap_or_default();

            let mut remove_card = |cid: &str| {
                if let Some(pos) = remaining_cards.iter().position(|c| c == cid) {
                    remaining_cards.swap_remove(pos);
                }
            };

            for g in &det.battlefield.groups {
                if g.state.owner == PlayerId(p_idx) {
                    if let ObjectKind::Card(cid) = &g.state.kind {
                        let count = g.qty.to_usize().unwrap_or(1);
                        for _ in 0..count {
                            remove_card(cid);
                        }
                    }
                }
            }
            for g in &det.stack.runs {
                if g.state.owner == PlayerId(p_idx) {
                    if let ObjectKind::Card(cid) = &g.state.kind {
                        let count = g.qty.to_usize().unwrap_or(1);
                        for _ in 0..count {
                            remove_card(cid);
                        }
                    }
                }
            }
            for g in &det.exile.groups {
                if g.state.owner == PlayerId(p_idx) {
                    if let ObjectKind::Card(cid) = &g.state.kind {
                        let count = g.qty.to_usize().unwrap_or(1);
                        for _ in 0..count {
                            remove_card(cid);
                        }
                    }
                }
            }
            for g in &det.command.groups {
                if g.state.owner == PlayerId(p_idx) {
                    if let ObjectKind::Card(cid) = &g.state.kind {
                        let count = g.qty.to_usize().unwrap_or(1);
                        for _ in 0..count {
                            remove_card(cid);
                        }
                    }
                }
            }
            for pl in &det.players {
                for g in &pl.graveyard.runs {
                    if g.state.owner == PlayerId(p_idx) {
                        if let ObjectKind::Card(cid) = &g.state.kind {
                            let count = g.qty.to_usize().unwrap_or(1);
                            for _ in 0..count {
                                remove_card(cid);
                            }
                        }
                    }
                }
            }
            if p_idx == seat {
                for g in &det.players[p_idx].hand.groups {
                    if let ObjectKind::Card(cid) = &g.state.kind {
                        let count = g.qty.to_usize().unwrap_or(1);
                        for _ in 0..count {
                            remove_card(cid);
                        }
                    }
                }
            }

            rng.shuffle(&mut remaining_cards);

            // A commander that went to a hand or library is known to every player, so the
            // redeal keeps it where it is (rule 903.3).
            let kept_hand: Vec<Group> = if p_idx != seat {
                det.players[p_idx]
                    .hand
                    .groups
                    .iter()
                    .filter(|g| g.state.commander.is_some())
                    .cloned()
                    .collect()
            } else {
                Vec::new()
            };
            let kept_library: Vec<Group> = det.players[p_idx]
                .library
                .runs
                .iter()
                .filter(|g| g.state.commander.is_some())
                .cloned()
                .collect();

            if p_idx != seat {
                let target_hand_count = det.players[p_idx]
                    .hand
                    .total_count()
                    .to_usize()
                    .unwrap_or(0)
                    .saturating_sub(kept_hand.len());
                det.players[p_idx].hand.groups.clear();
                for g in kept_hand {
                    let gid = GroupId(det.next_group_id);
                    det.next_group_id += 1;
                    det.players[p_idx].hand.insert(g.state, g.qty, false, gid);
                }
                for _ in 0..target_hand_count {
                    let cid = remaining_cards.pop().unwrap_or_else(|| {
                        det.decks
                            .get(p_idx)
                            .and_then(|d| d.first().cloned())
                            .unwrap_or_default()
                    });
                    let gid = GroupId(det.next_group_id);
                    det.next_group_id += 1;
                    let state = ObjectState::new_card(cid, PlayerId(p_idx));
                    det.players[p_idx].hand.insert(state, Qty::ONE, false, gid);
                }
            }

            let target_library_count = det.players[p_idx]
                .library
                .total_count()
                .to_usize()
                .unwrap_or(0)
                .saturating_sub(kept_library.len());
            det.players[p_idx].library.runs.clear();

            let mut counted: Vec<(ObjectState, Qty)> = Vec::new();
            for _ in 0..target_library_count {
                let cid = remaining_cards.pop().unwrap_or_else(|| {
                    det.decks
                        .get(p_idx)
                        .and_then(|d| d.first().cloned())
                        .unwrap_or_default()
                });
                let state = ObjectState::new_card(cid, PlayerId(p_idx));
                if let Some(entry) = counted.iter_mut().find(|(s, _)| *s == state) {
                    entry.1 += &Qty::ONE;
                } else {
                    counted.push((state, Qty::ONE));
                }
            }

            for (state, qty) in rng.shuffle_multiset(counted) {
                let gid = GroupId(det.next_group_id);
                det.next_group_id += 1;
                det.players[p_idx]
                    .library
                    .push_bottom(Group::new(gid, qty, state));
            }
            for g in kept_library {
                det.players[p_idx].library.push_top(g);
            }
        }

        det.bump_characteristics_generation();
        det
    }
}

/// Checks a player's mana color choices against the options, the amount and the choice mode.
fn validate_color_choices(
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
