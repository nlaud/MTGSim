//! Abstract Syntax Tree representations for Magic rules text grammar.

use mtg_ir::card_type::{CardType, SuperType};
use mtg_ir::filter::SubtypeBatchKind;
use mtg_ir::keyword::KeywordId;
use mtg_ir::mana::{Color, ManaColor, ManaCost};
use mtg_ir::mana_production::ChoiceMode;
use mtg_ir::obj_ref::{Cmp, CounterKind, ObjProperty};
use mtg_ir::replacement::{AsEntersChoice, DrawReplacementAction};
use mtg_ir::zone::ZoneKind;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DeterminerAst {
    Target,
    UpToTarget(i64),
    NTarget(i64),
    Each,
    All,
    A,
    Another,
    /// "another target": a target other than the source.
    AnotherTarget,
    Other,
    Any,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AdjectiveAst {
    Color(Color),
    Colorless,
    Multicolored,
    Non(Box<AdjectiveAst>),
    Tapped,
    Untapped,
    Token,
    Nontoken,
    Attacking,
    Blocking,
    Enchanted,
    Equipped,
    Activated,
    Triggered,
    CardType(CardType),
    SuperType(SuperType),
    Subtype(String),
    Batch(SubtypeBatchKind),
    /// A printed-style power and toughness pair, as in "a 1/1 creature".
    PowerToughness(i32, i32),
    Or(Vec<AdjectiveAst>),
    And(Vec<AdjectiveAst>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HeadNounAst {
    Permanent,
    Creature,
    Artifact,
    Enchantment,
    Land,
    Planeswalker,
    Battle,
    Spell,
    Ability,
    Card,
    Player,
    Opponent,
    /// "you", as the one who takes damage.
    You,
    /// "that player", as the one who takes damage.
    ThatPlayer,
    /// "its controller" or "that creature's controller".
    ItsController,
    AnyTarget,
    It,
    Its,
    ThatCreature,
    ThatPermanent,
    ThatSpell,
    ThoseCreatures,
    SelfToken,
    Subtype(String),
    CompoundOr(Vec<HeadNounAst>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ActionQualifier {
    DestroyedThisWay,
    ExiledThisWay,
    SacrificedThisWay,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum QualifierAst {
    YouControl,
    AnOpponentControls,
    YouDontControl,
    WithKeyword(KeywordId),
    WithoutKeyword(KeywordId),
    PropertyCompare {
        prop: ObjProperty,
        cmp: Cmp,
        value: ValueAst,
    },
    Action(ActionQualifier),
    /// "attached to it": the objects attached to the object the ability is on.
    AttachedToIt,
    /// "that was dealt damage this turn".
    DealtDamageThisTurn,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NounPhraseAst {
    pub determiner: Option<DeterminerAst>,
    pub adjectives: Vec<AdjectiveAst>,
    pub head: HeadNounAst,
    pub qualifiers: Vec<QualifierAst>,
}

impl NounPhraseAst {
    pub fn self_ref() -> Self {
        Self {
            determiner: None,
            adjectives: Vec::new(),
            head: HeadNounAst::SelfToken,
            qualifiers: Vec::new(),
        }
    }

    pub fn target_creature_you_control() -> Self {
        Self {
            determiner: Some(DeterminerAst::Target),
            adjectives: Vec::new(),
            head: HeadNounAst::Creature,
            qualifiers: vec![QualifierAst::YouControl],
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SubjectAst {
    You,
    TargetPlayer(Box<NounPhraseAst>),
    TargetOpponent,
    EachPlayer,
    EachOpponent,
    ItsController,
    ThatPlayer,
    /// "defending player" (rule 508.5).
    DefendingPlayer,
    SelfToken,
    NounPhrase(Box<NounPhraseAst>),
}

/// How a permanent put onto the battlefield joins combat.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CombatEntryAst {
    /// Attacking, tapped or not, at the named defending player when there is one.
    Attacking {
        tapped: bool,
        defender: Option<SubjectAst>,
    },
    /// Blocking an attacking creature.
    Blocking(NounPhraseAst),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ValueAst {
    Fixed(i64),
    Variable(char),
    EventAmount,
    Property {
        of: Box<NounPhraseAst>,
        prop: ObjProperty,
    },
    Count(Box<NounPhraseAst>),
    Sum(Box<ValueAst>, Box<ValueAst>),
    Product(Box<ValueAst>, Box<ValueAst>),
    Difference(Box<ValueAst>, Box<ValueAst>),
    /// The number of other spells cast this turn.
    SpellsCastThisTurn,
    /// "the greatest power among <noun phrase>"
    GreatestPower(Box<NounPhraseAst>),
    /// "the greatest number of cards an opponent has drawn this turn" (opponents), or "the
    /// number of cards you have drawn this turn".
    CardsDrawnThisTurn {
        opponents: bool,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ManaProductionAst {
    Fixed(ManaCost),
    Flexible {
        amount: ValueAst,
        options: Vec<ManaColor>,
        mode: ChoiceMode,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DurationAst {
    UntilEndOfTurn,
    UntilEndOfCombat,
    WhileSourceOnBattlefield,
    Indefinite,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum VerbAst {
    Destroy {
        target: NounPhraseAst,
        cant_be_regenerated: bool,
    },
    Exile {
        target: NounPhraseAst,
    },
    DealDamage {
        source: SubjectAst,
        amount: ValueAst,
        target: NounPhraseAst,
    },
    Draw {
        player: SubjectAst,
        count: ValueAst,
    },
    GainLife {
        player: SubjectAst,
        amount: ValueAst,
    },
    /// "mill N cards"
    Mill {
        player: SubjectAst,
        count: ValueAst,
    },
    /// "discard N cards": the player chooses.
    Discard {
        player: SubjectAst,
        count: ValueAst,
    },
    /// "return <card noun phrase> from your graveyard to the battlefield / your hand"
    ReturnFromGraveyard {
        target: NounPhraseAst,
        to: ZoneKind,
        attach_to: Option<NounPhraseAst>,
        combat: Option<CombatEntryAst>,
    },
    LoseLife {
        player: SubjectAst,
        amount: ValueAst,
    },
    CreateToken {
        count: ValueAst,
        power: i32,
        toughness: i32,
        colors: Vec<Color>,
        subtypes: Vec<String>,
        card_types: Vec<CardType>,
        keywords: Vec<KeywordId>,
        abilities: Vec<AbilityAst>,
        name: Option<String>,
        player: SubjectAst,
        combat: Option<CombatEntryAst>,
    },
    PutCounters {
        target: NounPhraseAst,
        counter: CounterKind,
        count: ValueAst,
    },
    CounterSpell {
        target: NounPhraseAst,
    },
    AddMana {
        player: SubjectAst,
        production: ManaProductionAst,
    },
    PumpAndKeywords {
        target: NounPhraseAst,
        power_mod: i32,
        toughness_mod: i32,
        keywords: Vec<KeywordId>,
        duration: DurationAst,
    },
    Tap {
        target: NounPhraseAst,
    },
    Untap {
        target: NounPhraseAst,
    },
    Sacrifice {
        player: SubjectAst,
        target: NounPhraseAst,
    },
    CreateDelayedTrigger {
        ability: Box<TriggeredAbilityAst>,
        one_shot: bool,
        until_end_of_turn: bool,
    },
    GrantTrigger {
        target: NounPhraseAst,
        ability: Box<TriggeredAbilityAst>,
        until_end_of_turn: bool,
    },
    ReflexiveTrigger {
        ability: Box<TriggeredAbilityAst>,
    },
    CreateReplacement {
        replacement: ReplacementEffectAst,
        duration: DurationAst,
    },
    CreateTokenCopy {
        target: NounPhraseAst,
        count: ValueAst,
        exceptions: Vec<ContinuousModificationAst>,
        player: SubjectAst,
        attach_to: Option<NounPhraseAst>,
    },
    CopySpell {
        target: NounPhraseAst,
        choose_new_targets: bool,
    },
    CopyAbility {
        target: NounPhraseAst,
        choose_new_targets: bool,
    },
    Attach {
        target: NounPhraseAst,
    },
    Unattach,
    /// "venture into the dungeon" (rule 701.49).
    Venture,
    /// "<noun phrase> becomes an attacking creature" (rule 508.4).
    EnterCombat {
        target: NounPhraseAst,
        entry: CombatEntryAst,
    },
    /// "reselect which player or permanent <noun phrase> is attacking" (rule 508.7).
    ReselectAttack {
        target: NounPhraseAst,
    },
    Transform {
        target: NounPhraseAst,
    },
    Flip {
        target: NounPhraseAst,
    },
    /// "counter all other spells" (`except_source`) or "counter all spells"
    CounterAllSpells {
        except_source: bool,
    },
    /// "switch target creature's power and toughness until end of turn"
    SwitchPt {
        target: NounPhraseAst,
    },
    /// "creatures can't be blocked this turn": rules restrictions for the turn.
    Restrict {
        target: NounPhraseAst,
        modifications: Vec<ContinuousModificationAst>,
    },
    /// "<effect> unless you pay <cost>"
    UnlessPays {
        cost: Vec<CostAst>,
        verb: Box<VerbAst>,
    },
    BecomesArtifactCreatureUntilEndOfTurn,
    GainControl {
        target: NounPhraseAst,
        duration: DurationAst,
    },
    /// "take an extra turn after this one", "skip your next draw step", ... (rules 500.7-500.11)
    TurnStructure {
        change: mtg_ir::effect::TurnChange,
    },
    /// "discards their hand" (rule 400.12).
    DiscardHand {
        player: SubjectAst,
    },
    /// "exile <target> face down" (rule 406.3).
    ExileFaceDown {
        target: NounPhraseAst,
    },
    /// "return each card exiled with this <noun> to its owner's hand" (rule 406.6).
    ReturnExiledWith {
        to: mtg_ir::zone::ZoneKind,
    },
    /// "you may cast that card for as long as it remains exiled" (rule 406.3a).
    MayCastExiled,
    /// "put <target card> from your graveyard <position> your library".
    PutInLibrary {
        target: NounPhraseAst,
        position: mtg_ir::effect::LibraryPosition,
    },
    /// "prevent all damage that would be dealt this turn by <target>" (rule 400.7c).
    PreventAllDamageFrom {
        target: NounPhraseAst,
        duration: DurationAst,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ForEachAst {
    Trailing(NounPhraseAst),
    /// "for each other spell cast this turn"
    SpellsCastThisTurn,
    Leading(SubjectAst),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SentenceAst {
    pub verbs: Vec<VerbAst>,
    pub for_each: Option<ForEachAst>,
    pub where_x: Option<ValueAst>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CostAst {
    Tap,
    Untap,
    Mana(ManaCost),
    SacrificeSelf,
    Sacrifice(NounPhraseAst),
    PayLife(ValueAst),
    Loyalty(i64),
    Crew(u32),
    Discard(ValueAst),
    Kicker(ManaCost),
    Flashback(ManaCost),
    Alternative(ManaCost),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AbilityAst {
    SpellEffect(Vec<SentenceAst>),
    Activated {
        costs: Vec<CostAst>,
        effects: Vec<SentenceAst>,
        is_mana_ability: bool,
        restrictions: Vec<mtg_ir::ability::ActivationRestriction>,
    },
    Triggered(TriggeredAbilityAst),
    Static(StaticAbilityAst),
    Enchant(NounPhraseAst),
    Multiple(Vec<AbilityAst>),
    /// "Ward {2}": counter the spell or ability unless its controller pays the costs.
    Ward(Vec<CostAst>),
    /// "Cast this spell only after your upkeep step."
    CastOnlyAtCombatTiming(mtg_ir::ability::CombatTiming),
    CastOnlyAfterUpkeep {
        opponents_turn: bool,
    },
}

impl AbilityAst {
    pub fn flatten(self) -> Vec<Self> {
        match self {
            Self::Multiple(list) => list.into_iter().flat_map(|a| a.flatten()).collect(),
            single => vec![single],
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StaticAbilityAst {
    pub filter: NounPhraseAst,
    pub modifications: Vec<ContinuousModificationAst>,
    pub condition: Option<ConditionAst>,
    pub replacement: Option<ReplacementEffectAst>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReplacementEffectAst {
    pub is_self: bool,
    pub kind: ReplacementKindAst,
    pub condition: Option<ConditionAst>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ReplacementKindAst {
    EntersTapped {
        filter: Option<NounPhraseAst>,
    },
    EntersWithCounters {
        filter: Option<NounPhraseAst>,
        counter: CounterKind,
        count: ValueAst,
    },
    AsEntersChoose {
        choice: AsEntersChoice,
    },
    EntersAsCopy {
        filter: Option<NounPhraseAst>,
        exceptions: Vec<ContinuousModificationAst>,
    },
    ZoneChange {
        filter: Option<NounPhraseAst>,
        from: Option<ZoneKind>,
        to: ZoneKind,
        replacement_to: ZoneKind,
    },
    Draw {
        player: SubjectAst,
        step: Option<mtg_ir::trigger::StepPattern>,
        action: DrawReplacementAction,
    },
    Damage {
        source_filter: Option<NounPhraseAst>,
        target_filter: Option<DamageTargetFilterAst>,
        is_combat: Option<bool>,
        modification: DamageModificationAst,
    },
    DamageCantBePrevented,
    TokenCreation {
        player: SubjectAst,
        multiplier: u32,
    },
    LifeGain {
        player: SubjectAst,
        modification: LifeGainModificationAst,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DamageTargetFilterAst {
    Any,
    Player(SubjectAst),
    Creature(Option<NounPhraseAst>),
    Planeswalker,
    Battle,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DamageModificationAst {
    Double,
    Add(ValueAst),
    PreventAll,
    PreventNext(ValueAst),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LifeGainModificationAst {
    Add(ValueAst),
    Double,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ContinuousModificationAst {
    ModifyPt {
        power: i32,
        toughness: i32,
    },
    SetPt {
        power: ValueAst,
        toughness: ValueAst,
    },
    SetPtCda {
        power: ValueAst,
        toughness: ValueAst,
    },
    SwitchPt,
    AddKeyword(KeywordId),
    RemoveKeyword(KeywordId),
    AddAbility(Box<AbilityAst>),
    LoseAllAbilities,
    AddType(CardType),
    SetType(CardType),
    AddSubtype(String),
    SetSubtype(String),
    AddColor(Color),
    SetColors(Vec<Color>),
    ChangeController(usize),
    CantAttack,
    CantBlock,
    CantBeBlocked,
    DoesntUntap,
    AdditionalLandPlays(u32),
    /// "creatures can't attack you unless their controller pays {N} for each of them"
    AttackTax {
        generic: u32,
        walkers: bool,
    },
    /// "creatures can't block unless their controller pays {N} for each of them"
    BlockTax {
        generic: u32,
    },
    /// "blocks each combat if able"
    BlocksEachCombatIfAble,
    /// "you may cast <type> cards from your graveyard" (rule 400.7g)
    MayCastFromGraveyard(CardType),
    /// "play with the top card of your library revealed" (rule 401.5)
    RevealTopOfLibrary,
    /// "you may cast spells from the top of your library" (rule 401.5)
    MayCastFromLibraryTop,
    AttacksEachCombatIfAble,
    CostReduction(ManaCost),
    CostIncrease(ManaCost),
    /// "costs {X} less to cast, where X is <value>"
    CostReductionGeneric(ValueAst),
    /// "gets +1/+1 for each <noun phrase>": the amount is `per` times the stated change.
    ModifyPtPer {
        power: i32,
        toughness: i32,
        per: ValueAst,
    },
    AllCreatureTypes,
    CantBeBlockedByMoreThanOne,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TriggeredAbilityAst {
    pub trigger: TriggerAst,
    pub effects: Vec<SentenceAst>,
    pub optional: bool,
    pub intervening_if: Option<ConditionAst>,
    pub limit: Option<mtg_ir::trigger::TriggerLimit>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TriggerAst {
    When(EventPatternAst),
    Whenever {
        pattern: EventPatternAst,
        one_or_more: bool,
    },
    At {
        step: mtg_ir::trigger::StepPattern,
        whose: mtg_ir::trigger::PlayerFilter,
    },
    State(ConditionAst),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ConditionAst {
    Compare {
        lhs: ValueAst,
        cmp: Cmp,
        rhs: ValueAst,
    },
    ControlCount {
        filter: NounPhraseAst,
        cmp: Cmp,
        count: ValueAst,
    },
    YourTurn,
    YouControl(NounPhraseAst),
    /// "you have 25 or more life".
    LifeTotal {
        cmp: Cmp,
        value: ValueAst,
    },
    /// "it has a shield counter on it": the object the ability is on.
    HasCounter {
        counter: CounterKind,
    },
    /// The condition does not hold ("unless ...").
    Not(Box<ConditionAst>),
    /// "it targets <noun phrase>"
    TargetsMatch(NounPhraseAst),
    /// "it was kicked" (rules 400.7d, 702.33).
    WasKicked,
    /// "you attacked this turn" (rule 508.6).
    AttackedThisTurn,
    /// "it had to attack" (rule 506.7).
    HadToAttack,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EventPatternAst {
    ZoneChange {
        filter: NounPhraseAst,
        from: Option<mtg_ir::zone::ZoneKind>,
        to: Option<mtg_ir::zone::ZoneKind>,
    },
    Dies {
        filter: NounPhraseAst,
    },
    SpellCast {
        filter: NounPhraseAst,
        caster: mtg_ir::trigger::PlayerFilter,
        order: Option<u32>,
        from_zone: Option<mtg_ir::zone::ZoneKind>,
    },
    SpellCopied {
        filter: NounPhraseAst,
    },
    AbilityActivated {
        filter: NounPhraseAst,
        not_mana: bool,
    },
    Attacks {
        filter: NounPhraseAst,
        alone: bool,
    },
    AttacksTarget {
        attacker: NounPhraseAst,
        target: mtg_ir::trigger::AttackTargetFilter,
    },
    Blocks {
        blocker: NounPhraseAst,
        attacker: Option<NounPhraseAst>,
    },
    BecomesBlocked {
        attacker: NounPhraseAst,
        blocker: Option<NounPhraseAst>,
        count: Option<mtg_ir::trigger::BlockerCount>,
    },
    DealsDamage {
        source: NounPhraseAst,
        target: mtg_ir::trigger::DamageTargetFilter,
        combat_only: bool,
    },
    DealtDamage {
        target: NounPhraseAst,
        combat_only: bool,
    },
    LifeGained {
        player: mtg_ir::trigger::PlayerFilter,
    },
    LifeLost {
        player: mtg_ir::trigger::PlayerFilter,
    },
    DrawCard {
        player: mtg_ir::trigger::PlayerFilter,
        order: Option<u32>,
    },
    Discards {
        player: mtg_ir::trigger::PlayerFilter,
    },
    BecomesTapped {
        filter: NounPhraseAst,
    },
    BecomesUntapped {
        filter: NounPhraseAst,
    },
    CounterAdded {
        filter: NounPhraseAst,
        counter: Option<CounterKind>,
    },
    CounterRemoved {
        filter: NounPhraseAst,
        counter: Option<CounterKind>,
    },
    TokenCreated {
        filter: NounPhraseAst,
        player: mtg_ir::trigger::PlayerFilter,
    },
    Sacrificed {
        filter: NounPhraseAst,
    },
    LandPlayed {
        player: mtg_ir::trigger::PlayerFilter,
    },
    BecomesTarget {
        target: NounPhraseAst,
        targeter: Option<NounPhraseAst>,
    },
    Unblocked {
        attacker: NounPhraseAst,
    },
    AttackDeclared {
        attacker: mtg_ir::trigger::PlayerFilter,
        defender: Option<mtg_ir::trigger::PlayerFilter>,
    },
    CounterSpell {
        target: NounPhraseAst,
    },
    SearchesLibrary {
        player: mtg_ir::trigger::PlayerFilter,
    },
    Shuffles {
        player: mtg_ir::trigger::PlayerFilter,
    },
    LosesGame {
        player: mtg_ir::trigger::PlayerFilter,
    },
    Transforms {
        filter: NounPhraseAst,
    },
    TurnedFaceUp {
        filter: NounPhraseAst,
    },
    Attached {
        attachment: NounPhraseAst,
        target: Option<NounPhraseAst>,
    },
    Unattached {
        attachment: NounPhraseAst,
    },
    SagaChapter {
        saga: NounPhraseAst,
        chapter: Option<u32>,
    },
    BattleDefeated {
        filter: NounPhraseAst,
    },
    Scry {
        player: mtg_ir::trigger::PlayerFilter,
    },
    Surveil {
        player: mtg_ir::trigger::PlayerFilter,
    },
    Explore {
        filter: NounPhraseAst,
    },
    Cycle {
        player: mtg_ir::trigger::PlayerFilter,
        filter: NounPhraseAst,
    },
    Crew {
        vehicle: NounPhraseAst,
    },
    Equip {
        equipment: NounPhraseAst,
    },
    Fight {
        filter: NounPhraseAst,
    },
    Proliferate {
        player: mtg_ir::trigger::PlayerFilter,
    },
}
