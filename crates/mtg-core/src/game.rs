use crate::catalog::CardCatalog;
use crate::combat::{
    AttackDeclaration, AttackerInCombat, BlockDeclaration, CombatDamageEvent, CombatDamageTarget,
    CombatantInfo, DamageAssignment, assign_combat_damage, check_assignment, damage_choice,
};
use crate::continuous::{ComputedCharacteristics, ContinuousEffectRecord, EffectId};
use crate::decision::{
    BlockAssignment, Decision, DecisionError, DecisionRequest, GameOver, PriorityAction,
};
use crate::events::{GameEvent, GameEventKind};
use crate::keywords::*;
use crate::mana_pool::ManaPool;
use crate::object::{Group, GroupId, ObjectKind, ObjectState, PlayerId, TargetChoice};
use crate::qty::Qty;
use crate::replacement::PendingEvent;
use crate::replay::{FormatConfig, ReplayFile};
use crate::resolution::ResolutionContext;
use crate::rng::Rng;
use crate::turn::{Phase, Step};
use crate::view::{FullView, GroupView, PlayerFullView, PlayerSeatView, SeatView};
use crate::zone::{LkiStore, ObjectSnapshot, OrderedZone, UnorderedZone, ZoneId};
use mtg_ir::cost::Cost;
use mtg_ir::effect::Effect;
use mtg_ir::mana::{ManaColor, ManaCost};
use mtg_ir::mana_production::{ChoiceMode, ManaProduction};
use mtg_ir::obj_ref::{CounterKind, Value};
use mtg_ir::replacement::DrawReplacementAction;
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
}

/// Pending spell cast or ability activation while awaiting targets or payment.
#[derive(Clone, Debug)]
pub struct PendingCast {
    pub seat: usize,
    pub spell_group_id: GroupId,
    pub chosen_targets: Vec<TargetChoice>,
    /// The mana cost to pay, known once targets are chosen.
    pub cost: ManaCost,
    pub activation: Option<PendingActivation>,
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
    },
    ResolveSpell {
        card_id: String,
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
    pub entries: std::collections::HashMap<GroupId, ComputedCharacteristics>,
}

impl std::ops::Deref for CharacteristicsCache {
    type Target = std::collections::HashMap<GroupId, ComputedCharacteristics>;

    fn deref(&self) -> &Self::Target {
        &self.entries
    }
}

/// Main game engine struct for rules, state, decisions and views.
#[derive(Clone)]
pub struct Game {
    pub config: FormatConfig,
    pub decks: Vec<Vec<String>>,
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
    pub continuous_effects: Vec<ContinuousEffectRecord>,
    pub replacement_effects: Vec<crate::replacement::ReplacementEffectRecord>,
    pub next_effect_id: u64,
    pub next_replacement_id: u64,
    pub next_timestamp: u64,
    pub characteristics_generation: u64,
    pub characteristics_cache: std::cell::RefCell<CharacteristicsCache>,
    pub pending_replacement: Option<crate::replacement::PendingReplacementChoice>,
    pub blocked_attackers: std::collections::HashSet<GroupId>,

    pub stage: GameStage,
    pub decision_log: Vec<Decision>,
    pub pending_request: Option<DecisionRequest>,
    pub pending_cast: Option<PendingCast>,
    /// The game as it was when the pending cast began, so the cast can be undone.
    pub cast_checkpoint: Option<Box<Game>>,
    pub log_events: Vec<LogEvent>,
}

fn zone_name(zone: &ZoneId) -> String {
    match zone {
        ZoneId::Library(seat) => format!("Seat {}'s library", seat + 1),
        ZoneId::Hand(seat) => format!("Seat {}'s hand", seat + 1),
        ZoneId::Graveyard(seat) => format!("Seat {}'s graveyard", seat + 1),
        ZoneId::Battlefield => "the battlefield".to_string(),
        ZoneId::Stack => "the stack".to_string(),
        ZoneId::Exile => "exile".to_string(),
        ZoneId::Command => "the command zone".to_string(),
    }
}

fn is_zone_visible_to(zone: &ZoneId, viewer: Option<usize>) -> bool {
    let Some(viewer_seat) = viewer else {
        return true;
    };
    match zone {
        ZoneId::Library(_) => false,
        ZoneId::Hand(seat) => *seat == viewer_seat,
        ZoneId::Graveyard(_)
        | ZoneId::Battlefield
        | ZoneId::Stack
        | ZoneId::Exile
        | ZoneId::Command => true,
    }
}

impl Game {
    pub fn new(
        config: FormatConfig,
        decks: Vec<Vec<String>>,
        seed: u64,
        catalog: Arc<dyn CardCatalog>,
    ) -> Result<Self, DecisionError> {
        let player_count = config.player_count;
        if decks.len() != player_count || player_count == 0 {
            return Err(DecisionError::InvalidDecision(
                "Deck count does not match player count".to_string(),
            ));
        }

        let mut rng = Rng::seed_from_u64(seed);
        let starting_player = rng.next_bounded(player_count as u64) as usize;
        let mut players = Vec::with_capacity(player_count);
        let mut next_group_id = 1u64;

        for (seat, deck) in decks.iter().enumerate() {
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
            decks,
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
            continuous_effects: Vec::new(),
            replacement_effects: Vec::new(),
            next_effect_id: 1,
            next_replacement_id: 1,
            next_timestamp: 1,
            characteristics_generation: 1,
            characteristics_cache: std::cell::RefCell::new(CharacteristicsCache::default()),
            pending_replacement: None,
            blocked_attackers: std::collections::HashSet::new(),
            stage: GameStage::Mulligan,
            decision_log: Vec::new(),
            pending_request: None,
            pending_cast: None,
            cast_checkpoint: None,
            log_events: Vec::new(),
        };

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
            );
            let result = all.get(&group.id).cloned().unwrap_or_else(|| {
                ComputedCharacteristics::from_base(&group.state, self.catalog.as_ref())
            });

            if let Ok(mut cache_mut) = self.characteristics_cache.try_borrow_mut() {
                cache_mut.generation = self.characteristics_generation;
                cache_mut.battlefield_len = self.battlefield.groups.len();
                cache_mut.effects_len = self.continuous_effects.len();
                cache_mut.entries = all;
            }

