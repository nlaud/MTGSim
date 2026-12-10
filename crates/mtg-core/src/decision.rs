use crate::catalog::TokenDef;
use crate::combat::{DamageAssignment, DamageChoice};
use crate::mana_pool::ManaPool;
use crate::object::{GroupId, TargetChoice};
use crate::qty::Qty;
use mtg_ir::mana::{ManaColor, ManaCost};
use mtg_ir::mana_production::ChoiceMode;
use mtg_ir::target::TargetSpec;
use serde::{Deserialize, Serialize};

/// Indicates game termination details.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct GameOver {
    pub winner: Option<usize>,
    pub reason: String,
}

/// An action other than passing that the player with priority can legally take now.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
#[ts(export, rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum PriorityAction {
    /// Play this land from the hand (rule 305.1).
    PlayLand { group_id: GroupId },
    /// Cast this spell from the hand (rule 601.2).
    CastSpell { group_id: GroupId },
    /// Pay {3} to put the companion from outside the game into the hand (rules 702.139a and
    /// 116.2g). This is a special action: it does not use the stack.
    TakeCompanion { group_id: GroupId },
    /// A special action that does not use the stack (rule 116), such as unlocking a door of a
    /// Room or turning a face-down permanent face up.
    Special {
        group_id: GroupId,
        action: SpecialActionKind,
    },
    /// Activate an ability on a permanent (rules 602, 605).
    ActivateAbility {
        group_id: GroupId,
        ability_index: usize,
        qty: Qty,
        /// True for a mana ability (rule 605), which never needs a decision from the player.
        is_mana_ability: bool,
    },
}

/// A special action of a card or permanent (rule 116.2).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
#[ts(export, rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum SpecialActionKind {
    /// Pays the unlock cost of a locked half of a Room (rule 709.5e). `door` is 0 for the left
    /// half and 1 for the right half.
    UnlockDoor { door: usize },
    /// Turns the face-down permanent face up by paying its turn-up cost (rule 708.7).
    TurnFaceUp,
    /// Takes the special action that an ability of the card or permanent allows (rules 116.2d
    /// and 116.2e).
    UseAbility { ability_index: usize },
    /// Pays to end an effect of the permanent (rule 116.2c).
    EndEffect,
}

/// Why a card in the hand cannot be played or cast now. The variants run from the thing that
/// stands furthest from legal to the one nearest to it, so for a card with two faces the
/// greatest reason is the one of the face that came closest.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum CastBlock {
    /// A sorcery-speed card outside the main phase of its owner with an empty stack.
    WrongTiming,
    /// The land drop of this turn is used (rule 305.2).
    LandAlreadyPlayed,
    /// The mana cost, with every cost increase and reduction, is more than the seat can pay.
    NotEnoughMana,
    /// A modal spell with too few modes that have a legal target (rule 700.2a).
    NoLegalModes,
    /// A target of the spell has no legal choice (rule 601.2c).
    NoLegalTargets,
    /// An additional cost, such as a sacrifice, cannot be paid.
    CannotPayCost,
    /// A rule or effect prohibits casting this spell (rule 601.3).
    Prohibited,
    /// A legendary instant or sorcery needs a legendary creature or planeswalker (rule 205.4e).
    NeedsLegend,
}

/// Why an activated ability of a permanent cannot be activated now.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum AbilityBlock {
    /// A rule or effect stops its activation (rule 602.5).
    Prohibited,
    /// It can be activated only at sorcery speed, or only at a set time in combat.
    WrongTiming,
    /// It, or a loyalty ability of the permanent, was activated this turn already (rule 606.3).
    OncePerTurn,
    /// A condition of the ability, such as a Class level or a number of counters, is not met.
    ConditionNotMet,
    /// Its cost includes {T} and the permanent is tapped.
    Tapped,
    /// Its cost includes {T} and the creature came under its controller's control this turn
    /// (rule 302.6).
    SummoningSick,
    /// A loyalty cost takes more loyalty counters than the permanent has (rule 606.6).
    NotEnoughLoyalty,
    /// The seat cannot pay its mana cost.
    NotEnoughMana,
    /// The untapped creatures other than the Vehicle have too little power (rule 702.122a).
    NotEnoughCrewPower,
    /// Another part of its cost, such as a sacrifice, cannot be paid.
    CannotPayCost,
    /// A target has no legal choice, such as an Equipment with no creature to attach to (rule
    /// 602.2b).
    NoLegalTargets,
}

/// An activated ability of a permanent that cannot be activated now, and why.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct BlockedAbility {
    pub group_id: GroupId,
    pub ability_index: usize,
    pub reason: AbilityBlock,
}

/// A card in the hand that cannot be played or cast now, and why.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct BlockedCard {
    pub group_id: GroupId,
    pub reason: CastBlock,
}

