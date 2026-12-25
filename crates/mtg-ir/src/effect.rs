use crate::ability::Ability;
use crate::card_type::CardType;
use crate::continuous::{ContinuousModification, EffectDuration};
use crate::filter::Filter;
use crate::keyword::KeywordId;
use crate::mana::Color;
use crate::mana_production::{ManaProduction, ManaRestriction};
use crate::obj_ref::{CounterKind, PlayerRef, Value};
use crate::replacement::ReplacementEffect;
use crate::target::TargetSpec;
use crate::trigger::TriggeredAbility;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum PlayWindow {
    ThisTurn,
    YourNextTurn,
    WhileExiled,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum TextWordKind {
    Color,
    BasicLandType,
    /// A creature type word such as "Elf", which also changes the name of a token that is
    /// named for its creature types (rule 612.2a).
    CreatureType,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum ExileUntil {
    SourceLeaves,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum Affected {
    Target(TargetSpec),
    /// All objects matching filter with no targeting (locked in on resolution).
    Filtered(Filter),
    Chosen(Filter),
    /// One object an earlier part of the ability named ("that creature", "it").
    Ref(crate::obj_ref::ObjRef),
    /// Players, for an effect that hits permanents and players alike, such as damage to
    /// "each opponent" or to "you".
    Players(PlayerRef),
}

impl Affected {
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
        /// A double-faced card enters the battlefield with its back face up (rule 712.11a).
        #[serde(default)]
        transformed: bool,
    },
    LoseLife {
        amount: Value,
        player: PlayerRef,
    },
    Destroy {
        target: Affected,
        #[serde(default)]
        cant_be_regenerated: bool,
    },
    Regenerate {
        target: Affected,
    },
    ScalePt {
        target: Affected,
        factor: i32,
        power: bool,
        toughness: bool,
        duration: EffectDuration,
    },
    DoubleLife {
        player: PlayerRef,
    },
    DoubleCounters {
        target: Affected,
        counter: Option<CounterKind>,
    },
    DoubleMana {
        player: PlayerRef,
    },
    Fight {
        first: Affected,
        second: Affected,
    },
    ExchangeControl {
        first: Affected,
        second: Affected,
    },
    ExchangeLifeTotals {
        first: PlayerRef,
        second: PlayerRef,
    },
    ExchangeZones {
        player: PlayerRef,
        first: crate::ZoneKind,
        second: crate::ZoneKind,
    },
    ExchangeLifeWithToughness {
        player: PlayerRef,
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
        #[serde(default)]
        keywords: Vec<KeywordId>,
        #[serde(default)]
        abilities: Vec<crate::ability::Ability>,
        player: PlayerRef,
        /// A name the effect gives the token, when it is not the subtypes (rule 111.3).
        #[serde(default)]
        name: Option<String>,
        #[serde(default)]
        supertypes: Vec<crate::card_type::SuperType>,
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
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        filter: Option<Filter>,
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
        effects: Vec<Effect>,
        /// The effect happens only if the controller pays ("You may pay 2 life. If you do,
        /// draw a card", rule 118.12).
        if_paid: bool,
        #[serde(default)]
        otherwise: Vec<Effect>,
    },
    /// The controller sacrifices permanents (rule 701.21). `Filtered(SelfRef)` sacrifices the
    /// source, such as "sacrifice this token".
    Sacrifice {
        target: Affected,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        by_its_controller: bool,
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
    /// "<replaced>. If <condition>, <replacement> instead": a self-replacement effect (rule 614.15).
    SelfReplacement {
        condition: crate::trigger::Condition,
        replacement: Vec<Effect>,
        replaced: Box<Effect>,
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
    CopySpellTimes {
        target: Affected,
        count: Value,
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
    Modal(crate::mode::Modes),
    /// Attaches an entering permanent from `object` onto `target` if legal, leaving it
    /// unattached otherwise (rules 301.5e, 303.4h).
    AttachEntering {
        object: crate::obj_ref::ObjRef,
        target: TargetSpec,
    },
    Venture,
    NextCardText,
    VentureInto {
        subtype: String,
    },
    DiscardHand {
        player: PlayerRef,
    },
    PlayCardIfAble {
        player: PlayerRef,
        from: CardToPlay,
    },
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
    GrantToCards {
        cards: Affected,
        abilities: Vec<crate::ability::Ability>,
    },
    CastForMadness {
        cost: Vec<crate::cost::Cost>,
    },
    CastForMiracle {
        cost: Vec<crate::cost::Cost>,
    },
    TurnStructure {
        change: TurnChange,
    },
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
    ReselectAttack {
        target: Affected,
    },
    /// Damage the caster divides among the targets as the spell is cast; each target gets at
    /// least 1 (rule 601.2d). The target spec holds the exact number of targets.
    DealDamageDivided {
        target: TargetSpec,
        amount: Value,
    },
    ExileTopOfLibrary {
        count: Value,
        player: PlayerRef,
        #[serde(default)]
        face_down: bool,
        /// The controller of the effect may look at the cards that are exiled face down.
        #[serde(default)]
        look: bool,
    },
    /// Offers to cast a card put in exile by `step` during resolution (rule 608.2g).
    MayCastResult {
        step: usize,
        without_paying: bool,
    },
    /// "Choose a color." The rest of the ability refers to the choice as "the chosen color".
    /// The ability is linked to itself (rule 607.1c).
    ChooseColor,
    ChooseSector,
    LimitBlocksToSectors,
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
    NextSpellGains {
        filter: Filter,
        gains: Vec<Ability>,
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
    PutTopOntoBattlefield {
        player: PlayerRef,
    },
    /// Reveal the top `count` cards of the controller's library. One player separates them into
    /// two piles and the other picks one: it goes to the controller's hand and the other pile
    /// goes to their graveyard (rule 700.3). `opponent_separates` says who separates.
    SeparateIntoPiles {
        count: u32,
        opponent_separates: bool,
    },
    /// Each player chooses a party from among the creatures they control, then sacrifices the
    /// rest (rule 700.8d).
    EachPlayerChoosesParty,
    FlipCoin {
        player: PlayerRef,
        /// True when the effect only checks heads or tails, with no winner or loser (rule 705.2).
        #[serde(default)]
        check_face_only: bool,
        #[serde(default)]
        on_win: Vec<Effect>,
        #[serde(default)]
        on_lose: Vec<Effect>,
        #[serde(default)]
        on_heads: Vec<Effect>,
        #[serde(default)]
        on_tails: Vec<Effect>,
    },
    RollDie {
        player: PlayerRef,
        /// Side count of each die rolled (e.g. `[20]` for 1d20, `[6, 6]` for 2d6).
        dice: Vec<u32>,
        #[serde(default)]
        modifier: i32,
        #[serde(default)]
        ignore_lowest: bool,
        #[serde(default)]
        results_table: Vec<DieResultRow>,
        /// Effects to run after rolling (using `Value::DieResult`).
        #[serde(default)]
        effects: Vec<Effect>,
        /// Effects to run if all kept dice rolled the same result (rule 706.5).
        #[serde(default)]
        on_doubles: Vec<Effect>,
        #[serde(default)]
        store_on_source: bool,
    },
    /// Rerolls all or chosen stored die results on the source permanent (rule 706.8b).
    RerollStoredDice {
        #[serde(default)]
        any_number: bool,
    },
    /// The source permanent becomes a copy of the target while it stays on the battlefield
    /// (rule 707.4).
    BecomeCopy {
        target: TargetSpec,
        #[serde(default)]
        duration: EffectDuration,
        /// The permanents that become the copy; the source permanent when absent.
        #[serde(default)]
        becomers: Option<Filter>,
    },
    /// Copies a spell or ability once for each other object matching `candidates` that every
    /// one of its targets could be, each copy targeting that object (rule 707.10d).
    CopyForEachCouldTarget {
        spell: Affected,
        candidates: crate::target::TargetFilter,
    },
    /// Copies a spell or ability, and the copy targets the chosen object instead. The copy is
    /// not created when that object is not a legal target for every target of the original
    /// (rule 707.10e).
    CopyWithTarget {
        spell: Affected,
        new_target: TargetSpec,
    },
    /// Copies each targeted card where it is, and the controller may cast each copy while this
    /// resolves, one choice a copy (rules 707.12 and 707.12a). The characteristics are the
    /// card's as it last existed (rule 707.14).
    CastCopy {
        cards: Affected,
        #[serde(default)]
        without_paying: bool,
        /// A double-faced card is cast transformed: the spell has its back face up (rule 712.8a).
        #[serde(default)]
        transformed: bool,
    },
    NoteCardName {
        card: Affected,
    },
    /// Creates a copy of the card whose name the source noted, made from what that card was in
    /// the graveyard, and the controller may cast it (rule 707.14).
    CastNotedCopy {
        #[serde(default)]
        without_paying: bool,
    },
    /// Creates a copy of a card defined by name, outside the game, and the controller may cast
    /// it (rule 707.13).
    CastCopyByName {
        name: String,
        #[serde(default)]
        without_paying: bool,
    },
    /// Casts an exiled card without copying it, optionally transformed and/or free (rule 310.12b).
    CastExiled {
        object: crate::obj_ref::ObjRef,
        #[serde(default)]
        transformed: bool,
        #[serde(default)]
        without_paying: bool,
    },
    /// Exile this permanent and the permanent named `partner` that its controller both owns and
    /// controls, then meld them into the combined card named `into` (rules 701.42 and 713.1a).
    Meld {
        partner: String,
        into: String,
    },
    /// Exile the target permanents, then return the cards to the battlefield under their
    /// owners' control (a flicker). A melded permanent comes back as its two cards (rule 713.8c).
    Flicker {
        target: Affected,
        /// The cards return under the control of the effect's controller, not their owners'.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        under_your_control: bool,
    },
    BecomeSolved,
    /// "You control target player during that player's next turn" (rule 724.1).
    ControlPlayer {
        player: PlayerRef,
    },
    /// It becomes day or night (rule 732.1). With `from_other` the effect is "day becomes
    /// night" or "night becomes day": it does something only when it is the other one now
    /// (rule 732.1a).
    BecomeDayNight {
        night: bool,
        #[serde(default)]
        from_other: bool,
    },
    /// Restart the game (rule 728.1). The cards matching `leave_in_exile` among those in exile
    /// stay there and are not in their owner's deck for the new game (rule 728.5); with
    /// `then_battlefield` they are put onto the battlefield under the controller's control as
    /// the first turn begins (rule 728.4).
    RestartGame {
        #[serde(default)]
        leave_in_exile: Option<crate::filter::Filter>,
        #[serde(default)]
        then_battlefield: bool,
    },
    BecomeMonarch {
        player: PlayerRef,
    },
    TakeInitiative {
        player: PlayerRef,
    },
    /// The check the rad counters make at the start of the precombat main phase of the player
    /// who has them: the player mills a card for each rad counter, and loses 1 life and removes
    /// a rad counter for each nonland card milled (rule 729.1).
    RadiationCheck {
        player: PlayerRef,
    },
    /// The player's speed increases by 1, up to 4; a player with no speed gets speed 1 (rules
    /// 702.179c and 702.179d).
    IncreaseSpeed {
        player: PlayerRef,
    },
    /// The turn ends (rule 725.1) or the combat phase ends (rule 725.2).
    EndTurnOrPhase {
        combat_only: bool,
    },
    SetPrepared {
        target: Affected,
        prepared: bool,
    },
    /// Put charge counters on this permanent equal to the power of the creature tapped for the
    /// station cost (rule 702.184a).
    StationCounters,
    /// Open an Attraction: the top card of the controller's Attraction deck is put onto the
    /// battlefield (rule 701.51).
    OpenAttraction,
    SetClassLevel {
        level: u32,
    },
    /// Unlocks a locked half of a Room: its controller chooses the half when both are locked
    /// (rule 709.5f).
    UnlockDoor {
        target: Affected,
    },
    LockDoor {
        target: Affected,
    },
    /// Manifests, manifests dread or cloaks the top of a library: the card is put onto the
    /// battlefield face down as a 2/2 creature (rules 701.40, 701.58, 701.62).
    Manifest {
        player: PlayerRef,
        kind: ManifestKind,
        count: Value,
    },
    TurnFaceDown {
        target: Affected,
    },
    TurnFaceUp {
        target: Affected,
    },
    /// Reveals a face-down permanent and, if its printed characteristics include `if_type` (ignoring
    /// continuous effects, rule 708.12), turns it face up (optionally if `optional`).
    RevealFaceDown {
        target: Affected,
        if_type: Option<crate::card_type::CardType>,
        optional: bool,
    },
    /// Puts a card owned by `owner` from exile into its owner's graveyard (rule 406.4).
    PutExiledToGraveyard {
        owner: crate::trigger::PlayerFilter,
    },
    ReturnToHand {
        target: Affected,
    },
    PutOnTopOfLibrary {
        target: Affected,
    },
    GameResult {
        player: PlayerRef,
        result: GameResultKind,
    },
    GivePlayerCounters {
        player: PlayerRef,
        counter: CounterKind,
        count: Value,
    },
    /// Each named player chooses `count` permanents matching `filter` they control and sacrifices
    /// them (rules 101.4b, 701.21).
    SacrificeChoice {
        player: PlayerRef,
        filter: Filter,
        count: Value,
    },
    AddRestrictedMana {
        player: PlayerRef,
        mana: ManaProduction,
        restriction: ManaRestriction,
    },
    /// Attaches the token that the step before created to a target (a Role token, rule 111.10j
    /// and the rules after it).
    AttachCreatedToken {
        target: TargetSpec,
    },
    AttachToCreatedToken,
    UnearthSource,
    ReturnCrafted,
    TokenOfSource(TokenOfSource),
    SacrificeEncored(u64),
    SacrificeAtTheEndStep {
        object: crate::obj_ref::ObjRef,
    },
    /// Returns the source card itself from the zone it is in ("return this card from your
    /// graveyard to your hand"). An ability with this effect works only in that zone
    /// (rule 113.6m).
    ReturnSource {
        from: crate::zone::ZoneKind,
        to: crate::zone::ZoneKind,
        #[serde(default)]
        with_counter: Option<CounterKind>,
        #[serde(default)]
        under_owner: bool,
    },
    /// Creates a token that is a copy of an object named before
    /// ("exile target creature, then create a token that's a copy of it"). An object that has
    /// left is copied as it last existed (rule 608.2h).
    CreateTokenCopyOf {
        object: crate::obj_ref::ObjRef,
        count: Value,
        exceptions: Vec<crate::continuous::ContinuousModification>,
        player: PlayerRef,
    },
    CreateTokenCopyOfSource {
        count: Value,
        exceptions: Vec<crate::continuous::ContinuousModification>,
        player: PlayerRef,
    },
    /// Creates a token by name only, taking its characteristics from the card of that name in
    /// the card reference (rule 111.11).
    CreateNamedToken {
        name: String,
        player: PlayerRef,
    },
    /// The player puts a card they own from outside the game, matching the filter, into their
    /// hand ("reveal a sorcery card you own from outside the game and put it into your hand",
    /// rule 108.3b). The card comes from the sideboard.
    TakeFromOutsideGame {
        filter: Filter,
        player: PlayerRef,
    },
    CreateEmblem {
        player: PlayerRef,
        abilities: Vec<crate::ability::Ability>,
    },
    /// The controller changes the targets of a spell or chooses new ones for it (rule 115.7).
    /// With `must_change`, each target that can be changed to another legal target is changed
    /// (115.7a); otherwise any target may be left as it is (115.7d).
    Retarget {
        target: TargetSpec,
        must_change: bool,
        limit: RetargetLimit,
    },
    /// A player's life total becomes a number: the player gains or loses what it takes
    /// (rule 119.5).
    SetLife {
        player: PlayerRef,
        value: Value,
    },
    /// Damage to a target in which the excess damage is dealt to the target's controller
    /// instead (rule 120.4a).
    DealDamageExcessToController {
        target: Affected,
        amount: Value,
    },
    /// The source loses its activated abilities that tap it and becomes an Aura enchantment
    /// until the player ends the effect by paying `end_cost`, a special action (rule 116.2c).
    BecomeAura {
        end_cost: Vec<crate::cost::Cost>,
    },
    /// The player puts the top cards of their library into their hand without drawing them
    /// (rule 121.5).
    PutTopIntoHand {
        count: Value,
        player: PlayerRef,
    },
    RemoveCounters {
        target: Affected,
        counter: CounterKind,
        count: Value,
    },
    /// Moves counters of one kind from one object to another: they are removed from the first
    /// and put on the second, and if either is not possible nothing is moved (rule 122.5).
    MoveCounters {
        from: Affected,
        to: Affected,
        counter: CounterKind,
        count: Value,
    },
    /// Puts counters of every kind that an object has, or had as it left the battlefield, on
    /// other objects ("put its counters on target creature", rules 122.8 and 122.9).
    MoveAllCounters {
        from: crate::obj_ref::ObjRef,
        to: Affected,
    },
    /// The controller chooses a sticker they have access to and puts it on a permanent they
    /// own that matches the filter (rule 123.3).
    PutSticker {
        class: crate::sticker::StickerClass,
        filter: Filter,
    },
    /// Returns the object that granted the ability from a public zone to another zone
    /// (rule 201.5a).
    ReturnGranter {
        from: crate::zone::ZoneKind,
        to: crate::zone::ZoneKind,
    },
    /// Damage that a referenced object deals, rather than the source of the ability, such as
    /// the granter that a granted ability names (rule 201.5a).
    DealDamageFrom {
        source: crate::obj_ref::ObjRef,
        target: Affected,
        amount: Value,
    },
    Scry {
        count: Value,
        player: PlayerRef,
    },
    Surveil {
        count: Value,
        player: PlayerRef,
    },
    Fateseal {
        count: Value,
        player: PlayerRef,
    },
    Shuffle {
        player: PlayerRef,
        #[serde(default)]
        optional: bool,
    },
    ShuffleIntoLibrary {
        objects: Affected,
        library: PlayerRef,
    },
    RevealCards {
        count: Value,
        player: PlayerRef,
        zone: RevealZone,
    },
    RevealUntil {
        player: PlayerRef,
        filter: Filter,
        count: Value,
        found_to: LibraryCardDest,
        rest_to: LibraryRestDest,
        #[serde(default)]
        put_all_revealed: bool,
    },
    SearchLibrary {
        searcher: PlayerRef,
        library_owner: PlayerRef,
        filter: Option<Filter>,
        count: Value,
        #[serde(default)]
        up_to: bool,
        #[serde(default)]
        reveal: bool,
        dest: LibraryCardDest,
        #[serde(default)]
        tapped: bool,
        #[serde(default)]
        shuffle: bool,
        #[serde(default)]
        shuffle_before_put: bool,
        #[serde(default)]
        also_graveyard: bool,
        #[serde(default)]
        may: bool,
        #[serde(default)]
        undefined_quality: bool,
        #[serde(default)]
        outside_game: bool,
    },
    LookAtTop {
        player: PlayerRef,
        count: Value,
        pick_count: Value,
        #[serde(default)]
        up_to: bool,
        filter: Option<Filter>,
        #[serde(default)]
        reveal: bool,
        #[serde(default)]
        reveal_all: bool,
        chosen_to: LibraryCardDest,
        rest_to: LibraryRestDest,
        #[serde(default)]
        tapped: bool,
        #[serde(default)]
        plus_counters: u32,
        #[serde(default)]
        hexproof_until_next_turn: bool,
        #[serde(default)]
        shuffle: bool,
    },
    DrawAndReveal {
        count: Value,
        player: PlayerRef,
        #[serde(default)]
        may_cast_one_free: bool,
    },
    Goad {
        target: Affected,
    },
    ExileHaunting {
        target: Affected,
    },
    Clash {
        with: PlayerRef,
    },
    Vote {
        options: Vec<String>,
    },
    Explore {
        target: Affected,
    },
    Learn,
    Detain {
        target: Affected,
    },
    Monstrosity {
        count: Value,
    },
    Proliferate,
    Populate,
    KeywordCounters {
        keyword: KeywordId,
        count: Value,
    },
    Exploit,
    Encode,
    Myriad,
    Firebend {
        count: Value,
    },
    GiveGift(crate::keyword::Gift),
    Bolster {
        count: Value,
    },
    Support {
        target: TargetSpec,
    },
    Adapt {
        count: Value,
    },
    Amass {
        subtype: String,
        count: Value,
    },
    EachPlayerLosesLifeUnless {
        life: Value,
        discard: bool,
        sacrifice_filter: Option<Filter>,
    },
    Connive {
        target: Affected,
        count: Value,
    },
    Incubate {
        count: Value,
        player: PlayerRef,
    },
    HealDamage {
        target: Affected,
    },
    Recruit {
        player: PlayerRef,
    },
    RingTempts {
        player: PlayerRef,
    },
    Fabricate {
        count: Value,
    },
    Mentor {
        target: TargetSpec,
    },
    Demonstrate,
    EndSuspected {
        target: Affected,
    },
    BecomeBlocked {
        target: Affected,
    },
    PhaseOut {
        target: Affected,
        #[serde(default)]
        until: Option<ExileUntil>,
    },
    Suspect {
        target: Affected,
    },
    BecomeSaddled {
        target: Affected,
    },
    Harness {
        target: Affected,
    },
    VillainousChoice {
        player: PlayerRef,
        option_a: String,
        option_b: String,
        effects_a: Vec<Effect>,
        effects_b: Vec<Effect>,
    },
    Endure {
        target: Affected,
        count: Value,
    },
    GainSuspend {
        target: Affected,
    },
    BecomePlotted {
        target: Affected,
    },
    ExileWarped {
        target: Affected,
    },
    MayPlay {
        target: Affected,
        window: PlayWindow,
    },
    BecomeForetold {
        target: Affected,
        ability: Option<Box<crate::keyword::KeywordAbility>>,
    },
    PlayExiled {
        suspended: bool,
    },
    Ripple {
        count: Value,
    },
    Cascade,
    Pair(crate::keyword::SoulbondPartner),
    SwapWithAuraInHand,
    TimeTravel {
        player: PlayerRef,
    },
    Discover {
        player: PlayerRef,
        value: Value,
    },
    Blight {
        player: PlayerRef,
        count: Value,
    },
    Airbend {
        target: Affected,
    },
    Earthbend {
        target: TargetSpec,
        count: Value,
    },
    Awaken {
        target: TargetSpec,
        count: Value,
    },
    Backup {
        target: TargetSpec,
        count: Value,
        abilities: Vec<Ability>,
    },
    EmpowerJace {
        player: PlayerRef,
        count: Value,
    },
    Assimilate {
        target: Affected,
    },
    ReturnEarthbent,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum LibraryRestDest {
    TopAnyOrder,
    BottomAnyOrder,
    BottomRandomOrder,
    Graveyard,
    Exile,
    ShuffleIntoLibrary,
    Hand,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum CardToPlay {
    RandomInHand,
    TopOfLibrary,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum LibraryCardDest {
    Hand,
    Battlefield,
    TopOfLibrary,
    Graveyard,
    Exile,
    ExileFaceDown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum RevealZone {
    Hand,
    TopOfLibrary,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum TokenOfSource {
    Embalmed,
    Eternalized,
    Encored,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum CombatEntry {
    /// An attacking creature, tapped when `tapped` is set. `defender` says what it attacks.
    Attacking {
        tapped: bool,
        defender: DefenderSpec,
    },
    Tapped,
    Blocking {
        attacker: TargetSpec,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum DefenderSpec {
    /// Its controller chooses a defending player, planeswalker or battle.
    Choose,
    Player(PlayerRef),
    AsReturned,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum TurnPart {
    Untap,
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
    SkipNextTurn,
    SkipNext(TurnPart),
    /// An additional combat phase directly after the current phase, and an additional main
    /// phase after it when `with_main` is set (rule 500.8).
    AdditionalCombat {
        with_main: bool,
    },
    /// An additional step directly after the current step (rule 500.9).
    AdditionalStep(TurnPart),
    /// An additional step directly after the current phase, in a phase created for it, with the
    /// other steps of that phase skipped (rule 500.10).
    AdditionalStepAfterPhase(TurnPart),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum LibraryPosition {
    /// "Nth from the top": 1 is the top card. A library with fewer than N cards takes the
    /// card on the bottom (rule 401.7).
    FromTop(u32),
    Bottom,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum ManifestKind {
    Manifest,
    /// The player looks at the top two cards, manifests one and puts the other into the
    /// graveyard.
    ManifestDread,
    /// The top card, and the face-down creature has ward {2}.
    Cloak,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum CoinSide {
    Heads,
    Tails,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct DieResultRow {
    pub min: u32,
    pub max: Option<u32>,
    pub effects: Vec<Effect>,
    #[serde(default)]
    pub roll_again: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[serde(tag = "kind", content = "value", rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum DieRollModifier {
    /// Reroll the die (considered first per rule 706.2b).
    Reroll,
    /// Add (or subtract if negative) to the roll result (considered second per rule 706.2b).
    Add(i32),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum RetargetLimit {
    /// "Change the target(s)": all of them change or none do (115.7a).
    All,
    /// "Change a target": only one changes (115.7b).
    One,
    /// "Change any targets": any number change (115.7c).
    Any,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum GameResultKind {
    Win,
    Lose,
    Draw,
}

impl Effect {
    pub fn added_mana(&self) -> Option<(&PlayerRef, &ManaProduction, Option<&ManaRestriction>)> {
        match self {
            Self::AddMana { player, mana } => Some((player, mana, None)),
            Self::AddRestrictedMana {
                player,
                mana,
                restriction,
            } => Some((player, mana, Some(restriction))),
            _ => None,
        }
    }

    pub fn affected(&self) -> Option<&Affected> {
        match self {
            Self::DealDamage { target, .. }
            | Self::DealDamageFrom { target, .. }
            | Self::DealDamageExcessToController { target, .. }
            | Self::PutCounters { target, .. }
            | Self::Destroy { target, .. }
            | Self::Regenerate { target }
            | Self::ScalePt { target, .. }
            | Self::DoubleCounters { target, .. }
            | Self::ExchangeLifeWithToughness { target, .. }
            | Self::Exile { target, .. }
            | Self::ExileFaceDown { target }
            | Self::Sacrifice { target, .. }
            | Self::GrantToCards { cards: target, .. }
            | Self::Tap { target }
            | Self::Untap { target }
            | Self::Transform { target }
            | Self::Flip { target }
            | Self::Flicker { target, .. }
            | Self::UnlockDoor { target }
            | Self::LockDoor { target }
            | Self::TurnFaceDown { target }
            | Self::TurnFaceUp { target }
            | Self::RevealFaceDown { target, .. }
            | Self::ReturnToHand { target }
            | Self::PutOnTopOfLibrary { target }
            | Self::ShuffleIntoLibrary {
                objects: target, ..
            }
            | Self::SetPrepared { target, .. }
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
            | Self::NoteCardName { card: target }
            | Self::CastCopy { cards: target, .. }
            | Self::Goad { target }
            | Self::ExileHaunting { target }
            | Self::Detain { target }
            | Self::Explore { target }
            | Self::Connive { target, .. }
            | Self::HealDamage { target }
            | Self::PhaseOut { target, .. }
            | Self::BecomeBlocked { target }
            | Self::Suspect { target }
            | Self::EndSuspected { target }
            | Self::Harness { target }
            | Self::BecomeSaddled { target }
            | Self::Endure { target, .. }
            | Self::Airbend { target }
            | Self::Assimilate { target }
            | Self::GrantTrigger { target, .. }
            | Self::RemoveCounters { target, .. } => Some(target),
            _ => None,
        }
    }

    pub fn target_spec(&self) -> Option<&TargetSpec> {
        match self {
            Self::CounterSpell { target }
            | Self::Retarget { target, .. }
            | Self::CreateTokenCopy { target, .. }
            | Self::BecomeCopy { target, .. }
            | Self::ReturnCard { target, .. }
            | Self::AttachCreatedToken { target }
            | Self::CopyWithTarget {
                new_target: target, ..
            }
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
            | Self::DealDamageFrom { target, .. }
            | Self::DealDamageExcessToController { target, .. }
            | Self::PutCounters { target, .. }
            | Self::Destroy { target, .. }
            | Self::Regenerate { target }
            | Self::ScalePt { target, .. }
            | Self::DoubleCounters { target, .. }
            | Self::ExchangeLifeWithToughness { target, .. }
            | Self::Exile { target, .. }
            | Self::ExileFaceDown { target }
            | Self::Sacrifice { target, .. }
            | Self::GrantToCards { cards: target, .. }
            | Self::Tap { target }
            | Self::Untap { target }
            | Self::Transform { target }
            | Self::Flip { target }
            | Self::Flicker { target, .. }
            | Self::UnlockDoor { target }
            | Self::LockDoor { target }
            | Self::TurnFaceDown { target }
            | Self::TurnFaceUp { target }
            | Self::RevealFaceDown { target, .. }
            | Self::ReturnToHand { target }
            | Self::PutOnTopOfLibrary { target }
            | Self::ShuffleIntoLibrary {
                objects: target, ..
            }
            | Self::SetPrepared { target, .. }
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
            | Self::NoteCardName { card: target }
            | Self::CastCopy { cards: target, .. }
            | Self::Goad { target }
            | Self::ExileHaunting { target }
            | Self::Detain { target }
            | Self::Explore { target }
            | Self::Connive { target, .. }
            | Self::HealDamage { target }
            | Self::PhaseOut { target, .. }
            | Self::BecomeBlocked { target }
            | Self::Suspect { target }
            | Self::EndSuspected { target }
            | Self::Harness { target }
            | Self::BecomeSaddled { target }
            | Self::Endure { target, .. }
            | Self::Airbend { target }
            | Self::Assimilate { target }
            | Self::GrantTrigger { target, .. } => target.target_spec(),
            Self::Support { target }
            | Self::Mentor { target }
            | Self::Earthbend { target, .. }
            | Self::Awaken { target, .. }
            | Self::Backup { target, .. } => Some(target),
            Self::SelfReplacement { replaced, .. } => replaced.target_spec(),
            Self::RemoveCounters { target, .. } => target.target_spec(),
            Self::MoveAllCounters { to, .. } => to.target_spec(),
            Self::MoveCounters { from, to, .. } => from.target_spec().or_else(|| to.target_spec()),
            Self::UnlessPays { effects, .. } => effects.iter().find_map(Self::target_spec),
            Self::Draw { player, .. }
            | Self::GainLife { player, .. }
            | Self::DoubleLife { player }
            | Self::DoubleMana { player }
            | Self::VillainousChoice { player, .. }
            | Self::ExchangeLifeTotals { second: player, .. }
            | Self::ExchangeZones { player, .. }
            | Self::SetLife { player, .. }
            | Self::Mill { player, .. }
            | Self::PutTopIntoHand { player, .. }
            | Self::Discard { player, .. }
            | Self::DiscardHand { player }
            | Self::PlayCardIfAble { player, .. }
            | Self::ControlPlayer { player }
            | Self::BecomeMonarch { player }
            | Self::TakeInitiative { player }
            | Self::GameResult { player, .. }
            | Self::GivePlayerCounters { player, .. }
            | Self::CreateEmblem { player, .. }
            | Self::SacrificeChoice { player, .. }
            | Self::ExileTopOfLibrary { player, .. }
            | Self::CreateToken { player, .. }
            | Self::Scry { player, .. }
            | Self::Surveil { player, .. }
            | Self::Fateseal { player, .. }
            | Self::Shuffle { player, .. }
            | Self::RevealCards { player, .. }
            | Self::RevealUntil { player, .. }
            | Self::LookAtTop { player, .. }
            | Self::DrawAndReveal { player, .. }
            | Self::LoseLife { player, .. } => match player {
                PlayerRef::Target(spec) => Some(spec),
                _ => None,
            },
            Self::SearchLibrary {
                searcher,
                library_owner,
                ..
            } => match searcher {
                PlayerRef::Target(spec) => Some(spec),
                _ => match library_owner {
                    PlayerRef::Target(spec) => Some(spec),
                    _ => None,
                },
            },
            _ => None,
        }
    }

    pub fn target_spec_mut(&mut self) -> Option<&mut TargetSpec> {
        match self {
            Self::CounterSpell { target }
            | Self::Retarget { target, .. }
            | Self::CreateTokenCopy { target, .. }
            | Self::BecomeCopy { target, .. }
            | Self::ReturnCard { target, .. }
            | Self::AttachCreatedToken { target }
            | Self::CopyWithTarget {
                new_target: target, ..
            }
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
            | Self::DealDamageFrom { target, .. }
            | Self::DealDamageExcessToController { target, .. }
            | Self::PutCounters { target, .. }
            | Self::Destroy { target, .. }
            | Self::Regenerate { target }
            | Self::ScalePt { target, .. }
            | Self::DoubleCounters { target, .. }
            | Self::ExchangeLifeWithToughness { target, .. }
            | Self::Exile { target, .. }
            | Self::ExileFaceDown { target }
            | Self::Sacrifice { target, .. }
            | Self::GrantToCards { cards: target, .. }
            | Self::Tap { target }
            | Self::Untap { target }
            | Self::Transform { target }
            | Self::Flip { target }
            | Self::Flicker { target, .. }
            | Self::UnlockDoor { target }
            | Self::LockDoor { target }
            | Self::TurnFaceDown { target }
            | Self::TurnFaceUp { target }
            | Self::RevealFaceDown { target, .. }
            | Self::ReturnToHand { target }
            | Self::PutOnTopOfLibrary { target }
            | Self::ShuffleIntoLibrary {
                objects: target, ..
            }
            | Self::SetPrepared { target, .. }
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
            | Self::NoteCardName { card: target }
            | Self::CastCopy { cards: target, .. }
            | Self::Goad { target }
            | Self::ExileHaunting { target }
            | Self::Detain { target }
            | Self::Explore { target }
            | Self::Connive { target, .. }
            | Self::HealDamage { target }
            | Self::PhaseOut { target, .. }
            | Self::BecomeBlocked { target }
            | Self::Suspect { target }
            | Self::EndSuspected { target }
            | Self::Harness { target }
            | Self::BecomeSaddled { target }
            | Self::Endure { target, .. }
            | Self::Airbend { target }
            | Self::Assimilate { target }
            | Self::GrantTrigger { target, .. } => target.target_spec_mut(),
            Self::Support { target }
            | Self::Mentor { target }
            | Self::Earthbend { target, .. }
            | Self::Awaken { target, .. }
            | Self::Backup { target, .. } => Some(target),
            Self::SelfReplacement { replaced, .. } => replaced.target_spec_mut(),
            Self::RemoveCounters { target, .. } => target.target_spec_mut(),
            Self::MoveAllCounters { to, .. } => to.target_spec_mut(),
            Self::MoveCounters { from, to, .. } => {
                if from.target_spec().is_some() {
                    from.target_spec_mut()
                } else {
                    to.target_spec_mut()
                }
            }
            Self::UnlessPays { effects, .. } => effects.iter_mut().find_map(Self::target_spec_mut),
            Self::Draw { player, .. }
            | Self::GainLife { player, .. }
            | Self::DoubleLife { player }
            | Self::DoubleMana { player }
            | Self::VillainousChoice { player, .. }
            | Self::ExchangeLifeTotals { second: player, .. }
            | Self::ExchangeZones { player, .. }
            | Self::SetLife { player, .. }
            | Self::Mill { player, .. }
            | Self::PutTopIntoHand { player, .. }
            | Self::Discard { player, .. }
            | Self::DiscardHand { player }
            | Self::PlayCardIfAble { player, .. }
            | Self::ControlPlayer { player }
            | Self::BecomeMonarch { player }
            | Self::TakeInitiative { player }
            | Self::GameResult { player, .. }
            | Self::GivePlayerCounters { player, .. }
            | Self::CreateEmblem { player, .. }
            | Self::SacrificeChoice { player, .. }
            | Self::ExileTopOfLibrary { player, .. }
            | Self::CreateToken { player, .. }
            | Self::Scry { player, .. }
            | Self::Surveil { player, .. }
            | Self::Fateseal { player, .. }
            | Self::Shuffle { player, .. }
            | Self::RevealCards { player, .. }
            | Self::RevealUntil { player, .. }
            | Self::LookAtTop { player, .. }
            | Self::DrawAndReveal { player, .. }
            | Self::LoseLife { player, .. } => match player {
                PlayerRef::Target(spec) => Some(spec),
                _ => None,
            },
            Self::SearchLibrary {
                searcher,
                library_owner,
                ..
            } => {
                if matches!(searcher, PlayerRef::Target(_)) {
                    match searcher {
                        PlayerRef::Target(spec) => Some(spec),
                        _ => None,
                    }
                } else {
                    match library_owner {
                        PlayerRef::Target(spec) => Some(spec),
                        _ => None,
                    }
                }
            }
            _ => None,
        }
    }

    pub fn targets_for_modes<'a>(&'a self, chosen_modes: &[usize]) -> Vec<&'a TargetSpec> {
        match self {
            Self::Modal(modes) => modes.targets_of_chosen(chosen_modes).collect(),
            Self::UnlessPays { effects, .. } | Self::Conditional { effects, .. } => effects
                .iter()
                .flat_map(|effect| effect.targets_for_modes(chosen_modes))
                .collect(),
            Self::Fight { first, second } | Self::ExchangeControl { first, second } => first
                .target_spec()
                .into_iter()
                .chain(second.target_spec())
                .collect(),
            other => other.target_spec().into_iter().collect(),
        }
    }

    pub fn references_x(&self) -> bool {
        match self {
            Self::DealDamage { amount, .. }
            | Self::DealDamageDivided { amount, .. }
            | Self::DealDamageFrom { amount, .. }
            | Self::DealDamageExcessToController { amount, .. }
            | Self::Draw { count: amount, .. }
            | Self::GainLife { amount, .. }
            | Self::LoseLife { amount, .. }
            | Self::Mill { count: amount, .. }
            | Self::PutTopIntoHand { count: amount, .. }
            | Self::Discard { count: amount, .. }
            | Self::CreateToken { count: amount, .. }
            | Self::PutCounters { count: amount, .. }
            | Self::ExileTopOfLibrary { count: amount, .. }
            | Self::RemoveCounters { count: amount, .. }
            | Self::MoveCounters { count: amount, .. }
            | Self::SacrificeChoice { count: amount, .. }
            | Self::Scry { count: amount, .. }
            | Self::Surveil { count: amount, .. }
            | Self::Fateseal { count: amount, .. }
            | Self::RevealCards { count: amount, .. }
            | Self::RevealUntil { count: amount, .. }
            | Self::SearchLibrary { count: amount, .. }
            | Self::LookAtTop { count: amount, .. }
            | Self::DrawAndReveal { count: amount, .. }
            | Self::EachPlayerLosesLifeUnless { life: amount, .. }
            | Self::Bolster { count: amount }
            | Self::Monstrosity { count: amount }
            | Self::KeywordCounters { count: amount, .. }
            | Self::Adapt { count: amount }
            | Self::Amass { count: amount, .. }
            | Self::CreateTokenCopyOfSource { count: amount, .. }
            | Self::CreateTokenCopy { count: amount, .. } => amount.references_x(),
            Self::Modal(modes) => modes
                .modes
                .iter()
                .any(|m| m.effects.iter().any(|e| e.references_x())),
            Self::FlipCoin {
                on_win,
                on_lose,
                on_heads,
                on_tails,
                ..
            } => on_win
                .iter()
                .chain(on_lose)
                .chain(on_heads)
                .chain(on_tails)
                .any(|e| e.references_x()),
            Self::RollDie {
                results_table,
                effects,
                on_doubles,
                ..
            } => effects
                .iter()
                .chain(on_doubles)
                .chain(results_table.iter().flat_map(|r| r.effects.iter()))
                .any(|e| e.references_x()),
            Self::UnlessPays { effects, .. } => effects.iter().any(Self::references_x),
            _ => false,
        }
    }
}
