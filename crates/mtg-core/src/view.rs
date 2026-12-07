use crate::continuous::{ComputedCharacteristics, EffectId};
use crate::events::CombatDamageEvent;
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
    #[serde(default)]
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
                commander: g.state.commander,
            },
        }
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
    pub decision_index: usize,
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
                hand: if p.seat == viewer_seat {
                    Some(p.hand.groups.iter().map(GroupView::from_group).collect())
                } else {
                    None
                },
                library_count: p.library.total_count(),
                library_top: self.revealed_library_top(p.seat).map(GroupView::from_group),
                graveyard: p.graveyard.runs.iter().map(GroupView::from_group).collect(),
                castable_outside_hand: self.castable_outside_hand_ids(p.seat),
                has_left: p.lost,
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
                    let mut view = GroupView::from_group_with_characteristics(
                        g,
                        Some(&self.compute_characteristics(g)),
                    );
                    view.state.art_source = self.displayed_copy_art(g);
                    view
                })
                .collect(),
            stack: self.stack.runs.iter().map(GroupView::from_group).collect(),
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
                castable_outside_hand: self.castable_outside_hand_ids(p.seat),
                has_left: p.lost,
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
                    }
                })
                .collect(),
            stack: self.stack.runs.clone(),
            exile: self.exile.groups.clone(),
            command: self.command.groups.clone(),
            commanders: self.commander_views(),
            commander_damage_limit: self.commander_damage_limit(),
            dungeons: self.dungeon_views(),
            outside_game: self.outside_game.groups.clone(),
            combat_damage_events: self.combat_damage_events.clone(),
            stack_just_resolved: self.stack_just_resolved,
            log: self.full_log(),
            decision_index: self.decision_log.len(),
        }
    }

    /// The name of an object for the log: a card's name, or a token's name.
    pub fn object_name(&self, state: &crate::object::ObjectState) -> String {
        match &state.kind {
            ObjectKind::Card(id) => self.card_name(id),
            ObjectKind::Token(t) => t.name.clone(),
            ObjectKind::Ability(ab) => ab
                .source_card_id
                .as_deref()
                .map(|id| self.card_name(id))
                .unwrap_or_else(|| "Ability".to_string()),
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
            outside: self.outside.clone(),
            seed: self.seed,
            decisions: self.decision_log.clone(),
        }
    }
}
