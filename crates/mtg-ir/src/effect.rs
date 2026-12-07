use crate::card_type::CardType;
use crate::continuous::{ContinuousModification, EffectDuration};
use crate::filter::Filter;
use crate::keyword::KeywordId;
use crate::mana::Color;
use crate::mana_production::ManaProduction;
use crate::obj_ref::{CounterKind, PlayerRef, Value};
use crate::replacement::ReplacementEffect;
use crate::target::TargetSpec;
use crate::trigger::TriggeredAbility;
use serde::{Deserialize, Serialize};

/// The kind of word a text-changing effect replaces (rule 612.2).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum TextWordKind {
    /// A color word such as "red".
    Color,
    /// A basic land type word such as "Forest".
    BasicLandType,
    /// A creature type word such as "Elf", which also changes the name of a token that is
    /// named for its creature types (rule 612.2a).
    CreatureType,
}

/// The event that ends an "exile until" effect (rule 610.3).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum ExileUntil {
    /// "until ~ leaves the battlefield".
    SourceLeaves,
}

/// The set of objects affected by an effect (rule 611.2c).
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum Affected {
    /// Chosen targets.
    Target(TargetSpec),
    /// All objects matching filter with no targeting (locked in on resolution).
    Filtered(Filter),
    /// One object an earlier part of the ability named ("that creature", "it").
    Ref(crate::obj_ref::ObjRef),
    /// Players, for an effect that hits permanents and players alike, such as damage to
    /// "each opponent" or to "you".
    Players(PlayerRef),
}

impl Affected {
    /// The target this names, if any: a chosen target, or a chosen player.
    pub fn target_spec(&self) -> Option<&TargetSpec> {
        match self {
            Self::Target(spec) => Some(spec),
            Self::Players(PlayerRef::Target(spec)) => Some(spec),
            _ => None,
        }
    }

    pub fn target_spec_mut(&mut self) -> Option<&mut TargetSpec> {
        match self {
            Self::Target(spec) => Some(spec),
            Self::Players(PlayerRef::Target(spec)) => Some(spec),
            _ => None,
        }
    }
}