/// A request from the engine for a player to make a choice.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
#[ts(export, rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum DecisionRequest {
    Mulligan {
        seat: usize,
        mulligan_count: u32,
        /// Cards in this seat's opening hand that may exile the hand and draw that many cards
        /// any time a mulligan could be taken (rule 103.5b).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        exile_and_draw_cards: Option<Vec<GroupId>>,
    },
    LondonMulliganBottom {
        seat: usize,
        count: usize,
        cards: Vec<GroupId>,
    },
    /// Opening-hand actions a player may take after mulligans complete (rule 103.6).
    OpeningHandActions {
        seat: usize,
        cards: Vec<GroupId>,
    },
    /// The seat may take one of `actions` or pass. An empty list means passing is the
    /// only legal choice, which is what lets a client pass automatically.
    Priority {
        seat: usize,
        actions: Vec<PriorityAction>,
        /// The cards in the hand, and the cards outside it the seat has a way to cast, that are
        /// not in `actions`, each with the reason, so the table can say why a click on one does
        /// nothing. A card with no known reason is not listed.
        #[serde(default)]
        blocked: Vec<BlockedCard>,
        /// The activated abilities of the seat's permanents that are not in `actions`, each with
        /// the reason.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        #[ts(optional, as = "Option<Vec<BlockedAbility>>")]
        blocked_abilities: Vec<BlockedAbility>,
    },
    DiscardToHandSize {
        seat: usize,
        count: usize,
        cards: Vec<GroupId>,
    },
    ChooseTargets {
        seat: usize,
        spell_group_id: GroupId,
        targets: Vec<TargetSpec>,
        legal_choices: Vec<Vec<TargetChoice>>,
        /// The targets a copy has now, when the question is about choosing new targets for it:
        /// choosing the same target again leaves it unchanged (rule 707.10c). Empty otherwise.
        #[serde(default)]
        current: Vec<TargetChoice>,
        /// Whether the player may cancel (undo the cast or activation) instead of choosing.
        #[serde(default)]
        cancellable: bool,
        /// The name of the spell, or of the source of the ability, that asks for the targets.
        #[serde(default)]
        source_name: String,
        /// The rules text of the spell or ability that asks for the targets, one ability or
        /// chosen mode a line, so the player sees what the targets are for. Empty when unknown.
        #[serde(default)]
        text: String,
        /// The controller of the spell or ability, when the question is put to an opponent
        /// who picks some of its targets (rules 601.7 and 602.3).
        #[serde(default)]
        asked_for: Option<usize>,
    },
    PayMana {
        seat: usize,
        cost: ManaCost,
        mana_pool: Box<ManaPool>,
        /// The part of `cost` that the mana pool does not cover yet.
        remaining: ManaCost,
        can_auto_pay: bool,
        /// The mana abilities the player can activate to pay by hand.
        mana_abilities: Vec<PriorityAction>,
        /// Whether the player may cancel (undo the cast or activation) instead of paying.
        #[serde(default)]
        cancellable: bool,
    },
    ChooseColorChoice {
        seat: usize,
        options: Vec<ManaColor>,
        amount: Qty,
        /// Whether each mana is chosen on its own or all of it must be one color.
        mode: ChoiceMode,
    },
    DeclareAttackers {
        seat: usize,
        legal_attackers: Vec<GroupId>,
        defenders: Vec<crate::combat::AttackTarget>,
        /// The generic mana each creature costs to attack a defender, when it costs any. The
        /// total is paid as the attackers are declared (rules 508.1h to 508.1j).
        #[serde(default)]
        attack_costs: Vec<(crate::combat::AttackTarget, u32)>,
    },
    DeclareBlockers {
        seat: usize,
        legal_blockers: Vec<GroupId>,
        attackers: Vec<GroupId>,
        /// The generic mana each creature costs to block, when it costs any (rules 509.1d to
        /// 509.1f).
        #[serde(default)]
        block_cost: u32,
    },
    /// The attacking player divides the combat damage of the attackers that have a choice
    /// (rules 510.1c and 702.19b).
    AssignCombatDamage {
        seat: usize,
        /// The first strike damage step, rather than the regular one (rule 510.4).
        first_strike: bool,
        choices: Vec<DamageChoice>,
    },
    /// The player chooses the order to put their simultaneous triggers on the stack (rule 603.3b).
    OrderTriggers {
        seat: usize,
        groups: Vec<TriggerGroupView>,
    },
    /// A choice of which replacement or prevention effect to apply to an event (rule 616.1).
    ChooseReplacement {
        seat: usize,
        event: crate::events::GameEvent,
        options: Vec<ReplacementOption>,
    },
    /// Choice of modes for a modal spell or ability (rule 700.2).
    ChooseModes {
        seat: usize,
        spell_group_id: GroupId,
        min_modes: usize,
        max_modes: usize,
        modes: Vec<String>,
        /// The modes that can be chosen: a mode whose targets have no legal choice cannot
        /// be chosen (rules 700.2a, 601.2c).
        #[serde(default)]
        legal_modes: Vec<usize>,
        /// Whether the player may cancel (undo the cast or activation) instead of choosing.
        #[serde(default)]
        cancellable: bool,
        /// Whether the same mode may be chosen more than once (rule 700.2d).
        #[serde(default)]
        allow_repeat: bool,
        /// The most pawprint symbols the chosen modes may add up to (rule 700.2i).
        #[serde(default)]
        pawprint_budget: Option<u32>,
        /// The pawprint symbols of each mode, empty when no mode has any.
        #[serde(default)]
        mode_pawprints: Vec<u32>,
        /// The mana each mode adds to the cost of the spell, as text, empty when none does
        /// (rule 700.2h).
        #[serde(default)]
        mode_costs: Vec<String>,
    },
    /// A player separates revealed cards into two piles (rule 700.3). The answer names the
    /// cards of the first pile by position, and the rest make up the second pile.
    SeparatePiles {
        seat: usize,
        cards: Vec<crate::piles::PileCard>,
    },
    /// A player chooses the creatures of their party (rule 700.8d). `options` are the creatures
    /// that can be in it.
    ChooseParty {
        seat: usize,
        options: Vec<GroupId>,
    },
    /// A player chooses a sector designation for each creature in these groups (rule 704.5u).
    /// Each entry is a group and how many creatures it holds.
    ChooseSector {
        seat: usize,
        creatures: Vec<(GroupId, usize)>,
    },
    /// A player picks which half of a Room an effect unlocks or locks (rules 709.5f and
    /// 709.5g). `doors` are the halves that can be chosen: 0 for left and 1 for right.
    ChooseDoor {
        seat: usize,
        group_id: GroupId,
        doors: Vec<usize>,
        unlock: bool,
    },
    /// A player picks one of the piles (rules 406.4 and 700.3).
    ChoosePile {
        seat: usize,
        piles: Vec<Vec<crate::piles::PileCard>>,
        purpose: crate::piles::PilePurpose,
    },
    /// Announcement of the value of X when casting a spell or activating an ability (rule 107.3).
    ChooseX {
        seat: usize,
        spell_group_id: GroupId,
        min: Qty,
        max: Option<Qty>,
        /// Whether the player may cancel (undo the cast or activation) instead of choosing.
        #[serde(default)]
        cancellable: bool,
        /// The name of the spell, or of the source of the ability, that asks.
        #[serde(default)]
        source_name: String,
        /// The rules text of the spell or ability that asks, one ability or chosen mode a line.
        /// Empty when unknown.
        #[serde(default)]
        text: String,
        /// Whether the amount is life that a permanent pays as it enters the battlefield
        /// (rule 607.2g), not a value of X.
        #[serde(default)]
        pays_life: bool,
    },
    /// Division of an amount among the targets of a spell as it is cast: damage or counters
    /// split so that each target gets at least 1 (rule 601.2d).
    ChooseDivision {
        seat: usize,
        spell_group_id: GroupId,
        /// The amount to divide.
        total: u32,
        /// The targets that share it, in the order of the parts of the answer.
        targets: Vec<TargetChoice>,
        #[serde(default)]
        cancellable: bool,
        #[serde(default)]
        source_name: String,
        #[serde(default)]
        text: String,
    },
    /// Choice of permanents to sacrifice for a sacrifice cost (rules 118, 601.2h).
    ChooseSacrifice {
        seat: usize,
        filter: mtg_ir::Filter,
        count: Qty,
        options: Vec<(GroupId, Qty)>,
        /// Whether the player may cancel (undo the cast or activation) instead of choosing.
        #[serde(default)]
        cancellable: bool,
        /// The name of the spell, or of the source of the ability, that asks.
        #[serde(default)]
        source_name: String,
        /// The rules text of the spell or ability that asks, one ability or chosen mode a line.
        /// Empty when unknown.
        #[serde(default)]
        text: String,
    },
    /// The creatures to tap to crew a Vehicle (rule 702.122a). Each option is a pile of
    /// creatures with the power of each one; the chosen creatures need a total power of at
    /// least `power`.
    ChooseCrew {
        seat: usize,
        vehicle: GroupId,
        power: u32,
        options: Vec<(GroupId, Qty, i32)>,
        /// Whether the player may cancel (undo the cast or activation) instead of choosing.
        #[serde(default)]
        cancellable: bool,
    },
    /// A "you may" triggered ability is resolving: the controller says whether to do it
    /// (rule 603.5). `ability` is the ability on the stack.
    ChooseOptional {
        seat: usize,
        ability: GroupId,
        /// The name of the spell, or of the source of the ability, that asks.
        #[serde(default)]
        source_name: String,
        /// The rules text of the spell or ability that asks, one ability or chosen mode a line.
        /// Empty when unknown.
        #[serde(default)]
        text: String,
        /// The question is whether to skip the step that would begin (rule 614.10b), not
        /// whether to do part of a resolving ability.
        #[serde(default)]
        skips_step: bool,
    },
    /// A player chooses a card from outside the game that fits what an effect asks for
    /// (rule 108.3b). The cards are those of their sideboard that match, one of each name.
    ChooseOutsideGameCard {
        seat: usize,
        cards: Vec<crate::outside_game::OutsideCardOption>,
    },
    /// A player who drew a card they may reveal as they draw it says whether to reveal it
    /// (rule 121.9). The card is in their hand and they have looked at it.
    RevealDrawnCard {
        seat: usize,
        group: GroupId,
    },
    /// Choice of face or characteristics to cast or play (rules 702.102, 709, 712, 715, 718).
    ChooseFace {
        seat: usize,
        spell_group_id: GroupId,
        options: Vec<FaceOption>,
        /// Whether the player may cancel (undo the cast) instead of choosing.
        #[serde(default)]
        cancellable: bool,
    },
    /// The controller of a spell or ability that targeted a permanent with ward may pay the
    /// ward cost, or it is countered (rule 702.21a).
    PayWard {
        seat: usize,
        /// The spell or ability on the stack that is countered unless the cost is paid.
        spell: GroupId,
        ward_source: GroupId,
        cost: Vec<mtg_ir::cost::Cost>,
        /// The name of the spell, or of the source of the ability, that asks.
        #[serde(default)]
        source_name: String,
        /// The rules text of the spell or ability that asks, one ability or chosen mode a line.
        /// Empty when unknown.
        #[serde(default)]
        text: String,
    },
    /// The controller of an ability may pay a cost, or its effect happens (rule 118.12).
    PayUnless {
        seat: usize,
        /// The permanent the ability is on.
        source: GroupId,
        cost: Vec<mtg_ir::cost::Cost>,
        /// The name of the spell, or of the source of the ability, that asks.
        #[serde(default)]
        source_name: String,
        /// The rules text of the spell or ability that asks, one ability or chosen mode a line.
        /// Empty when unknown.
        #[serde(default)]
        text: String,
    },
    /// A player controls two or more legendary permanents with the same name: the player
    /// chooses one to keep, and the others go to their owners' graveyards (rule 704.5j).
    /// `options` are the piles of those permanents; one object of the pile chosen stays.
    ChooseLegend {
        seat: usize,
        name: String,
        options: Vec<GroupId>,
    },
    /// An Aura that is entering without being cast, or is being turned face up: its controller
    /// chooses which of `options` it enchants (rules 303.4f and 303.4k). With `optional` they
    /// may also leave it unattached.
    ChooseAttachment {
        seat: usize,
        attachment: GroupId,
        options: Vec<GroupId>,
        #[serde(default)]
        optional: bool,
    },
    /// A creature is put onto the battlefield attacking, or its controller may reselect what it
    /// attacks: the controller chooses which of `options` it attacks (rules 508.4 and 508.7).
    ChooseAttackTarget {
        seat: usize,
        creature: GroupId,
        options: Vec<crate::combat::AttackTarget>,
    },
    /// The owner of cards put into a library at the same time arranges them, top first
    /// (rule 401.4). `cards` is the order they have now.
    OrderLibraryCards {
        seat: usize,
        cards: Vec<GroupId>,
        /// The card id of each of `cards`, so a client can show what they are.
        card_ids: Vec<String>,
    },
    /// A player chooses which sticker to put on an object (rule 123.3). Stickers whose ticket
    /// cost the player can't pay are listed but can't be chosen.
    ChooseSticker {
        seat: usize,
        options: Vec<StickerOption>,
    },
    /// A player clicks the permanent to put the chosen sticker on (rule 123.3).
    ChooseStickerTarget {
        seat: usize,
        sticker: mtg_ir::sticker::StickerDef,
        candidates: Vec<GroupId>,
    },
    /// A player chooses where in the name a name sticker's word goes (rule 123.6b). Option `i`
    /// puts the word after `i` words of the name.
    ChooseStickerPosition {
        seat: usize,
        sticker: mtg_ir::sticker::StickerDef,
        object: GroupId,
        names: Vec<String>,
    },
    /// The owner of a commander may put it into the command zone instead of where it goes
    /// (rules 903.9a and 903.9b): a commander in a graveyard or in exile since the last
    /// state-based action check, or one that would go to its owner's hand or library.
    /// `object` is the commander as it is now.
    ChooseCommandZone {
        seat: usize,
        object: GroupId,
        /// Which commander it is.
        commander: usize,
        /// The zone it is in now, or is about to go to when it would go to a hand or library.
        zone: crate::zone::ZoneId,
    },
    /// Another player proposes to repeat a recorded sequence of choices; this player accepts
    /// it or shortens it to fewer repeats (rules 733.2a to 733.2c).
    ShortcutProposal {
        /// The player who answers now.
        seat: usize,
        /// The player who proposed the shortcut.
        proposer: usize,
        /// How many times the sequence repeats as proposed so far.
        times: Qty,
        /// True when an earlier player already shortened the proposal.
        shortened: bool,
    },
    /// A permanent that enters as a copy may copy one of these permanents, or none (rule 614.12).
    ChooseCopy {
        seat: usize,
        /// The permanent that is entering.
        object: GroupId,
        candidates: Vec<GroupId>,
        /// Whether the player may decline to choose ("you may have..." vs "choose a...").
        #[serde(default)]
        optional: bool,
        /// The name of the spell, or of the source of the ability, that asks.
        #[serde(default)]
        source_name: String,
        /// The rules text of the spell or ability that asks, one ability or chosen mode a line.
        /// Empty when unknown.
        #[serde(default)]
        text: String,
    },
    /// A player ventures into the dungeon and owns no dungeon card in the command zone: they
    /// choose a dungeon card they own from outside the game (rule 309.2a). `options` are card ids.
    ChooseDungeon {
        seat: usize,
        options: Vec<String>,
    },
    /// A player ventures into the dungeon from a room with several arrows: they choose the next
    /// room among `options`, indexes into the rooms of the dungeon card `dungeon` (rule 309.5a).
    ChooseRoom {
        seat: usize,
        dungeon: GroupId,
        options: Vec<usize>,
    },
    /// An effect needs a source of damage chosen as it is created: a permanent, or a spell on
    /// the stack (rule 609.7a). The player clicks it on the table.
    ChooseDamageSource {
        seat: usize,
        /// The permanents and spells that can be chosen.
        options: Vec<GroupId>,
        /// The name of the spell, or of the source of the ability, that asks.
        #[serde(default)]
        source_name: String,
        /// The rules text of the spell or ability that asks, one ability or chosen mode a line.
        #[serde(default)]
        text: String,
    },
    /// A permanent that enters with an "as this enters, choose" ability: its controller picks
    /// one of the options, and the permanent's linked abilities refer to it (rule 607.2d).
    ChooseNamed {
        seat: usize,
        /// The permanent that is entering.
        object: GroupId,
        options: Vec<mtg_ir::ChosenValue>,
        /// The words of a choice between words, in the order of the options (rule 607.2f).
        #[serde(default)]
        words: Vec<String>,
        /// For open-ended named choices (card name, creature type), what kind of choice this is
        /// (rules 201.4, 205.3e).
        #[serde(default)]
        choice_kind: Option<mtg_ir::NamedChoiceKind>,
        /// The name of the spell, or of the source of the ability, that asks.
        #[serde(default)]
        source_name: String,
        /// The rules text of the spell or ability that asks, one ability or chosen mode a line.
        /// Empty when unknown.
        #[serde(default)]
        text: String,
    },
    /// A permanent that enters exiles cards of its choice from its controller's graveyard: any
    /// number of the options (rule 614.13a). The cards have no tile on the table, so a dialog
    /// lists them.
    ChooseGraveyardCards {
        seat: usize,
        /// The permanent that is entering.
        object: GroupId,
        /// The cards that can be chosen: never one that enters the battlefield with it.
        options: Vec<GroupId>,
        /// The most cards that can be chosen. Any number when there is none.
        #[serde(default)]
        max: Option<u32>,
        /// The cards are a cost of the spell being cast, not part of a permanent entering.
        #[serde(default)]
        cost: bool,
        /// A cost chosen while casting can be given up with the whole cast.
        #[serde(default)]
        cancellable: bool,
        /// The name of the spell, or of the source of the ability, that asks.
        #[serde(default)]
        source_name: String,
        /// The rules text of the spell or ability that asks, one ability or chosen mode a line.
        /// Empty when unknown.
        #[serde(default)]
        text: String,
    },
    /// Calls heads or tails for a coin flip (rule 705.2).
    CallCoinFlip {
        seat: usize,
        #[serde(default)]
        source_name: String,
        #[serde(default)]
        text: String,
    },
    /// Modifies a die roll with reroll or add/subtract effects (rules 706.2a, 706.2b).
    ModifyDieRoll {
        seat: usize,
        rolls: Vec<(u32, i32)>,
        options: Vec<DieModifierOption>,
        mana_abilities: Vec<PriorityAction>,
        #[serde(default)]
        source_name: String,
        #[serde(default)]
        text: String,
    },
    /// Chooses which tied lowest die roll to ignore (rule 706.6).
    IgnoreDieRoll {
        seat: usize,
        rolls: Vec<(u32, i32)>,
        tied_indices: Vec<usize>,
        #[serde(default)]
        source_name: String,
        #[serde(default)]
        text: String,
    },
    /// Chooses which stored die rolls on a permanent to reroll (rule 706.8b).
    ChooseStoredDieRolls {
        seat: usize,
        object: GroupId,
        rolls: Vec<(u32, u32)>,
        #[serde(default)]
        source_name: String,
        #[serde(default)]
        text: String,
    },
    GameOver(GameOver),
}

