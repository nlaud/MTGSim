//! Abstract Syntax Tree representations for Magic rules text grammar.

use mtg_ir::card_type::{CardType, SuperType};
use mtg_ir::filter::SubtypeBatchKind;
use mtg_ir::keyword::KeywordId;
use mtg_ir::mana::{Color, ManaColor, ManaCost};
use mtg_ir::mana_production::ChoiceMode;
use mtg_ir::obj_ref::{Cmp, CounterKind, ObjProperty};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DeterminerAst {
    Target,
    UpToTarget(i64),
    NTarget(i64),
    Each,
    All,
    A,
    Another,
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
    CardType(CardType),
    SuperType(SuperType),
    Subtype(String),
    Batch(SubtypeBatchKind),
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
    Card,
    Player,
    Opponent,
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
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NounPhraseAst {
    pub determiner: Option<DeterminerAst>,
    pub adjectives: Vec<AdjectiveAst>,
    pub head: HeadNounAst,
    pub qualifiers: Vec<QualifierAst>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SubjectAst {
    You,
    TargetPlayer(Box<NounPhraseAst>),
    TargetOpponent,
    EachPlayer,
    EachOpponent,
    ItsController,
    SelfToken,
    NounPhrase(Box<NounPhraseAst>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ValueAst {
    Fixed(i64),
    Variable(char),
    Property {
        of: Box<NounPhraseAst>,
        prop: ObjProperty,
    },
    Count(Box<NounPhraseAst>),
    Sum(Box<ValueAst>, Box<ValueAst>),
    Product(Box<ValueAst>, Box<ValueAst>),
    Difference(Box<ValueAst>, Box<ValueAst>),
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
        name: Option<String>,
        player: SubjectAst,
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
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ForEachAst {
    Trailing(NounPhraseAst),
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
}
