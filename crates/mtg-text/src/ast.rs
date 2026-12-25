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
    UpToOtherTarget(i64),
    NTarget(i64),
    Each,
    All,
    A,
    Another,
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
    Stickered,
    Untapped,
    Token,
    Nontoken,
    Attacking,
    Unblocked,
    Blocking,
    Enchanted,
    Equipped,
    Activated,
    Triggered,
    Modified,
    Historic,
    Kicked,
    FaceDown,
    Transformed,
    RingBearer,
    Suspected,
    Renowned,
    Harnessed,
    Saddled,
    Worthy,
    Commander,
    CardType(CardType),
    SuperType(SuperType),
    Subtype(String),
    Batch(SubtypeBatchKind),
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
    You,
    ThatPlayer,
    DefendingPlayer,
    ItsController,
    AnyTarget,
    It,
    Its,
    ThatCreature,
    ThatPermanent,
    ThatSpell,
    ThoseCreatures,
    PairedCreatures,
    SelfOrEquipped,
    AmassedArmy,
    ActedOn(mtg_ir::KeywordAction),
    SelfToken,
    Commander,
    GranterToken,
    Subtype(String),
    CompoundOr(Vec<HeadNounAst>),
    OfBothTypes(CardType, CardType),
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
    YouOwn,
    AnOpponentControls,
    ThatPlayerControls,
    EnchantedPlayerControls,
    YouDontControl,
    OfAnOpponentsChoice,
    WithKeyword(Vec<KeywordId>),
    WithoutKeyword(Vec<KeywordId>),
    PropertyCompare {
        prop: ObjProperty,
        cmp: Cmp,
        value: ValueAst,
    },
    Action(ActionQualifier),
    AttachedToIt,
    DealtDamageThisTurn,
    BandedWithSource,
    ConvokedSource,
    CrewedSource,
    SaddledSource,
    TougherThanPower,
    OfTheChosenColor,
    WithTheChosenName,
    OfTheChosenType,
    InTheChosenSector,
    CreatedWithSource,
    AssimilatedWithSource,
    HauntedBySource,
    ActivatedThisTurn,
    HasAdventure,
    HasOmen,
    HasPrepareSpell,
    Targets {
        only: bool,
        what: Box<NounPhraseAst>,
    },
    TargetCount(u32),
    SameName,
    DifferentName,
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

    pub fn card() -> Self {
        Self {
            determiner: None,
            adjectives: vec![AdjectiveAst::Nontoken],
            head: HeadNounAst::Permanent,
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
    EnchantedPlayer,
    DefendingPlayer,
    SelfToken,
    GranterToken,
    NounPhrase(Box<NounPhraseAst>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CombatEntryAst {
    Attacking {
        tapped: bool,
        defender: Option<SubjectAst>,
    },
    Tapped,
    Blocking(NounPhraseAst),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ValueAst {
    Fixed(i64),
    Variable(char),
    EventAmount,
    TimesKicked(Option<Vec<CostAst>>),
    ColorsSpentToCast,
    Devoured(Box<NounPhraseAst>),
    SpellsCastBefore,
    Property {
        of: Box<NounPhraseAst>,
        prop: ObjProperty,
    },
    Count(Box<NounPhraseAst>),
    Sum(Box<ValueAst>, Box<ValueAst>),
    Product(Box<ValueAst>, Box<ValueAst>),
    Difference(Box<ValueAst>, Box<ValueAst>),
    SpellsCastThisTurn,
    GreatestPower(Box<NounPhraseAst>),
    ExcessDamage,
    LifeLostThisWay,
    CardsDrawnThisTurn {
        opponents: bool,
    },
    CreaturesAttackedThisTurn,
    CreaturesBlocking {
        of: Box<NounPhraseAst>,
        beyond: u32,
    },
    VotesFor(String),
    ChosenAmount,
    LinkedExiled(ObjProperty),
    PlayerStat(mtg_ir::PlayerStat),
    StatOf(mtg_ir::PlayerStat, mtg_ir::PlayerRef),
    DieResult,
    StoredDieSum,
    CommanderProperty(ObjProperty),
    CommanderColorIdentityCount,
    ColorPairs(Box<NounPhraseAst>),
    ChosenX,
    CardsInHand,
    StickerStat(mtg_ir::sticker::StickerStat),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ManaProductionAst {
    Fixed(ManaCost),
    ChosenColor {
        amount: ValueAst,
    },
    Flexible {
        amount: ValueAst,
        options: Vec<ManaColor>,
        mode: ChoiceMode,
    },
    CommanderColorIdentity {
        amount: ValueAst,
        mode: ChoiceMode,
    },
    CouldProduce {
        filter: NounPhraseAst,
        any_type: bool,
    },
    Circled,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DurationAst {
    UntilEndOfTurn,
    UntilEndOfCombat,
    UntilYourNextTurn,
    WhileSourceOnBattlefield,
    Indefinite,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum VerbAst {
    Destroy {
        target: NounPhraseAst,
        cant_be_regenerated: bool,
    },
    Regenerate {
        target: NounPhraseAst,
    },
    ScalePt {
        target: NounPhraseAst,
        factor: i32,
        power: bool,
        toughness: bool,
        duration: DurationAst,
    },
    DoubleLife {
        player: SubjectAst,
    },
    DoubleCounters {
        target: NounPhraseAst,
        counter: Option<mtg_ir::obj_ref::CounterKind>,
    },
    DoubleMana {
        player: SubjectAst,
    },
    Fight {
        first: NounPhraseAst,
        second: NounPhraseAst,
    },
    ExchangeControl {
        first: NounPhraseAst,
        second: NounPhraseAst,
    },
    ExchangeLifeTotals {
        first: SubjectAst,
        second: SubjectAst,
    },
    ExchangeZones {
        player: SubjectAst,
        first: mtg_ir::zone::ZoneKind,
        second: mtg_ir::zone::ZoneKind,
    },
    ExchangeLifeWithToughness {
        player: SubjectAst,
        target: NounPhraseAst,
    },
    Exile {
        target: NounPhraseAst,
        until: Option<mtg_ir::effect::ExileUntil>,
    },
    ExcessDamageToController,
    BecomeAura,
    EndEffectFor {
        cost: Vec<CostAst>,
    },
    DealDamage {
        source: SubjectAst,
        amount: ValueAst,
        target: NounPhraseAst,
    },
    DealDamageDivided {
        source: SubjectAst,
        amount: ValueAst,
        target: NounPhraseAst,
    },
    Draw {
        player: SubjectAst,
        count: ValueAst,
    },
    PlayCardIfAble {
        player: SubjectAst,
        from: mtg_ir::effect::CardToPlay,
    },
    DrawRevealDiscardUnlessLand {
        player: SubjectAst,
    },
    SetLife {
        player: SubjectAst,
        value: ValueAst,
    },
    GainLife {
        player: SubjectAst,
        amount: ValueAst,
    },
    PutTopIntoHand {
        player: SubjectAst,
        count: ValueAst,
    },
    Mill {
        player: SubjectAst,
        count: ValueAst,
    },
    Discard {
        player: SubjectAst,
        count: ValueAst,
    },
    ReturnFromGraveyard {
        target: NounPhraseAst,
        from: ZoneKind,
        to: ZoneKind,
        attach_to: Option<NounPhraseAst>,
        combat: Option<CombatEntryAst>,
        transformed: bool,
        any_graveyard: bool,
    },
    LoseLife {
        player: SubjectAst,
        amount: ValueAst,
    },
    GameResult {
        player: SubjectAst,
        result: mtg_ir::effect::GameResultKind,
    },
    CreateNamedToken {
        name: String,
        player: SubjectAst,
    },
    TakeFromOutsideGame {
        player: SubjectAst,
        card: NounPhraseAst,
    },
    CreateEmblem {
        player: SubjectAst,
        abilities: Vec<AbilityAst>,
    },
    GivePlayerCounters {
        player: SubjectAst,
        counter: mtg_ir::obj_ref::CounterKind,
        count: ValueAst,
    },
    CreateToken {
        supertypes: Vec<mtg_ir::card_type::SuperType>,
        attach_to: Option<NounPhraseAst>,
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
    RemoveCounters {
        target: NounPhraseAst,
        counter: CounterKind,
        count: ValueAst,
    },
    MoveAllCounters {
        to: NounPhraseAst,
    },
    PutSticker {
        class: mtg_ir::sticker::StickerClass,
        target: NounPhraseAst,
    },
    MoveCounters {
        from: NounPhraseAst,
        to: NounPhraseAst,
        counter: CounterKind,
        count: ValueAst,
    },
    CounterSpell {
        target: NounPhraseAst,
    },
    Retarget {
        target: NounPhraseAst,
        must_change: bool,
        limit: mtg_ir::effect::RetargetLimit,
    },
    AddMana {
        player: SubjectAst,
        production: ManaProductionAst,
    },
    SpendManaOnlyOnSpells {
        spells: NounPhraseAst,
        forbid: bool,
    },
    PumpAndKeywords {
        target: NounPhraseAst,
        power_mod: i32,
        toughness_mod: i32,
        keywords: Vec<KeywordId>,
        duration: DurationAst,
    },
    ChangeText {
        target: NounPhraseAst,
        kind: mtg_ir::effect::TextWordKind,
        to: Option<String>,
    },
    ExchangeText {
        target: NounPhraseAst,
    },
    SetName {
        target: NounPhraseAst,
        name: String,
        until_end_of_turn: bool,
    },
    NextSpellGains {
        spells: NounPhraseAst,
        gains: Vec<KeywordAbilityAst>,
    },
    CopySpellTimes {
        target: NounPhraseAst,
        count: ValueAst,
        choose_new_targets: bool,
    },
    NextSpellCostReduction {
        reduction: mtg_ir::mana::ManaCost,
    },
    PumpByX {
        target: NounPhraseAst,
        power: i32,
        power_is_x: bool,
        toughness: i32,
        toughness_is_x: bool,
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
    ChooseColor,
    ChooseSector,
    LimitBlocksToSectors,
    NoteAmount {
        value: ValueAst,
    },
    PreventFromChosenSource {
        source_filter: Option<mtg_ir::Filter>,
        target: mtg_ir::trigger::DamageTargetFilter,
        amount: Option<ValueAst>,
    },
    PayAnyNumberOfTimes {
        cost: Vec<CostAst>,
    },
    Conditional {
        condition: ConditionAst,
        sentence: Box<SentenceAst>,
        instead: bool,
    },
    CreateReplacement {
        replacement: ReplacementEffectAst,
        duration: DurationAst,
    },
    CreateTokenCopy {
        combat: Option<CombatEntryAst>,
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
    CopyForEachCouldTarget {
        target: NounPhraseAst,
        candidates: NounPhraseAst,
    },
    CopyWithTarget {
        target: NounPhraseAst,
        new_target: NounPhraseAst,
    },
    NoteCardName {
        target: NounPhraseAst,
    },
    CastNotedCopy {
        without_paying: bool,
    },
    CastCopy {
        target: NounPhraseAst,
        without_paying: bool,
        transformed: bool,
    },
    Attach {
        target: NounPhraseAst,
    },
    Unattach,
    Venture,
    VentureInto {
        subtype: String,
    },
    EnterCombat {
        target: NounPhraseAst,
        entry: CombatEntryAst,
    },
    ReselectAttack {
        target: NounPhraseAst,
    },
    BecomeCopy {
        becomers: Option<NounPhraseAst>,
        target: NounPhraseAst,
        duration: DurationAst,
    },
    Transform {
        target: NounPhraseAst,
    },
    UnlockDoor {
        target: NounPhraseAst,
    },
    LockDoor {
        target: NounPhraseAst,
    },
    Manifest {
        kind: mtg_ir::effect::ManifestKind,
        count: ValueAst,
    },
    TurnFaceDown {
        target: NounPhraseAst,
    },
    TurnFaceUp {
        target: NounPhraseAst,
    },
    RevealFaceDown {
        target: NounPhraseAst,
        if_type: Option<mtg_ir::card_type::CardType>,
        optional: bool,
    },
    PutExiledToGraveyard {
        owner: mtg_ir::trigger::PlayerFilter,
    },
    Flip {
        target: NounPhraseAst,
    },
    Flicker {
        target: NounPhraseAst,
        under_your_control: bool,
    },
    ReturnToHand {
        target: NounPhraseAst,
    },
    PutOnTopOfLibrary {
        target: NounPhraseAst,
    },
    OpenAttraction,
    RestartGame {
        leave_in_exile: Option<mtg_ir::Filter>,
        then_battlefield: bool,
    },
    BecomeDayNight {
        night: bool,
        from_other: bool,
    },
    BecomeMonarch {
        player: SubjectAst,
    },
    TakeInitiative {
        player: SubjectAst,
    },
    ControlPlayer {
        player: SubjectAst,
    },
    EndTurnOrPhase {
        combat_only: bool,
    },
    SetPrepared {
        target: NounPhraseAst,
        prepared: bool,
    },
    CounterAllSpells {
        except_source: bool,
    },
    SwitchPt {
        target: NounPhraseAst,
    },
    BecomeTypes {
        target: NounPhraseAst,
        modifications: Vec<ContinuousModificationAst>,
    },
    Restrict {
        target: NounPhraseAst,
        modifications: Vec<ContinuousModificationAst>,
        duration: DurationAst,
    },
    UnlessPays {
        cost: Vec<CostAst>,
        sentence: Box<SentenceAst>,
        if_paid: bool,
    },
    BecomesArtifactCreatureUntilEndOfTurn,
    GainControl {
        target: NounPhraseAst,
        duration: DurationAst,
    },
    TurnStructure {
        change: mtg_ir::effect::TurnChange,
    },
    DiscardHand {
        player: SubjectAst,
    },
    ExileFaceDown {
        target: NounPhraseAst,
    },
    ReturnExiledWith {
        to: mtg_ir::zone::ZoneKind,
    },
    MayCastExiled,
    PlayExiled,
    GainSuspend,
    BecomePlotted,
    MayPlay {
        window: mtg_ir::PlayWindow,
    },
    BecomeForetold {
        ability: Option<KeywordAbilityAst>,
    },
    GrantToCards {
        cards: NounPhraseAst,
        abilities: Vec<AbilityAst>,
    },
    PutInLibrary {
        target: NounPhraseAst,
        position: mtg_ir::effect::LibraryPosition,
    },
    PreventAllDamageFrom {
        target: NounPhraseAst,
        duration: DurationAst,
    },
    ExileTopOfLibrary {
        count: ValueAst,
        player: SubjectAst,
        face_down: bool,
        look: bool,
    },
    PutTopOntoBattlefield {
        player: SubjectAst,
    },
    Scry {
        count: ValueAst,
        player: SubjectAst,
    },
    Surveil {
        count: ValueAst,
        player: SubjectAst,
    },
    Fateseal {
        count: ValueAst,
        player: SubjectAst,
    },
    Shuffle {
        player: SubjectAst,
        optional: bool,
    },
    ShuffleIntoLibrary {
        cards: Option<NounPhraseAst>,
        player: SubjectAst,
    },
    RevealCards {
        count: ValueAst,
        player: SubjectAst,
        zone: mtg_ir::RevealZone,
    },
    RevealUntil {
        player: SubjectAst,
        filter: mtg_ir::Filter,
        count: ValueAst,
        found_to: mtg_ir::LibraryCardDest,
        rest_to: mtg_ir::LibraryRestDest,
        put_all_revealed: bool,
    },
    SearchLibrary {
        searcher: SubjectAst,
        library_owner: SubjectAst,
        filter: Option<mtg_ir::Filter>,
        count: ValueAst,
        up_to: bool,
        reveal: bool,
        dest: mtg_ir::LibraryCardDest,
        tapped: bool,
        shuffle: bool,
        shuffle_before_put: bool,
        also_graveyard: bool,
        may: bool,
        undefined_quality: bool,
        outside_game: bool,
    },
    LookAtTop {
        player: SubjectAst,
        count: ValueAst,
        pick_count: ValueAst,
        up_to: bool,
        filter: Option<mtg_ir::Filter>,
        reveal: bool,
        reveal_all: bool,
        chosen_to: mtg_ir::LibraryCardDest,
        rest_to: mtg_ir::LibraryRestDest,
        tapped: bool,
        plus_counters: u32,
        hexproof_until_next_turn: bool,
        shuffle: bool,
    },
    DrawAndReveal {
        count: ValueAst,
        player: SubjectAst,
        may_cast_one_free: bool,
    },
    Clash {
        with: SubjectAst,
    },
    Vote {
        options: Vec<String>,
    },
    Explore {
        target: NounPhraseAst,
    },
    Connive {
        target: NounPhraseAst,
        count: ValueAst,
    },
    Incubate {
        count: ValueAst,
        player: SubjectAst,
    },
    HealDamage {
        target: NounPhraseAst,
    },
    Recruit {
        player: SubjectAst,
    },
    RingTempts {
        player: SubjectAst,
    },
    BecomeBlocked {
        target: NounPhraseAst,
    },
    PhaseOut {
        target: NounPhraseAst,
        until: Option<mtg_ir::effect::ExileUntil>,
    },
    Suspect {
        target: NounPhraseAst,
    },
    EndSuspected {
        target: NounPhraseAst,
    },
    BecomeSaddled {
        target: NounPhraseAst,
    },
    Harness {
        target: NounPhraseAst,
    },
    VillainousChoice {
        player: SubjectAst,
        option_a: String,
        option_b: String,
        effects_a: Vec<VerbAst>,
        effects_b: Vec<VerbAst>,
    },
    Endure {
        target: NounPhraseAst,
        count: ValueAst,
    },
    TimeTravel {
        player: SubjectAst,
    },
    Discover {
        player: SubjectAst,
        value: ValueAst,
    },
    Blight {
        player: SubjectAst,
        count: ValueAst,
    },
    Airbend {
        target: NounPhraseAst,
    },
    Earthbend {
        count: ValueAst,
    },
    EmpowerJace {
        player: SubjectAst,
        count: ValueAst,
    },
    Assimilate {
        target: NounPhraseAst,
        graveyard: Option<GraveyardOwnerAst>,
    },
    Learn,
    ClaimPrize,
    Detain {
        target: NounPhraseAst,
    },
    Monstrosity {
        count: ValueAst,
    },
    Proliferate,
    Populate,
    Bolster {
        count: ValueAst,
    },
    Support {
        count: u32,
    },
    Adapt {
        count: ValueAst,
    },
    Amass {
        subtype: String,
        count: ValueAst,
    },
    Goad {
        target: NounPhraseAst,
    },
    EachPlayerLosesLifeUnless {
        life: ValueAst,
        discard: bool,
        sacrifice_filter: Option<mtg_ir::Filter>,
    },
    MayCastResult {
        without_paying: bool,
    },
    FlipCoin {
        player: SubjectAst,
        check_face_only: bool,
        on_win: Vec<SentenceAst>,
        on_lose: Vec<SentenceAst>,
        on_heads: Vec<SentenceAst>,
        on_tails: Vec<SentenceAst>,
    },
    RollDie {
        player: SubjectAst,
        dice: Vec<u32>,
        modifier: i32,
        ignore_lowest: bool,
        on_doubles: Vec<SentenceAst>,
        store_on_source: bool,
    },
    RerollStoredDice {
        any_number: bool,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ForEachAst {
    Trailing(NounPhraseAst),
    SpellsCastThisTurn,
    CreaturesAttackedThisTurn,
    VotesFor(String),
    Value(ValueAst),
    Leading(SubjectAst),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SentenceAst {
    pub verbs: Vec<VerbAst>,
    pub for_each: Option<ForEachAst>,
    pub where_x: Option<ValueAst>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GraveyardOwnerAst {
    Any,
    You,
    Opponent,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CostAst {
    PromiseGift(mtg_ir::Gift),
    Tap,
    Untap,
    ExertSelf,
    Mana(ManaCost),
    GenericMana(ValueAst),
    SacrificeSelf,
    SacrificeGranter,
    ExileSelfFromGraveyard,
    DiscardSelf,
    RevealSelfFromHand,
    Mill(u32),
    Sacrifice {
        count: i64,
        what: NounPhraseAst,
    },
    PayLife(ValueAst),
    Loyalty(i64),
    Crew(u32),
    Saddle(u32),
    Waterbend(ManaCost),
    CollectEvidence(u32),
    Craft {
        materials: Option<NounPhraseAst>,
        min: u32,
        max: Option<u32>,
    },
    Forage,
    ExileOthersFromGraveyard(u32),
    Blight(u32),
    Optional {
        cost: Box<CostAst>,
        or_pay: Option<ManaCost>,
    },
    Discard(ValueAst),
    HandCard {
        what: NounPhraseAst,
        action: mtg_ir::cost::HandCardAction,
    },
    TapUntapped {
        count: i64,
        what: NounPhraseAst,
    },
    ReturnToHand {
        count: i64,
        what: NounPhraseAst,
    },
    Morph(Vec<CostAst>),
    Megamorph(Vec<CostAst>),
    Disguise(Vec<CostAst>),
    Mutate(ManaCost),
    Alternative(ManaCost),
    PayPlayerCounters(CounterKind, ValueAst),
    RemoveCounters(CounterKind, ValueAst),
    ManaCostOf(Box<NounPhraseAst>),
    MayExileFromGraveyard {
        cards: Box<NounPhraseAst>,
        max: Option<u32>,
    },
    Behold {
        quality: Box<NounPhraseAst>,
        or_pay: Option<ManaCost>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeywordAbilityAst {
    pub kind: KeywordId,
    pub quality: Option<KeywordQualityAst>,
    pub value: Option<ValueAst>,
    pub cost: Vec<CostAst>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum KeywordQualityAst {
    Objects(NounPhraseAst),
    Known(mtg_ir::KeywordQuality),
}

impl KeywordAbilityAst {
    pub fn plain(kind: KeywordId) -> Self {
        Self {
            kind,
            quality: None,
            value: None,
            cost: Vec::new(),
        }
    }

    pub fn with_quality(kind: KeywordId, quality: KeywordQualityAst) -> Self {
        Self {
            kind,
            quality: Some(quality),
            value: None,
            cost: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AbilityAst {
    SpellEffect(Vec<SentenceAst>),
    Activated {
        costs: Vec<CostAst>,
        effects: Vec<SentenceAst>,
        is_mana_ability: bool,
        restrictions: Vec<mtg_ir::ability::ActivationRestriction>,
        keyword: Option<KeywordId>,
    },
    ActivatedKeyword {
        kind: KeywordId,
        value: Option<ValueAst>,
        cost: Vec<CostAst>,
    },
    Triggered(TriggeredAbilityAst),
    Static(StaticAbilityAst),
    Enchant(NounPhraseAst),
    Keyword(KeywordAbilityAst),
    Multiple(Vec<AbilityAst>),
    CastOnlyAtCombatTiming(mtg_ir::ability::CombatTiming),
    CastOnlyAfterUpkeep {
        opponents_turn: bool,
    },
    OpeningHand(OpeningHandAst),
    ColorIndicator(Vec<mtg_ir::mana::Color>),
    SpecialAction(SpecialActionAst),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SpecialActionAst {
    DiscardSelf,
    IgnorePreviousStatic {
        cost: Vec<CostAst>,
        any_player: bool,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OpeningHandAst {
    MulliganExileAndDraw,
    BeginOnBattlefield,
    Reveal { effects: Vec<SentenceAst> },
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
    SkipPart {
        everyone: bool,
        part: mtg_ir::effect::TurnPart,
        optional: bool,
        then: Vec<SentenceAst>,
    },
    PreventDamageFromSources {
        filter: mtg_ir::Filter,
    },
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
    BecomesDay,
    AsEntersExileFromGraveyard {
        cards: NounPhraseAst,
    },
    AsEntersChoosePermanent {
        filter: NounPhraseAst,
    },
    AsTurnedFaceUp {
        counter: CounterKind,
        count: ValueAst,
    },
    AsTurnedFaceUpAttach {
        filter: Option<NounPhraseAst>,
        optional: bool,
    },
    AsTransformsGetEmblem {
        abilities: Vec<AbilityAst>,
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
        delayed: Option<Box<TriggeredAbilityAst>>,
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
    EntersUnderYourControl {
        filter: Option<NounPhraseAst>,
    },
    TokenCreation {
        player: SubjectAst,
        multiplier: u32,
        card_type: Option<mtg_ir::card_type::CardType>,
    },
    Mill {
        player: SubjectAst,
        multiplier: u32,
    },
    LifeGain {
        player: SubjectAst,
        modification: LifeGainModificationAst,
    },
    Counters {
        player: SubjectAst,
        modification: mtg_ir::replacement::CounterModification,
    },
    CantHappen {
        player: SubjectAst,
        event: mtg_ir::replacement::ProhibitedEvent,
    },
    PayLifeExileTop {
        player: SubjectAst,
    },
    RadiationGain,
    CoinFlip {
        player: SubjectAst,
        result: Option<mtg_ir::CoinSide>,
        win: bool,
    },
    DieRoll {
        player: SubjectAst,
        modifier: mtg_ir::DieRollModifier,
        optional: bool,
        cost: Vec<CostAst>,
    },
    ManaProduction {
        player: SubjectAst,
        filter: NounPhraseAst,
        multiplier: u32,
    },
    SearchLibraryTop {
        player: mtg_ir::trigger::PlayerFilter,
        count: u32,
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
    PreventAllThenGainLife,
    RedirectToSource,
    PreventNext(ValueAst),
    Reduce(ValueAst),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LifeGainModificationAst {
    Add(ValueAst),
    Double,
    DrawThatMany,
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
    CantHaveKeyword(KeywordId),
    PlayerKeyword(KeywordId),
    PlayerKeywordWith(KeywordAbilityAst),
    MayBlockCreaturesWith(KeywordId),
    AsThoughWithout {
        keyword: KeywordAbilityAst,
        for_you: bool,
    },
    ProtectionKeep(mtg_ir::keyword::ProtectionKeep),
    CantBeCountered,
    CantBeCopied,
    CastableFromGraveyard,
    CastableFromGraveyardFor(mtg_ir::KeywordId),
    CantGainLife(mtg_ir::continuous::PlayerScope),
    CantLoseLife(mtg_ir::continuous::PlayerScope),
    CantDraw(mtg_ir::continuous::PlayerScope),
    CantDrawMoreThanOne(mtg_ir::continuous::PlayerScope),
    SpendManaAsAnyColor,
    RevealFirstDraw,
    PutLandAsYouCascade,
    CantHaveCounters(Option<mtg_ir::obj_ref::CounterKind>),
    DoubleCountersYouPut(Option<mtg_ir::obj_ref::CounterKind>),
    AddAbility(Box<AbilityAst>),
    LoseAllAbilities,
    HasStickerAbilities,
    AddType(CardType),
    RemoveType(CardType),
    SetType(CardType),
    AddSubtype(String),
    SetSubtype(String),
    AddColor(Color),
    SetColors(Vec<Color>),
    ChooseColorBeforeGame,
    ChangeController(usize),
    CantAttack,
    CantAttackAlone,
    CantAttackPlayer(SubjectAst),
    CantBlock,
    CantCrew,
    CrewsAs(mtg_ir::continuous::CrewPower),
    CantBeBlocked,
    CantBeRegenerated,
    CantTransform,
    CantBeBeamedUp,
    StaticRegenerate,
    CantPhaseIn,
    DoesntUntap,
    AdditionalLandPlays(u32),
    ExtraVillainousChoice(u32),
    SurveilBonus(u32),
    ExtraVotes {
        count: u32,
        optional: bool,
    },
    MayExertAsItAttacks,
    AttackTax {
        generic: u32,
        walkers: bool,
    },
    BlockTax {
        generic: u32,
    },
    BlocksEachCombatIfAble,
    BlocksSourceIfAble,
    RevealTopOfLibrary,
    LookAtTopOfLibrary,
    PlotOnLibraryTop,
    DiscardToLibraryTop,
    MayPlotFromLibraryTop,
    MayCastFromLibraryTop,
    AttacksEachCombatIfAble,
    CostReduction(ManaCost),
    CostIncrease(ManaCost),
    CostReductionGeneric(ValueAst),
    ModifyPtPer {
        power: i32,
        toughness: i32,
        per: ValueAst,
    },
    AllCreatureTypes,
    FullTextOfTopGraveyardCreature,
    CopyChosenObject,
    SpellsCastGain(Vec<KeywordAbilityAst>),
    CastFromGraveyard {
        gains: Vec<TriggeredAbilityAst>,
    },
    AllCreatureNames,
    CantBeBlockedByMoreThanOne,
    CantCastSpells(mtg_ir::continuous::CastScope),
    CastAsThoughFlash,
    CastOnlyDuring(mtg_ir::continuous::CastTiming),
    CastFromFaceDownExile,
    DelayedWhenCastFromFaceDownExile(Box<TriggeredAbilityAst>),
    ActivateAgain {
        keyword: mtg_ir::KeywordId,
        more: Option<u32>,
    },
    KeywordCostChange {
        keyword: mtg_ir::KeywordId,
        generic: u32,
        increase: bool,
        payer: mtg_ir::trigger::PlayerFilter,
    },
    CardsHave {
        zone: Option<mtg_ir::zone::ZoneKind>,
        of_each_player: bool,
        abilities: Vec<AbilityAst>,
    },
    CantActivateAbilities {
        except_mana: bool,
        any_zone: bool,
        keyword: Option<mtg_ir::KeywordId>,
    },
    TriggersAdditionalTime {
        cause: TriggerCauseAst,
    },
    ActivationCostChange {
        generic: u32,
        increase: bool,
        floor_one: bool,
        except_mana: bool,
        keyword: Option<KeywordId>,
    },
    LoyaltyCostChange {
        delta: i64,
    },
    CantEnterBattlefield,
    SpendManaAsAnyType,
    CounterLimit {
        counter: mtg_ir::obj_ref::CounterKind,
        max: u32,
    },
    IfCopyHasType {
        card_type: CardType,
        modifications: Vec<ContinuousModificationAst>,
    },
    EntersWithCounters {
        counter: mtg_ir::obj_ref::CounterKind,
        count: ValueAst,
    },
    LinkedTrigger {
        ability: Box<TriggeredAbilityAst>,
    },
    KeywordsAmong {
        kinds: Vec<KeywordId>,
        card_type: Option<CardType>,
        place: mtg_ir::continuous::KeywordPlace,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TriggeredEffectsAst {
    Mandatory(Vec<SentenceAst>),
    Optional(SentenceAst),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TriggeredAbilityAst {
    pub trigger: TriggerAst,
    pub effects: TriggeredEffectsAst,
    pub intervening_if: Option<ConditionAst>,
    pub limit: Option<mtg_ir::trigger::TriggerLimit>,
}

impl TriggeredAbilityAst {
    pub fn mandatory(
        trigger: TriggerAst,
        effects: Vec<SentenceAst>,
        intervening_if: Option<ConditionAst>,
        limit: Option<mtg_ir::trigger::TriggerLimit>,
    ) -> Self {
        Self {
            trigger,
            effects: TriggeredEffectsAst::Mandatory(effects),
            intervening_if,
            limit,
        }
    }

    pub fn optional(
        trigger: TriggerAst,
        effect: SentenceAst,
        intervening_if: Option<ConditionAst>,
        limit: Option<mtg_ir::trigger::TriggerLimit>,
    ) -> Self {
        Self {
            trigger,
            effects: TriggeredEffectsAst::Optional(effect),
            intervening_if,
            limit,
        }
    }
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
    LifeTotal {
        cmp: Cmp,
        value: ValueAst,
    },
    HasCounter {
        object: HeadNounAst,
        counter: CounterKind,
    },
    Not(Box<ConditionAst>),
    TargetsMatch(NounPhraseAst),
    WasKicked {
        with: Option<Vec<CostAst>>,
        times: u32,
    },
    WasCastFor(KeywordId),
    WonClash,
    WonVote {
        choice: String,
        or_tied: bool,
    },
    Monstrous,
    ItIsRenowned,
    Paired,
    Attached,
    AdditionalCostPaid(Option<mtg_ir::KeywordAction>),
    AttackedThisTurn,
    HadToAttack,
    AllTriggerConditionsThisTurn,
    AbilityResolvedThisTurn(u32),
    ChoseWord(String),
    PaidAsEntered,
    SourceInZone(ZoneKind),
    SourceNotInZones(Vec<ZoneKind>),
    All(Vec<ConditionAst>),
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
    KeywordActivated {
        player: mtg_ir::PlayerFilter,
        keyword: KeywordId,
        of: Option<NounPhraseAst>,
    },
    KeywordDone {
        keyword: KeywordId,
        filter: NounPhraseAst,
        other: Option<NounPhraseAst>,
    },
    Attacks {
        filter: NounPhraseAst,
        alone: bool,
    },
    AttacksWith {
        filter: NounPhraseAst,
        others: NounPhraseAst,
        stronger: bool,
        count: u32,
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
        excess_only: bool,
    },
    DamagePrevented {
        target: mtg_ir::trigger::DamageTargetFilter,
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
        filter: Option<NounPhraseAst>,
    },
    BecomesTapped {
        filter: NounPhraseAst,
    },
    BecomesUntapped {
        filter: NounPhraseAst,
    },
    PhasesOut {
        filter: NounPhraseAst,
    },
    PhasesIn {
        filter: NounPhraseAst,
    },
    CounterAdded {
        filter: NounPhraseAst,
        counter: Option<CounterKind>,
        nth: Option<u32>,
    },
    CounterRemoved {
        last: bool,
        filter: NounPhraseAst,
        counter: Option<CounterKind>,
        in_exile: bool,
    },
    Championed {
        filter: NounPhraseAst,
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
        into: Option<NounPhraseAst>,
    },
    TurnedFaceUp {
        filter: NounPhraseAst,
    },
    UnlocksDoor {
        fully: bool,
    },
    Mutates {
        filter: NounPhraseAst,
    },
    ClassLevelUp {
        level: Option<u32>,
    },
    Attached {
        attachment: NounPhraseAst,
        target: Option<NounPhraseAst>,
    },
    Unattached {
        attachment: NounPhraseAst,
    },
    ControlLost {
        filter: NounPhraseAst,
    },
    SagaChapter {
        saga: NounPhraseAst,
        chapter: Option<u32>,
    },
    BattleDefeated {
        filter: NounPhraseAst,
    },
    DayNightChanges,
    Foretells {
        player: mtg_ir::trigger::PlayerFilter,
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
    Mentors {
        filter: NounPhraseAst,
    },
    Connive {
        filter: NounPhraseAst,
    },
    KeywordAction {
        action: mtg_ir::KeywordAction,
        player: mtg_ir::trigger::PlayerFilter,
    },
    BecomesMonstrous {
        filter: NounPhraseAst,
    },
    Exert {
        filter: NounPhraseAst,
        as_it_attacks: bool,
    },
    Cycle {
        player: mtg_ir::trigger::PlayerFilter,
        filter: NounPhraseAst,
    },
    Crew {
        vehicle: NounPhraseAst,
    },
    Crews {
        creature: NounPhraseAst,
        saddles: bool,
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
    TappedForMana {
        filter: NounPhraseAst,
        player: mtg_ir::trigger::PlayerFilter,
    },
    CardRevealed {
        filter: NounPhraseAst,
    },
    AnyOf(Vec<EventPatternAst>),
    SpellResolved,
    CommitsCrime {
        player: mtg_ir::trigger::PlayerFilter,
    },
    Expends {
        player: mtg_ir::trigger::PlayerFilter,
        amount: u32,
    },
    FacesDilemma {
        player: mtg_ir::trigger::PlayerFilter,
    },
    RollsToVisit {
        player: mtg_ir::trigger::PlayerFilter,
        numbers: mtg_ir::trigger::VisitNumbers,
    },
    FlipsCoin {
        player: mtg_ir::trigger::PlayerFilter,
    },
    WinsCoinFlip {
        player: mtg_ir::trigger::PlayerFilter,
    },
    LosesCoinFlip {
        player: mtg_ir::trigger::PlayerFilter,
    },
    RollsDie {
        player: mtg_ir::trigger::PlayerFilter,
        result: Option<u32>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TriggerCauseAst {
    Any,
    Enters(NounPhraseAst),
    Dies(NounPhraseAst),
}
