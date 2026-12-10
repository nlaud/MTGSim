use crate::continuous::{ComputedCharacteristics, EffectId};
use crate::events::CombatDamageEvent;
use crate::facedown::FACE_DOWN_NAME;
use crate::game::{Game, LogEvent};
use crate::mana_pool::ManaPool;
use crate::object::{Group, GroupId, ObjectKind, PlayerId, TargetChoice};
use crate::qty::Qty;
use crate::replay::ReplayFile;
use crate::turn::{Phase, Step};
use crate::zone::ZoneId;
use mtg_ir::Ability;
use mtg_ir::card_type::{CardType, SuperType};
use mtg_ir::keyword::KeywordId;
use mtg_ir::mana::Color;
use mtg_ir::obj_ref::CounterKind;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Sanitized view of an object's state where hidden information is obscured.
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
    pub blocking: Option<GroupId>,
    #[serde(default)]
    pub attached_to: Option<GroupId>,
    #[serde(default)]
    pub protector: Option<usize>,
    /// The sector designation of a creature: 0 alpha, 1 beta, 2 gamma (rule 702.158b).
    #[serde(default)]
    pub sector: Option<u8>,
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
    /// The face in use, for a card with more than one face.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub current_face: Option<usize>,
    /// The value of X announced for a spell on the stack (rule 107.3).
    #[serde(default)]
    pub x_value: Option<Qty>,
    /// The indexes of the modes chosen for a spell on the stack (rule 700.2).
    #[serde(default)]
    pub chosen_modes: Vec<usize>,
    /// Whether the spell on the stack was cast with its kicker paid (rule 702.33).
    #[serde(default)]
    pub kicker_paid: bool,
    /// Whether the spell on the stack was cast with flashback (rule 702.34).
    #[serde(default)]
    pub cast_with_flashback: bool,
    /// Which commander this card is, when it is one (rule 903.3).
    #[serde(default)]
    pub commander: Option<usize>,
    /// For a Room: which halves are unlocked, bit 0 for the left half and bit 1 for the right
    /// (rule 709.5c).
    #[serde(default)]
    pub unlocked: u8,
    /// The level of a Class, or 0 when the permanent is not a Class (rule 717.2).
    #[serde(default)]
    pub class_level: u32,
    /// Whether a Case is solved (rule 720.3b).
    #[serde(default)]
    pub solved: bool,
    /// Whether a permanent with a prepare spell is prepared (rule 723.3a).
    #[serde(default)]
    pub prepared: bool,
    /// For a face-down permanent its controller sees: what turning it face up costs
    /// (rules 708.5 and 708.7).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub turn_up_cost: Option<mtg_ir::mana::ManaCost>,
    /// What its controller pays to end the effect that made the permanent an Aura, while that
    /// effect lasts (rule 116.2c).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub end_effect_cost: Option<mtg_ir::mana::ManaCost>,
    /// What the permanent chose, such as a color or a card name, for its other abilities
    /// (rule 607.2d).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub chosen_text: Option<String>,
    /// The name of the card the permanent noted (rule 707.14).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub noted_card_name: Option<String>,
    /// Whether a face-down permanent or spell has ward {2} (rules 702.168 and 701.58).
    #[serde(default)]
    pub face_down_ward: bool,
    /// A flip card that has flipped (rules 710.3 and 710.4): the table shows it turned over.
    #[serde(default)]
    pub flipped: bool,
    /// For a Room on the battlefield: its two doors, with the unlock cost of each (rule 709.5).
    #[serde(default)]
    pub doors: Vec<DoorView>,
    /// The components of a merged permanent below the topmost one, top first (rule 731.2).
    /// Empty when the permanent is face down.
    #[serde(default)]
    pub merged: Vec<ObjectKind>,
}

/// One half of a Room permanent (rule 709.5j).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct DoorView {
    pub name: String,
    pub unlocked: bool,
    pub cost: Option<mtg_ir::mana::ManaCost>,
}

