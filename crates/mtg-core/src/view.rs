use crate::continuous::{ComputedCharacteristics, EffectId};
use crate::events::{CombatDamageEvent, LifeChangeEvent};
use crate::facedown::{FACE_DOWN_NAME, FACE_DOWN_NAME_SENTENCE_START};
use crate::game::{Game, LogEvent};
use crate::mana_pool::ManaPool;
use crate::object::{CommanderId, Group, GroupId, ObjectKind, PlayerId, TargetChoice};
use crate::qty::Qty;
use crate::replay::ReplayFile;
use crate::turn::{Phase, Step};
use crate::zone::ZoneId;
use mtg_ir::Ability;
use mtg_ir::card_type::{CardType, SuperType};
use mtg_ir::keyword::{KeywordAbility, KeywordId};
use mtg_ir::mana::{Color, ManaColor};
use mtg_ir::obj_ref::CounterKind;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct ObjectViewState {
    pub kind: Option<ObjectKind>,
    pub owner: usize,
    pub controller: usize,
    pub tapped: bool,
    pub face_down: bool,
    pub summoning_sick: bool,
    pub counters: BTreeMap<CounterKind, Qty>,
    #[serde(default)]
    pub stickers: Vec<crate::object::PlacedSticker>,
    /// The name the object has now, when it is not the printed one: a copy has the name it
    /// copied (rule 707.2), and stickers and other effects change names (rule 613.1c).
    #[serde(default)]
    pub current_name: Option<String>,
    pub marked_damage: i32,
    pub effective_power: Option<i32>,
    pub effective_toughness: Option<i32>,
    pub effective_keywords: Vec<KeywordId>,
    #[serde(default)]
    pub applied_effects: Vec<EffectId>,
    pub targets: Vec<TargetChoice>,
    pub attacking: Option<crate::combat::AttackTarget>,
    #[serde(default)]
    pub band: Option<u32>,
    pub blocking: Option<GroupId>,
    #[serde(default)]
    pub attached_to: Option<GroupId>,
    #[serde(default)]
    pub attached_to_player: Option<usize>,
    #[serde(default)]
    pub protector: Option<usize>,
    #[serde(default)]
    #[ts(as = "Option<u8>")]
    pub sector: Option<crate::sectors::Sector>,
    /// Die roll results stored on this permanent, as `(sides, result)` pairs (rule 706.8a).
    #[serde(default)]
    pub stored_die_rolls: Vec<(u32, u32)>,
    #[serde(default)]
    pub trace: Vec<crate::continuous::LayerTraceStep>,
    #[serde(default)]
    pub abilities: Vec<Ability>,
    #[serde(default)]
    pub card_types: Vec<CardType>,
    /// Whether the card types, subtypes and colors are the ones the object has in play now
    /// (rule 613.1d). It is false for an object outside the battlefield, which shows only
    /// what is printed.
    #[serde(default)]
    pub types_in_play: bool,
    #[serde(default)]
    pub supertypes: Vec<SuperType>,
    #[serde(default)]
    pub subtypes: Vec<String>,
    #[serde(default)]
    pub colors: Vec<Color>,
    /// The object whose art the permanent shows when it is a copy of something (rule 707.2).
    /// None for a permanent that shows its own art, and for a face-down one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub art_source: Option<crate::copy::ArtSource>,
    #[serde(default)]
    pub current_face: usize,
    #[serde(default)]
    pub x_value: Option<Qty>,
    #[serde(default)]
    pub chosen_modes: Vec<usize>,
    #[serde(default)]
    pub optional_costs_paid: Vec<crate::optional_costs::PaidCost>,
    #[serde(default)]
    pub spliced: Vec<String>,
    #[serde(default)]
    pub is_copy: bool,
    #[serde(default)]
    pub is_fused: bool,
    #[serde(default)]
    pub cast_for: Option<mtg_ir::KeywordId>,
    #[serde(default)]
    pub foretold: bool,
    #[serde(default)]
    pub plotted: bool,
    #[serde(default)]
    pub warped: bool,
    #[serde(default)]
    pub commander: Option<CommanderId>,
    /// For a Room: which halves are unlocked, bit 0 for the left half and bit 1 for the right
    /// (rule 709.5c).
    #[serde(default)]
    pub unlocked: u8,
    /// The level of a Class, or 0 when the permanent is not a Class (rule 717.2).
    #[serde(default)]
    pub class_level: u32,
    #[serde(default)]
    pub solved: bool,
    #[serde(default)]
    pub prepared: bool,
    /// For a face-down permanent its controller sees: what turning it face up costs
    /// (rules 708.5 and 708.7).
    #[serde(default)]
    pub turn_up_costs: Vec<Vec<mtg_ir::cost::Cost>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub end_aura_effect_cost: Option<mtg_ir::mana::ManaCost>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub chosen_text: Option<String>,
    /// The color the permanent chose as it entered, or its circled colors.
    #[serde(default)]
    pub chosen_colors: Vec<ManaColor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub noted_card_name: Option<String>,
    /// Whether a face-down permanent or spell has ward {2} (rules 702.168 and 701.58).
    #[serde(default)]
    pub face_down_ward: bool,
    #[serde(default)]
    pub flipped: bool,
    #[serde(default)]
    pub doors: Vec<DoorView>,
    /// The components of a merged permanent below the topmost one, top first (rule 731.2).
    /// Empty when the permanent is face down.
    #[serde(default)]
    pub merged: Vec<ObjectKind>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(optional, as = "Option<Vec<u32>>")]
    pub attraction_lights: Vec<u32>,
    #[serde(default)]
    pub goaded_by: Vec<usize>,
    #[serde(default)]
    pub detained: bool,
    #[serde(default)]
    pub monstrous: bool,
    pub renowned: bool,
    #[serde(default)]
    pub paired: Option<crate::object::Paired>,
    #[serde(default)]
    pub exerted_by: Vec<usize>,
    #[serde(default)]
    pub ring_bearer: bool,
    #[serde(default)]
    pub suspected: bool,
    pub unearthed: bool,
    #[serde(default)]
    pub harnessed: bool,
    #[serde(default)]
    pub saddled: bool,
    #[serde(default)]
    pub haunted_by: Vec<GroupId>,
    #[serde(default)]
    pub encoded_by: Vec<GroupId>,
    #[serde(default)]
    pub regeneration_shields: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct DoorView {
    pub name: String,
    pub unlocked: bool,
    pub cost: Option<mtg_ir::mana::ManaCost>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct GroupView {
    pub id: GroupId,
    pub qty: Qty,
    pub pinned: bool,
    pub state: ObjectViewState,
}

impl GroupView {
    pub fn from_group(g: &Group) -> Self {
        Self::from_group_with_characteristics(g, None)
    }

    pub fn from_group_with_characteristics(
        g: &Group,
        chars: Option<&ComputedCharacteristics>,
    ) -> Self {
        Self {
            id: g.id,
            qty: g.qty.clone(),
            pinned: g.pinned,
            state: ObjectViewState {
                kind: if g.state.face_down {
                    None
                } else if let Some(meld) = &g.state.melded {
                    Some(crate::object::ObjectKind::Card(meld.result.clone()))
                } else {
                    Some(g.state.kind.clone())
                },
                owner: g.state.owner.0,
                controller: chars.map(|c| c.controller).unwrap_or(g.state.controller.0),
                tapped: g.state.tapped,
                face_down: g.state.face_down,
                summoning_sick: g.state.summoning_sick
                    && chars.is_none_or(|c| {
                        c.card_types
                            .contains(&mtg_ir::card_type::CardType::Creature)
                            && !c.keywords.contains(&mtg_ir::keyword::KeywordId::Haste)
                    }),
                counters: g.state.counters.clone(),
                stickers: g.state.stickers.clone(),
                current_name: None,
                marked_damage: g.state.marked_damage,
                effective_power: chars.and_then(|c| c.power),
                effective_toughness: chars.and_then(|c| c.toughness),
                effective_keywords: chars.map(|c| c.keywords.clone()).unwrap_or_default(),
                applied_effects: g.state.applied_effects.clone(),
                targets: g
                    .state
                    .targets
                    .iter()
                    .copied()
                    .filter(TargetChoice::is_chosen)
                    .collect(),
                attacking: g.state.attacking,
                band: g.state.band,
                blocking: g.state.blocking,
                attached_to: g.state.attached_to,
                attached_to_player: g.state.attached_to_player,
                protector: g.state.protector,
                sector: g.state.sector,
                stored_die_rolls: g.state.stored_die_rolls.clone(),
                trace: chars.map(|c| c.trace.clone()).unwrap_or_default(),
                abilities: chars
                    .map(ComputedCharacteristics::clone_abilities)
                    .unwrap_or_default(),
                card_types: chars.map(|c| c.card_types.clone()).unwrap_or_default(),
                types_in_play: chars.is_some(),
                supertypes: chars.map(|c| c.supertypes.clone()).unwrap_or_default(),
                subtypes: chars.map(|c| c.subtypes.clone()).unwrap_or_default(),
                colors: chars.map(|c| c.colors.clone()).unwrap_or_default(),
                art_source: None,
                current_face: g.state.current_face,
                x_value: g.state.x_value.clone(),
                chosen_modes: g.state.chosen_modes.clone(),
                optional_costs_paid: g.state.optional_costs_paid.clone(),
                is_copy: g.state.is_copy,
                is_fused: g.state.is_fused,
                spliced: g
                    .state
                    .spliced
                    .iter()
                    .map(|card| card.name.clone())
                    .collect(),
                cast_for: g.state.cast_for,
                foretold: g.state.foretold.is_some(),
                plotted: g.state.plotted.is_some(),
                warped: g.state.warped.is_some(),
                commander: g.state.commander_id(),
                unlocked: g.state.room.unlocked_bits(),
                class_level: chars
                    .filter(|c| c.subtypes.iter().any(|t| t.eq_ignore_ascii_case("Class")))
                    .map_or(0, |_| g.state.class_level.max(1)),
                solved: g.state.solved,
                prepared: g.state.prepared,
                turn_up_costs: Vec::new(),
                end_aura_effect_cost: None,
                chosen_text: None,
                chosen_colors: Vec::new(),
                noted_card_name: None,
                face_down_ward: g.state.face_down_ward,
                doors: Vec::new(),
                flipped: false,
                merged: if g.state.face_down {
                    Vec::new()
                } else {
                    g.state
                        .merged
                        .iter()
                        .map(|part| part.kind.clone())
                        .collect()
                },
                attraction_lights: if g.state.face_down {
                    Vec::new()
                } else {
                    g.state.attraction_lights.clone()
                },
                goaded_by: chars.map(|c| c.goaded_by.clone()).unwrap_or_default(),
                detained: chars.is_some_and(|c| c.detained),
                monstrous: g.state.monstrous,
                renowned: g.state.renowned,
                paired: g.state.paired,
                exerted_by: g.state.exerted_by.clone(),
                ring_bearer: g.state.ring_bearer_for.is_some(),
                suspected: g.state.suspected,
                unearthed: g.state.unearthed,
                harnessed: g.state.harnessed,
                saddled: g.state.saddled,
                haunted_by: g.state.haunted_by.clone(),
                encoded_by: g.state.encoded_by.clone(),
                regeneration_shields: g.state.regeneration_shields,
            },
        }
    }
}

impl Game {
    pub(crate) fn hand_is_seen_by(&self, seat: usize, viewer: usize) -> bool {
        seat == viewer || self.deciding_seat(seat) == viewer
    }

    fn revealed_hand_cards(&self, p: &crate::game::PlayerState) -> Option<Vec<GroupView>> {
        let opening = self.stage == crate::game::GameStage::Mulligan;
        let shown: Vec<GroupView> = p
            .hand
            .groups
            .iter()
            .filter(|g| {
                (opening && p.revealed_opening_cards.contains(&g.id))
                    || p.revealed_draw_cards.contains(&g.id)
                    || self.stays_revealed_for_forecast(p.seat, g)
                    || self.stays_revealed_for_miracle(g.id)
            })
            .map(GroupView::from_group)
            .collect();
        (!shown.is_empty()).then_some(shown)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct PlayerSeatView {
    pub seat: usize,
    pub life: Qty,
    pub mana_pool: ManaPool,
    pub hand_count: Qty,
    pub hand: Option<Vec<GroupView>>,
    pub library_count: Qty,
    #[serde(default)]
    pub library_shuffles: u32,
    /// The top card of the library when an effect has its player play with it revealed
    /// (rule 401.5).
    #[serde(default)]
    pub library_top: Option<GroupView>,
    pub graveyard: Vec<GroupView>,
    /// The cards outside the hand this player has a way to cast, such as a card with flashback
    /// in the graveyard or an Adventure card on an adventure in exile (rule 601.2a), whether it
    /// can cast them now or not. Each names a group of the graveyard or exile.
    #[serde(default)]
    pub castable_outside_hand: Vec<GroupId>,
    #[serde(default)]
    pub suspended: Vec<GroupId>,
    #[serde(default)]
    pub has_left: bool,
    #[serde(default)]
    pub casts_no_more_spells: bool,
    #[serde(default)]
    pub citys_blessing: bool,
    #[serde(default)]
    pub enduring_story: bool,
    #[serde(default)]
    pub speed: Option<u32>,
    #[serde(default)]
    pub controlled_by: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub counters: Option<std::collections::BTreeMap<mtg_ir::obj_ref::CounterKind, Qty>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub revealed_hand_cards: Option<Vec<GroupView>>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct SeatView {
    pub viewer_seat: usize,
    pub turn_number: u32,
    pub active_player: usize,
    pub priority_player: Option<usize>,
    pub phase: Phase,
    pub step: Step,
    pub players: Vec<PlayerSeatView>,
    pub battlefield: Vec<GroupView>,
    #[serde(default)]
    pub phased_out: Vec<GroupView>,
    pub stack: Vec<GroupView>,
    #[serde(default)]
    pub stack_texts: Vec<StackText>,
    #[serde(default)]
    pub split_second: Vec<GroupId>,
    /// What the activated abilities of the permanents and of the cards in graveyards say. Only
    /// a view for a person has it: the server fills it in with [`Game::ability_texts`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub ability_texts: Option<Vec<AbilityText>>,
    /// The keywords each player has, by seat. Only a view for a person has it, as the texts above.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub player_keywords: Option<Vec<Vec<KeywordAbility>>>,
    pub exile: Vec<GroupView>,
    pub command: Vec<GroupView>,
    #[serde(default)]
    pub commanders: Vec<crate::commander::CommanderView>,
    /// The combat damage from one commander that makes a player lose (rule 903.10a), when the
    /// format has that rule.
    #[serde(default)]
    pub commander_damage_limit: Option<Qty>,
    #[serde(default)]
    pub dungeons: Vec<crate::dungeon::DungeonView>,
    /// The revealed companions that wait outside the game (rule 702.139a).
    #[serde(default)]
    pub outside_game: Vec<GroupView>,
    pub combat_damage_events: Vec<CombatDamageEvent>,
    /// Every change to a life total since the decision that started this update, one entry for
    /// each instance of damage or life change, in the order they happened.
    #[serde(default)]
    pub life_changes: Vec<LifeChangeEvent>,
    #[serde(default)]
    pub blocked_attackers: Vec<GroupId>,
    /// Whether the last change to the stack was an object resolving, rather than an object
    /// going on it. A client that passes priority for a player holds it after a resolution.
    pub stack_just_resolved: bool,
    pub log: Vec<String>,
    /// The most recent coin flips and die rolls, newest last, for the table to show.
    #[serde(default)]
    pub random_results: Vec<RandomResult>,
    #[serde(default)]
    pub revealed_cards: Vec<crate::revealed_view::RevealedCard>,
    #[serde(default)]
    pub monarch: Option<usize>,
    #[serde(default)]
    pub initiative: Option<usize>,
    #[serde(default)]
    pub day_night: Option<crate::day_night::DayNight>,
    pub decision_index: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum RandomKind {
    Coin,
    Die,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct RandomResult {
    pub seq: usize,
    pub seat: usize,
    pub kind: RandomKind,
    pub coin: Option<mtg_ir::CoinSide>,
    /// Whether the flipper won a called flip.
    pub won: Option<bool>,
    pub sides: u32,
    pub natural: u32,
    /// The die's result after modifiers.
    pub result: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct PlayerFullView {
    pub seat: usize,
    pub life: Qty,
    pub mana_pool: ManaPool,
    pub hand: Vec<Group>,
    pub library: Vec<Group>,
    #[serde(default)]
    pub library_shuffles: u32,
    pub graveyard: Vec<Group>,
    /// The cards outside the hand this player has a way to cast, such as a card with flashback
    /// in the graveyard or an Adventure card on an adventure in exile (rule 601.2a), whether it
    /// can cast them now or not. Each names a group of the graveyard or exile.
    #[serde(default)]
    pub castable_outside_hand: Vec<GroupId>,
    #[serde(default)]
    pub suspended: Vec<GroupId>,
    #[serde(default)]
    pub has_left: bool,
    #[serde(default)]
    pub casts_no_more_spells: bool,
    #[serde(default)]
    pub citys_blessing: bool,
    #[serde(default)]
    pub enduring_story: bool,
    #[serde(default)]
    pub speed: Option<u32>,
    #[serde(default)]
    pub controlled_by: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub counters: Option<std::collections::BTreeMap<mtg_ir::obj_ref::CounterKind, Qty>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub revealed_hand_cards: Option<Vec<GroupView>>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct BattlefieldCharacteristics {
    pub group_id: GroupId,
    pub card_types: Vec<CardType>,
    pub supertypes: Vec<SuperType>,
    pub subtypes: Vec<String>,
    pub colors: Vec<Color>,
    pub effective_power: Option<i32>,
    pub effective_toughness: Option<i32>,
    pub effective_keywords: Vec<KeywordId>,
    pub abilities: Vec<Ability>,
    pub trace: Vec<crate::continuous::LayerTraceStep>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub end_aura_effect_cost: Option<mtg_ir::mana::ManaCost>,
    /// The name the permanent has now, when it is not the printed one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub current_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub chosen_text: Option<String>,
    /// The color the permanent chose as it entered, or its circled colors.
    #[serde(default)]
    pub chosen_colors: Vec<ManaColor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub noted_card_name: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct StackText {
    pub group_id: GroupId,
    pub source_name: String,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct AbilityText {
    pub group_id: GroupId,
    pub ability_index: usize,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct FullView {
    pub turn_number: u32,
    pub active_player: usize,
    pub priority_player: Option<usize>,
    pub phase: Phase,
    pub step: Step,
    pub players: Vec<PlayerFullView>,
    pub battlefield: Vec<Group>,
    pub battlefield_characteristics: Vec<BattlefieldCharacteristics>,
    #[serde(default)]
    pub phased_out: Vec<GroupView>,
    pub stack: Vec<Group>,
    #[serde(default)]
    pub stack_texts: Vec<StackText>,
    #[serde(default)]
    pub split_second: Vec<GroupId>,
    /// What the activated abilities of the permanents and of the cards in graveyards say. Only
    /// a view for a person has it: the server fills it in with [`Game::ability_texts`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub ability_texts: Option<Vec<AbilityText>>,
    /// The keywords each player has, by seat. Only a view for a person has it, as the texts above.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub player_keywords: Option<Vec<Vec<KeywordAbility>>>,
    pub exile: Vec<Group>,
    pub command: Vec<Group>,
    #[serde(default)]
    pub commanders: Vec<crate::commander::CommanderView>,
    /// The combat damage from one commander that makes a player lose (rule 903.10a), when the
    /// format has that rule.
    #[serde(default)]
    pub commander_damage_limit: Option<Qty>,
    #[serde(default)]
    pub dungeons: Vec<crate::dungeon::DungeonView>,
    /// The revealed companions that wait outside the game (rule 702.139a).
    #[serde(default)]
    pub outside_game: Vec<Group>,
    pub combat_damage_events: Vec<CombatDamageEvent>,
    /// Every change to a life total since the decision that started this update, one entry for
    /// each instance of damage or life change, in the order they happened.
    #[serde(default)]
    pub life_changes: Vec<LifeChangeEvent>,
    #[serde(default)]
    pub blocked_attackers: Vec<GroupId>,
    /// Whether the last change to the stack was an object resolving, rather than an object
    /// going on it. A client that passes priority for a player holds it after a resolution.
    pub stack_just_resolved: bool,
    pub log: Vec<String>,
    /// The most recent coin flips and die rolls, newest last, for the table to show.
    #[serde(default)]
    pub random_results: Vec<RandomResult>,
    #[serde(default)]
    pub revealed_cards: Vec<crate::revealed_view::RevealedCard>,
    #[serde(default)]
    pub monarch: Option<usize>,
    #[serde(default)]
    pub initiative: Option<usize>,
    #[serde(default)]
    pub day_night: Option<crate::day_night::DayNight>,
    pub decision_index: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LogViewer {
    Seat(usize),
    Omniscient,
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

fn is_zone_visible_to(zone: &ZoneId, viewer: LogViewer) -> bool {
    let viewer_seat = match viewer {
        LogViewer::Omniscient => return true,
        LogViewer::Seat(seat) => seat,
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

fn capitalize_leading_face_down(line: String) -> String {
    match line.strip_prefix(FACE_DOWN_NAME) {
        Some(rest) => format!("{FACE_DOWN_NAME_SENTENCE_START}{rest}"),
        None => line,
    }
}

impl Game {
    pub fn seat_view(&self, viewer_seat: usize) -> SeatView {
        let players = self
            .players
            .iter()
            .map(|p| PlayerSeatView {
                seat: p.seat,
                life: p.life.clone(),
                mana_pool: p.mana_pool.clone(),
                hand_count: p.hand.total_count(),
                hand: if self.hand_is_seen_by(p.seat, viewer_seat) {
                    Some(p.hand.groups.iter().map(GroupView::from_group).collect())
                } else {
                    None
                },
                library_count: p.library.total_count(),
                library_shuffles: p.library_shuffles,
                library_top: self
                    .library_top_seen_by(p.seat, viewer_seat)
                    .map(|top| GroupView {
                        qty: Qty::ONE,
                        ..GroupView::from_group(top)
                    }),
                graveyard: p
                    .graveyard
                    .iter_top_to_bottom()
                    .map(|g| {
                        let mut view = GroupView::from_group(g);
                        self.show_sticker_name(g, &mut view);
                        view
                    })
                    .collect(),
                castable_outside_hand: self.castable_cards_seen_by(p.seat, viewer_seat),
                suspended: self.suspended_cards_of(p.seat),
                has_left: p.lost,
                casts_no_more_spells: p.casts_no_more_spells,
                citys_blessing: p.citys_blessing,
                enduring_story: p.enduring_story,
                speed: p.speed,
                controlled_by: self.player_control.get(p.seat).copied().flatten(),
                counters: (!p.counters.is_empty()).then(|| p.counters.clone()),
                revealed_hand_cards: self.revealed_hand_cards(p),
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
                    let chars = self.compute_characteristics(g);
                    let mut view = GroupView::from_group_with_characteristics(g, Some(&chars));
                    view.state.current_name = self.changed_name(g, &chars.name);
                    view.state.art_source = self.copied_art(g);
                    self.show_face_down_to_controller(g, viewer_seat, &mut view);
                    self.show_doors(g, &mut view);
                    view.state.end_aura_effect_cost = self.end_aura_effect_cost(g);
                    view.state.chosen_text = self.chosen_text(&g.state);
                    view.state.chosen_colors = self.chosen_colors(g);
                    view.state.noted_card_name = self.noted_card_name(&g.state);
                    self.show_flipped(g, &mut view);
                    view
                })
                .collect(),
            phased_out: self.phased_out_views(Some(viewer_seat)),
            stack: self
                .stack
                .iter_top_to_bottom()
                .map(|g| {
                    let mut view = GroupView::from_group(g);
                    self.show_face_down_to_controller(g, viewer_seat, &mut view);
                    view.state.chosen_text = self.chosen_text(&g.state);
                    if let ObjectKind::Ability(ab) = &g.state.kind
                        && let Some((name, art)) = self.ability_source_look(ab)
                    {
                        view.state.current_name = Some(name);
                        view.state.art_source = art;
                    }
                    self.show_sticker_name(g, &mut view);
                    view
                })
                .collect(),
            stack_texts: self.stack_texts(),
            split_second: self.split_second_spells(),
            ability_texts: None,
            player_keywords: None,
            exile: self
                .exile
                .groups
                .iter()
                .map(|g| {
                    let mut view = GroupView::from_group(g);
                    if g.state
                        .face_down_viewers
                        .iter()
                        .any(|p| p.0 == viewer_seat || self.deciding_seat(p.0) == viewer_seat)
                    {
                        view.state.kind = Some(g.state.kind.clone());
                    }
                    self.show_sticker_name(g, &mut view);
                    view
                })
                .collect(),
            command: self
                .command
                .groups
                .iter()
                .map(GroupView::from_group)
                .collect(),
            commanders: self.commander_views(),
            commander_damage_limit: self.commander_damage_limit(),
            dungeons: self.dungeon_views(),
            outside_game: self
                .outside_game
                .groups
                .iter()
                .map(GroupView::from_group)
                .collect(),
            combat_damage_events: self.combat_damage_events.clone(),
            life_changes: self.life_changes.clone(),
            blocked_attackers: self.blocked_attackers_in_order(),
            stack_just_resolved: self.stack_just_resolved,
            log: self.seat_log(viewer_seat),
            random_results: self.random_results(),
            revealed_cards: self.revealed_cards(),
            monarch: self.monarch,
            initiative: self.initiative,
            day_night: self.day_night,
            decision_index: self.decision_log.len(),
        }
    }

    fn show_flipped(&self, g: &Group, view: &mut GroupView) {
        view.state.flipped = g.state.current_face == 1
            && self
                .get_card_def(&g.state.kind)
                .is_some_and(|d| d.layout == mtg_ir::CardLayout::Flip);
    }

    fn show_doors(&self, g: &Group, view: &mut GroupView) {
        self.with_card_def(&g.state.kind, |def| {
            if !def.is_room() {
                return;
            }
            view.state.doors = def
                .faces
                .iter()
                .zip(crate::room::Door::BOTH)
                .map(|(f, door)| DoorView {
                    name: f.name.clone(),
                    unlocked: g.state.room.is_unlocked(door),
                    cost: f.mana_cost.clone(),
                })
                .collect();
        });
    }

    fn show_face_down_to_controller(&self, g: &Group, viewer_seat: usize, view: &mut GroupView) {
        let controller = self.effective_controller(g);
        if g.state.face_down
            && (controller == viewer_seat || self.deciding_seat(controller) == viewer_seat)
        {
            view.state.kind = Some(g.state.kind.clone());
            view.state.turn_up_costs = self
                .turn_up_costs(g.id)
                .into_iter()
                .map(|way| way.costs)
                .collect();
        }
    }

    fn phased_out_views(&self, viewer: Option<usize>) -> Vec<GroupView> {
        self.phased_out
            .iter()
            .map(|phased| {
                let mut group = phased.group.clone();
                group.state.controller = PlayerId(phased.seat);
                let chars = self.compute_characteristics(&group);
                let mut view = GroupView::from_group_with_characteristics(&group, Some(&chars));
                view.state.art_source = self.copied_art(&group);
                match viewer {
                    Some(seat) => self.show_face_down_to_controller(&group, seat, &mut view),
                    None => view.state.kind = Some(group.state.kind.clone()),
                }
                view
            })
            .collect()
    }

    fn blocked_attackers_in_order(&self) -> Vec<GroupId> {
        let mut blocked: Vec<GroupId> = self.blocked_attackers.iter().copied().collect();
        blocked.sort();
        blocked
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
                library: p.library.clone_top_to_bottom(),
                library_shuffles: p.library_shuffles,
                graveyard: p.graveyard.clone_top_to_bottom(),
                castable_outside_hand: self.castable_outside_hand_ids(p.seat),
                suspended: self.suspended_cards_of(p.seat),
                has_left: p.lost,
                casts_no_more_spells: p.casts_no_more_spells,
                citys_blessing: p.citys_blessing,
                enduring_story: p.enduring_story,
                speed: p.speed,
                controlled_by: self.player_control.get(p.seat).copied().flatten(),
                counters: (!p.counters.is_empty()).then(|| p.counters.clone()),
                revealed_hand_cards: self.revealed_hand_cards(p),
            })
            .collect();

        FullView {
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
                    let mut shown = g.clone();
                    shown.state.controller = PlayerId(self.effective_controller(g));
                    shown.state.art_source = self.copied_art(g);
                    shown
                })
                .collect(),
            battlefield_characteristics: self
                .battlefield
                .groups
                .iter()
                .map(|g| {
                    let c = self.compute_characteristics(g);
                    let current_name = self.changed_name(g, &c.name);
                    let abilities = c.clone_abilities();
                    BattlefieldCharacteristics {
                        group_id: g.id,
                        card_types: c.card_types.clone(),
                        supertypes: c.supertypes.clone(),
                        subtypes: c.subtypes.clone(),
                        colors: c.colors.clone(),
                        effective_power: c.power,
                        effective_toughness: c.toughness,
                        effective_keywords: c.keywords.clone(),
                        abilities,
                        trace: c.trace.clone(),
                        end_aura_effect_cost: self.end_aura_effect_cost(g),
                        current_name,
                        chosen_text: self.chosen_text(&g.state),
                        chosen_colors: self.chosen_colors(g),
                        noted_card_name: self.noted_card_name(&g.state),
                    }
                })
                .collect(),
            phased_out: self.phased_out_views(None),
            stack: self.stack.clone_top_to_bottom(),
            stack_texts: self.stack_texts(),
            split_second: self.split_second_spells(),
            ability_texts: None,
            player_keywords: None,
            exile: self.exile.groups.clone(),
            command: self.command.groups.clone(),
            commanders: self.commander_views(),
            commander_damage_limit: self.commander_damage_limit(),
            dungeons: self.dungeon_views(),
            outside_game: self.outside_game.groups.clone(),
            combat_damage_events: self.combat_damage_events.clone(),
            life_changes: self.life_changes.clone(),
            blocked_attackers: self.blocked_attackers_in_order(),
            stack_just_resolved: self.stack_just_resolved,
            log: self.full_log(),
            random_results: self.random_results(),
            revealed_cards: self.revealed_cards(),
            monarch: self.monarch,
            initiative: self.initiative,
            day_night: self.day_night,
            decision_index: self.decision_log.len(),
        }
    }

    fn stack_texts(&self) -> Vec<StackText> {
        self.stack
            .iter_top_to_bottom()
            .filter(|g| matches!(g.state.kind, ObjectKind::Ability(_)))
            .map(|g| {
                let asker = self.stack_object_asker(&g.state);
                StackText {
                    group_id: g.id,
                    source_name: asker.source_name,
                    text: asker.text,
                }
            })
            .collect()
    }

    fn show_sticker_name(&self, g: &Group, view: &mut GroupView) {
        let has_name_sticker = g
            .state
            .stickers
            .iter()
            .any(|s| matches!(s.sticker.kind, mtg_ir::sticker::StickerKind::Name(_)));
        if !has_name_sticker || view.state.kind.is_none() {
            return;
        }
        let mut name = self.face_up_object_name(&g.state);
        for placed in &g.state.stickers {
            crate::stickers::add_name_sticker(&mut name, placed);
        }
        view.state.current_name = Some(name);
    }

    fn changed_name(&self, g: &Group, now: &str) -> Option<String> {
        (!g.state.face_down && !now.is_empty() && now != self.permanent_name(&g.state))
            .then(|| now.to_string())
    }

    pub fn public_object_name(&self, state: &crate::object::ObjectState) -> String {
        if state.face_down {
            return FACE_DOWN_NAME.to_string();
        }
        self.face_up_object_name(state)
    }

    pub(crate) fn face_up_object_name(&self, state: &crate::object::ObjectState) -> String {
        match &state.kind {
            ObjectKind::Card(id) => self.card_name(id),
            ObjectKind::Token(t) => t.name.clone(),
            ObjectKind::Ability(ab) => self
                .ability_source_look(ab)
                .map(|(name, _)| name)
                .or_else(|| ab.source_card_id.as_deref().map(|id| self.card_name(id)))
                .or_else(|| Self::inherent_source_name(ab.source_group_id).map(String::from))
                .unwrap_or_else(|| self.group_name(ab.source_group_id)),
        }
    }

    pub fn group_name(&self, gid: GroupId) -> String {
        self.battlefield
            .find(gid)
            .or_else(|| self.phased_out(gid).map(|p| &p.group))
            .or_else(|| self.exile.find(gid))
            .or_else(|| self.command.find(gid))
            .or_else(|| self.outside_game.find(gid))
            .map(|g| self.public_object_name(&g.state))
            .or_else(|| self.lki.get(gid).map(|s| self.public_object_name(&s.state)))
            .unwrap_or_else(|| "a permanent".to_string())
    }

    pub fn pile_text(&self, name: &str, qty: &Qty) -> String {
        if *qty == Qty::ONE {
            name.to_string()
        } else if name == FACE_DOWN_NAME {
            format!("{qty} face-down cards")
        } else {
            format!("{qty} {name}")
        }
    }

    pub fn card_name(&self, card_id: &str) -> String {
        self.catalog
            .peek(card_id)
            .map(|d| d.name.clone())
            .unwrap_or_else(|| card_id.to_string())
    }

    pub fn format_event(&self, event: &LogEvent, viewer: LogViewer) -> String {
        capitalize_leading_face_down(self.event_text(event, viewer))
    }

    fn event_text(&self, event: &LogEvent, viewer: LogViewer) -> String {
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
            LogEvent::CastSpell {
                seat,
                card_id,
                face_name,
            } => {
                let name = face_name.clone().unwrap_or_else(|| self.card_name(card_id));
                format!("Seat {} casts {}", seat + 1, name)
            }
            LogEvent::ResolveSpell { card_id, face_name } => {
                let name = face_name.clone().unwrap_or_else(|| self.card_name(card_id));
                format!("{name} resolves")
            }
            LogEvent::Mulligan { seat, count } => {
                if *count <= 1 {
                    format!("Seat {} mulligans", seat + 1)
                } else {
                    format!("Seat {} mulligans again ({count} in all)", seat + 1)
                }
            }
            LogEvent::CoinFlip { seat, result, won } => {
                let side = match result {
                    mtg_ir::CoinSide::Heads => "heads",
                    mtg_ir::CoinSide::Tails => "tails",
                };
                let outcome = match won {
                    Some(true) => " and wins the flip",
                    Some(false) => " and loses the flip",
                    None => "",
                };
                format!("Seat {} flips a coin: {side}{outcome}", seat + 1)
            }
            LogEvent::DieRoll {
                seat,
                sides,
                natural,
                result,
            } => {
                if natural == result {
                    format!("Seat {} rolls a d{sides}: {result}", seat + 1)
                } else {
                    format!(
                        "Seat {} rolls a d{sides}: {natural}, modified to {result}",
                        seat + 1
                    )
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
                if matches!(viewer, LogViewer::Omniscient) || viewer == LogViewer::Seat(*seat) {
                    let names: Vec<_> = card_ids.iter().map(|id| self.card_name(id)).collect();
                    format!("Seat {s} puts {} on the bottom", names.join(", "))
                } else {
                    format!(
                        "Seat {s} puts {count} card{} on the bottom",
                        if *count == 1 { "" } else { "s" }
                    )
                }
            }
            LogEvent::Reveal { seat, card_id } => {
                format!("Seat {} reveals {}", seat + 1, self.card_name(card_id))
            }
            LogEvent::Discard { seat, card_ids } => {
                let names: Vec<_> = card_ids.iter().map(|id| self.card_name(id)).collect();
                format!("Seat {} discards {}", seat + 1, names.join(", "))
            }
            LogEvent::CreateTokens { seat, name, qty } => {
                let name = name.trim_end_matches(" token");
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
            LogEvent::Note(text) => text.clone(),
        }
    }

    pub fn seat_log(&self, viewer_seat: usize) -> Vec<String> {
        self.log_events
            .iter()
            .map(|e| self.format_event(e, LogViewer::Seat(viewer_seat)))
            .collect()
    }

    pub fn random_results(&self) -> Vec<RandomResult> {
        const RECENT_RANDOM_RESULTS: usize = 8;
        struct UnnumberedRandomResult {
            seat: usize,
            kind: RandomKind,
            coin: Option<mtg_ir::CoinSide>,
            won: Option<bool>,
            sides: u32,
            natural: u32,
            result: u32,
        }
        let all: Vec<RandomResult> = self
            .log_events
            .iter()
            .filter_map(|e| match e {
                LogEvent::CoinFlip { seat, result, won } => Some(UnnumberedRandomResult {
                    seat: *seat,
                    kind: RandomKind::Coin,
                    coin: Some(*result),
                    won: *won,
                    sides: 0,
                    natural: 0,
                    result: 0,
                }),
                LogEvent::DieRoll {
                    seat,
                    sides,
                    natural,
                    result,
                } => Some(UnnumberedRandomResult {
                    seat: *seat,
                    kind: RandomKind::Die,
                    coin: None,
                    won: None,
                    sides: *sides,
                    natural: *natural,
                    result: *result,
                }),
                _ => None,
            })
            .enumerate()
            .map(|(seq_from_game_start, item)| RandomResult {
                seq: seq_from_game_start,
                seat: item.seat,
                kind: item.kind,
                coin: item.coin,
                won: item.won,
                sides: item.sides,
                natural: item.natural,
                result: item.result,
            })
            .collect();
        let skip = all.len().saturating_sub(RECENT_RANDOM_RESULTS);
        all.into_iter().skip(skip).collect()
    }

    pub fn full_log(&self) -> Vec<String> {
        self.log_events
            .iter()
            .map(|e| self.format_event(e, LogViewer::Omniscient))
            .collect()
    }

    pub fn to_replay_file(&self) -> ReplayFile {
        ReplayFile {
            format_version: 1,
            engine_version: crate::ENGINE_VERSION.to_string(),
            config: self.config.clone(),
            decks: self.decks.clone(),
            commanders: self.commanders.clone(),
            companions: self.companions.clone(),
            sideboards: self.sideboards.clone(),
            stickers: self.stickers.clone(),
            circles: self.circles.clone(),
            attraction_lights: self.attraction_lights.clone(),
            commander_colors: self.commander_colors.clone(),
            seed: self.seed,
            decisions: self.decision_log.clone(),
        }
    }
}