/// An available die-roll modifier presented to the rolling player (rule 706.2).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct DieModifierOption {
    pub description: String,
    pub source_name: String,
    pub is_reroll: bool,
    pub cost: Vec<mtg_ir::cost::Cost>,
    pub can_pay: bool,
}

/// An available option when choosing which face or characteristics to cast or play.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct FaceOption {
    pub face_index: usize,
    pub name: String,
    pub mana_cost: Option<mtg_ir::mana::ManaCost>,
    pub is_land: bool,
    pub is_fused: bool,
    pub is_prototyped: bool,
    #[serde(default)]
    pub is_kicked: bool,
    #[serde(default)]
    pub is_alternative: bool,
    /// Cast face down for {3} (rules 702.37 and 702.168).
    #[serde(default)]
    pub is_face_down: bool,
    /// Cast with mutate for its mutate cost (rule 702.140a).
    #[serde(default)]
    pub is_mutate: bool,
    /// Picks the next card of a pile that the owner of a merged permanent that left the
    /// battlefield arranges (rule 731.3a).
    #[serde(default)]
    pub is_arrangement: bool,
    /// The order chosen is the timestamp order of exiled cards (rule 731.3b).
    #[serde(default)]
    pub is_timestamp_order: bool,
    /// The option is a card that can keep the stickers of the permanent that left (rule 123.5c).
    #[serde(default)]
    pub is_sticker_keeper: bool,
    /// The mana the option costs now, with every cost change in effect (rule 601.2f), or none
    /// when the option is not priced, as a land or a choice that is not a cast.
    #[serde(default)]
    pub cost_now: Option<ManaCost>,
}