/// An atomic effect performed by a spell or ability (rules 608, 609).
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum Effect {
    DealDamage {
        target: Affected,
        amount: Value,
    },
    Draw {
        count: Value,
        player: PlayerRef,
    },
    /// "Draw a card and reveal it. If it isn't a land card, discard it." The additional action
    /// is done only to a card that was drawn: a draw that a replacement effect changed gives
    /// no card to reveal or discard (rule 614.11b).
    DrawRevealDiscardUnlessLand {
        player: PlayerRef,
    },
    GainLife {
        amount: Value,
        player: PlayerRef,
    },
    /// The player puts the top cards of their library into their graveyard (rule 701.17).
    Mill {
        count: Value,
        player: PlayerRef,
    },
    /// The player chooses cards from their hand and discards them (rule 701.9).
    Discard {
        count: Value,
        player: PlayerRef,
    },
    /// Returns a targeted card from a graveyard to the battlefield or its owner's hand.
    ReturnCard {
        target: TargetSpec,
        to: crate::zone::ZoneKind,
    },
    LoseLife {
        amount: Value,
        player: PlayerRef,
    },
    Destroy {
        target: Affected,
    },
    Exile {
        target: Affected,
        /// "Exile ... until <event>": the object comes back when the event happens (610.3).
        #[serde(default)]
        until: Option<ExileUntil>,
    },
    CreateToken {
        count: Value,
        power: i32,
        toughness: i32,
        colors: Vec<Color>,
        subtypes: Vec<String>,
        /// Card types of the token. Empty means a plain creature token.
        #[serde(default)]
        card_types: Vec<CardType>,
        /// Keywords the token has.
        #[serde(default)]
        keywords: Vec<KeywordId>,
        /// Abilities the token has, such as "crew 2" or a quoted ability (rule 111.3).
        #[serde(default)]
        abilities: Vec<crate::ability::Ability>,
        player: PlayerRef,
    },
    PutCounters {
        target: Affected,
        counter: CounterKind,
        count: Value,
    },
    CounterSpell {
        target: TargetSpec,
    },
    /// Counters every spell on the stack ("counter all other spells"). `except_source` leaves
    /// the spell this effect is part of.
    CounterAllSpells {
        except_source: bool,
    },
    /// Counters the spell or ability this ability targets unless its controller pays the cost.
    /// It is what ward does (rule 702.21a).
    CounterUnlessPays {
        cost: Vec<crate::cost::Cost>,
    },
    /// The controller may pay the cost; the effect happens unless they do ("exile ~ unless you
    /// pay 2 life", rule 118.12).
    UnlessPays {
        cost: Vec<crate::cost::Cost>,
        effect: Box<Effect>,
    },
    /// The controller sacrifices permanents (rule 701.21). `Filtered(SelfRef)` sacrifices the
    /// source, such as "sacrifice this token".
    Sacrifice {
        target: Affected,
    },
    Tap {
        target: Affected,
    },
    Untap {
        target: Affected,
    },
    ContinuousMod {
        affected: Affected,
        power_mod: i32,
        toughness_mod: i32,
        keywords: Vec<KeywordId>,
    },
    /// A continuous effect generated by a resolving spell or ability (rule 611.2).
    Continuous {
        affected: Affected,
        modifications: Vec<ContinuousModification>,
        duration: EffectDuration,
    },
    AddMana {
        player: PlayerRef,
        mana: ManaProduction,
    },
    CreateDelayedTrigger {
        ability: Box<TriggeredAbility>,
        one_shot: bool,
        until_end_of_turn: bool,
    },
    GrantTrigger {
        target: Affected,
        ability: Box<TriggeredAbility>,
        until_end_of_turn: bool,
    },
    ReflexiveTrigger {
        ability: Box<TriggeredAbility>,
    },
    /// "You may pay <cost> any number of times." The controller decides how many times, and
    /// a reflexive triggered ability that follows triggers once, however often the cost was
    /// paid (rule 603.12a). "That many" in it counts the payments.
    PayAnyNumberOfTimes {
        cost: Vec<crate::cost::Cost>,
    },
    /// Executes `effects` only if `condition` holds when this effect resolves (rules 603.1b, 603.7h).
    Conditional {
        condition: crate::trigger::Condition,
        effects: Vec<Effect>,
    },
    /// Executes `effects` if `condition` holds when this effect resolves, `otherwise` if not.
    /// The effects of a self-replacement effect: "If <condition>, <effect> instead"
    /// replaces the effect before it (rule 614.15).
    IfElse {
        condition: crate::trigger::Condition,
        effects: Vec<Effect>,
        otherwise: Vec<Effect>,
    },
    CreateReplacement {
        replacement: Box<ReplacementEffect>,
        duration: EffectDuration,
    },
    CreateTokenCopy {
        target: TargetSpec,
        count: Value,
        #[serde(default)]
        exceptions: Vec<ContinuousModification>,
        player: PlayerRef,
    },
    /// Copies a spell on the stack: a chosen one, or the one that set the ability off ("copy that
    /// spell").
    CopySpell {
        target: Affected,
        choose_new_targets: bool,
    },
    CopyAbility {
        target: Affected,
        choose_new_targets: bool,
    },
    Attach {
        target: TargetSpec,
    },
    Unattach,
    Transform {
        target: Affected,
    },
    Flip {
        target: Affected,
    },
    /// Modal effect with branches (rule 700.2).
    Modal(crate::mode::Modes),
    /// Attaches an entering permanent from `object` onto `target` if legal, leaving it
    /// unattached otherwise (rules 301.5e, 303.4h).
    AttachEntering {
        object: crate::obj_ref::ObjRef,
        target: TargetSpec,
    },
    /// The controller ventures into the dungeon (rule 701.49).
    Venture,
    /// The player discards every card in their hand (rule 400.12: the action applies to all
    /// cards of the zone).
    DiscardHand {
        player: PlayerRef,
    },
    /// Exiles the affected permanents face down (rule 406.3).
    ExileFaceDown {
        target: Affected,
    },
    /// Returns each card exiled with the source of this ability to its owner's hand or onto
    /// the battlefield (the linked ability of rule 406.6).
    ReturnExiledWith {
        to: crate::zone::ZoneKind,
    },
    /// The controller may cast the exiled card for as long as it remains in exile (rules
    /// 400.7h and 406.3a). `object` names the cards an earlier step exiled.
    MayCastExiled {
        object: crate::obj_ref::ObjRef,
    },
    /// Puts the targeted card from a graveyard into its owner's library at a position (rules
    /// 401.7 and 400.12).
    PutInLibrary {
        target: TargetSpec,
        position: LibraryPosition,
    },
    /// Adds or skips turns, phases and steps (rules 500.7-500.11).
    TurnStructure {
        change: TurnChange,
    },
    /// Prevents all damage that would be dealt this turn by the targeted spell or permanent
    /// (rule 400.7c).
    PreventAllDamageFrom {
        target: TargetSpec,
        duration: EffectDuration,
    },
    /// Puts permanents that an earlier step put onto the battlefield, or that a target names,
    /// into combat as attacking or blocking creatures (rules 506.3, 508.4).
    EnterCombat {
        object: Affected,
        entry: CombatEntry,
    },
    /// The controller reselects what the attacking creatures it names attack (rule 508.7).
    ReselectAttack {
        target: Affected,
    },
    /// Damage the caster divides among the targets as the spell is cast; each target gets at
    /// least 1 (rule 601.2d). The target spec holds the exact number of targets.
    DealDamageDivided {
        target: TargetSpec,
        amount: Value,
    },
    /// Exiles the top `count` cards of `player`'s library (rule 608.2g).
    ExileTopOfLibrary {
        count: Value,
        player: PlayerRef,
    },
    /// Offers to cast a card put in exile by `step` during resolution (rule 608.2g).
    MayCastResult {
        step: usize,
        without_paying: bool,
    },
    /// "Choose a color." The rest of the ability refers to the choice as "the chosen color".
    /// The ability is linked to itself (rule 607.1c).
    ChooseColor,
    /// "Note the number of ...": the source remembers the amount for its other abilities
    /// (rule 607.2e).
    NoteAmount {
        value: Value,
    },
    /// "The next spell you cast this turn costs {N} less to cast." It does not begin at
    /// once: it applies to the next spell the controller puts on the stack (rule 611.2f).
    NextSpellCostReduction {
        reduction: crate::mana::ManaCost,
    },
    /// "Change the text of <object> by replacing all instances of one <kind> word with
    /// another." Its controller names the word to replace, then the new word, as the effect
    /// happens; `from` and `to` are filled in by those answers (rule 612.2).
    ChangeText {
        target: Affected,
        kind: TextWordKind,
        #[serde(default)]
        from: Option<String>,
        #[serde(default)]
        to: Option<String>,
    },
    /// "Exchange the text boxes of two target creatures" (rule 612.5): each of the two objects
    /// has the rules text of the other from now on.
    ExchangeText {
        target: Affected,
    },
    /// "<Objects> get +X/+X until end of turn". The amounts are worked out once, as the effect
    /// happens (rule 611.2d).
    PumpByValue {
        affected: Affected,
        power: Value,
        toughness: Value,
    },
    /// "Prevent the next N damage that a source of your choice would deal to you this turn" and
    /// "The next time a red source of your choice would deal damage to you this turn, prevent
    /// that damage". The source is chosen as the effect is created (rule 609.7a) and must have
    /// the properties of `source_filter` when it deals damage (rule 609.7b). Without an
    /// `amount` the shield prevents all of the next damage and is then used up.
    PreventDamageFromChosenSource {
        source_filter: Option<Filter>,
        target: crate::trigger::DamageTargetFilter,
        amount: Option<Value>,
    },
    /// "Return all <cards> from your graveyard to the battlefield / your hand": every matching
    /// card moves at the same time (rules 614.12b and 614.13a).
    ReturnAllFromGraveyard {
        filter: Filter,
        to: crate::zone::ZoneKind,
    },
    /// "Put the top card of your library onto the battlefield."
    PutTopOntoBattlefield {
        player: PlayerRef,
    },
}

