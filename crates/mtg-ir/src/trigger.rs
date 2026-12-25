use crate::cost::Cost;
use crate::effect::Effect;
use crate::filter::Filter;
use crate::keyword::KeywordId;
use crate::keyword_action::KeywordAction;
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

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum VisitNumbers {
    #[default]
    Any,
    CardLights,
    Explicit(Vec<u32>),
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum TriggerZones {
    Only(ZoneKind),
    Except(Vec<ZoneKind>),
}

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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub functions_in: Option<TriggerZones>,
}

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
    VenturedIntoRoom,
}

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
    Enchanted,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum TriggerLimit {
    OnceEachTurn,
    CantBeCountered,
    OnceEachTurnAndCantBeCountered,
}

impl TriggerLimit {
    pub fn is_once_each_turn(self) -> bool {
        matches!(
            self,
            Self::OnceEachTurn | Self::OnceEachTurnAndCantBeCountered
        )
    }

    pub fn is_cant_be_countered(self) -> bool {
        matches!(
            self,
            Self::CantBeCountered | Self::OnceEachTurnAndCantBeCountered
        )
    }
}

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
    /// One object that the effect named before matches the filter, as in "if you control that
    /// creature".
    ObjectMatches {
        object: ObjRef,
        filter: Filter,
    },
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
    WasKicked {
        #[serde(default)]
        with: Option<Vec<Cost>>,
        times: u32,
    },
    WasCastFor(KeywordId),
    /// The additional cost of the spell was paid, or evidence was collected or a card was beheld
    /// for it (rules 601.2b and 607.2).
    AdditionalCostPaid {
        action: Option<KeywordAction>,
    },
    /// "if you attacked this turn": the controller declared attackers this turn (rule 508.6).
    AttackedThisTurn,
    /// "if it had to attack": an effect required the source to attack when attackers were
    /// declared (rule 506.7).
    HadToAttack,
    /// All trigger conditions of the current ability occurred this turn (rule 603.1b).
    AllTriggerConditionsThisTurn,
    /// This ability is resolving for the N-th time this turn (rule 603.7h).
    AbilityResolvedThisTurn(u32),
    /// The source permanent's as-enters choice between words was this word, as in "if you
    /// chose Khans" (rule 607.2f). The word is compared without regard to case.
    ChoseWord(String),
    /// "you paid as it entered": the cost of its "as this enters, you may pay" ability was paid
    /// (rule 607.2g).
    PaidAsEntered,
    /// The source has at least `min` and, when `max` is set, at most `max` counters of a kind
    /// (the level symbols of a leveler, rule 711.2).
    CounterRange {
        counter: CounterKind,
        min: u32,
        max: Option<u32>,
    },
    /// The source is a permanent whose level is at least `min`: the level of a Class (rule
    /// 717.2a). A permanent with no level is treated as level 1 (rule 717.2d).
    ClassLevel {
        min: u32,
    },
    /// The source has the solved designation (rule 720.3b).
    Solved,
    /// "if you both own and control this permanent and a creature named ...": the check of a
    /// meld card for its partner (rule 713.1a).
    CanMeldWith {
        partner: String,
    },
    WonClash,
    WonVote {
        choice: String,
        or_tied: bool,
    },
    Monstrous,
    Paired,
    Attached,
    CanPair(crate::keyword::SoulbondPartner),
    EchoDue,
    AsItTriggers(Box<Condition>),
    All(Vec<Condition>),
    /// The source of the ability is in this zone, as in "if this card is in your graveyard". An
    /// ability that says so works in that zone (rule 113.6b).
    SourceInZone(ZoneKind),
    /// The source of the ability is in any zone other than the listed zones (rule 113.6c).
    SourceNotInZones(Vec<ZoneKind>),
}

impl Condition {
    pub fn max_speed() -> Self {
        Self::Compare {
            lhs: Value::PlayerStat {
                stat: crate::player_stat::PlayerStat::Speed,
                player: PlayerRef::You,
            },
            cmp: Cmp::GreaterOrEqual,
            rhs: Value::Fixed(crate::player_stat::MAX_SPEED.into()),
        }
    }