impl DecisionRequest {
    pub fn seat(&self) -> Option<usize> {
        match self {
            DecisionRequest::Mulligan { seat, .. } => Some(*seat),
            DecisionRequest::LondonMulliganBottom { seat, .. } => Some(*seat),
            DecisionRequest::OpeningHandActions { seat, .. } => Some(*seat),
            DecisionRequest::Priority { seat, .. } => Some(*seat),
            DecisionRequest::DiscardToHandSize { seat, .. } => Some(*seat),
            DecisionRequest::ChooseTargets { seat, .. } => Some(*seat),
            DecisionRequest::PayMana { seat, .. } => Some(*seat),
            DecisionRequest::ChooseColorChoice { seat, .. } => Some(*seat),
            DecisionRequest::DeclareAttackers { seat, .. } => Some(*seat),
            DecisionRequest::DeclareBlockers { seat, .. } => Some(*seat),
            DecisionRequest::AssignCombatDamage { seat, .. } => Some(*seat),
            DecisionRequest::OrderTriggers { seat, .. } => Some(*seat),
            DecisionRequest::ChooseReplacement { seat, .. } => Some(*seat),
            DecisionRequest::ChooseModes { seat, .. } => Some(*seat),
            DecisionRequest::SeparatePiles { seat, .. } => Some(*seat),
            DecisionRequest::ChooseSector { seat, .. } => Some(*seat),
            DecisionRequest::ChooseParty { seat, .. } => Some(*seat),
            DecisionRequest::ChoosePile { seat, .. } => Some(*seat),
            DecisionRequest::ChooseDoor { seat, .. } => Some(*seat),
            DecisionRequest::ChooseX { seat, .. } => Some(*seat),
            DecisionRequest::ChooseDivision { seat, .. } => Some(*seat),
            DecisionRequest::ChooseSacrifice { seat, .. } => Some(*seat),
            DecisionRequest::ChooseCrew { seat, .. } => Some(*seat),
            DecisionRequest::ChooseOptional { seat, .. } => Some(*seat),
            DecisionRequest::ChooseFace { seat, .. } => Some(*seat),
            DecisionRequest::ChooseOutsideGameCard { seat, .. } => Some(*seat),
            DecisionRequest::RevealDrawnCard { seat, .. } => Some(*seat),
            DecisionRequest::ChooseCopy { seat, .. } => Some(*seat),
            DecisionRequest::ChooseNamed { seat, .. } => Some(*seat),
            DecisionRequest::ChooseGraveyardCards { seat, .. } => Some(*seat),
            DecisionRequest::ChooseDamageSource { seat, .. } => Some(*seat),
            DecisionRequest::ChooseLegend { seat, .. } => Some(*seat),
            DecisionRequest::ChooseAttachment { seat, .. } => Some(*seat),
            DecisionRequest::ChooseAttackTarget { seat, .. } => Some(*seat),
            DecisionRequest::OrderLibraryCards { seat, .. } => Some(*seat),
            DecisionRequest::ChooseSticker { seat, .. } => Some(*seat),
            DecisionRequest::ChooseStickerTarget { seat, .. } => Some(*seat),
            DecisionRequest::ChooseStickerPosition { seat, .. } => Some(*seat),
            DecisionRequest::ChooseCommandZone { seat, .. } => Some(*seat),
            DecisionRequest::ChooseDungeon { seat, .. } => Some(*seat),
            DecisionRequest::ChooseRoom { seat, .. } => Some(*seat),
            DecisionRequest::ShortcutProposal { seat, .. } => Some(*seat),
            DecisionRequest::PayWard { seat, .. } => Some(*seat),
            DecisionRequest::PayUnless { seat, .. } => Some(*seat),
            DecisionRequest::CallCoinFlip { seat, .. } => Some(*seat),
            DecisionRequest::ModifyDieRoll { seat, .. } => Some(*seat),
            DecisionRequest::IgnoreDieRoll { seat, .. } => Some(*seat),
            DecisionRequest::ChooseStoredDieRolls { seat, .. } => Some(*seat),
            DecisionRequest::GameOver(_) => None,
        }
    }