/// How a permanent joins combat without being declared (rules 506.3 and 508.4).
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum CombatEntry {
    /// An attacking creature, tapped when `tapped` is set. `defender` says what it attacks.
    Attacking {
        tapped: bool,
        defender: DefenderSpec,
    },
    /// A blocking creature that blocks the chosen attacking creature.
    Blocking { attacker: TargetSpec },
}

/// What a creature that is put onto the battlefield attacking attacks (rule 508.4).
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum DefenderSpec {
    /// Its controller chooses a defending player, planeswalker or battle.
    Choose,
    /// The effect names the player it attacks.
    Player(PlayerRef),
}

/// A step or phase of a turn that an effect adds or skips (rules 500.7-500.11).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum TurnPart {
    Upkeep,
    Draw,
    PrecombatMain,
    Combat,
    PostcombatMain,
    EndStep,
}

/// A change to the turn structure made by an effect, for its controller (rules 500.7-500.11).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum TurnChange {
    /// An extra turn directly after the current one (rule 500.7).
    ExtraTurn,
    /// The controller's next turn is skipped (rule 500.11).
    SkipNextTurn,
    /// The controller's next such step or phase is skipped (rule 500.11).
    SkipNext(TurnPart),
    /// An additional combat phase directly after the current phase, and an additional main
    /// phase after it when `with_main` is set (rule 500.8).
    AdditionalCombat { with_main: bool },
    /// An additional step directly after the current step (rule 500.9).
    AdditionalStep(TurnPart),
    /// An additional step directly after the current phase, in a phase created for it, with the
    /// other steps of that phase skipped (rule 500.10).
    AdditionalStepAfterPhase(TurnPart),
}

/// Where a card goes in a library.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum LibraryPosition {
    /// "Nth from the top": 1 is the top card. A library with fewer than N cards takes the
    /// card on the bottom (rule 401.7).
    FromTop(u32),
    Bottom,
}

