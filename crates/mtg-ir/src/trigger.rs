use crate::effect::Effect;
use crate::filter::Filter;
use crate::obj_ref::{Cmp, CounterKind, ObjRef, PlayerRef, Value};
use crate::zone::ZoneKind;
use serde::{Deserialize, Serialize};

/// The number of creatures that block an attacker, for abilities that count them (rule 509.3e).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct BlockerCount {
    pub min: u32,
    pub max: Option<u32>,
}

/// A triggered ability (rule 603).
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct TriggeredAbility {
    pub trigger: Trigger,
    pub effects: Vec<Effect>,
    #[serde(default)]
    pub optional: bool,
    #[serde(default)]
    pub intervening_if: Option<Condition>,
    #[serde(default)]
    pub limit: Option<TriggerLimit>,
}

/// The triggering condition (rule 603.1).
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum Trigger {
    Event {
        event: EventPattern,
        #[serde(default)]
        one_or_more: bool,
    },
    Phase {
        step: StepPattern,
        whose: PlayerFilter,
    },
    State(Condition),
}

/// Step or phase at which a turn trigger fires.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum StepPattern {
    BeginningOfUpkeep,
    BeginningOfDraw,
    BeginningOfPreCombatMain,
    BeginningOfCombat,
    EndOfCombat,
    BeginningOfPostCombatMain,
    BeginningOfEndStep,
    /// The first main phase of the turn, counting every main phase of the turn (rule 505.1b).
    BeginningOfFirstMain,
    /// The second main phase of the turn, counting every main phase of the turn (rule 505.1b).
    BeginningOfSecondMain,
}

/// Filter on a player for triggers.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum PlayerFilter {
    You,
    Opponent,
    Any,
    Defending,
    Triggering,
    ControllerOf(ObjRef),
}

/// Frequency limits on triggering.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum TriggerLimit {
    OnceEachTurn,
}

/// An intervening "if" or state trigger condition (rules 603.4, 603.8).
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum Condition {
    Compare {
        lhs: Value,
        cmp: Cmp,
        rhs: Value,
    },
    ControlCount {
        filter: Filter,
        cmp: Cmp,
        count: Value,
    },
    YourTurn,
    YouControl(Filter),
    /// A target the spell has matches the filter, as in "if it targets an attacking creature".
    /// It is checked when the cost is determined, after the targets are chosen (rule 601.2c).
    TargetsMatch(Filter),
    Not(Box<Condition>),
    LifeTotal {
        player: PlayerRef,
        cmp: Cmp,
        value: Value,
    },
    HasCounter {
        target: ObjRef,
        counter: CounterKind,
    },
    /// "if it was kicked" (rules 400.7d, 702.33).
    WasKicked,
    /// "if you attacked this turn": the controller declared attackers this turn (rule 508.6).
    AttackedThisTurn,
    /// "if it had to attack": an effect required the source to attack when attackers were
    /// declared (rule 506.7).
    HadToAttack,
}

/// Pattern matching a game event.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum EventPattern {
    ZoneChange {
        filter: Filter,
        from: Option<ZoneKind>,
        to: Option<ZoneKind>,
    },
    Dies {
        filter: Filter,
    },
    SpellCast {
        filter: Filter,
        caster: PlayerFilter,
        order: Option<u32>,
        #[serde(default)]
        from_zone: Option<ZoneKind>,
    },
    SpellCopied {
        filter: Filter,
    },
    AbilityActivated {
        filter: Filter,
        not_mana: bool,
    },
    Attacks {
        filter: Filter,
        alone: bool,
    },
    AttacksTarget {
        attacker: Filter,
        target: AttackTargetFilter,
    },
    Blocks {
        blocker: Filter,
        attacker: Option<Filter>,
    },
    BecomesBlocked {
        attacker: Filter,
        blocker: Option<Filter>,
        /// How many creatures must block it for the ability to trigger (rule 509.3e).
        #[serde(default)]
        count: Option<BlockerCount>,
    },
    DealsDamage {
        source: Filter,
        target: DamageTargetFilter,
        combat_only: bool,
    },
    DealtDamage {
        target: Filter,
        combat_only: bool,
    },
    LifeGained {
        player: PlayerFilter,
    },
    LifeLost {
        player: PlayerFilter,
    },
    DrawCard {
        player: PlayerFilter,
        order: Option<u32>,
    },
    Discards {
        player: PlayerFilter,
    },
    BecomesTapped {
        filter: Filter,
    },
    BecomesUntapped {
        filter: Filter,
    },
    CounterAdded {
        filter: Filter,
        counter: Option<CounterKind>,
    },
    CounterRemoved {
        filter: Filter,
        counter: Option<CounterKind>,
    },
    TokenCreated {
        filter: Filter,
        player: PlayerFilter,
    },
    Sacrificed {
        filter: Filter,
    },
    LandPlayed {
        player: PlayerFilter,
    },
    BecomesTarget {
        target: Filter,
        targeter: Option<Filter>,
    },
    Unblocked {
        attacker: Filter,
    },
    CounterSpell {
        target: Filter,
    },
    SearchesLibrary {
        player: PlayerFilter,
    },
    Shuffles {
        player: PlayerFilter,
    },
    LosesGame {
        player: PlayerFilter,
    },
    Transforms {
        filter: Filter,
    },
    TurnedFaceUp {
        filter: Filter,
    },
    Attached {
        attachment: Filter,
        target: Option<Filter>,
    },
    Unattached {
        attachment: Filter,
    },
    SagaChapter {
        saga: Filter,
        chapter: Option<u32>,
    },
    BattleDefeated {
        filter: Filter,
    },
    Scry {
        player: PlayerFilter,
    },
    Surveil {
        player: PlayerFilter,
    },
    Explore {
        filter: Filter,
    },
    Cycle {
        player: PlayerFilter,
        filter: Filter,
    },
    Crew {
        vehicle: Filter,
    },
    Equip {
        equipment: Filter,
    },
    Fight {
        filter: Filter,
    },
    Proliferate {
        player: PlayerFilter,
    },
    /// Attackers were declared (rules 508.3b to 508.3e). It happens once for each declaration
    /// that has an attacker of a matching player, and once for each matching defending player
    /// when `defender` is set.
    AttackDeclared {
        attacker: PlayerFilter,
        defender: Option<PlayerFilter>,
    },
}

/// Target of damage in a damage event filter.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum DamageTargetFilter {
    Any,
    Player(PlayerFilter),
    /// "a player or planeswalker"
    PlayerOrPlaneswalker,
    Creature(Option<Filter>),
    Planeswalker,
    Battle,
}

/// Target of attack in an attack event filter.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum AttackTargetFilter {
    Any,
    Player(PlayerFilter),
    Planeswalker,
    Battle,
}