    /// The name and the rules text of the spell or ability that asks, for a question that
    /// shows them.
    pub fn asker_text(&self) -> Option<(&str, &str)> {
        match self {
            DecisionRequest::ChooseTargets {
                source_name, text, ..
            }
            | DecisionRequest::ChooseX {
                source_name, text, ..
            }
            | DecisionRequest::ChooseDivision {
                source_name, text, ..
            }
            | DecisionRequest::ChooseSacrifice {
                source_name, text, ..
            }
            | DecisionRequest::ChooseOptional {
                source_name, text, ..
            }
            | DecisionRequest::PayWard {
                source_name, text, ..
            }
            | DecisionRequest::PayUnless {
                source_name, text, ..
            }
            | DecisionRequest::ChooseCopy {
                source_name, text, ..
            }
            | DecisionRequest::ChooseDamageSource {
                source_name, text, ..
            }
            | DecisionRequest::ChooseNamed {
                source_name, text, ..
            }
            | DecisionRequest::ChooseGraveyardCards {
                source_name, text, ..
            } => Some((source_name, text)),
            DecisionRequest::CallCoinFlip {
                source_name, text, ..
            }
            | DecisionRequest::ModifyDieRoll {
                source_name, text, ..
            }
            | DecisionRequest::IgnoreDieRoll {
                source_name, text, ..
            }
            | DecisionRequest::ChooseStoredDieRolls {
                source_name, text, ..
            } => Some((source_name, text)),
            _ => None,
        }
    }