    pub fn as_it_resolves(&self) -> Self {
        match self {
            Self::AsItTriggers(_) => Self::All(Vec::new()),
            Self::All(parts) => Self::All(parts.iter().map(Self::as_it_resolves).collect()),
            other => other.clone(),
        }
    }
}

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
    KeywordActivated {
        player: PlayerFilter,
        keyword: crate::keyword::KeywordId,
        of: Option<Filter>,
    },
    Attacks {
        filter: Filter,
        alone: bool,
    },
    AttacksWith {
        filter: Filter,
        others: Filter,
        count: u32,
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
        /// Only damage in excess of lethal counts (rule 120.10).
        excess_only: bool,
    },
    /// "Whenever damage that would be dealt to you is prevented": each time a prevention effect
    /// prevents some damage (rule 615.13). The amount is what was prevented.
    DamagePrevented {
        target: DamageTargetFilter,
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
        #[serde(default)]
        filter: Option<Filter>,
    },
    BecomesTapped {
        filter: Filter,
    },
    BecomesUntapped {
        filter: Filter,
    },
    PhasesOut {
        filter: Filter,
    },
    PhasesIn {
        filter: Filter,
    },
    CounterAdded {
        filter: Filter,
        counter: Option<CounterKind>,
        /// Triggers when the object goes from fewer than this many counters to this many or
        /// more (rule 122.7).
        #[serde(default)]
        nth: Option<u32>,
    },
    CounterRemoved {
        #[serde(default)]
        in_exile: bool,
        filter: Filter,
        counter: Option<CounterKind>,
        #[serde(default)]
        last: bool,
    },
    Championed {
        filter: Filter,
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
        #[serde(default)]
        into: Option<Filter>,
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
    /// This Class becomes a level, or any level when none is named (rule 717.2).
    ClassLevelUp {
        level: Option<u32>,
    },
    BattleDefeated {
        filter: Filter,
    },
    DayNightChanges,
    Foretells {
        player: PlayerFilter,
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
    Mentors {
        filter: Filter,
    },
    Connive {
        filter: Filter,
    },
    KeywordAction {
        action: KeywordAction,
        player: PlayerFilter,
    },
    BecomesMonstrous {
        filter: Filter,
    },
    KeywordDone {
        keyword: KeywordId,
        filter: Filter,
        other: Option<Filter>,
    },
    Exert {
        filter: Filter,
        as_it_attacks: bool,
    },
    Cycle {
        player: PlayerFilter,
        filter: Filter,
    },
    Crew {
        vehicle: Filter,
    },
    Crews {
        creature: Filter,
        #[serde(default)]
        saddles: bool,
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
    AnyOf(Vec<EventPattern>),
    /// A player loses control of a permanent (rule 603.10d); looks back in time.
    ControlLost {
        filter: Filter,
    },
    SpellResolved,
    CommitsCrime {
        player: PlayerFilter,
    },
    Expends {
        player: PlayerFilter,
        amount: u32,
    },
    FacesDilemma {
        player: PlayerFilter,
    },
    /// The player rolls to visit their Attractions (rule 701.52).
    RollsToVisit {
        player: PlayerFilter,
        #[serde(default)]
        numbers: VisitNumbers,
    },
    FlipsCoin {
        player: PlayerFilter,
    },
    WinsCoinFlip {
        player: PlayerFilter,
    },
    LosesCoinFlip {
        player: PlayerFilter,
    },
    RollsDie {
        player: PlayerFilter,
        #[serde(default)]
        result: Option<u32>,
    },
    /// The controller unlocks the half of a Room that has this ability, or "fully unlocks" the
    /// Room (rules 709.5h and 709.5i).
    UnlocksDoor {
        fully: bool,
    },
    /// A creature mutates: a mutating creature spell merges with it (rule 702.140d).
    Mutates {
        filter: Filter,
    },
    /// A permanent that matches the filter is tapped for mana by a player (rules 106.12a
    /// and 605.1b).
    TappedForMana {
        filter: Filter,
        player: PlayerFilter,
    },
    /// A player reveals a card that matches the filter as they draw it (rule 121.9).
    CardRevealed {
        filter: Filter,
        player: PlayerFilter,
    },
    TakeInitiative {
        player: PlayerFilter,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum DamageTargetFilter {
    Any,
    Player(PlayerFilter),
    PlayerOrPlaneswalker,
    Creature(Option<Filter>),
    Planeswalker,
    Battle,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum AttackTargetFilter {
    Any,
    Player(PlayerFilter),
    PlayerWithMostLife,
    Planeswalker,
    Battle,
}
