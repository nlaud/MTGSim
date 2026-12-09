use crate::object::{GroupId, TargetChoice};
use crate::qty::Qty;
use crate::zone::{ObjectSnapshot, ZoneId};
use mtg_ir::obj_ref::CounterKind;
use serde::{Deserialize, Serialize};

/// Context data carried with a triggered ability when it fires.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct TriggerContext {
    #[serde(default)]
    pub triggering_object: Option<Box<ObjectSnapshot>>,
    #[serde(default)]
    pub triggering_player: Option<usize>,
    #[serde(default)]
    pub amount: Option<Qty>,
    #[serde(default)]
    pub damaged_object: Option<Box<ObjectSnapshot>>,
}

/// Target of combat damage: either an object (creature) or a player seat.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, ts_rs::TS,
)]
#[serde(tag = "kind", content = "value", rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum CombatDamageTarget {
    Group(GroupId),
    Player(usize),
}

/// A combat damage assignment event in assignment order (rule 510).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct CombatDamageEvent {
    pub source: GroupId,
    pub target: CombatDamageTarget,
    pub amount: Qty,
}

/// Category of counted game event.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(tag = "kind", rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum GameEventKind {
    ZoneChange {
        object: GroupId,
        from: ZoneId,
        to: ZoneId,
    },
    Damage {
        source: GroupId,
        target: TargetChoice,
        amount: Qty,
        /// The part of the damage that was more than lethal (rule 120.10).
        excess: Qty,
    },
    LifeChange {
        player: usize,
        delta: i64,
    },
    /// A prevention effect prevented damage that would have been dealt (rule 615.13).
    DamagePrevented {
        source: GroupId,
        target: TargetChoice,
        amount: Qty,
    },
    Counters {
        object: GroupId,
        counter: CounterKind,
        count: Qty,
    },
    /// Counters were removed from a permanent (rule 122.1).
    CountersRemoved {
        object: GroupId,
        counter: CounterKind,
        count: Qty,
    },
    TokenCreated {
        object: GroupId,
        #[serde(default)]
        player: usize,
    },
    Death {
        object: GroupId,
    },
    CombatDamage(CombatDamageEvent),
    /// A permanent was dealt combat damage, by however many sources at once.
    TookCombatDamage {
        object: GroupId,
        amount: Qty,
        /// The part of the damage that was more than lethal (rule 120.10).
        excess: Qty,
    },
    SpellCast {
        spell: GroupId,
        card_id: Option<String>,
        caster: usize,
        #[serde(default)]
        from_zone: Option<ZoneId>,
    },
    SpellCopied {
        spell: GroupId,
    },
    AbilityActivated {
        source: GroupId,
        is_mana: bool,
    },
    Attacks {
        attacker: GroupId,
        defender_seat: usize,
    },
    Blocks {
        blocker: GroupId,
        attacker: GroupId,
    },
    BecomesTapped {
        object: GroupId,
    },
    /// A permanent was tapped for mana by this player (rule 106.12a).
    TappedForMana {
        object: GroupId,
        player: usize,
    },
    BecomesUntapped {
        object: GroupId,
    },
    DrawCard {
        player: usize,
    },
    Discard {
        player: usize,
        card: Option<GroupId>,
    },
    Sacrificed {
        object: GroupId,
    },
    LandPlayed {
        player: usize,
        land: GroupId,
    },
    BecomesTarget {
        target: GroupId,
        targeter: Option<GroupId>,
    },
    Unblocked {
        attacker: GroupId,
    },
    /// A player declared attackers. `defender` is the player they attack, and `None` for the
    /// declaration as a whole (rules 508.3b to 508.3e).
    AttackDeclared {
        attacking_player: usize,
        defender: Option<usize>,
    },
    /// An attacker becomes blocked by a blocker. `first` is set for the first block of that
    /// attacker, so an ability that does not name the blocker triggers once (rule 509.3c).
    BecomesBlocked {
        attacker: GroupId,
        blocker: GroupId,
        first: bool,
        /// How many creatures block the attacker in the declaration (rule 509.3e).
        blockers: u32,
    },
    CounterSpell {
        spell: GroupId,
    },
    SearchesLibrary {
        player: usize,
    },
    Shuffles {
        player: usize,
    },
    LosesGame {
        player: usize,
    },
    Transforms {
        object: GroupId,
    },
    TurnedFaceUp {
        object: GroupId,
    },
    /// A Class became a level (rule 717.2).
    ClassLevelUp {
        object: GroupId,
        level: u32,
    },
    /// A half of a Room got its unlocked designation (rules 709.5c and 709.5h).
    DoorUnlocked {
        object: GroupId,
        door: usize,
    },
    /// A mutating creature spell merged with a creature (rule 702.140d).
    Mutated {
        object: GroupId,
    },
    /// A Room became fully unlocked (rule 709.5i).
    FullyUnlocked {
        object: GroupId,
    },
    Attached {
        attachment: GroupId,
        target: Option<GroupId>,
    },
    /// An attachment is no longer attached to `from` (rule 701.3d).
    Unattached {
        attachment: GroupId,
        from: GroupId,
    },
    /// A permanent changed controller from `from` to `to` (rule 603.10d).
    ControlLost {
        object: GroupId,
        from: usize,
        to: usize,
    },
    SagaChapter {
        saga: GroupId,
        chapter: Option<u32>,
    },
    BattleDefeated {
        battle: GroupId,
    },
    Scry {
        player: usize,
    },
    Surveil {
        player: usize,
    },
    Explore {
        object: GroupId,
    },
    Cycle {
        player: usize,
        card: GroupId,
    },
    Crew {
        vehicle: GroupId,
    },
    Equip {
        equipment: GroupId,
    },
    Fight {
        object: GroupId,
    },
    Proliferate {
        player: usize,
    },
    /// A spell finished resolving (rule 608.2p).
    SpellResolved {
        spell: GroupId,
        card_id: Option<String>,
        controller: usize,
    },
    CommitsCrime {
        player: usize,
    },
    Expends {
        player: usize,
        before: u64,
        after: u64,
    },
    FacesDilemma {
        player: usize,
    },
    RollsToVisit {
        player: usize,
        result: u32,
    },
    FlipsCoin {
        player: usize,
        result: mtg_ir::CoinSide,
        won: Option<bool>,
    },
    RollsDie {
        player: usize,
        sides: u32,
        natural: u32,
        result: u32,
    },
    /// A player revealed a card of their hand as they drew it (rule 121.9).
    Reveal {
        player: usize,
        card: GroupId,
    },
}

/// A counted event emitted by the engine.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct GameEvent {
    pub kind: GameEventKind,
    pub qty: Qty,
}

/// A collection of identical triggers from one event batch.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TriggerGroup {
    pub source: GroupId,
    pub ability_index: usize,
    pub qty: Qty,
}

/// Collector that merges identical triggers from an event batch.
#[derive(Clone, Debug, Default)]
pub struct TriggerCollector {
    pub groups: Vec<TriggerGroup>,
}

impl TriggerCollector {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn collect(&mut self, source: GroupId, ability_index: usize, qty: Qty) {
        if let Some(existing) = self
            .groups
            .iter_mut()
            .find(|g| g.source == source && g.ability_index == ability_index)
        {
            existing.qty += qty;
        } else {
            self.groups.push(TriggerGroup {
                source,
                ability_index,
                qty,
            });
        }
    }
}