    /// Whether this request can be cancelled (e.g. undoing a cast or activation).
    pub fn cancellable(&self) -> bool {
        match self {
            DecisionRequest::ChooseTargets { cancellable, .. }
            | DecisionRequest::PayMana { cancellable, .. }
            | DecisionRequest::ChooseModes { cancellable, .. }
            | DecisionRequest::ChooseX { cancellable, .. }
            | DecisionRequest::ChooseDivision { cancellable, .. }
            | DecisionRequest::ChooseSacrifice { cancellable, .. }
            | DecisionRequest::ChooseCrew { cancellable, .. }
            | DecisionRequest::ChooseFace { cancellable, .. }
            | DecisionRequest::ChooseGraveyardCards { cancellable, .. } => *cancellable,
            _ => false,
        }
    }
}

/// One block: `blockers` creatures of a blocking pile block `attackers` creatures of an
/// attacking pile, spread evenly, so each of those attackers has `blockers / attackers` of them.
///
/// The blocks of one declaration each take their own attackers from a pile, so a blocking
/// pile can split over a pile of attackers in any way. A block with `with_block` takes no
/// attackers of its own: it blocks the same attackers as that earlier block of the
/// declaration, so creatures from several piles can block one attacker of a pile together.
/// A single attacker takes every block on it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct BlockAssignment {
    pub blocker: GroupId,
    pub blockers: Qty,
    pub attacker: GroupId,
    pub attackers: Qty,
    /// The index of an earlier block in the same declaration whose attackers this one blocks.
    #[serde(default)]
    pub with_block: Option<u32>,
}

/// View of a trigger group offered for APNAP ordering (rule 603.3b).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct TriggerGroupView {
    pub source_id: GroupId,
    pub source_name: String,
    pub ability_index: usize,
    pub qty: Qty,
    /// The text of the triggered ability itself, so that two triggers of one source can be told
    /// apart. It is the rules text line the ability came from, or a short description for an
    /// ability that has no printed text, such as a granted or delayed one.
    pub text: String,
}

/// An option presented to a player when choosing between replacement/prevention effects (rule 616.1).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct ReplacementOption {
    pub effect_id: u64,
    pub description: String,
    pub source_name: String,
    /// The permanent or object that generates the effect when it is on the table, so that the
    /// player picks it there (rule 616.1). Empty for an emblem or an effect of a resolved spell.
    #[serde(default)]
    pub source: Option<GroupId>,
}

/// A decision submitted by a player or sandbox tool.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(
    tag = "action",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
