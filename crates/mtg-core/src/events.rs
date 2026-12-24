use crate::object::{GroupId, TargetChoice};
use crate::qty::Qty;
use crate::zone::{ObjectSnapshot, ZoneId};
use mtg_ir::keyword_action::KeywordAction;
use mtg_ir::obj_ref::CounterKind;
use serde::{Deserialize, Serialize};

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

#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, ts_rs::TS,
)]
#[serde(tag = "kind", content = "value", rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum CombatDamageTarget {
    Group(GroupId),
    Player(usize),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct CombatDamageEvent {
    pub source: GroupId,
    pub target: CombatDamageTarget,
    pub amount: Qty,
}

/// One change of a player's life total, as the table shows it: a loss is negative, a gain is
/// positive. Each instance of damage or life change is its own entry.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct LifeChangeEvent {
    pub player: usize,
    pub delta: Qty,
}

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
        excess: Qty,
    },
    LifeChange {
        player: usize,
        delta: i64,
    },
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
    TookCombatDamage {
        object: GroupId,
        amount: Qty,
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
        player: usize,
        keyword: Option<mtg_ir::KeywordId>,
    },
    Attacks {
        attacker: GroupId,
        defender_seat: usize,
    },
    Blocks {
        blocker: GroupId,
        attacker: GroupId,
        first: bool,
    },
    BecomesTapped {
        object: GroupId,
    },
    TappedForMana {
        object: GroupId,
        player: usize,
    },
    BecomesUntapped {
        object: GroupId,
    },
    PhasesOut {
        object: GroupId,
    },
    PhasesIn {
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
        blocker: Option<GroupId>,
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
    ClassLevelUp {
        object: GroupId,
        level: u32,
    },
    DoorUnlocked {
        object: GroupId,
        #[ts(as = "usize")]
        door: crate::room::Door,
    },
    Mutated {
        object: GroupId,
    },
    FullyUnlocked {
        object: GroupId,
    },
    Attached {
        attachment: GroupId,
        target: Option<GroupId>,
    },
    Unattached {
        attachment: GroupId,
        from: GroupId,
    },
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
    DayNightChanges,
    Foretells {
        player: usize,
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
    Mentored {
        mentor: GroupId,
        student: GroupId,
    },
    Connive {
        object: GroupId,
        player: usize,
    },
    BecomesMonstrous {
        object: GroupId,
        amount: Qty,
    },
    KeywordDone {
        keyword: mtg_ir::KeywordId,
        object: GroupId,
        other: Option<GroupId>,
    },
    Exert {
        object: GroupId,
        player: usize,
        attacking: bool,
    },
    Cycle {
        player: usize,
        card: GroupId,
        x: Qty,
    },
    BecomesCrewed {
        vehicle: GroupId,
        creatures: Qty,
    },
    Crews {
        creature: GroupId,
        vehicle: GroupId,
        saddles: bool,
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
    KeywordAction {
        action: KeywordAction,
        player: usize,
        object: Option<GroupId>,
    },
    Championed {
        champion: GroupId,
        object: GroupId,
    },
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
    Reveal {
        player: usize,
        card: GroupId,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct GameEvent {
    pub kind: GameEventKind,
    pub qty: Qty,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TriggerGroup {
    pub source: GroupId,
    pub ability_index: usize,
    pub qty: Qty,
}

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