/// Sanitized view of a counted group.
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
                    // A melded permanent shows the combined back face (rule 713.5c).
                    Some(crate::object::ObjectKind::Card(meld.result.clone()))
                } else {
                    Some(g.state.kind.clone())
                },
                owner: g.state.owner.0,
                controller: chars.map(|c| c.controller).unwrap_or(g.state.controller.0),
                tapped: g.state.tapped,
                face_down: g.state.face_down,
                // Only a creature without haste is held back by summoning sickness (rule 302.6).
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
                targets: g.state.targets.clone(),
                attacking: g.state.attacking,
                blocking: g.state.blocking,
                attached_to: g.state.attached_to,
                protector: g.state.protector,
                sector: g.state.sector,
                stored_die_rolls: g.state.stored_die_rolls.clone(),
                trace: chars.map(|c| c.trace.clone()).unwrap_or_default(),
                abilities: chars.map(|c| c.abilities.clone()).unwrap_or_default(),
                card_types: chars.map(|c| c.card_types.clone()).unwrap_or_default(),
                types_in_play: chars.is_some(),
                supertypes: chars.map(|c| c.supertypes.clone()).unwrap_or_default(),
                subtypes: chars.map(|c| c.subtypes.clone()).unwrap_or_default(),
                colors: chars.map(|c| c.colors.clone()).unwrap_or_default(),
                art_source: None,
                current_face: Some(g.state.current_face),
                x_value: g.state.x_value.clone(),
                chosen_modes: g.state.chosen_modes.clone(),
                kicker_paid: g.state.kicker_paid,
                cast_with_flashback: g.state.cast_with_flashback,
                commander: g.state.commander_id(),
                unlocked: g.state.unlocked & 3,
                class_level: chars
                    .filter(|c| c.subtypes.iter().any(|t| t.eq_ignore_ascii_case("Class")))
                    .map_or(0, |_| g.state.class_level.max(1)),
                solved: g.state.solved,
                prepared: g.state.prepared,
                turn_up_cost: None,
                end_effect_cost: None,
                chosen_text: None,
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
            },
        }
    }
}

impl Game {
    /// The cards of a hand that every player may see: those revealed from the opening hand until
    /// the first turn begins (rule 103.6b) and those revealed as they were drawn (rule 121.9).
    fn revealed_hand_cards(&self, p: &crate::game::PlayerState) -> Option<Vec<GroupView>> {
        let opening = self.stage == crate::game::GameStage::Mulligan;
        let shown: Vec<GroupView> = p
            .hand
            .groups
            .iter()
            .filter(|g| {
                (opening && p.revealed_opening_cards.contains(&g.id))
                    || p.revealed_draw_cards.contains(&g.id)
            })
            .map(GroupView::from_group)
            .collect();
        (!shown.is_empty()).then_some(shown)
    }
}

/// A player's state visible from a specific seat.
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
    /// Whether this player has left the game: they lost or conceded (rule 800.4a).
    #[serde(default)]
    pub has_left: bool,
    /// The player who controls this player during the turn that is under way (rule 724.1).
    #[serde(default)]
    pub controlled_by: Option<usize>,
    /// Counters on this player, such as poison, energy and rad counters (rule 122.1).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub counters: Option<std::collections::BTreeMap<mtg_ir::obj_ref::CounterKind, Qty>>,
    /// Cards revealed from this player's opening hand until the first turn begins (rule 103.6b).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub revealed_opening_hand: Option<Vec<GroupView>>,
}

/// Complete game view visible to a single seat (with hidden info masked).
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
    pub stack: Vec<GroupView>,
    /// What the abilities on the stack say.
    #[serde(default)]
    pub stack_texts: Vec<StackText>,
    /// What the activated abilities of the permanents and of the cards in graveyards say. Only
    /// a view for a person has it: the server fills it in with [`Game::ability_texts`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub ability_texts: Option<Vec<AbilityText>>,
    pub exile: Vec<GroupView>,
    pub command: Vec<GroupView>,
    /// Each commander: how often it was cast from the command zone, its tax now and the combat
    /// damage each player took from it (rules 903.8 and 903.10a).
    #[serde(default)]
    pub commanders: Vec<crate::commander::CommanderView>,
    /// The combat damage from one commander that makes a player lose (rule 903.10a), when the
    /// format has that rule.
    #[serde(default)]
    pub commander_damage_limit: Option<Qty>,
    /// The dungeon cards in the command zone with their venture markers (rule 309.4).
    #[serde(default)]
    pub dungeons: Vec<crate::dungeon::DungeonView>,
    /// The revealed companions that wait outside the game (rule 702.139a).
    #[serde(default)]
    pub outside_game: Vec<GroupView>,
    pub combat_damage_events: Vec<CombatDamageEvent>,
    /// Whether the last change to the stack was an object resolving, rather than an object
    /// going on it. A client that passes priority for a player holds it after a resolution.
    pub stack_just_resolved: bool,
    pub log: Vec<String>,
    /// The most recent coin flips and die rolls, newest last, for the table to show.
    #[serde(default)]
    pub random_results: Vec<RandomResult>,
    /// The monarch, when there is one (rule 726.1).
    #[serde(default)]
    pub monarch: Option<usize>,
    /// The player who has the initiative, when any does (rule 727.1).
    #[serde(default)]
    pub initiative: Option<usize>,
    /// Whether it is day or night, when it is either (rule 732.1).
    #[serde(default)]
    pub day_night: Option<crate::day_night::DayNight>,
    pub decision_index: usize,
}