            result
        } else {
            crate::layers::compute_characteristics(
                group,
                &self.battlefield.groups,
                &self.continuous_effects,
                self.catalog.as_ref(),
            )
        }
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

    pub fn eval_condition(&self, cond: &Condition, controller: usize) -> bool {
        self.evaluate_condition(cond, controller, &crate::events::TriggerContext::default())
    }

    pub fn effective_power(&self, group: &Group) -> Option<i32> {
        self.compute_characteristics(group).power
    }

    pub fn effective_toughness(&self, group: &Group) -> Option<i32> {
        self.compute_characteristics(group).toughness
    }

    /// Extracts the copiable values of an object on the battlefield (Rule 707.2).
    /// These are the base characteristics modified only by Layer 1 copy effects.
    pub fn copiable_values_of(&self, group_id: GroupId) -> Option<mtg_ir::CopiableValues> {
        let group = self.battlefield.find(group_id)?;
        let mut chars = ComputedCharacteristics::from_base(&group.state, self.catalog.as_ref());
        for rec in &self.continuous_effects {
            if rec.modification.layer() == mtg_ir::Layer::Copy {
                if let Some(ref filter) = rec.filter {
                    if crate::layers::chars_match_filter(
                        &chars,
                        group,
                        filter,
                        group.id,
                        chars.controller,
                        &self.battlefield.groups,
                    ) {
                        crate::layers::apply_continuous_modification(
                            &mut chars,
                            &rec.modification,
                            None,
                            None,
                        );
                    }
                } else if group.state.applied_effects.contains(&rec.id) {
                    crate::layers::apply_continuous_modification(
                        &mut chars,
                        &rec.modification,
                        None,
                        None,
                    );
                }
            }
        }
        let mana_cost = match &group.state.kind {
            ObjectKind::Card(card_id) => self
                .catalog
                .get(card_id)
                .and_then(|c| c.face.mana_cost.clone()),
            ObjectKind::Token(token) => token.mana_cost.clone(),
            _ => None,
        };
        Some(mtg_ir::CopiableValues {
            name: chars.name,
            card_types: chars.card_types,
            supertypes: chars.supertypes,
            subtypes: chars.subtypes,
            colors: chars.colors,
            power: chars.power,
            toughness: chars.toughness,
            keywords: chars.keywords,
            abilities: chars.abilities,
            mana_cost,
        })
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

    /// Applies replacement effects (Rule 616.1) to an event and executes the final result.
    pub fn apply_and_execute_event(&mut self, event: PendingEvent) {
        match crate::replacement::apply_replacement_chain(self, event, Vec::new()) {
            Ok(final_ev) => {
                self.execute_final_event(final_ev);
            }
            Err(pending_choice) => {
                let active = crate::replacement::collect_active_replacement_effects(self, None);
                let options = pending_choice
                    .candidate_ids
                    .iter()
                    .map(|&cid| {
                        let rec = active.iter().find(|r| r.id == cid);
                        crate::decision::ReplacementOption {
                            effect_id: cid,
                            description: rec
                                .map(|r| format!("{:?}", r.effect.kind))
                                .unwrap_or_default(),
                            source_name: rec.map(|r| r.source_name.clone()).unwrap_or_default(),
                        }
                    })
                    .collect();
                let seat = pending_choice.seat;
                let game_ev = pending_choice.event.to_game_event();
                self.pending_replacement = Some(*pending_choice);
                self.pending_request = Some(DecisionRequest::ChooseReplacement {
                    seat,
                    event: game_ev,
                    options,
                });
            }
        }
    }

    /// Executes an event after all applicable replacement effects have been applied.
    pub fn execute_final_event(&mut self, event: PendingEvent) {
        match event {
            PendingEvent::EntersBattlefield {
                object,
                controller,
                tapped,
                counters,
                copy_of,
                ..
            } => {
                if let Some((copiable, exceptions)) = copy_of {
                    let eid = self.gen_effect_id();
                    let ts = self.gen_timestamp();
                    self.continuous_effects.push(ContinuousEffectRecord {
                        id: eid,
                        timestamp: ts,
                        source: object,
                        controller,
                        duration: mtg_ir::continuous::EffectDuration::WhileSourceOnBattlefield,
                        modification: mtg_ir::continuous::ContinuousModification::Copy {
                            values: Box::new(copiable),
                            exceptions,
                        },
                        filter: None,
                        condition: None,
                    });
                    self.modify_battlefield_state(object, &Qty::ONE, |state| {
                        state.applied_effects.push(eid);
                    });
                    self.bump_characteristics_generation();
                }
                if tapped {
                    self.modify_battlefield_state(object, &Qty::ONE, |state| {
                        state.tapped = true;
                    });
                }
                for (counter_kind, count) in counters {
                    self.modify_battlefield_state(object, &Qty::ONE, |state| {
                        let cur = state
                            .counters
                            .get(&counter_kind)
                            .cloned()
                            .unwrap_or(Qty::ZERO);
                        state.counters.insert(counter_kind, &cur + &count);
                    });
                    self.game_events.push(GameEvent {
                        kind: GameEventKind::Counters {
                            object,
                            counter: counter_kind,
                            count: count.clone(),
                        },
                        qty: Qty::ONE,
                    });
                }
            }
            PendingEvent::ZoneChange {
                object,
                from,
                to,
                qty,
            } => {
                let moved_group = match from {
                    ZoneId::Battlefield => {
                        let new_split_id = self.gen_group_id();
                        let g = self.battlefield.split_off(object, &qty, new_split_id);
                        if g.is_some() {
                            self.bump_characteristics_generation();
                            self.move_combat_members(object, CombatMove::Left(new_split_id), &qty);
                        }
                        g
                    }
                    ZoneId::Stack => {
                        let pos = self.stack.runs.iter().position(|r| r.id == object);
                        pos.map(|i| self.stack.runs.remove(i))
                    }
                    ZoneId::Hand(s) => {
                        let new_split_id = self.gen_group_id();
                        self.players[s].hand.split_off(object, &qty, new_split_id)
                    }
                    ZoneId::Graveyard(s) => {
                        let new_split_id = self.gen_group_id();
                        self.players[s]
                            .graveyard
                            .split_off(object, &qty, new_split_id)
                    }
                    ZoneId::Library(s) => {
                        let new_split_id = self.gen_group_id();
                        self.players[s]
                            .library
                            .split_off(object, &qty, new_split_id)
                    }
                    ZoneId::Exile => {
                        let new_split_id = self.gen_group_id();
                        self.exile.split_off(object, &qty, new_split_id)
                    }
                    ZoneId::Command => {
                        let new_split_id = self.gen_group_id();
                        self.command.split_off(object, &qty, new_split_id)
                    }
                };

                if let Some(group) = moved_group {
                    match to {
                        ZoneId::Exile => {
                            let exile_gid = self.gen_group_id();
                            self.exile.insert(group.state, group.qty, false, exile_gid);
                        }
                        ZoneId::Graveyard(owner) => {
                            self.players[owner].graveyard.push_top(group);
                        }
                        ZoneId::Hand(owner) => {
                            let new_gid = self.gen_group_id();
                            self.players[owner]
                                .hand
                                .insert(group.state, group.qty, false, new_gid);
                        }
                        ZoneId::Library(owner) => {
                            self.players[owner].library.push_top(group);
                        }
                        ZoneId::Battlefield => {
                            let ctrl = group.state.controller.0;
                            let new_gid = self.gen_group_id();
                            let actual_gid =
                                self.battlefield
                                    .insert(group.state, group.qty, false, new_gid);
                            self.bump_characteristics_generation();
                            self.apply_enters_battlefield_replacements(actual_gid, ctrl);
                        }
                        _ => {}
                    }
                    self.game_events.push(GameEvent {
                        kind: GameEventKind::ZoneChange { object, from, to },
                        qty,
                    });
                }
            }
            PendingEvent::Draw {
                player,
                count,
                action,
                ..
            } => match action {
                None => self.raw_draw_cards(player, count),
                Some(DrawReplacementAction::Skip) => {
                    // Draw skipped
                }
                Some(DrawReplacementAction::ExileTopCard) => {
                    let mut next_gid = self.next_group_id;
                    let cards = self.players[player].library.pop_top(count, || {
                        let id = GroupId(next_gid);
                        next_gid += 1;
                        id
                    });
                    self.next_group_id = next_gid;
                    for g in cards {
                        let gid = self.gen_group_id();
                        self.exile.insert(g.state, g.qty, false, gid);
                    }
                }
            },
            PendingEvent::Damage {
                source,
                target,
                amount,
                ..
            } => {
                if amount > Qty::ZERO {
                    match target {
                        TargetChoice::Player(p) => {
                            self.players[p.0].life -= &amount;
                            self.game_events.push(GameEvent {
                                kind: GameEventKind::Damage {
                                    source,
                                    target,
                                    amount,
                                },
                                qty: Qty::ONE,
                            });
                        }
                        TargetChoice::Object(gid) => {
                            let dmg = amount.to_i64().unwrap_or(0) as i32;
                            let is_planeswalker = self
                                .battlefield
                                .find(gid)
                                .and_then(|g| self.get_card_def(&g.state.kind))
                                .map(|d| d.face.card_types.contains(&CardType::Planeswalker))
                                .unwrap_or(false);

                            let modified = if is_planeswalker {
                                self.modify_battlefield_state(gid, &Qty::ONE, |state| {
                                    let current = state
                                        .counters
                                        .get(&CounterKind::Loyalty)
                                        .cloned()
                                        .unwrap_or(Qty::ZERO);
                                    let remove = current.clone().min(Qty::Small(dmg as i64));
                                    state
                                        .counters
                                        .insert(CounterKind::Loyalty, &current - &remove);
                                })
                            } else {
                                self.modify_battlefield_state(gid, &Qty::ONE, |state| {
                                    state.marked_damage += dmg;
                                })
                            };

                            if modified.is_some() {
                                self.game_events.push(GameEvent {
                                    kind: GameEventKind::Damage {
                                        source,
                                        target,
                                        amount,
                                    },
                                    qty: Qty::ONE,
                                });
                            }
                        }
                    }
                }
            }
            PendingEvent::CreateTokens {
                seat,
                definition,
                qty,
            } => {
                let mut state = ObjectState::new_token(definition.clone(), PlayerId(seat));
                state.summoning_sick = false;
                let gid = self.gen_group_id();
                let actual_gid = self.battlefield.insert(state, qty.clone(), false, gid);
                self.bump_characteristics_generation();
                self.apply_enters_battlefield_replacements(actual_gid, seat);
                self.decision_log.push(Decision::CreateTokens {
                    seat,
                    definition: definition.clone(),
                    qty: qty.clone(),
                });
                self.log_events.push(LogEvent::CreateTokens {
                    seat,
                    name: definition.name,
                    qty: qty.clone(),
                });
                self.game_events.push(GameEvent {
                    kind: GameEventKind::TokenCreated {
                        object: actual_gid,
                        player: seat,
                    },
                    qty,
                });
            }
            PendingEvent::LifeGain { player, amount } => {
                self.players[player].life += &amount;
                self.game_events.push(GameEvent {
                    kind: GameEventKind::LifeChange {
                        player,
                        delta: amount.to_i64().unwrap_or(0),
                    },
                    qty: Qty::ONE,
                });
            }
        }
    }

    /// Evaluates entering-the-battlefield replacement effects (enters tapped, enters with counters, etc.)
    pub fn apply_enters_battlefield_replacements(&mut self, gid: GroupId, controller: usize) {
        let mut ev = PendingEvent::EntersBattlefield {
            object: gid,
            controller,
            tapped: false,
            counters: Vec::new(),
            as_enters_choice: None,
            copy_of: None,
        };

        let mut active = crate::replacement::collect_active_replacement_effects(self, None);
        if let Some(g) = self.battlefield.find(gid) {
            let chars = self.compute_characteristics(g);
            for ab in &chars.abilities {
                if let Ability::Static(sa) = ab {
                    if let Some(ref repl) = sa.replacement {
                        if repl.is_self {
                            active.push(crate::replacement::ReplacementEffectRecord {
                                id: 9_999_999,
                                source: gid,
                                source_name: chars.name.clone(),
                                controller,
                                effect: repl.clone(),
                                duration:
                                    mtg_ir::continuous::EffectDuration::WhileSourceOnBattlefield,
                                remaining_shield: None,
                            });
                        }
                    }
                }
            }
        }

        for r in active {
            if crate::replacement::replacement_applies_to_event(self, &r, &ev) {
                crate::replacement::apply_replacement_to_event(self, r.id, &mut ev);
            }
        }

        self.execute_final_event(ev);
    }

    /// State-based actions check loop (rule 704).
    pub fn check_state_based_actions(&mut self) -> Option<GameOver> {
        let player_count = self.players.len();

        loop {
            let mut changed = false;

            // Rule 704.5a: Life <= 0; Rule 704.5b: Drew from empty library
            let mut newly_lost = Vec::new();
            for player in &mut self.players {
                if !player.lost && (player.life <= Qty::ZERO || player.drew_from_empty) {
                    player.lost = true;
                    changed = true;
                    let seat = player.seat;
                    let reason = if player.drew_from_empty {
                        "Drew from empty library".to_string()
                    } else {
                        "Life total reached 0 or less".to_string()
                    };
                    self.log_events.push(LogEvent::PlayerLoss { seat, reason });
                    newly_lost.push(seat);
                }
            }
            // Rule 800.4a: a player who loses leaves the game with everything they own, but only
            // when the game goes on. When it ends (rule 104.2a), the table stays as it was.
            let still_playing = self.players.iter().filter(|p| !p.lost).count();
            if still_playing >= 2 {
                for seat in newly_lost {
                    self.remove_player_objects(seat);
                }
            }

            // Rule 704.5d: Tokens in zones other than battlefield cease to exist
            for player in &mut self.players {
                player
                    .hand
                    .groups
                    .retain(|g| !matches!(g.state.kind, ObjectKind::Token(_)));
                player
                    .library
                    .runs
                    .retain(|g| !matches!(g.state.kind, ObjectKind::Token(_)));
                player
                    .graveyard
                    .runs
                    .retain(|g| !matches!(g.state.kind, ObjectKind::Token(_)));
            }
            self.exile
                .groups
                .retain(|g| !matches!(g.state.kind, ObjectKind::Token(_)));
            self.command
                .groups
                .retain(|g| !matches!(g.state.kind, ObjectKind::Token(_)));
            self.stack
                .runs
                .retain(|g| !matches!(g.state.kind, ObjectKind::Token(_)));

            // Rule 704.5q: +1/+1 and -1/-1 counter cancelation
            for group in &mut self.battlefield.groups {
                let p1 = group
                    .state
                    .counters
                    .get(&CounterKind::P1P1)
                    .cloned()
                    .unwrap_or(Qty::ZERO);
                let m1 = group
                    .state
                    .counters
                    .get(&CounterKind::M1M1)
                    .cloned()
                    .unwrap_or(Qty::ZERO);
                if p1.is_positive() && m1.is_positive() {
                    let cancel = p1.clone().min(m1.clone());
                    group
                        .state
                        .counters
                        .insert(CounterKind::P1P1, &p1 - &cancel);
                    group
                        .state
                        .counters
                        .insert(CounterKind::M1M1, &m1 - &cancel);
                    changed = true;
                }
            }

            // Rule 704.5f & 704.5g & 704.5h: Creature death from toughness <= 0, lethal damage, or deathtouch damage
            let mut dead_groups = Vec::new();
            for group in &self.battlefield.groups {
                let chars = self.compute_characteristics(group);
                if chars.card_types.contains(&CardType::Creature) {
                    let eff_toughness = chars.toughness.unwrap_or(0);
                    let indestructible = is_indestructible(&chars.keywords);

                    let dies_zero_toughness = eff_toughness <= 0;
                    let dies_damage = !indestructible
                        && (group.state.marked_damage >= eff_toughness
                            || group.state.deathtouch_damage);

                    if dies_zero_toughness || dies_damage {
                        dead_groups.push((group.id, group.qty.clone(), group.state.clone()));
                    }
                }
            }

            // Rule 704.5i: Planeswalker with loyalty 0 is put into its owner's graveyard
            for group in &self.battlefield.groups {
                if let Some(def) = self.get_card_def(&group.state.kind)
                    && def.face.card_types.contains(&CardType::Planeswalker)
                {
                    let loyalty = group
                        .state
                        .counters
                        .get(&CounterKind::Loyalty)
                        .cloned()
                        .unwrap_or(Qty::ZERO);
                    if loyalty.is_zero() {
                        dead_groups.push((group.id, group.qty.clone(), group.state.clone()));
                    }
                }
            }

            for (gid, qty, state) in dead_groups {
                changed = true;
                self.lki.record(gid, state.clone(), ZoneId::Battlefield);
                let owner = state.owner.0;
                self.apply_and_execute_event(PendingEvent::ZoneChange {
                    object: gid,
                    from: ZoneId::Battlefield,
                    to: ZoneId::Graveyard(owner),
                    qty,
                });
            }

            if !changed {
                break;
            }
        }

        // Check victory / loss condition
        let alive: Vec<usize> = self
            .players
            .iter()
            .enumerate()
            .filter(|(_, p)| !p.lost)
            .map(|(i, _)| i)
            .collect();

        if alive.len() == 1 && player_count > 1 {
            let winner = alive[0];
            Some(GameOver {
                winner: Some(winner),
                reason: format!("Seat {} won: all other players lost.", winner + 1),
            })
        } else if alive.is_empty() {
            Some(GameOver {
                winner: None,
                reason: "Game drawn: all players lost simultaneously.".to_string(),
            })
        } else {
            None
        }
    }

    /// Rule 511.3: as the combat phase ends, creatures stop attacking and blocking, and the
    /// combat damage of this combat is history.
    fn end_combat(&mut self) {
        for g in &mut self.battlefield.groups {
            g.state.attacking = None;
            g.state.blocking = None;
        }
        self.attacks.clear();
        self.blocks.clear();
        self.blocked_attackers.clear();
        self.combat_damage_events.clear();
        self.release_pins();
    }

    /// Pins keep a group's id while a spell on the stack or a combat refers to it. Once
    /// nothing does, the pins go, and identical groups merge into piles again.
    fn release_pins(&mut self) {
        if !self.stack.runs.is_empty() || !self.attacks.is_empty() || !self.blocks.is_empty() {
            return;
        }
        for g in &mut self.battlefield.groups {
            g.pinned = false;
        }
        self.battlefield.merge_equal_unpinned();
    }

    /// Removes every object that a player owns, when that player leaves the game (rule 800.4a).
    fn remove_player_objects(&mut self, seat: usize) {
        let player = &mut self.players[seat];
        player.hand.groups.clear();
        player.library.runs.clear();
        player.graveyard.runs.clear();
        let owner = PlayerId(seat);
        self.battlefield.groups.retain(|g| g.state.owner != owner);
        self.exile.groups.retain(|g| g.state.owner != owner);
        self.command.groups.retain(|g| g.state.owner != owner);
        self.stack.runs.retain(|g| g.state.owner != owner);
    }

    /// Whether a permanent can pay a {T} cost now: it is untapped, and a creature among them
    /// has been under its controller's control since the turn began or has haste (rule 302.6).
    pub fn can_pay_tap_cost(&self, group: &Group) -> bool {
        if group.state.tapped {
            return false;
        }
        let is_creature = self
            .get_card_def(&group.state.kind)
            .is_some_and(|d| d.is_creature());
        !(is_creature
            && group.state.summoning_sick
            && !self.has_keyword(&group.state, KeywordId::Haste))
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
            if self.players[self.active_player].lost && self.step != Step::Cleanup {
                self.step = Step::Cleanup;
                self.phase = Phase::Ending;
                self.priority_player = None;
                self.consecutive_passes = 0;
            } else if let Some(p) = self.priority_player
                && self.players[p].lost
            {
                self.priority_player = Some(self.active_player);
                self.consecutive_passes = 0;
            }

            match self.step {
                Step::Untap => {
                    let active = PlayerId(self.active_player);
                    for group in &mut self.battlefield.groups {
                        if group.state.controller == active {
                            group.state.tapped = false;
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

                    if !skips_draw && !self.has_drawn_this_turn {
                        self.draw_cards(self.active_player, 1);
                        self.has_drawn_this_turn = true;
                    }

                    if let Some(go) = self.check_state_based_actions() {
                        self.stage = GameStage::Over(go.clone());
                        let req = DecisionRequest::GameOver(go);
                        self.pending_request = Some(req.clone());
                        return req;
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
                    self.check_step_triggers(Step::BeginningOfCombat);
                    let seat = self.priority_player.unwrap_or(self.active_player);
                    return self.priority_request_or_triggers(seat);
                }
                Step::DeclareAttackers => {
                    if !self.declared_attackers_this_step {
                        let active = PlayerId(self.active_player);
                        let mut legal_attackers = Vec::new();
                        for g in &self.battlefield.groups {
                            if g.state.controller == active && !g.state.tapped {
                                let chars = self.compute_characteristics(g);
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

                        let defenders: Vec<usize> = (0..player_count)
                            .filter(|&s| s != self.active_player && !self.players[s].lost)
                            .collect();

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
                    }
                    let seat = self.priority_player.unwrap_or(self.active_player);
                    return self.priority_request_or_triggers(seat);
                }
                Step::EndOfCombat | Step::EndStep => {
                    let seat = self.priority_player.unwrap_or(self.active_player);
                    return self.priority_request_or_triggers(seat);
                }
                Step::Cleanup => {
                    let hand_count = self.players[self.active_player]
                        .hand
                        .total_count()
                        .to_usize()
                        .unwrap_or(0);
                    if hand_count > 7 && !self.has_discarded_in_cleanup {
                        let excess = hand_count - 7;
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

                    for g in &mut self.battlefield.groups {
                        g.state.marked_damage = 0;
                        g.state.deathtouch_damage = false;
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
                    self.active_player = self.next_alive(self.active_player);
                    // Every turn has its own number (rule 500.1), not every round.
                    self.turn_number += 1;
                    self.step = Step::Untap;
                    self.phase = Phase::Beginning;
                    self.lands_played_this_turn = 0;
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
        DecisionRequest::Priority { seat, actions }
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
        self.state_matches_filter(&group.state, filter, viewer)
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
                        .face
                        .mana_cost
                        .as_ref()
                        .map(|c| c.colors())
                        .unwrap_or_default(),
                    ObjectKind::Ability(_) => Vec::new(),
                };
                leaf.matches_static(
                    &def.face.card_types,
                    &def.face.supertypes,
                    &def.face.subtypes,
                    &colors,
                    state.tapped,
                    state.controller.0 == viewer,
                )
            }
        }
    }

    pub fn get_legal_target_choices(
        &self,
        seat: usize,
        filter: &TargetFilter,
    ) -> Vec<TargetChoice> {
        let mut choices = Vec::new();
        match filter {
            TargetFilter::AnyTarget => {
                for g in &self.battlefield.groups {
                    if let Some(def) = self.get_card_def(&g.state.kind)
                        && (def.is_creature()
                            || def.face.card_types.contains(&CardType::Planeswalker)
                            || def.face.card_types.contains(&CardType::Battle))
                    {
                        let is_opp = g.state.controller.0 != seat;
                        if !is_hexproof_against(&self.keywords_of(&g.state), is_opp) {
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
                    if self.matches_filter_static(g, f, seat) {
                        let is_opp = g.state.controller.0 != seat;
                        if !is_hexproof_against(&self.keywords_of(&g.state), is_opp) {
                            choices.push(TargetChoice::Object(g.id));
                        }
                    }
                }
            }
            TargetFilter::Spell(f) => {
                for r in &self.stack.runs {
                    if self.state_matches_filter(&r.state, f, seat) {
                        choices.push(TargetChoice::Object(r.id));
                    }
                }
            }
            TargetFilter::Ability(f) => {
                for r in &self.stack.runs {
                    if matches!(r.state.kind, ObjectKind::Ability(_))
                        && self.state_matches_filter(&r.state, f, seat)
                    {
                        choices.push(TargetChoice::Object(r.id));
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

    fn mulligans_owed(&self, seat: usize) -> usize {
        let taken = self.players[seat].mulligan_count as usize;
        let owed = if self.players.len() >= 3 {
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
        let result = self.apply(decision);
        match result {
            Ok(()) => {
                if self.pending_request == old_req {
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

        match decision {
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
                                self.collect_triggers();
                                self.process_pending_triggers_apnap();
                                self.priority_player = Some(self.active_player);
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
                    DecisionRequest::Priority { seat, actions } => {
                        if !actions.contains(&PriorityAction::PlayLand { group_id }) {
                            return Err(DecisionError::InvalidDecision(
                                "Cannot play land right now or illegal land choice".to_string(),
                            ));
                        }
                        let seat = *seat;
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
                        // A land that is also a creature, such as a land creature, has
                        // summoning sickness like any creature (rule 302.6).
                        battlefield_state.summoning_sick =
                            self.catalog.get(&card_id).is_some_and(|d| d.is_creature());

                        let new_gid = self.gen_group_id();
                        let actual_gid =
                            self.battlefield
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

                        self.decision_log.push(Decision::PlayLand { group_id });
                        self.log_events.push(LogEvent::PlayLand { seat, card_id });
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
                let DecisionRequest::Priority { seat, actions } = req else {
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
                let group = self.players[seat]
                    .hand
                    .find(group_id)
                    .ok_or(DecisionError::ObjectNotFound(group_id.0))?;
                let card_id = match &group.state.kind {
                    ObjectKind::Card(id) => id.clone(),
                    _ => {
                        return Err(DecisionError::InvalidDecision(
                            "Tokens cannot be cast".to_string(),
                        ));
                    }
                };
                let def = self
                    .catalog
                    .get(&card_id)
                    .ok_or(DecisionError::ObjectNotFound(group_id.0))?;

                // The cast can be cancelled until the spell is on the stack: keep the game as
                // it is now, without its own log, which stays with the game.
                let mut checkpoint = self.clone();
                checkpoint.cast_checkpoint = None;
                checkpoint.decision_log = Vec::new();
                self.cast_checkpoint = Some(Box::new(checkpoint));

                let targets = def.face.spell_targets();
                if !targets.is_empty() {
                    let mut legal_choices = Vec::new();
                    for spec in &targets {
                        legal_choices.push(self.get_legal_target_choices(seat, &spec.filter));
                    }
                    self.pending_cast = Some(PendingCast {
                        seat,
                        spell_group_id: group_id,
                        chosen_targets: Vec::new(),
                        cost: ManaCost::default(),
                        activation: None,
                    });
                    self.pending_request = Some(DecisionRequest::ChooseTargets {
                        seat,
                        spell_group_id: group_id,
                        targets: targets.into_iter().cloned().collect(),
                        legal_choices,
                    });
                    self.decision_log.push(Decision::CastSpell { group_id });
                    return Ok(());
                }

                // No targets: pay cost and move to stack
                self.pending_cast = Some(PendingCast {
                    seat,
                    spell_group_id: group_id,
                    chosen_targets: Vec::new(),
                    cost: ManaCost::default(),
                    activation: None,
                });
                self.finish_cast(seat, group_id, Vec::new())?;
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

                self.decision_log.push(Decision::ChooseTargets {
                    targets: targets.clone(),
                });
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
                    DecisionRequest::Priority { seat, actions } => {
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
                    .ok_or(DecisionError::ObjectNotFound(group_id.0))?;
                if group.qty < qty {
                    return Err(DecisionError::InsufficientQuantity);
                }

                let def = self
                    .get_card_def(&group.state.kind)
                    .ok_or(DecisionError::ObjectNotFound(group_id.0))?;
                let ability = def.face.abilities.get(ability_index).ok_or_else(|| {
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

                    if !targets.is_empty() {
                        let mut legal_choices = Vec::new();
                        for spec in &targets {
                            legal_choices.push(self.get_legal_target_choices(seat, &spec.filter));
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
                            },
                        };
                        self.pending_cast = Some(PendingCast {
                            seat,
                            spell_group_id: group_id,
                            chosen_targets: Vec::new(),
                            cost: ManaCost::default(),
                            activation: Some(pending_act),
                        });
                        self.pending_request = Some(DecisionRequest::ChooseTargets {
                            seat,
                            spell_group_id: group_id,
                            targets,
                            legal_choices,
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
                    self.pending_cast = Some(PendingCast {
                        seat,
                        spell_group_id: group_id,
                        chosen_targets: Vec::new(),
                        cost: ManaCost::default(),
                        activation: None,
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
                for cost in costs {
                    match cost {
                        Cost::Tap => {
                            split_group.state.tapped = true;
                        }
                        Cost::SacrificeSelf => {
                            sacrificed = true;
                        }
                        Cost::Sacrifice { filter, count: _ } => {
                            let match_id = self
                                .battlefield
                                .groups
                                .iter()
                                .find(|g| {
                                    g.state.controller.0 == seat
                                        && self.matches_filter_static(g, &filter, seat)
                                })
                                .map(|g| g.id)
                                .ok_or_else(|| {
                                    DecisionError::InvalidDecision(
                                        "No permanent to sacrifice".to_string(),
                                    )
                                })?;

                            let sac_split_id = self.gen_group_id();
                            let sac_group = self
                                .battlefield
                                .split_off(match_id, &Qty::ONE, sac_split_id)
                                .ok_or(DecisionError::ObjectNotFound(match_id.0))?;
                            self.lki
                                .record(match_id, sac_group.state.clone(), ZoneId::Battlefield);
                            let new_gid = self.gen_group_id();
                            self.players[seat].graveyard.push_top(Group::new(
                                new_gid,
                                Qty::ONE,
                                sac_group.state,
                            ));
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
                    }
                }

                if sacrificed {
                    self.lki
                        .record(group_id, split_group.state.clone(), ZoneId::Battlefield);
                    let new_gid = self.gen_group_id();
                    self.players[seat].graveyard.push_top(Group::new(
                        new_gid,
                        qty.clone(),
                        split_group.state,
                    ));
                } else {
                    let keep_id = split_group.id;
                    self.battlefield
                        .insert(split_group.state, qty.clone(), false, keep_id);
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

                for (gid, qty, def_seat) in &attacks {
                    let new_split_id = self.gen_group_id();
                    let mut split = self
                        .battlefield
                        .split_off(*gid, qty, new_split_id)
                        .ok_or(DecisionError::ObjectNotFound(gid.0))?;
                    if taps_on_attack(&self.keywords_of(&split.state)) {
                        split.state.tapped = true;
                    }
                    split.state.attacking = Some(*def_seat);
                    let new_gid = self.gen_group_id();
                    self.battlefield
                        .insert(split.state, qty.clone(), false, new_gid);
                    self.attacks.push(AttackDeclaration {
                        attacker_group: new_gid,
                        qty: qty.clone(),
                        defender_seat: *def_seat,
                    });
                    self.game_events.push(crate::events::GameEvent {
                        kind: crate::events::GameEventKind::Attacks {
                            attacker: new_gid,
                            defender_seat: *def_seat,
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
                        let new_att_gid = self.gen_group_id();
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
                            let def_seat = self.attacks[pos].defender_seat;
                            self.attacks.push(AttackDeclaration {
                                attacker_group: new_att_gid,
                                qty: block.attackers.clone(),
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
                    let new_gid = self.gen_group_id();
                    self.battlefield
                        .insert(split.state, block.blockers.clone(), true, new_gid);
                    self.blocks.push(BlockDeclaration {
                        blocker_group: new_gid,
                        qty: block.blockers.clone(),
                        attacker_group: target_att_gid,
                    });
                    self.blocked_attackers.insert(target_att_gid);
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

                        self.has_discarded_in_cleanup = true;
                        self.decision_log.push(Decision::Discard { card_ids });
                        self.log_events.push(LogEvent::Discard {
                            seat,
                            card_ids: card_identifiers,
                        });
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

                let group = split.ok_or(DecisionError::ObjectNotFound(group_id.0))?;
                if from_zone == ZoneId::Battlefield || to_zone == ZoneId::Battlefield {
                    self.bump_characteristics_generation();
                }
                self.lki.record(group_id, group.state.clone(), from_zone);

                let card_name = match &group.state.kind {
                    ObjectKind::Card(id) => self.card_name(id),
                    ObjectKind::Token(t) => t.name.clone(),
                    ObjectKind::Ability(ab) => ab
                        .source_card_id
                        .as_deref()
                        .map(|id| self.card_name(id))
                        .unwrap_or_else(|| "Ability".to_string()),
                };

                let new_gid = self.gen_group_id();
                match to_zone {
                    ZoneId::Battlefield => {
                        self.battlefield
                            .insert(group.state, qty.clone(), false, new_gid);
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
                self.pending_triggers = other_triggers;

                for &idx in &order {
                    let pt = player_triggers[idx].clone();
                    self.put_triggered_ability_on_stack(pt);
                }

                self.decision_log.push(Decision::OrderTriggers { order });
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
        }
    }

    /// Changes the state of `qty` members of a battlefield group, merges the result by state,
    /// and keeps the combat declarations pointing at the groups the creatures are now in.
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

    /// Moves `qty` members of an attacking or blocking group to another group, or out of the
    /// game's combat when they leave the battlefield, so that declarations never name more
    /// creatures than a group holds.
    ///
    /// Blockers follow the attackers they block: when attackers move to a new group, their share
    /// of each blocking pile moves with them and blocks the new group, because a blocked creature
    /// stays blocked (rule 509.1h). When attackers leave, their share of blockers keeps blocking
    /// the creatures that left, so it deals no damage to the attackers that stay.
    pub(crate) fn move_combat_members(&mut self, from: GroupId, to: CombatMove, qty: &Qty) {
        // The attacker pile held this many before the move.
        let before = &self
            .battlefield
            .find(from)
            .map(|g| g.qty.clone())
            .unwrap_or(Qty::ZERO)
            + qty;

        if let Some(pos) = self.attacks.iter().position(|a| a.attacker_group == from) {
            let take = self.attacks[pos].qty.clone().min(qty.clone());
            let defender_seat = self.attacks[pos].defender_seat;
            self.attacks[pos].qty = &self.attacks[pos].qty - &take;
            if self.attacks[pos].qty.is_zero() {
                self.attacks.remove(pos);
            }
            if let CombatMove::To(to) = to {
                if self.blocked_attackers.contains(&from) {
                    self.blocked_attackers.insert(to);
                }
                if let Some(other) = self.attacks.iter_mut().find(|a| a.attacker_group == to) {
                    other.qty += &take;
                } else {
                    self.attacks.push(AttackDeclaration {
                        attacker_group: to,
                        qty: take,
                        defender_seat,
                    });
                }
            }
            let now = match to {
                CombatMove::To(id) | CombatMove::Left(id) => id,
            };
            self.move_blockers_of(from, now, qty, &before);
        }

        if let Some(pos) = self.blocks.iter().position(|b| b.blocker_group == from) {
            let take = self.blocks[pos].qty.clone().min(qty.clone());
            let attacker_group = self.blocks[pos].attacker_group;
            self.blocks[pos].qty = &self.blocks[pos].qty - &take;
            if self.blocks[pos].qty.is_zero() {
                self.blocks.remove(pos);
            }
            if let CombatMove::To(to) = to {
                self.add_block(to, take, attacker_group);
            }
        }
    }

    /// Moves the share of blockers that blocks `moved` of the `before` attackers in `from` so
    /// that they block `to` instead, splitting each blocking pile as needed.
    fn move_blockers_of(&mut self, from: GroupId, to: GroupId, moved: &Qty, before: &Qty) {
        let blocking: Vec<(GroupId, Qty)> = self
            .blocks
            .iter()
            .filter(|b| b.attacker_group == from)
            .map(|b| (b.blocker_group, b.qty.clone()))
            .collect();
        for (blocker, block_qty) in blocking {
            let share = match (block_qty.to_i64(), moved.to_i64(), before.to_i64()) {
                (Some(b), Some(m), Some(t)) if t > 0 => Qty::from(b * m / t),
                _ => block_qty.clone(),
            };
            if share.is_zero() {
                continue;
            }
            let spare = self.gen_group_id();
            let Some(new_blocker) = self.battlefield.modify_state(
                blocker,
                &share,
                |state| state.blocking = Some(to),
                spare,
            ) else {
                continue;
            };
            if let Some(pos) = self
                .blocks
                .iter()
                .position(|b| b.blocker_group == blocker && b.attacker_group == from)
            {
                self.blocks[pos].qty = &self.blocks[pos].qty - &share;
                if self.blocks[pos].qty.is_zero() {
                    self.blocks.remove(pos);
                }
            }
            self.add_block(new_blocker, share, to);
        }
    }

    fn add_block(&mut self, blocker_group: GroupId, qty: Qty, attacker_group: GroupId) {
        self.blocked_attackers.insert(attacker_group);
        if let Some(other) = self
            .blocks
            .iter_mut()
            .find(|b| b.blocker_group == blocker_group && b.attacker_group == attacker_group)
        {
            other.qty += &qty;
        } else {
            self.blocks.push(BlockDeclaration {
                blocker_group,
                qty,
                attacker_group,
            });
        }
    }

    fn has_first_strike_combatants(&self) -> bool {
        let attackers = self.attacks.iter().map(|a| a.attacker_group);
        let blockers = self.blocks.iter().map(|b| b.blocker_group);
        attackers.chain(blockers).any(|id| {
            self.battlefield
                .find(id)
                .is_some_and(|g| has_first_strike_damage(&self.keywords_of(&g.state)))
        })
    }

    /// The request for the next defending player who has not declared blockers, in turn order
    /// from the active player (rule 802.4). Each blocks only creatures attacking them, with
    /// creatures they control (rule 802.4a). A player with nothing that can block those
    /// attackers has nothing to decide and is passed over.
    fn next_block_request(&mut self) -> Option<DecisionRequest> {
        let count = self.players.len();
        for offset in 1..count {
            let seat = (self.active_player + offset) % count;
            if self.players[seat].lost || self.blockers_declared_by.contains(&seat) {
                continue;
            }
            let attackers: Vec<GroupId> = self
                .attacks
                .iter()
                .filter(|a| a.defender_seat == seat)
                .map(|a| a.attacker_group)
                .collect();
            if attackers.is_empty() {
                continue;
            }
            let attacker_info: Vec<(Vec<KeywordId>, bool)> = attackers
                .iter()
                .filter_map(|id| self.battlefield.find(*id))
                .map(|g| {
                    let chars = self.compute_characteristics(g);
                    (chars.keywords, chars.cant_be_blocked)
                })
                .collect();
            let mut legal_blockers = Vec::new();
            for g in &self.battlefield.groups {
                if g.state.controller.0 == seat && !g.state.tapped {
                    let chars = self.compute_characteristics(g);
                    if chars
                        .card_types
                        .contains(&mtg_ir::card_type::CardType::Creature)
                        && !chars.cant_block
                    {
                        if attacker_info.iter().any(|(a_kw, cant_be_blocked)| {
                            !cant_be_blocked && can_block(a_kw, &chars.keywords)
                        }) {
                            legal_blockers.push(g.id);
                        }
                    }
                }
            }
            if legal_blockers.is_empty() {
                self.blockers_declared_by.push(seat);
                continue;
            }
            return Some(DecisionRequest::DeclareBlockers {
                seat,
                legal_blockers,
                attackers,
            });
        }
        None
    }

    /// The request for the attacking player to divide combat damage in this step, unless no
    /// attacker has a choice or the player has divided it already.
    fn damage_assignment_request(&self, is_first_strike: bool) -> Option<DecisionRequest> {
        if self.damage_assignments.is_some() {
            return None;
        }
        let choices: Vec<_> = self
            .combat_attackers()
            .iter()
            .filter_map(|a| damage_choice(a, is_first_strike))
            .collect();
        if choices.is_empty() {
            return None;
        }
        Some(DecisionRequest::AssignCombatDamage {
            seat: self.active_player,
            first_strike: is_first_strike,
            choices,
        })
    }

    /// Each attacking group still on the battlefield, with its blockers still there.
    fn combat_attackers(&self) -> Vec<AttackerInCombat> {
        let combatant = |g: &Group| -> Option<CombatantInfo> {
            let chars = self.compute_characteristics(g);
            Some(CombatantInfo {
                group_id: g.id,
                qty: g.qty.clone(),
                power: chars.power.unwrap_or(0),
                toughness: chars.toughness.unwrap_or(0),
                keywords: chars.keywords,
                marked_damage: g.state.marked_damage,
            })
        };

        let mut attackers = Vec::new();
        for att in &self.attacks {
            // An attacker that left the battlefield deals and takes no damage.
            let Some(info) = self
                .battlefield
                .find(att.attacker_group)
                .and_then(combatant)
            else {
                continue;
            };
            let blocks: Vec<&BlockDeclaration> = self
                .blocks
                .iter()
                .filter(|b| b.attacker_group == att.attacker_group)
                .collect();
            let blockers = blocks
                .iter()
                .filter_map(|b| self.battlefield.find(b.blocker_group).and_then(combatant))
                .collect();
            attackers.push(AttackerInCombat {
                info,
                defender_seat: att.defender_seat,
                blocked: self.blocked_attackers.contains(&att.attacker_group) || !blocks.is_empty(),
                blockers,
                assignment: None,
            });
        }
        attackers
    }

    fn perform_combat_damage(&mut self, is_first_strike: bool) {
        // Each attacker divides its damage as its controller chose, if it had a choice.
        let chosen = self.damage_assignments.take().unwrap_or_default();
        let mut attackers = self.combat_attackers();
        for attacker in &mut attackers {
            attacker.assignment = chosen
                .iter()
                .find(|a| a.attacker == attacker.info.group_id)
                .cloned();
        }

        let damage = assign_combat_damage(&attackers, is_first_strike);

        let mut final_events = Vec::new();
        for evt in &damage.events {
            let target_choice = match evt.target {
                CombatDamageTarget::Player(seat) => TargetChoice::Player(PlayerId(seat)),
                CombatDamageTarget::Group(gid) => TargetChoice::Object(gid),
            };
            let ev = PendingEvent::Damage {
                source: evt.source,
                target: target_choice,
                amount: evt.amount.clone(),
                is_combat: true,
            };
            let applied_ids = Vec::new();
            if let Ok(final_ev) = crate::replacement::apply_replacement_chain(self, ev, applied_ids)
            {
                if let PendingEvent::Damage { amount, .. } = final_ev {
                    if amount > Qty::ZERO {
                        final_events.push(CombatDamageEvent {
                            source: evt.source,
                            target: evt.target,
                            amount,
                        });
                    }
                }
            } else {
                final_events.push(evt.clone());
            }
        }

        let mut original_total_for_target: std::collections::HashMap<GroupId, Qty> =
            std::collections::HashMap::new();
        for evt in &damage.events {
            if let CombatDamageTarget::Group(gid) = evt.target {
                *original_total_for_target.entry(gid).or_insert(Qty::ZERO) += &evt.amount;
            }
        }
        let mut new_total_for_target: std::collections::HashMap<GroupId, Qty> =
            std::collections::HashMap::new();
        for evt in &final_events {
            if let CombatDamageTarget::Group(gid) = evt.target {
                *new_total_for_target.entry(gid).or_insert(Qty::ZERO) += &evt.amount;
            }
        }

        // Mark damage object by object: a pile whose objects take different damage splits.
        for mark in &damage.marks {
            let Some(group) = self.battlefield.find(mark.target) else {
                continue;
            };
            let orig = original_total_for_target
                .get(&mark.target)
                .cloned()
                .unwrap_or(Qty::ZERO);
            let new_tot = new_total_for_target
                .get(&mark.target)
                .cloned()
                .unwrap_or(Qty::ZERO);
            if new_tot.is_zero() && !orig.is_zero() {
                continue;
            }
            let (each, deathtouch) = (mark.each, mark.deathtouch);
            let dmg_to_mark = if orig == new_tot {
                each
            } else if let (Some(o), Some(n)) = (orig.to_i64(), new_tot.to_i64()) {
                if o > 0 {
                    ((each as i64 * n) / o) as i32
                } else {
                    each
                }
            } else {
                each
            };
            let count = group.qty.clone().min(mark.count.clone());
            self.modify_battlefield_state(mark.target, &count, |state| {
                state.marked_damage += dmg_to_mark;
                if deathtouch {
                    state.deathtouch_damage = true;
                }
            });
        }

        for evt in &final_events {
            if let CombatDamageTarget::Player(seat) = evt.target {
                self.players[seat].life -= &evt.amount;
            }
            // Lifelink (rule 702.15b): the source's controller gains the damage it dealt.
            if let Some(src_group) = self.battlefield.find(evt.source)
                && self.has_keyword(&src_group.state, KeywordId::Lifelink)
            {
                let ctrl = src_group.state.controller.0;
                self.players[ctrl].life += &evt.amount;
            }
        }

        for evt in &final_events {
            self.game_events.push(GameEvent {
                kind: GameEventKind::CombatDamage(evt.clone()),
                qty: Qty::ONE,
            });
        }
        self.combat_damage_events.extend(final_events);
    }

    pub fn seat_view(&self, viewer_seat: usize) -> SeatView {
        let players = self
            .players
            .iter()
            .map(|p| PlayerSeatView {
                seat: p.seat,
                life: p.life.clone(),
                mana_pool: p.mana_pool.clone(),
                hand_count: p.hand.total_count(),
                hand: if p.seat == viewer_seat {
                    Some(p.hand.groups.iter().map(GroupView::from_group).collect())
                } else {
                    None
                },
                library_count: p.library.total_count(),
                graveyard: p.graveyard.runs.iter().map(GroupView::from_group).collect(),
            })
            .collect();

        SeatView {
            viewer_seat,
            turn_number: self.turn_number,
            active_player: self.active_player,
            priority_player: self.priority_player,
            phase: self.phase,
            step: self.step,
            players,
            battlefield: self
                .battlefield
                .groups
                .iter()
                .map(|g| {
                    GroupView::from_group_with_characteristics(
                        g,
                        Some(&self.compute_characteristics(g)),
                    )
                })
                .collect(),
            stack: self.stack.runs.iter().map(GroupView::from_group).collect(),
            exile: self
                .exile
                .groups
                .iter()
                .map(GroupView::from_group)
                .collect(),
            command: self
                .command
                .groups
                .iter()
                .map(GroupView::from_group)
                .collect(),
            combat_damage_events: self.combat_damage_events.clone(),
            stack_just_resolved: self.stack_just_resolved,
            log: self.seat_log(viewer_seat),
            decision_index: self.decision_log.len(),
        }
    }

    pub fn full_view(&self) -> FullView {
        let players = self
            .players
            .iter()
            .map(|p| PlayerFullView {
                seat: p.seat,
                life: p.life.clone(),
                mana_pool: p.mana_pool.clone(),
                hand: p.hand.groups.clone(),
                library: p.library.runs.clone(),
                graveyard: p.graveyard.runs.clone(),
            })
            .collect();

        FullView {
            turn_number: self.turn_number,
            active_player: self.active_player,
            priority_player: self.priority_player,
            phase: self.phase,
            step: self.step,
            players,
            battlefield: self.battlefield.groups.clone(),
            stack: self.stack.runs.clone(),
            exile: self.exile.groups.clone(),
            command: self.command.groups.clone(),
            combat_damage_events: self.combat_damage_events.clone(),
            stack_just_resolved: self.stack_just_resolved,
            log: self.full_log(),
            decision_index: self.decision_log.len(),
        }
    }

    pub fn card_name(&self, card_id: &str) -> String {
        self.catalog
            .get(card_id)
            .map(|d| d.name)
            .unwrap_or_else(|| card_id.to_string())
    }

    pub fn format_event(&self, event: &LogEvent, viewer: Option<usize>) -> String {
        match event {
            LogEvent::TurnStart {
                turn_number,
                active_player,
            } => {
                format!(
                    "Turn {turn_number} begins (Seat {} active)",
                    active_player + 1
                )
            }
            LogEvent::Draw {
                seat,
                count,
                card_ids: _,
            } => {
                let s = seat + 1;
                if *count == 1 {
                    format!("Seat {s} draws a card")
                } else {
                    format!("Seat {s} draws {count} cards")
                }
            }
            LogEvent::PlayLand { seat, card_id } => {
                format!("Seat {} plays {}", seat + 1, self.card_name(card_id))
            }
            LogEvent::CastSpell { seat, card_id } => {
                format!("Seat {} casts {}", seat + 1, self.card_name(card_id))
            }
            LogEvent::ResolveSpell { card_id } => {
                format!("{} resolves", self.card_name(card_id))
            }
            LogEvent::Mulligan { seat, count } => {
                if *count <= 1 {
                    format!("Seat {} mulligans", seat + 1)
                } else {
                    format!("Seat {} mulligans again ({count} in all)", seat + 1)
                }
            }
            LogEvent::Keep { seat } => {
                format!("Seat {} keeps", seat + 1)
            }
            LogEvent::BottomCards {
                seat,
                count,
                card_ids,
            } => {
                let s = seat + 1;
                if viewer.is_none() || viewer == Some(*seat) {
                    let names: Vec<_> = card_ids.iter().map(|id| self.card_name(id)).collect();
                    format!("Seat {s} puts {} on the bottom", names.join(", "))
                } else {
                    format!(
                        "Seat {s} puts {count} card{} on the bottom",
                        if *count == 1 { "" } else { "s" }
                    )
                }
            }
            LogEvent::Discard { seat, card_ids } => {
                let names: Vec<_> = card_ids.iter().map(|id| self.card_name(id)).collect();
                format!("Seat {} discards {}", seat + 1, names.join(", "))
            }
            LogEvent::CreateTokens { seat, name, qty } => {
                format!(
                    "Seat {} creates {qty} {name} token{}",
                    seat + 1,
                    if *qty == Qty::ONE { "" } else { "s" }
                )
            }
            LogEvent::MoveObjects {
                from_zone,
                to_zone,
                card_name,
                qty,
            } => {
                let from_str = zone_name(from_zone);
                let to_str = zone_name(to_zone);
                let both_visible =
                    is_zone_visible_to(from_zone, viewer) && is_zone_visible_to(to_zone, viewer);
                if both_visible {
                    format!("Moved {qty} {card_name} from {from_str} to {to_str}")
                } else {
                    let card_desc = if qty == &Qty::ONE {
                        "1 card".to_string()
                    } else {
                        format!("{qty} cards")
                    };
                    format!("Moved {card_desc} from {from_str} to {to_str}")
                }
            }
            LogEvent::SetLife { seat, life } => {
                format!("Seat {} life set to {life}", seat + 1)
            }
            LogEvent::PlayerLoss { seat, reason } => {
                format!("Seat {} lost: {reason}", seat + 1)
            }
        }
    }

    pub fn seat_log(&self, viewer_seat: usize) -> Vec<String> {
        self.log_events
            .iter()
            .map(|e| self.format_event(e, Some(viewer_seat)))
            .collect()
    }

    pub fn full_log(&self) -> Vec<String> {
        self.log_events
            .iter()
            .map(|e| self.format_event(e, None))
            .collect()
    }

    pub fn to_replay_file(&self) -> ReplayFile {
        ReplayFile {
            format_version: 1,
            engine_version: crate::ENGINE_VERSION.to_string(),
            config: self.config.clone(),
            decks: self.decks.clone(),
            seed: self.seed,
            decisions: self.decision_log.clone(),
        }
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

/// Where members of a combat group go when an effect splits or removes them.
#[derive(Clone, Copy, Debug)]
pub(crate) enum CombatMove {
    /// Into another group on the battlefield.
    To(GroupId),
    /// Off the battlefield, under the id of the group that left.
    Left(GroupId),
}
