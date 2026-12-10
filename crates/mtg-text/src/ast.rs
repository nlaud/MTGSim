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
    Stickered,
    Untapped,
    Token,
    Nontoken,
    Attacking,
    Blocking,
    Enchanted,
    Equipped,
    Activated,
    Triggered,
    /// "modified" (rule 700.9).
    Modified,
    /// "historic" (rule 700.6).
    Historic,
    FaceDown,
    /// "worthy" (rule 700.16).
    Worthy,
    /// "commander" (rule 903.3d).
    Commander,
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
    /// "defending player", as the one who takes damage.
    DefendingPlayer,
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
    Commander,
    GranterToken,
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
    /// "of an opponent's choice": an opponent picks the target (rules 601.7 and 602.3).
    OfAnOpponentsChoice,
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
    /// "of the chosen color": the color the source chose as it entered (rule 607.2d).
    OfTheChosenColor,
    /// "with the chosen name": the card name the source chose (rules 201.4, 607.2d).
    WithTheChosenName,
    /// "of the chosen type": the creature type or card type the source chose (rules 205.3e,
    /// 607.2d).
    OfTheChosenType,
    /// "created with this <noun>" (rule 607.2c)
    CreatedWithSource,
    /// "that was activated this turn" (rule 700.10).
    ActivatedThisTurn,
    /// "that has an Adventure" (rule 716.2a).
    HasAdventure,
    HasOmen,
    HasPrepareSpell,
    /// "that targets <noun phrase>" or "that targets only <noun phrase>" (rule 115.9).
    Targets {
        only: bool,
        what: Box<NounPhraseAst>,
    },
    /// "with a single target", "with two targets" (rule 115.9a).
    TargetCount(u32),
    /// "with the same name as this creature" (rule 201.2a).
    SameName,
    /// "with a different name than this creature" (rule 201.2c).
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

    /// A card: any object that is not a token.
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
    /// "defending player" (rule 508.5).
    DefendingPlayer,
    SelfToken,
    GranterToken,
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
    /// "the excess damage dealt this way" (rule 120.4a)
    ExcessDamage,
    /// "the greatest number of cards an opponent has drawn this turn" (opponents), or "the
    /// number of cards you have drawn this turn".
    CardsDrawnThisTurn {
        opponents: bool,
    },
    /// "the number of creatures you attacked with this turn" (rule 608.2i)
    CreaturesAttackedThisTurn,
    /// "the life paid as it entered" (rule 607.2g)
    ChosenAmount,
    /// "the exiled card's mana value" or "the power of the exiled card" (rule 607.3)
    LinkedExiled(ObjProperty),
    /// A number about the controller: devotion, party size, crimes and the like (rule 700).
    PlayerStat(mtg_ir::PlayerStat),
    /// The result of the most recent die roll in this resolution (rule 706.4).
    DieResult,
    /// The sum of stored die results on the source permanent (rule 706.8).
    StoredDieSum,
    /// A characteristic of the controller's commander across all zones (rule 903.3e).
    CommanderProperty(ObjProperty),
    /// The number of colors in the controller's commander's color identity (rule 903.4).
    CommanderColorIdentityCount,
    /// "the number of different color pairs among <noun phrase>"
    ColorPairs(Box<NounPhraseAst>),
    /// "where X is a number you choose" (rule 107.3f)
    ChosenX,
    /// "cards in hand" in "you have three or fewer cards in hand".
    CardsInHand,
    /// "the number of unique vowels on that sticker" and similar (rules 123.6d, 123.6e, 123.8a).
    StickerStat(mtg_ir::sticker::StickerStat),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ManaProductionAst {
    Fixed(ManaCost),
    /// "one mana of the chosen color" (rule 607.2d).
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
    /// "one mana of either of the circled colors" (rule 207.5).
    Circled,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DurationAst {
    UntilEndOfTurn,
    UntilEndOfCombat,
    /// "until your next turn" (rule 611.2b).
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
    Exile {
        target: NounPhraseAst,
        until: Option<mtg_ir::effect::ExileUntil>,
    },
    /// A sentence that sends excess damage to the controller of the damaged creature (rule 120.4a)
    ExcessDamageToController,
    /// "This creature loses this ability and becomes an Aura enchantment with enchant
    /// creature." (rule 116.2c)
    BecomeAura,
    /// "You may pay <cost> to end this effect." (rule 116.2c)
    EndEffectFor {
        cost: Vec<CostAst>,
    },
    DealDamage {
        source: SubjectAst,
        amount: ValueAst,
        target: NounPhraseAst,
    },
    /// "deals N damage divided as you choose among two target creatures" (rule 601.2d).
    DealDamageDivided {
        source: SubjectAst,
        amount: ValueAst,
        target: NounPhraseAst,
    },
    Draw {
        player: SubjectAst,
        count: ValueAst,
    },
    DrawRevealDiscardUnlessLand {
        player: SubjectAst,
    },
    /// "Your life total becomes 7" (rule 119.5).
    SetLife {
        player: SubjectAst,
        value: ValueAst,
    },
    GainLife {
        player: SubjectAst,
        amount: ValueAst,
    },
    /// "put the top N cards of your library into your hand" (rule 121.5)
    PutTopIntoHand {
        player: SubjectAst,
        count: ValueAst,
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
    /// "return <card noun phrase> from your graveyard (or exile) to the battlefield / your hand"
    ReturnFromGraveyard {
        target: NounPhraseAst,
        from: ZoneKind,
        to: ZoneKind,
        attach_to: Option<NounPhraseAst>,
        combat: Option<CombatEntryAst>,
        transformed: bool,
        /// "from a graveyard" instead of "from your graveyard".
        any_graveyard: bool,
    },
    LoseLife {
        player: SubjectAst,
        amount: ValueAst,
    },
    /// "win the game", "lose the game", "the game is a draw" (rule 104).
    GameResult {
        player: SubjectAst,
        result: mtg_ir::effect::GameResultKind,
    },
    /// "create Name": a token known only by its name (rule 111.11).
    CreateNamedToken {
        name: String,
        player: SubjectAst,
    },
    /// "reveal a <card> you own from outside the game and put it into your hand" (rule 108.3b).
    TakeFromOutsideGame {
        player: SubjectAst,
        card: NounPhraseAst,
    },
    /// `get an emblem with "<ability>"` (rule 114.1).
    CreateEmblem {
        player: SubjectAst,
        abilities: Vec<AbilityAst>,
    },
    /// "get a poison counter", "get {E}{E}" (rule 122.1).
    GivePlayerCounters {
        player: SubjectAst,
        counter: mtg_ir::obj_ref::CounterKind,
        count: ValueAst,
    },
    CreateToken {
        /// "legendary" in "create Name, a legendary ... token" (rule 111.9).
        supertypes: Vec<mtg_ir::card_type::SuperType>,
        /// "attached to target creature": the target of an Aura token.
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
    /// "change the target of target spell", "choose new targets for target spell" (rule 115.7).
    Retarget {
        target: NounPhraseAst,
        must_change: bool,
        limit: mtg_ir::effect::RetargetLimit,
    },
    AddMana {
        player: SubjectAst,
        production: ManaProductionAst,
    },
    /// "Spend this mana only to cast Bear spells": limits the mana the sentence before added
    /// (rule 106.6).
    SpendManaOnlyOnSpells {
        spells: NounPhraseAst,
        /// "This mana can't be spent to cast ..." instead of "Spend this mana only to cast ...".
        forbid: bool,
    },
    PumpAndKeywords {
        target: NounPhraseAst,
        power_mod: i32,
        toughness_mod: i32,
        keywords: Vec<KeywordId>,
        duration: DurationAst,
    },
    /// "Change the text of <np> by replacing all instances of one <kind> with another."
    ChangeText {
        target: NounPhraseAst,
        kind: mtg_ir::effect::TextWordKind,
        to: Option<String>,
    },
    /// "Exchange the text boxes of <np>." (rule 612.5)
    ExchangeText {
        target: NounPhraseAst,
    },
    /// "<np> becomes named <Name> [until end of turn]" (rule 612.8).
    SetName {
        target: NounPhraseAst,
        name: String,
        until_end_of_turn: bool,
    },
    /// "The next spell you cast this turn costs {N} less to cast."
    NextSpellCostReduction {
        reduction: mtg_ir::mana::ManaCost,
    },
    /// "<np> gets +X/+X until end of turn".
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
    /// "choose a color" (rule 607.1c)
    ChooseColor,
    /// "note <value>" (rule 607.2e)
    NoteAmount {
        value: ValueAst,
    },
    /// A prevention shield for damage from a source its controller chooses (rule 609.7)
    PreventFromChosenSource {
        source_filter: Option<mtg_ir::Filter>,
        target: mtg_ir::trigger::DamageTargetFilter,
        amount: Option<ValueAst>,
    },
    /// "you may pay <cost> any number of times"
    PayAnyNumberOfTimes {
        cost: Vec<CostAst>,
    },
    /// "[then] if <condition>, <sentence>"
    Conditional {
        condition: ConditionAst,
        sentence: Box<SentenceAst>,
        /// "... instead": the sentence replaces the one before it, a self-replacement effect of
        /// the same spell or ability (rule 614.15).
        instead: bool,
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
    /// "copy that spell for each other creature that spell could target" (rule 707.10d).
    CopyForEachCouldTarget {
        target: NounPhraseAst,
        candidates: NounPhraseAst,
    },
    /// "copy that spell. The copy targets target creature" (rule 707.10e).
    CopyWithTarget {
        target: NounPhraseAst,
        new_target: NounPhraseAst,
    },
    /// "you may cast a copy of target instant card in your graveyard" (rules 707.12, 707.14).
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
    /// "venture into the dungeon" (rule 701.49).
    Venture,
    /// "venture into Undercity" (rule 701.49d).
    VentureInto {
        subtype: String,
    },
    /// "<noun phrase> becomes an attacking creature" (rule 508.4).
    EnterCombat {
        target: NounPhraseAst,
        entry: CombatEntryAst,
    },
    /// "reselect which player or permanent <noun phrase> is attacking" (rule 508.7).
    ReselectAttack {
        target: NounPhraseAst,
    },
    /// "~ becomes a copy of target creature until end of turn" (rule 707.4).
    BecomeCopy {
        becomers: Option<NounPhraseAst>,
        target: NounPhraseAst,
        duration: DurationAst,
    },
    Transform {
        target: NounPhraseAst,
    },
    /// "unlock a locked door of target Room you control" (rule 709.5f).
    UnlockDoor {
        target: NounPhraseAst,
    },
    /// "lock an unlocked door of target Room you control" (rule 709.5g).
    LockDoor {
        target: NounPhraseAst,
    },
    /// "manifest the top card of your library", "manifest dread" or "cloak the top card of
    /// your library".
    Manifest {
        kind: mtg_ir::effect::ManifestKind,
    },
    /// "turn target creature face down" (rule 708.2a).
    TurnFaceDown {
        target: NounPhraseAst,
    },
    /// "turn target face-down creature face up" (rule 708.8).
    TurnFaceUp {
        target: NounPhraseAst,
    },
    /// "reveal <target>. If it's a <type> card, [you may] turn it face up." (rule 708.12).
    RevealFaceDown {
        target: NounPhraseAst,
        if_type: Option<mtg_ir::card_type::CardType>,
        optional: bool,
    },
    /// "put a card <owner> own[s] from exile into that player's/your graveyard" (rule 406.4).
    PutExiledToGraveyard {
        owner: mtg_ir::trigger::PlayerFilter,
    },
    Flip {
        target: NounPhraseAst,
    },
    /// "exile target creature you control, then return it to the battlefield under its owner's
    /// control".
    Flicker {
        target: NounPhraseAst,
        under_your_control: bool,
    },
    /// "return <permanent> to its owner's hand".
    ReturnToHand {
        target: NounPhraseAst,
    },
    /// "put <permanent> on top of its owner's library".
    PutOnTopOfLibrary {
        target: NounPhraseAst,
    },
    /// "open an Attraction" (rule 701.51).
    OpenAttraction,
    /// "restart the game, leaving in exile all creature cards, then put those cards onto the
    /// battlefield under your control" (rule 728).
    RestartGame {
        leave_in_exile: Option<mtg_ir::Filter>,
        then_battlefield: bool,
    },
    /// "it becomes day", "day becomes night" (rules 732.1 and 732.1a).
    BecomeDayNight {
        night: bool,
        from_other: bool,
    },
    /// "you become the monarch" (rule 726.1).
    BecomeMonarch {
        player: SubjectAst,
    },
    /// "you take the initiative" (rule 727.2).
    TakeInitiative {
        player: SubjectAst,
    },
    /// "you control target player during that player's next turn" (rule 724.1).
    ControlPlayer {
        player: SubjectAst,
    },
    /// "end the turn" or "end the combat phase" (rule 725).
    EndTurnOrPhase {
        combat_only: bool,
    },
    /// "target creature becomes prepared" or "becomes unprepared" (rule 723.3).
    SetPrepared {
        target: NounPhraseAst,
        prepared: bool,
    },
    /// "counter all other spells" (`except_source`) or "counter all spells"
    CounterAllSpells {
        except_source: bool,
    },
    /// "switch target creature's power and toughness until end of turn"
    SwitchPt {
        target: NounPhraseAst,
    },
    /// "It's a Zombie in addition to its other types": a lasting characteristic from a
    /// resolving spell or ability (rule 611.2e).
    BecomeTypes {
        target: NounPhraseAst,
        modifications: Vec<ContinuousModificationAst>,
    },
    /// "creatures can't be blocked this turn": rules restrictions for the turn.
    Restrict {
        target: NounPhraseAst,
        modifications: Vec<ContinuousModificationAst>,
        duration: DurationAst,
    },
    /// "<effect> unless you pay <cost>"
    UnlessPays {
        cost: Vec<CostAst>,
        verb: Box<VerbAst>,
        /// "You may pay <cost>. If you do, <effect>."
        if_paid: bool,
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
    /// "exile the top [N] card[s] of <player's> library" (rule 608.2g)
    ExileTopOfLibrary {
        count: ValueAst,
        player: SubjectAst,
        /// "face down" after "library" (rule 406.3).
        face_down: bool,
        /// "and look at it" after "face down".
        look: bool,
    },
    /// "put the top card of your library onto the battlefield"
    PutTopOntoBattlefield {
        player: SubjectAst,
    },
    /// "you may cast it / that card [without paying its mana cost]" (rule 608.2g)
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
    /// "for each other spell cast this turn"
    SpellsCastThisTurn,
    /// "for each creature you attacked with this turn"
    CreaturesAttackedThisTurn,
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
    SacrificeGranter,
    ExileSelfFromGraveyard,
    Sacrifice(NounPhraseAst),
    PayLife(ValueAst),
    Loyalty(i64),
    Crew(u32),
    Discard(ValueAst),
    Kicker(ManaCost),
    Flashback(ManaCost),
    Morph(ManaCost),
    Megamorph(ManaCost),
    Disguise(ManaCost),
    Mutate(ManaCost),
    Alternative(ManaCost),
    PayPlayerCounters(CounterKind, ValueAst),
    ManaCostOf(Box<NounPhraseAst>),
    /// "you may exile a <card> from your graveyard", or any number of them.
    MayExileFromGraveyard {
        cards: Box<NounPhraseAst>,
        max: Option<u32>,
    },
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
    /// Opening-hand action (rules 103.5b, 103.6).
    OpeningHand(OpeningHandAst),
    /// A color indicator (rules 107.13, 202.2e).
    ColorIndicator(Vec<mtg_ir::mana::Color>),
    /// A special action (rules 116.2d, 116.2e).
    SpecialAction(SpecialActionAst),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SpecialActionAst {
    /// A card that its owner may discard at instant speed (rule 116.2e).
    DiscardSelf,
    /// A payment that lets a player ignore the static ability before it (rule 116.2d).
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
    /// A static "skip" of a step or phase, mandatory or offered before it begins (rules 614.1b
    /// and 614.10).
    SkipPart {
        everyone: bool,
        part: mtg_ir::effect::TurnPart,
        optional: bool,
        then: Vec<SentenceAst>,
    },
    /// "Prevent all damage that <sources> would deal to you." The sources are described by an
    /// object filter and may be anywhere, not only on the battlefield (rule 609.7c).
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
    /// "As ~ enters, exile any number of <cards> from your graveyard" (rule 614.13a)
    AsEntersExileFromGraveyard {
        cards: NounPhraseAst,
    },
    /// "As ~ enters, choose a <permanent>" (rule 707.2c)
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
    EntersAsCopy {
        filter: Option<NounPhraseAst>,
        exceptions: Vec<ContinuousModificationAst>,
    },
    ZoneChange {
        filter: Option<NounPhraseAst>,
        from: Option<ZoneKind>,
        to: ZoneKind,
        replacement_to: ZoneKind,
        /// "At the beginning of the next end step, ..." that follows the replacement.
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
    /// "If <np> would enter under an opponent's control, it enters under your control instead."
    EntersUnderYourControl {
        filter: Option<NounPhraseAst>,
    },
    TokenCreation {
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
    /// A replacement of paying life by exiling as many cards from the top of the library, when
    /// the library has that many (rule 614.13b).
    PayLifeExileTop {
        player: SubjectAst,
    },
    /// "You gain life rather than lose life from radiation" (rule 729.1a).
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
    /// "If you tap a permanent for mana, it produces twice as much mana instead."
    ManaProduction {
        player: SubjectAst,
        filter: NounPhraseAst,
        multiplier: u32,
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
    /// "Prevent N of that damage" from a static ability (rule 615.10).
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
    CantBeCountered,
    CantBeCopied,
    CastableFromGraveyard,
    CantGainLife(mtg_ir::continuous::PlayerScope),
    CantLoseLife(mtg_ir::continuous::PlayerScope),
    CantDraw(mtg_ir::continuous::PlayerScope),
    CantDrawMoreThanOne(mtg_ir::continuous::PlayerScope),
    SpendManaAsAnyColor,
    RevealFirstDraw,
    CantHaveCounters(Option<mtg_ir::obj_ref::CounterKind>),
    DoubleCountersYouPut(Option<mtg_ir::obj_ref::CounterKind>),
    AddAbility(Box<AbilityAst>),
    LoseAllAbilities,
    HasStickerAbilities,
    AddType(CardType),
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
    /// "has the full text of the creature card on top of your graveyard" (rule 612.6)
    FullTextOfTopGraveyardCreature,
    /// "is a copy of the chosen creature" (rule 707.2c)
    CopyChosenObject,
    /// "<spells> you cast have <keyword>" (rule 610.5)
    SpellsCastGainKeyword(mtg_ir::KeywordId),
    /// "You may cast <spells> from your graveyard. If you do, it gains <ability>." (rule 611.3d)
    CastFromGraveyard {
        gains: Vec<TriggeredAbilityAst>,
    },
    /// "has all names of nonlegendary creature cards in addition to its name" (rule 612.7)
    AllCreatureNames,
    CantBeBlockedByMoreThanOne,
    /// "<players> can't cast <spells>"
    CantCastSpells(mtg_ir::continuous::CastScope),
    /// "you may cast <spells> as though they had flash"
    CastAsThoughFlash,
    /// "Cast this spell only during <timing>"
    CastOnlyDuring(mtg_ir::continuous::CastTiming),
    /// "you may cast <spells> from among face-down cards you exiled"
    CastFromFaceDownExile,
    /// "If you do, at the beginning of the next end step, ..." after a cast permission.
    DelayedWhenCastFromFaceDownExile(Box<TriggeredAbilityAst>),
    /// "activated abilities of <permanents> can't be activated"
    CantActivateAbilities {
        except_mana: bool,
        /// "of sources", in any zone, not only "of permanents".
        any_zone: bool,
    },
    /// "if a triggered ability of <permanents> triggers, that ability triggers an additional time"
    TriggersAdditionalTime {
        cause: TriggerCauseAst,
    },
    /// "activated abilities of <permanents> cost {N} less/more to activate"
    ActivationCostChange {
        generic: u32,
        increase: bool,
        floor_one: bool,
        except_mana: bool,
    },
    /// "loyalty abilities of <permanents> cost an additional [+N]/[-N] to activate"
    LoyaltyCostChange {
        delta: i64,
    },
    /// "<permanents> can't enter the battlefield"
    CantEnterBattlefield,
    /// "you may spend mana as though it were mana of any type to cast <spells>"
    SpendManaAsAnyType,
    CounterLimit {
        counter: mtg_ir::obj_ref::CounterKind,
        max: u32,
    },
    /// "except if it's a creature, it has haste" (rule 707.9f).
    IfCopyHasType {
        card_type: CardType,
        modifications: Vec<ContinuousModificationAst>,
    },
    /// "except it enters with two additional +1/+1 counters on it" (rule 707.9e).
    EntersWithCounters {
        counter: mtg_ir::obj_ref::CounterKind,
        count: ValueAst,
    },
    /// "When you do, ..." written after a copy replacement (rule 707.9g).
    LinkedTrigger {
        ability: Box<TriggeredAbilityAst>,
    },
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
    /// "all of those conditions occurred this turn" (rule 603.1b)
    AllTriggerConditionsThisTurn,
    /// "this is the Nth time this ability has resolved this turn" (rule 603.7h)
    AbilityResolvedThisTurn(u32),
    /// "you chose <word>" (rule 607.2f)
    ChoseWord(String),
    /// "you paid as it entered" (rule 607.2g)
    PaidAsEntered,
    /// "this card is in your graveyard".
    SourceInZone(ZoneKind),
    /// "this card is in any zone other than <zones>" (rule 113.6c).
    SourceNotInZones(Vec<ZoneKind>),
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
        nth: Option<u32>,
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
    /// "you unlock this door" or "you fully unlock this Room" (rules 709.5h, 709.5i).
    UnlocksDoor {
        fully: bool,
    },
    /// "this creature mutates" (rule 702.140d).
    Mutates {
        filter: NounPhraseAst,
    },
    /// "this Class becomes level N" (rule 717.2).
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
    /// "you tap a land for mana"
    TappedForMana {
        filter: NounPhraseAst,
        player: mtg_ir::trigger::PlayerFilter,
    },
    /// "you reveal an instant card this way"
    CardRevealed {
        filter: NounPhraseAst,
    },
    AnyOf(Vec<EventPatternAst>),
    /// "whenever a spell resolves" (rule 608.2p)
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
        lit: Vec<u32>,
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

/// What sets off a triggered ability that an effect makes trigger an additional time.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TriggerCauseAst {
    Any,
    Enters(NounPhraseAst),
    Dies(NounPhraseAst),
}