/// What a recent random result is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum RandomKind {
    Coin,
    Die,
}

/// One coin flip or die roll the table shows (rules 705, 706).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct RandomResult {
    pub seq: usize,
    pub seat: usize,
    pub kind: RandomKind,
    /// The side a coin landed on.
    pub coin: Option<mtg_ir::CoinSide>,
    /// Whether the flipper won a called flip.
    pub won: Option<bool>,
    /// The number of sides of a die.
    pub sides: u32,
    /// The die's natural roll.
    pub natural: u32,
    /// The die's result after modifiers.
    pub result: u32,
}

/// A player's full state in a full-information view.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct PlayerFullView {
    pub seat: usize,
    pub life: Qty,
    pub mana_pool: ManaPool,
    pub hand: Vec<Group>,
    pub library: Vec<Group>,
    pub graveyard: Vec<Group>,
    /// The cards outside the hand this player has a way to cast, such as a card with flashback
    /// in the graveyard or an Adventure card on an adventure in exile (rule 601.2a), whether it
    /// can cast them now or not. Each names a group of the graveyard or exile.
    #[serde(default)]
    pub castable_outside_hand: Vec<GroupId>,
    /// Whether this player has left the game: they lost or conceded (rule 800.4a).
    #[serde(default)]
    pub has_left: bool,
    /// The player who controls this player during the turn that is under way (rule 724.1).
    #[serde(default)]
    pub controlled_by: Option<usize>,
    /// Counters on this player, such as poison, energy and rad counters (rule 122.1).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub counters: Option<std::collections::BTreeMap<mtg_ir::obj_ref::CounterKind, Qty>>,
    /// Cards revealed from this player's opening hand until the first turn begins (rule 103.6b).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub revealed_opening_hand: Option<Vec<GroupView>>,
}

/// The characteristics one permanent has now, after every continuous effect (rule 613): the
/// same values a seat view sends in its object state.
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
    /// What ending the effect that made the permanent an Aura costs (rule 116.2c).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub end_effect_cost: Option<mtg_ir::mana::ManaCost>,
    /// The name the permanent has now, when it is not the printed one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub current_name: Option<String>,
    /// What the permanent chose, such as a color or a card name, for its other abilities
    /// (rule 607.2d).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub chosen_text: Option<String>,
    /// The name of the card the permanent noted (rule 707.14).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub noted_card_name: Option<String>,
}

/// The rules text of an ability on the stack.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct StackText {
    pub group_id: GroupId,
    /// The name of the spell, or of the source of the ability.
    pub source_name: String,
    pub text: String,
}

/// The rules text of an activated ability of a permanent or of a card in a graveyard.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct AbilityText {
    pub group_id: GroupId,
    pub ability_index: usize,
    pub text: String,
}