#[ts(export, rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Decision {
    /// A player concedes the game (rule 104.3a). Valid at any time for any seat still in the game.
    Concede {
        seat: usize,
    },
    Keep,
    Mulligan,
    LondonMulliganBottom {
        card_ids: Vec<GroupId>,
    },
    /// Stops casting the spell that is waiting for targets or payment, and undoes every mana
    /// ability activated for it, as if the cast never started.
    CancelCast,
    PassPriority,
    PlayLand {
        group_id: GroupId,
    },
    CastSpell {
        group_id: GroupId,
    },
    /// Takes the companion into the hand for {3} (rules 702.139a and 116.2g).
    TakeCompanion {
        group_id: GroupId,
    },
    /// Takes a special action of a permanent (rule 116.2).
    Special {
        group_id: GroupId,
        special: SpecialActionKind,
    },
    /// Picks the half of a Room an unlock or lock effect changes (rules 709.5f and 709.5g).
    ChooseDoor {
        door: usize,
    },
    ActivateAbility {
        group_id: GroupId,
        ability_index: usize,
        qty: Qty,
        color_choices: Option<Vec<(ManaColor, Qty)>>,
    },
    ChooseTargets {
        targets: Vec<TargetChoice>,
    },
    PayMana {
        auto: bool,
    },
    ChooseColorChoice {
        choices: Vec<(ManaColor, Qty)>,
    },
    ChooseFace {
        choice_index: usize,
    },
    /// Takes the card at this place of the list from outside the game (rule 108.3b).
    ChooseOutsideGameCard {
        choice_index: usize,
    },
    /// Reveals the card just drawn, or keeps it hidden (rule 121.9).
    RevealDrawnCard {
        reveal: bool,
    },
    DeclareAttackers {
        attacks: Vec<(GroupId, Qty, crate::combat::AttackTarget)>,
    },
    DeclareBlockers {
        blocks: Vec<BlockAssignment>,
    },
    /// One division for each attacker the request lists.
    AssignCombatDamage {
        assignments: Vec<DamageAssignment>,
    },
    Discard {
        card_ids: Vec<GroupId>,
    },
    CreateTokens {
        seat: usize,
        definition: TokenDef,
        qty: Qty,
    },
    MoveObjects {
        from_zone: crate::zone::ZoneId,
        to_zone: crate::zone::ZoneId,
        group_id: GroupId,
        qty: Qty,
    },
    SetLife {
        seat: usize,
        life: Qty,
    },
    /// Specifies the chosen order (indices into the request's groups list) to put triggers on the stack.
    OrderTriggers {
        order: Vec<usize>,
    },
    /// Chooses which replacement effect from the request's options to apply (rule 616.1).
    ChooseReplacement {
        option_index: usize,
    },
    /// Chooses modes for a modal spell or ability (rule 700.2).
    ChooseModes {
        modes: Vec<usize>,
    },
    /// Puts the cards at these positions in the first pile and the rest in the second (rule 700.3).
    SeparatePiles {
        first_pile: Vec<usize>,
    },
    /// Names the creatures of the party, one entry per creature (rule 700.8d).
    ChooseParty {
        creatures: Vec<GroupId>,
    },
    /// Gives each creature of each group a sector: 0 alpha, 1 beta, 2 gamma (rule 704.5u).
    ChooseSector {
        sectors: Vec<(GroupId, Vec<u8>)>,
    },
    /// Picks pile 0 or pile 1 (rule 700.3).
    ChoosePile {
        pile: usize,
    },
    /// Announces X value for a spell or ability (rule 107.3).
    ChooseX {
        x_value: Qty,
    },
    /// Divides the amount of a spell among its targets, one part for each (rule 601.2d).
    ChooseDivision {
        parts: Vec<u32>,
    },
    /// Chooses permanents to sacrifice for a sacrifice cost.
    ChooseSacrifice {
        choices: Vec<(GroupId, Qty)>,
    },
    /// Chooses the creatures to tap to crew a Vehicle.
    ChooseCrew {
        choices: Vec<(GroupId, Qty)>,
    },
    /// Says whether to do what a "you may" triggered ability offers.
    ChooseOptional {
        accept: bool,
    },
    /// Pays the ward cost or lets the spell or ability be countered (rule 702.21a).
    PayWard {
        pay: bool,
    },
    /// Pays the cost of an "unless you pay" effect, or lets the effect happen (rule 118.12).
    PayUnless {
        pay: bool,
    },
    /// Chooses the permanent a copy enters as, or `None` to enter as itself (rule 614.12).
    ChooseCopy {
        choice: Option<GroupId>,
    },
    /// The source of damage an effect asks for, a permanent or a spell on the stack
    /// (rule 609.7a).
    ChooseDamageSource {
        source: GroupId,
    },
    /// The cards a `ChooseGraveyardCards` request exiles: none, or any of its options
    /// (rule 614.13a).
    ChooseGraveyardCards {
        choices: Vec<GroupId>,
    },
    /// Picks one of the options of a `ChooseNamed` request, by its place in the list
    /// (rule 607.2d), or supplies `name` for open-ended card-name / creature-type choices
    /// (rules 201.4 and 205.3e).
    ChooseNamed {
        choice: usize,
        #[serde(default)]
        name: Option<String>,
    },
    /// The legendary permanent to keep: one object of this pile stays (rule 704.5j).
    ChooseLegend {
        keep: GroupId,
    },
    /// The permanent an Aura that is entering or turning face up enchants (rules 303.4f and
    /// 303.4k), or `None` to leave it unattached when that is allowed.
    ChooseAttachment {
        target: Option<GroupId>,
    },
    /// What a creature put onto the battlefield attacking, or one that reselects, attacks
    /// (rules 508.4 and 508.7).
    ChooseAttackTarget {
        target: crate::combat::AttackTarget,
    },
    /// The order of the cards put into a library together, top first (rule 401.4).
    OrderLibraryCards {
        order: Vec<GroupId>,
    },
    /// The sticker to put on an object, by its number (rule 123.3).
    ChooseSticker {
        sticker: u32,
    },
    /// The permanent that gets the sticker (rule 123.3).
    ChooseStickerTarget {
        target: GroupId,
    },
    /// How many words of the name come before a name sticker's word (rule 123.6b).
    ChooseStickerPosition {
        position: usize,
    },
    /// Answers a commander's move to the command zone: true puts it there (rules 903.9a, 903.9b).
    ChooseCommandZone {
        move_it: bool,
    },
    /// Begin recording a sequence of decisions for a loop shortcut (rule 733).
    StartRecording,
    /// Stop recording decisions.
    StopRecording,
    /// Replay the recorded sequence of decisions N times (rule 733).
    /// `times` may be very large (e.g. 10^30).
    RepeatRecorded {
        times: Qty,
    },
    /// The dungeon card to bring into the game, by card id (rule 309.2a).
    ChooseDungeon {
        card_id: String,
    },
    /// The room to move the venture marker into, an index into the rooms (rule 309.5a).
    ChooseRoom {
        room: usize,
    },
    /// Accepts a proposed shortcut (rule 733.2b).
    AcceptShortcut,
    /// Shortens a proposed shortcut to this many repeats (rule 733.2b).
    ShortenShortcut {
        times: Qty,
    },
    /// Calls heads or tails for a coin flip (rule 705.2).
    CallCoinFlip {
        side: mtg_ir::CoinSide,
    },
    /// Applies a die roll modifier (or `None` to skip this modifier phase) (rule 706.2).
    ModifyDieRoll {
        option_index: Option<usize>,
        die_index: usize,
    },
    /// Chooses which tied lowest die roll to ignore (rule 706.6).
    IgnoreDieRoll {
        die_index: usize,
    },
    /// Chooses which stored die rolls to reroll (rule 706.8b).
    ChooseStoredDieRolls {
        indices: Vec<usize>,
    },
    /// Exiles the opening hand and draws that many cards any time a mulligan could be taken
    /// (rule 103.5b).
    MulliganExileAndDraw {
        card_id: GroupId,
    },
    /// Takes an opening-hand action on `card_id`, or `None` when done (rule 103.6).
    OpeningHandAction {
        card_id: Option<GroupId>,
    },
}

impl Decision {
    /// Whether the decision answers a request of the game. Sandbox commands, recording a loop
    /// and conceding change the game beside the request, which stays the same.
    pub fn answers_request(&self) -> bool {
        !matches!(
            self,
            Decision::CreateTokens { .. }
                | Decision::MoveObjects { .. }
                | Decision::SetLife { .. }
                | Decision::StartRecording
                | Decision::StopRecording
                | Decision::Concede { .. }
        )
    }
}

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error, ts_rs::TS)]
#[ts(export, rename_all = "camelCase")]
pub enum DecisionError {
    #[error("{0}")]
    InvalidDecision(String),
    #[error("Invalid replacement choice")]
    InvalidReplacementChoice,
    #[error("Wrong player acted: expected {expected}, got {got}")]
    WrongPlayer { expected: usize, got: usize },
    #[error("Object not found: {0}")]
    ObjectNotFound(u64),
    #[error("Insufficient quantity")]
    InsufficientQuantity,
    #[error("Wrong seat")]
    WrongSeat,
    #[error("Zone error: {0}")]
    ZoneError(String),
    #[error("Game is already over")]
    GameAlreadyOver,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gid(n: u64) -> GroupId {
        GroupId(n)
    }