impl Effect {
    pub fn target_spec(&self) -> Option<&TargetSpec> {
        match self {
            Self::CounterSpell { target }
            | Self::CreateTokenCopy { target, .. }
            | Self::ReturnCard { target, .. }
            | Self::PutInLibrary { target, .. }
            | Self::PreventAllDamageFrom { target, .. }
            | Self::Attach { target }
            | Self::DealDamageDivided { target, .. }
            | Self::AttachEntering { target, .. }
            | Self::EnterCombat {
                entry: CombatEntry::Blocking { attacker: target },
                ..
            } => Some(target),
            Self::EnterCombat { object, .. } => object.target_spec(),
            Self::CopySpell { target, .. }
            | Self::CopyAbility { target, .. }
            | Self::DealDamage { target, .. }
            | Self::PutCounters { target, .. }
            | Self::Destroy { target }
            | Self::Exile { target, .. }
            | Self::ExileFaceDown { target }
            | Self::Sacrifice { target }
            | Self::Tap { target }
            | Self::Untap { target }
            | Self::Transform { target }
            | Self::Flip { target }
            | Self::ContinuousMod {
                affected: target, ..
            }
            | Self::PumpByValue {
                affected: target, ..
            }
            | Self::ChangeText { target, .. }
            | Self::ExchangeText { target }
            | Self::Continuous {
                affected: target, ..
            }
            | Self::ReselectAttack { target }
            | Self::GrantTrigger { target, .. } => target.target_spec(),
            // The effect that is replaced names the target; the replacement refers to it.
            Self::IfElse { otherwise, .. } => otherwise.iter().find_map(Effect::target_spec),
            Self::Draw { player, .. }
            | Self::GainLife { player, .. }
            | Self::Mill { player, .. }
            | Self::Discard { player, .. }
            | Self::DiscardHand { player }
            | Self::LoseLife { player, .. } => match player {
                PlayerRef::Target(spec) => Some(spec),
                _ => None,
            },
            _ => None,
        }
    }

    pub fn target_spec_mut(&mut self) -> Option<&mut TargetSpec> {
        match self {
            Self::CounterSpell { target }
            | Self::CreateTokenCopy { target, .. }
            | Self::ReturnCard { target, .. }
            | Self::PutInLibrary { target, .. }
            | Self::PreventAllDamageFrom { target, .. }
            | Self::Attach { target }
            | Self::DealDamageDivided { target, .. }
            | Self::AttachEntering { target, .. }
            | Self::EnterCombat {
                entry: CombatEntry::Blocking { attacker: target },
                ..
            } => Some(target),
            Self::EnterCombat { object, .. } => object.target_spec_mut(),
            Self::CopySpell { target, .. }
            | Self::CopyAbility { target, .. }
            | Self::DealDamage { target, .. }
            | Self::PutCounters { target, .. }
            | Self::Destroy { target }
            | Self::Exile { target, .. }
            | Self::ExileFaceDown { target }
            | Self::Sacrifice { target }
            | Self::Tap { target }
            | Self::Untap { target }
            | Self::Transform { target }
            | Self::Flip { target }
            | Self::ContinuousMod {
                affected: target, ..
            }
            | Self::PumpByValue {
                affected: target, ..
            }
            | Self::ChangeText { target, .. }
            | Self::ExchangeText { target }
            | Self::Continuous {
                affected: target, ..
            }
            | Self::ReselectAttack { target }
            | Self::GrantTrigger { target, .. } => target.target_spec_mut(),
            Self::IfElse { otherwise, .. } => {
                otherwise.iter_mut().find_map(Effect::target_spec_mut)
            }
            Self::Draw { player, .. }
            | Self::GainLife { player, .. }
            | Self::Mill { player, .. }
            | Self::Discard { player, .. }
            | Self::DiscardHand { player }
            | Self::LoseLife { player, .. } => match player {
                PlayerRef::Target(spec) => Some(spec),
                _ => None,
            },
            _ => None,
        }
    }

    pub fn references_x(&self) -> bool {
        match self {
            Self::DealDamage { amount, .. }
            | Self::DealDamageDivided { amount, .. }
            | Self::Draw { count: amount, .. }
            | Self::GainLife { amount, .. }
            | Self::LoseLife { amount, .. }
            | Self::Mill { count: amount, .. }
            | Self::Discard { count: amount, .. }
            | Self::CreateToken { count: amount, .. }
            | Self::PutCounters { count: amount, .. }
            | Self::ExileTopOfLibrary { count: amount, .. }
            | Self::CreateTokenCopy { count: amount, .. } => amount.references_x(),
            Self::Modal(modes) => modes
                .modes
                .iter()
                .any(|m| m.effects.iter().any(|e| e.references_x())),
            _ => false,
        }
    }
}