/// Full game view exposing all information (omniscient / server / debug view).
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
    /// The characteristics each permanent has in play now (rule 613): a crewed Vehicle is a
    /// creature, a God that is not a creature is not, and a copy has the power and toughness
    /// of what it copies.
    pub battlefield_characteristics: Vec<BattlefieldCharacteristics>,
    pub stack: Vec<Group>,
    /// What the abilities on the stack say.
    #[serde(default)]
    pub stack_texts: Vec<StackText>,
    /// What the activated abilities of the permanents and of the cards in graveyards say. Only
    /// a view for a person has it: the server fills it in with [`Game::ability_texts`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub ability_texts: Option<Vec<AbilityText>>,
    pub exile: Vec<Group>,
    pub command: Vec<Group>,
    /// Each commander: how often it was cast from the command zone, its tax now and the combat
    /// damage each player took from it (rules 903.8 and 903.10a).
    #[serde(default)]
    pub commanders: Vec<crate::commander::CommanderView>,
    /// The combat damage from one commander that makes a player lose (rule 903.10a), when the
    /// format has that rule.
    #[serde(default)]
    pub commander_damage_limit: Option<Qty>,
    /// The dungeon cards in the command zone with their venture markers (rule 309.4).
    #[serde(default)]
    pub dungeons: Vec<crate::dungeon::DungeonView>,
    /// The revealed companions that wait outside the game (rule 702.139a).
    #[serde(default)]
    pub outside_game: Vec<Group>,
    pub combat_damage_events: Vec<CombatDamageEvent>,
    /// Whether the last change to the stack was an object resolving, rather than an object
    /// going on it. A client that passes priority for a player holds it after a resolution.
    pub stack_just_resolved: bool,
    pub log: Vec<String>,
    /// The most recent coin flips and die rolls, newest last, for the table to show.
    #[serde(default)]
    pub random_results: Vec<RandomResult>,
    /// The monarch, when there is one (rule 726.1).
    #[serde(default)]
    pub monarch: Option<usize>,
    /// The player who has the initiative, when any does (rule 727.1).
    #[serde(default)]
    pub initiative: Option<usize>,
    /// Whether it is day or night, when it is either (rule 732.1).
    #[serde(default)]
    pub day_night: Option<crate::day_night::DayNight>,
    pub decision_index: usize,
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
    pub fn seat_view(&self, viewer_seat: usize) -> SeatView {
        let players = self
            .players
            .iter()
            .map(|p| PlayerSeatView {
                seat: p.seat,
                life: p.life.clone(),
                mana_pool: p.mana_pool.clone(),
                hand_count: p.hand.total_count(),
                // The controller of a player sees that player's hand (rule 724.4).
                hand: if p.seat == viewer_seat || self.deciding_seat(p.seat) == viewer_seat {
                    Some(p.hand.groups.iter().map(GroupView::from_group).collect())
                } else {
                    None
                },
                library_count: p.library.total_count(),
                library_top: self.revealed_library_top(p.seat).map(GroupView::from_group),
                graveyard: p
                    .graveyard
                    .runs
                    .iter()
                    .map(|g| {
                        let mut view = GroupView::from_group(g);
                        self.show_sticker_name(g, &mut view);
                        view
                    })
                    .collect(),
                castable_outside_hand: self.castable_outside_hand_ids(p.seat),
                has_left: p.lost,
                controlled_by: self.player_control.get(p.seat).copied().flatten(),
                counters: (!p.counters.is_empty()).then(|| p.counters.clone()),
                revealed_opening_hand: self.revealed_hand_cards(p),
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
                    view.state.art_source = self.displayed_copy_art(g);
                    self.show_face_down_to_controller(g, viewer_seat, &mut view);
                    self.show_doors(g, &mut view);
                    view.state.end_effect_cost = self.end_effect_cost(g);
                    view.state.chosen_text = self.chosen_text(&g.state);
                    view.state.noted_card_name = self.noted_card_name(&g.state);
                    self.show_flipped(g, &mut view);
                    view
                })
                .collect(),
            stack: self
                .stack
                .runs
                .iter()
                .map(|g| {
                    let mut view = GroupView::from_group(g);
                    self.show_face_down_to_controller(g, viewer_seat, &mut view);
                    // An ability shows the name and art its source has (rule 707.2).
                    if let ObjectKind::Ability(ab) = &g.state.kind
                        && let Some((name, art)) = self.ability_source_look(ab)
                    {
                        view.state.current_name = Some(name);
                        view.state.art_source = art;
                    }
                    view
                })
                .collect(),
            stack_texts: self.stack_texts(),
            ability_texts: None,
            exile: self
                .exile
                .groups
                .iter()
                .map(|g| {
                    let mut view = GroupView::from_group(g);
                    // The player who exiled a card face down may look at it (rule 601.3f).
                    if g.state.face_down_viewer.map(|p| p.0) == Some(viewer_seat) {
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
            stack_just_resolved: self.stack_just_resolved,
            log: self.seat_log(viewer_seat),
            random_results: self.random_results(),
            monarch: self.monarch,
            initiative: self.initiative,
            day_night: self.day_night,
            decision_index: self.decision_log.len(),
        }
    }

    /// Whether a flip card shows its other half (rule 710.2).
    fn show_flipped(&self, g: &Group, view: &mut GroupView) {
        view.state.flipped = g.state.current_face == 1
            && self
                .get_card_def(&g.state.kind)
                .is_some_and(|d| d.layout == mtg_ir::CardLayout::Flip);
    }

    /// The two doors of a Room, with their names, costs and whether they are unlocked.
    fn show_doors(&self, g: &Group, view: &mut GroupView) {
        self.with_card_def(&g.state.kind, |def| {
            if !def.is_room() {
                return;
            }
            view.state.doors = def
                .faces
                .iter()
                .take(2)
                .enumerate()
                .map(|(i, f)| DoorView {
                    name: f.name.clone(),
                    unlocked: g.state.unlocked & (1 << i) != 0,
                    cost: f.mana_cost.clone(),
                })
                .collect();
        });
    }

    /// A face-down spell or permanent shows its card only to its controller, who may look at
    /// it at any time (rule 708.5), with what turning it face up costs.
    fn show_face_down_to_controller(&self, g: &Group, viewer_seat: usize, view: &mut GroupView) {
        if g.state.face_down && self.effective_controller(g) == viewer_seat {
            view.state.kind = Some(g.state.kind.clone());
            view.state.turn_up_cost = self.turn_up_cost(g.id).map(|(cost, _)| cost);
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
                castable_outside_hand: self.castable_outside_hand_ids(p.seat),
                has_left: p.lost,
                controlled_by: self.player_control.get(p.seat).copied().flatten(),
                counters: (!p.counters.is_empty()).then(|| p.counters.clone()),
                revealed_opening_hand: self.revealed_hand_cards(p),
            })
            .collect();

        FullView {
            turn_number: self.turn_number,
            active_player: self.active_player,
            priority_player: self.priority_player,
            phase: self.phase,
            step: self.step,
            players,
            // Control effects change who controls a permanent, so each shows its controller now.
            battlefield: self
                .battlefield
                .groups
                .iter()
                .map(|g| {
                    let mut shown = g.clone();
                    shown.state.controller = PlayerId(self.effective_controller(g));
                    shown.state.art_source = self.displayed_copy_art(g);
                    shown
                })
                .collect(),
            battlefield_characteristics: self
                .battlefield
                .groups
                .iter()
                .map(|g| {
                    let c = self.compute_characteristics(g);
                    BattlefieldCharacteristics {
                        group_id: g.id,
                        card_types: c.card_types,
                        supertypes: c.supertypes,
                        subtypes: c.subtypes,
                        colors: c.colors,
                        effective_power: c.power,
                        effective_toughness: c.toughness,
                        effective_keywords: c.keywords,
                        abilities: c.abilities,
                        trace: c.trace,
                        end_effect_cost: self.end_effect_cost(g),
                        current_name: self.changed_name(g, &c.name),
                        chosen_text: self.chosen_text(&g.state),
                        noted_card_name: self.noted_card_name(&g.state),
                    }
                })
                .collect(),
            stack: self.stack.runs.clone(),
            stack_texts: self.stack_texts(),
            ability_texts: None,
            exile: self.exile.groups.clone(),
            command: self.command.groups.clone(),
            commanders: self.commander_views(),
            commander_damage_limit: self.commander_damage_limit(),
            dungeons: self.dungeon_views(),
            outside_game: self.outside_game.groups.clone(),
            combat_damage_events: self.combat_damage_events.clone(),
            stack_just_resolved: self.stack_just_resolved,
            log: self.full_log(),
            random_results: self.random_results(),
            monarch: self.monarch,
            initiative: self.initiative,
            day_night: self.day_night,
            decision_index: self.decision_log.len(),
        }
    }

    /// The source and the rules text of each ability on the stack. An ability that no card
    /// prints says what it does in words made from the ability.
    fn stack_texts(&self) -> Vec<StackText> {
        self.stack
            .runs
            .iter()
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

    /// A name sticker on a card that is not on the battlefield also adds its word to the name
    /// (rule 612.9). A card the viewer cannot identify shows no name.
    fn show_sticker_name(&self, g: &Group, view: &mut GroupView) {
        let has_name_sticker = g
            .state
            .stickers
            .iter()
            .any(|s| matches!(s.sticker.kind, mtg_ir::sticker::StickerKind::Name(_)));
        if !has_name_sticker || view.state.kind.is_none() {
            return;
        }
        let mut name = self.revealed_name(&g.state);
        for placed in &g.state.stickers {
            crate::stickers::add_name_sticker(&mut name, placed);
        }
        view.state.current_name = Some(name);
    }

    /// The name a permanent has now, when effects or stickers gave it another than the printed
    /// one.
    fn changed_name(&self, g: &Group, now: &str) -> Option<String> {
        (!g.state.face_down && !now.is_empty() && now != self.permanent_name(&g.state))
            .then(|| now.to_string())
    }

    /// The name of an object for the log: a card's name, or a token's name. Every player reads the
    /// log, so it does not tell what a face-down object is (rule 708.5).
    pub fn object_name(&self, state: &crate::object::ObjectState) -> String {
        if state.face_down {
            return FACE_DOWN_NAME.to_string();
        }
        self.revealed_name(state)
    }

    /// The name of an object that the reader may know, even when it is face down.
    pub(crate) fn revealed_name(&self, state: &crate::object::ObjectState) -> String {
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

    /// The name of a permanent in a group, also after it left the battlefield.
    pub fn group_name(&self, gid: GroupId) -> String {
        self.battlefield
            .find(gid)
            .or_else(|| self.command.find(gid))
            .or_else(|| self.outside_game.find(gid))
            .map(|g| self.object_name(&g.state))
            .or_else(|| self.lki.get(gid).map(|s| self.object_name(&s.state)))
            .unwrap_or_else(|| "a permanent".to_string())
    }

    /// "3 Soldier" or just the name, for a pile in the log.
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
            .get(card_id)
            .map(|d| d.name)
            .unwrap_or_else(|| card_id.to_string())
    }

    /// A log event as a line of text, for one seat or for a viewer who sees everything.
    pub fn format_event(&self, event: &LogEvent, viewer: Option<usize>) -> String {
        let mut line = self.event_text(event, viewer);
        // A face-down card has no name to start the line with.
        if line.starts_with(FACE_DOWN_NAME) {
            line.replace_range(..1, "A");
        }
        line
    }

    fn event_text(&self, event: &LogEvent, viewer: Option<usize>) -> String {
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
            LogEvent::Reveal { seat, card_id } => {
                format!("Seat {} reveals {}", seat + 1, self.card_name(card_id))
            }
            LogEvent::Discard { seat, card_ids } => {
                let names: Vec<_> = card_ids.iter().map(|id| self.card_name(id)).collect();
                format!("Seat {} discards {}", seat + 1, names.join(", "))
            }
            LogEvent::CreateTokens { seat, name, qty } => {
                // A token's name is its subtypes, so the log adds the word "token" once.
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
            .map(|e| self.format_event(e, Some(viewer_seat)))
            .collect()
    }

    /// The last few coin flips and die rolls. `seq` counts them from the start of the game, so a
    /// client can tell a new result from one it already showed.
    pub fn random_results(&self) -> Vec<RandomResult> {
        let all: Vec<RandomResult> = self
            .log_events
            .iter()
            .filter_map(|e| match e {
                LogEvent::CoinFlip { seat, result, won } => {
                    Some((*seat, RandomKind::Coin, *result, *won, 0, 0))
                }
                LogEvent::DieRoll {
                    seat,
                    sides,
                    natural,
                    result,
                } => Some((
                    *seat,
                    RandomKind::Die,
                    mtg_ir::CoinSide::Heads,
                    None,
                    *sides,
                    (*natural << 16) | *result,
                )),
                _ => None,
            })
            .enumerate()
            .map(
                |(seq, (seat, kind, side, won, sides, packed))| RandomResult {
                    seq,
                    seat,
                    kind,
                    coin: (kind == RandomKind::Coin).then_some(side),
                    won,
                    sides,
                    natural: packed >> 16,
                    result: packed & 0xffff,
                },
            )
            .collect();
        let skip = all.len().saturating_sub(8);
        all.into_iter().skip(skip).collect()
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
            commanders: self.commanders.clone(),
            companions: self.companions.clone(),
            sideboards: self.sideboards.clone(),
            stickers: self.stickers.clone(),
            circles: self.circles.clone(),
            commander_colors: self.commander_colors.clone(),
            seed: self.seed,
            decisions: self.decision_log.clone(),
        }
    }
}