    /// Only the questions of casting a spell or activating an ability, which the cast
    /// checkpoint can undo, let the player cancel. Every other request is a mandatory choice.
    #[test]
    fn only_cast_steps_can_be_cancelled_when_the_engine_says_so() {
        let cast_steps = [
            DecisionRequest::ChooseTargets {
                seat: 0,
                spell_group_id: gid(1),
                targets: Vec::new(),
                legal_choices: Vec::new(),
                current: Vec::new(),
                cancellable: true,
                source_name: String::new(),
                text: String::new(),
                asked_for: None,
            },
            DecisionRequest::ChooseModes {
                seat: 0,
                spell_group_id: gid(1),
                min_modes: 1,
                max_modes: 1,
                modes: Vec::new(),
                legal_modes: Vec::new(),
                cancellable: true,
                allow_repeat: false,
                pawprint_budget: None,
                mode_pawprints: Vec::new(),
                mode_costs: Vec::new(),
            },
            DecisionRequest::ChooseX {
                seat: 0,
                spell_group_id: gid(1),
                min: Qty::ZERO,
                max: None,
                cancellable: true,
                source_name: String::new(),
                text: String::new(),
                pays_life: false,
            },
            DecisionRequest::ChooseDivision {
                seat: 0,
                spell_group_id: gid(1),
                total: 2,
                targets: Vec::new(),
                cancellable: true,
                source_name: String::new(),
                text: String::new(),
            },
            DecisionRequest::ChooseSacrifice {
                seat: 0,
                filter: mtg_ir::Filter::SelfRef,
                count: Qty::ONE,
                options: Vec::new(),
                cancellable: true,
                source_name: String::new(),
                text: String::new(),
            },
            DecisionRequest::ChooseCrew {
                seat: 0,
                vehicle: gid(1),
                power: 1,
                options: Vec::new(),
                cancellable: true,
            },
            DecisionRequest::ChooseFace {
                seat: 0,
                spell_group_id: gid(1),
                options: Vec::new(),
                cancellable: true,
            },
        ];
        for request in &cast_steps {
            assert!(request.cancellable(), "{request:?}");
        }
        // The same question is mandatory when the engine marks it so, as for a trigger or a copy.
        let mandatory_targets = DecisionRequest::ChooseTargets {
            seat: 0,
            spell_group_id: gid(1),
            targets: Vec::new(),
            legal_choices: Vec::new(),
            current: Vec::new(),
            cancellable: false,
            source_name: String::new(),
            text: String::new(),
            asked_for: None,
        };
        assert!(!mandatory_targets.cancellable());
    }

    #[test]
    fn mandatory_requests_are_never_cancellable() {
        let mandatory = [
            DecisionRequest::Mulligan {
                seat: 0,
                mulligan_count: 0,
                exile_and_draw_cards: None,
            },
            DecisionRequest::LondonMulliganBottom {
                seat: 0,
                count: 1,
                cards: Vec::new(),
            },
            DecisionRequest::OpeningHandActions {
                seat: 0,
                cards: Vec::new(),
            },
            DecisionRequest::Priority {
                seat: 0,
                actions: Vec::new(),
                blocked: Vec::new(),
                blocked_abilities: Vec::new(),
            },
            DecisionRequest::DiscardToHandSize {
                seat: 0,
                count: 1,
                cards: Vec::new(),
            },
            DecisionRequest::ChooseColorChoice {
                seat: 0,
                options: Vec::new(),
                amount: Qty::ONE,
                mode: ChoiceMode::Same,
            },
            DecisionRequest::DeclareAttackers {
                seat: 0,
                legal_attackers: Vec::new(),
                defenders: Vec::new(),
                attack_costs: Vec::new(),
            },
            DecisionRequest::DeclareBlockers {
                seat: 0,
                legal_blockers: Vec::new(),
                attackers: Vec::new(),
                block_cost: 0,
            },
            DecisionRequest::AssignCombatDamage {
                seat: 0,
                first_strike: false,
                choices: Vec::new(),
            },
            DecisionRequest::OrderTriggers {
                seat: 0,
                groups: Vec::new(),
            },
            DecisionRequest::ChooseOptional {
                seat: 0,
                ability: gid(1),
                source_name: String::new(),
                text: String::new(),
                skips_step: false,
            },
            DecisionRequest::ChooseDoor {
                seat: 0,
                group_id: gid(1),
                doors: vec![0, 1],
                unlock: true,
            },
            DecisionRequest::ChooseReplacement {
                seat: 0,
                event: crate::events::GameEvent {
                    kind: crate::events::GameEventKind::LifeChange {
                        player: 0,
                        delta: 1,
                    },
                    qty: Qty::ONE,
                },
                options: Vec::new(),
            },
            DecisionRequest::PayWard {
                seat: 0,
                spell: gid(1),
                ward_source: gid(2),
                cost: Vec::new(),
                source_name: String::new(),
                text: String::new(),
            },
            DecisionRequest::PayUnless {
                seat: 0,
                source: gid(1),
                cost: Vec::new(),
                source_name: String::new(),
                text: String::new(),
            },
            DecisionRequest::ChooseCopy {
                seat: 0,
                object: gid(1),
                candidates: Vec::new(),
                optional: true,
                source_name: String::new(),
                text: String::new(),
            },
            DecisionRequest::ChooseNamed {
                seat: 0,
                object: gid(1),
                options: Vec::new(),
                words: Vec::new(),
                choice_kind: None,
                source_name: String::new(),
                text: String::new(),
            },
            DecisionRequest::ChooseGraveyardCards {
                seat: 0,
                object: gid(1),
                options: Vec::new(),
                max: None,
                cost: false,
                cancellable: false,
                source_name: String::new(),
                text: String::new(),
            },
            DecisionRequest::GameOver(GameOver {
                winner: None,
                reason: String::new(),
            }),
        ];
        for request in &mandatory {
            assert!(!request.cancellable(), "{request:?}");
        }
    }
}

/// A sticker a player may choose, as the table shows it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct StickerOption {
    pub sticker: mtg_ir::sticker::StickerDef,
    /// Whether the player can pay the ticket cost now (rule 123.3c).
    pub affordable: bool,
}
