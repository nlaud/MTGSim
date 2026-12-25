use crate::catalog::TokenDef;
use crate::combat::{DamageAssignment, DamageChoice};
use crate::mana_pool::ManaPool;
use crate::object::{GroupId, TargetChoice};
use crate::qty::Qty;
use mtg_ir::mana::{ManaColor, ManaCost};
use mtg_ir::mana_production::ChoiceMode;
use mtg_ir::target::TargetSpec;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum LibraryArrangeKind {
    Scry,
    Surveil,
    Fateseal,
    Explore,
    Clash,
    Reorder,
    ReorderBottom,
}

impl LibraryArrangeKind {
    pub fn keeps_cards_together(self) -> bool {
        matches!(self, Self::Reorder | Self::ReorderBottom)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct LibraryCardView {
    pub group_id: GroupId,
    pub card_id: String,
    pub name: String,
    pub selectable: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
#[ts(export, rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum LibraryPickPurpose {
    Search {
        dest: mtg_ir::zone::ZoneKind,
        tapped: bool,
        reveal: bool,
        shuffle: bool,
    },
    Look {
        chosen_to: mtg_ir::zone::ZoneKind,
        rest_to: mtg_ir::LibraryRestDest,
        reveal: bool,
        reveal_all: bool,
        #[serde(default)]
        face_down: bool,
    },
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase", rename_all_fields = "camelCase")]
#[ts(export, rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum GraveyardCardsPurpose {
    #[default]
    Exile,
    Dredge {
        mills: Vec<u32>,
    },
    Delve,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum HandCardsPurpose {
    Amplify,
    Splice,
    Discard,
    Reveal,
    Exile,
    AuraSwap,
    DiscardToLibrary,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
#[ts(export, rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum PermanentPickPurpose {
    Populate,
    Exploit,
    Encode,
    Enlist { by: GroupId },
    Explore,
    Connive,
    RingBearer,
    ForageFood,
    Offering,
    Emerge,
    Harmonize { may_decline: bool },
    Champion,
    UmbraArmor,
    Soulbond,
    ReturnToHand { count: u32 },
    Tap { count: u32 },
    Blight { count: u32 },
    JaceToken { count: u32 },
    Bolster { count: u32 },
    Amass { subtype: String, count: u32 },
    PutCounters,
    Exile,
    Affect,
}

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
    PlayLand {
        group_id: GroupId,
    },
    CastSpell {
        group_id: GroupId,
    },
    TakeCompanion {
        group_id: GroupId,
    },
    Special {
        group_id: GroupId,
        action: SpecialActionKind,
    },
    ActivateAbility {
        group_id: GroupId,
        ability_index: usize,
        qty: Qty,
        /// True for a mana ability (rule 605), which never needs a decision from the player.
        is_mana_ability: bool,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
#[ts(export, rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum SpecialActionKind {
    /// Pays the unlock cost of a locked half of a Room (rule 709.5e).
    UnlockDoor {
        #[ts(as = "usize")]
        door: crate::room::Door,
    },
    TurnFaceUp {
        #[serde(default)]
        cost: usize,
    },
    UseAbility {
        ability_index: usize,
    },
    EndEffect,
    Suspend {
        option: usize,
    },
    Foretell,
    Plot {
        option: usize,
    },
}

/// Why a card in the hand cannot be played or cast now. The variants are in the order the
/// checks run, from the thing that stands furthest from legal to the one nearest to it, so for
/// a card with two faces the greatest reason is the one of the face that came closest.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum CastBlock {
    SplitSecond,
    Prohibited,
    WrongTiming,
    ForetoldThisTurn,
    PlottedThisTurn,
    WarpedThisTurn,
    LandAlreadyPlayed,
    NeedsLegend,
    NotEnoughMana,
    NoLegalModes,
    NoLegalTargets,
    CannotPayCost,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum AbilityBlock {
    SplitSecond,
    Prohibited,
    WrongTiming,
    OncePerTurn,
    AlreadyUsed,
    ConditionNotMet,
    Tapped,
    SummoningSick,
    NotEnoughLoyalty,
    NotEnoughMana,
    NotEnoughCrewPower,
    CannotPayCost,
    NoLegalTargets,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct BlockedAbility {
    pub group_id: GroupId,
    pub ability_index: usize,
    pub reason: AbilityBlock,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct BlockedCard {
    pub group_id: GroupId,
    pub reason: CastBlock,
}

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
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        exile_and_draw_cards: Option<Vec<GroupId>>,
    },
    LondonMulliganBottom {
        seat: usize,
        count: usize,
        cards: Vec<GroupId>,
    },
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
        #[serde(default)]
        cancellable: bool,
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
        remaining: ManaCost,
        can_auto_pay: bool,
        mana_abilities: Vec<PriorityAction>,
        #[serde(default)]
        convoke: Vec<GroupId>,
        #[serde(default)]
        payable_with_life: Vec<ManaColor>,
        #[serde(default)]
        cancellable: bool,
    },
    ChooseColorChoice {
        seat: usize,
        options: Vec<ManaColor>,
        amount: Qty,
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
        #[serde(default)]
        band_rules: Vec<crate::keywords::BandRule>,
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
    AssignCombatDamage {
        seat: usize,
        first_strike: bool,
        choices: Vec<DamageChoice>,
    },
    OrderTriggers {
        seat: usize,
        groups: Vec<TriggerGroupView>,
    },
    ChooseReplacement {
        seat: usize,
        event: crate::events::GameEvent,
        options: Vec<ReplacementOption>,
    },
    ChooseModes {
        seat: usize,
        spell_group_id: GroupId,
        min_modes: usize,
        max_modes: usize,
        modes: Vec<String>,
        #[serde(default)]
        legal_modes: Vec<usize>,
        #[serde(default)]
        cancellable: bool,
        #[serde(default)]
        allow_repeat: bool,
        #[serde(default)]
        pawprint_budget: Option<u32>,
        /// The pawprint symbols of each mode, empty when no mode has any.
        #[serde(default)]
        mode_pawprints: Vec<u32>,
        /// The mana each mode adds to the cost of the spell, as text, empty when none does
        /// (rule 700.2h).
        #[serde(default)]
        mode_costs: Vec<String>,
        #[serde(default)]
        escalate: Vec<mtg_ir::cost::Cost>,
    },
    /// A player separates revealed cards into two piles (rule 700.3). The answer names the
    /// cards of the first pile by position, and the rest make up the second pile.
    SeparatePiles {
        seat: usize,
        cards: Vec<crate::piles::PileCard>,
    },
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
    /// 709.5g). `doors` are the halves that can be chosen.
    ChooseDoor {
        seat: usize,
        group_id: GroupId,
        #[ts(as = "Vec<usize>")]
        doors: Vec<crate::room::Door>,
        unlock: bool,
    },
    ChoosePile {
        seat: usize,
        piles: Vec<Vec<crate::piles::PileCard>>,
        purpose: crate::piles::PilePurpose,
    },
    ChooseX {
        seat: usize,
        spell_group_id: GroupId,
        min: Qty,
        max: Option<Qty>,
        #[serde(default)]
        cancellable: bool,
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
        #[serde(default)]
        assists: Option<usize>,
    },
    /// Division of an amount among the targets of a spell as it is cast: damage or counters
    /// split so that each target gets at least 1 (rule 601.2d).
    ChooseDivision {
        seat: usize,
        spell_group_id: GroupId,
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
    ChooseSacrifice {
        seat: usize,
        filter: mtg_ir::Filter,
        count: Qty,
        #[serde(default)]
        up_to: bool,
        #[serde(default)]
        materials_at_least: Option<u32>,
        options: Vec<(GroupId, Qty)>,
        #[serde(default)]
        cancellable: bool,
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
        keyword: mtg_ir::KeywordId,
        power: u32,
        options: Vec<(GroupId, Qty, i32)>,
        #[serde(default)]
        cancellable: bool,
    },
    ChooseOptional {
        seat: usize,
        ability: GroupId,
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
    ChooseOutsideGameCard {
        seat: usize,
        cards: Vec<crate::outside_game::OutsideCardOption>,
    },
    RevealDrawnCard {
        seat: usize,
        group: GroupId,
        miracle: Vec<mtg_ir::cost::Cost>,
    },
    ChooseFace {
        seat: usize,
        spell_group_id: GroupId,
        options: Vec<FaceOption>,
        #[serde(default)]
        cancellable: bool,
    },
    PayWard {
        seat: usize,
        spell: GroupId,
        ward_source: GroupId,
        cost: Vec<mtg_ir::cost::Cost>,
        #[serde(default)]
        source_name: String,
        /// The rules text of the spell or ability that asks, one ability or chosen mode a line.
        /// Empty when unknown.
        #[serde(default)]
        text: String,
    },
    PayUnless {
        seat: usize,
        source: GroupId,
        cost: Vec<mtg_ir::cost::Cost>,
        #[serde(default)]
        if_paid: bool,
        #[serde(default)]
        or_sacrifice_source: bool,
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
        #[serde(default)]
        may_decline: bool,
    },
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
    ChooseCommandZone {
        seat: usize,
        object: GroupId,
        commander: crate::object::CommanderId,
        /// The zone it is in now, or is about to go to when it would go to a hand or library.
        zone: crate::zone::ZoneId,
    },
    ShortcutProposal {
        seat: usize,
        proposer: usize,
        times: Qty,
        shortened: bool,
    },
    ChooseCopy {
        seat: usize,
        object: GroupId,
        candidates: Vec<GroupId>,
        #[serde(default)]
        optional: bool,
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
    ArrangeLibraryTop {
        seat: usize,
        library_owner: usize,
        arrange_kind: LibraryArrangeKind,
        cards: Vec<LibraryCardView>,
        #[serde(default)]
        source_name: String,
        #[serde(default)]
        text: String,
    },
    ChooseLibraryCards {
        seat: usize,
        library_owner: usize,
        purpose: LibraryPickPurpose,
        cards: Vec<LibraryCardView>,
        min: usize,
        max: usize,
        #[serde(default)]
        description: String,
        #[serde(default)]
        source_name: String,
        #[serde(default)]
        text: String,
    },
    ChooseBehold {
        seat: usize,
        quality: String,
        options: Vec<GroupId>,
        or_pay: Option<ManaCost>,
        cancellable: bool,
        #[serde(default)]
        source_name: String,
        #[serde(default)]
        text: String,
    },
    ChooseHandCards {
        seat: usize,
        object: GroupId,
        options: Vec<GroupId>,
        min: u32,
        max: Option<u32>,
        purpose: HandCardsPurpose,
        cancellable: bool,
        source_name: String,
        text: String,
    },
    ChooseProliferate {
        seat: usize,
        permanent_options: Vec<(GroupId, Qty)>,
        player_options: Vec<usize>,
        #[serde(default)]
        source_name: String,
        #[serde(default)]
        text: String,
    },
    ChoosePermanent {
        seat: usize,
        purpose: PermanentPickPurpose,
        options: Vec<GroupId>,
        #[serde(default)]
        cancellable: bool,
        #[serde(default)]
        source_name: String,
        #[serde(default)]
        text: String,
    },
    ChooseExert {
        seat: usize,
        options: Vec<GroupId>,
    },
    ChoosePlayer {
        seat: usize,
        options: Vec<usize>,
        #[serde(default)]
        assists: bool,
        #[serde(default)]
        gift: Option<mtg_ir::Gift>,
        #[serde(default)]
        cancellable: bool,
        #[serde(default)]
        source_name: String,
        #[serde(default)]
        text: String,
    },
    ChooseVote {
        seat: usize,
        options: Vec<String>,
        optional: bool,
        votes_so_far: Vec<(usize, String)>,
        #[serde(default)]
        source_name: String,
        #[serde(default)]
        text: String,
    },
    ChooseEffectOption {
        seat: usize,
        title: String,
        options: Vec<String>,
        #[serde(default)]
        cancellable: bool,
        #[serde(default)]
        source_name: String,
        #[serde(default)]
        text: String,
    },
    ChooseTimeTravel {
        seat: usize,
        options: Vec<(GroupId, bool)>,
        #[serde(default)]
        source_name: String,
        #[serde(default)]
        text: String,
    },
    ChooseOptionalCosts {
        seat: usize,
        spell_group_id: GroupId,
        mana: ManaCost,
        options: Vec<crate::optional_costs::OptionalCost>,
        may_decline: bool,
        one_only: bool,
        cancellable: bool,
        #[serde(default)]
        source_name: String,
        #[serde(default)]
        text: String,
    },
    ChooseWaterbend {
        seat: usize,
        cost: ManaCost,
        options: Vec<(GroupId, Qty)>,
        cancellable: bool,
        #[serde(default)]
        source_name: String,
        #[serde(default)]
        text: String,
    },
    ChooseDamageSource {
        seat: usize,
        options: Vec<GroupId>,
        #[serde(default)]
        source_name: String,
        /// The rules text of the spell or ability that asks, one ability or chosen mode a line.
        #[serde(default)]
        text: String,
    },
    ChooseNamed {
        seat: usize,
        object: GroupId,
        options: Vec<mtg_ir::ChosenValue>,
        /// The words of a choice between words, in the order of the options (rule 607.2f).
        #[serde(default)]
        words: Vec<String>,
        #[serde(default)]
        choice_kind: Option<mtg_ir::NamedChoiceKind>,
        #[serde(default)]
        source_name: String,
        /// The rules text of the spell or ability that asks, one ability or chosen mode a line.
        /// Empty when unknown.
        #[serde(default)]
        text: String,
    },
    ChooseGraveyardCards {
        seat: usize,
        object: GroupId,
        options: Vec<GroupId>,
        /// The most cards that can be chosen. Any number when there is none.
        #[serde(default)]
        max: Option<u32>,
        #[serde(default)]
        min_mana_value: u32,
        #[serde(default)]
        min_cards: u32,
        /// The cards are a cost of the spell being cast, not part of a permanent entering.
        #[serde(default)]
        cost: bool,
        #[serde(default)]
        purpose: GraveyardCardsPurpose,
        #[serde(default)]
        cancellable: bool,
        #[serde(default)]
        source_name: String,
        /// The rules text of the spell or ability that asks, one ability or chosen mode a line.
        /// Empty when unknown.
        #[serde(default)]
        text: String,
    },
    CallCoinFlip {
        seat: usize,
        #[serde(default)]
        source_name: String,
        #[serde(default)]
        text: String,
    },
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
    IgnoreDieRoll {
        seat: usize,
        rolls: Vec<(u32, i32)>,
        tied_indices: Vec<usize>,
        #[serde(default)]
        source_name: String,
        #[serde(default)]
        text: String,
    },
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
    pub keyword_cast: Option<crate::card_abilities::KeywordCast>,
    #[serde(default)]
    pub is_alternative: bool,
    #[serde(default)]
    pub is_face_down: bool,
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
    #[serde(default)]
    pub unaffordable: bool,
}

/// The list of card names or creature types to choose from depends on the card database, so a
/// recorded choice says the name and not only its place in the list.
pub(crate) fn name_to_record(
    value: &mtg_ir::ChosenValue,
    choice_kind: Option<&mtg_ir::NamedChoiceKind>,
) -> Option<String> {
    match (choice_kind?, value) {
        (mtg_ir::NamedChoiceKind::CardName { .. }, mtg_ir::ChosenValue::CardName { name, .. })
        | (
            mtg_ir::NamedChoiceKind::CreatureType,
            mtg_ir::ChosenValue::CreatureType {
                creature_type: name,
            },
        ) => Some(name.clone()),
        _ => None,
    }
}

impl DecisionRequest {
    /// The answers to a question for a name or a value: one for each option.
    pub fn named_choices(&self) -> Vec<Decision> {
        let DecisionRequest::ChooseNamed {
            options,
            choice_kind,
            ..
        } = self
        else {
            return Vec::new();
        };
        options
            .iter()
            .enumerate()
            .map(|(choice, value)| Decision::ChooseNamed {
                choice,
                name: name_to_record(value, choice_kind.as_ref()),
            })
            .collect()
    }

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
            DecisionRequest::ArrangeLibraryTop { seat, .. } => Some(*seat),
            DecisionRequest::ChooseLibraryCards { seat, .. } => Some(*seat),
            DecisionRequest::ChooseBehold { seat, .. }
            | DecisionRequest::ChooseHandCards { seat, .. } => Some(*seat),
            DecisionRequest::ChooseProliferate { seat, .. } => Some(*seat),
            DecisionRequest::ChoosePermanent { seat, .. } => Some(*seat),
            DecisionRequest::ChooseExert { seat, .. } => Some(*seat),
            DecisionRequest::ChoosePlayer { seat, .. } => Some(*seat),
            DecisionRequest::ChooseVote { seat, .. } => Some(*seat),
            DecisionRequest::ChooseEffectOption { seat, .. } => Some(*seat),
            DecisionRequest::ChooseTimeTravel { seat, .. } => Some(*seat),
            DecisionRequest::ChooseWaterbend { seat, .. } => Some(*seat),
            DecisionRequest::ChooseOptionalCosts { seat, .. } => Some(*seat),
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
            }
            | DecisionRequest::ArrangeLibraryTop {
                source_name, text, ..
            }
            | DecisionRequest::ChooseLibraryCards {
                source_name, text, ..
            }
            | DecisionRequest::ChooseBehold {
                source_name, text, ..
            }
            | DecisionRequest::ChooseHandCards {
                source_name, text, ..
            }
            | DecisionRequest::ChooseProliferate {
                source_name, text, ..
            }
            | DecisionRequest::ChoosePermanent {
                source_name, text, ..
            }
            | DecisionRequest::ChoosePlayer {
                source_name, text, ..
            }
            | DecisionRequest::ChooseVote {
                source_name, text, ..
            }
            | DecisionRequest::ChooseEffectOption {
                source_name, text, ..
            }
            | DecisionRequest::ChooseTimeTravel {
                source_name, text, ..
            }
            | DecisionRequest::ChooseOptionalCosts {
                source_name, text, ..
            }
            | DecisionRequest::ChooseWaterbend {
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

    pub fn cancellable(&self) -> bool {
        match self {
            DecisionRequest::ChooseTargets { cancellable, .. }
            | DecisionRequest::PayMana { cancellable, .. }
            | DecisionRequest::ChooseModes { cancellable, .. }
            | DecisionRequest::ChooseX { cancellable, .. }
            | DecisionRequest::ChoosePlayer { cancellable, .. }
            | DecisionRequest::ChooseDivision { cancellable, .. }
            | DecisionRequest::ChooseSacrifice { cancellable, .. }
            | DecisionRequest::ChooseCrew { cancellable, .. }
            | DecisionRequest::ChooseWaterbend { cancellable, .. }
            | DecisionRequest::ChooseHandCards { cancellable, .. }
            | DecisionRequest::ChooseOptionalCosts { cancellable, .. }
            | DecisionRequest::ChooseFace { cancellable, .. }
            | DecisionRequest::ChooseEffectOption { cancellable, .. }
            | DecisionRequest::ChoosePermanent { cancellable, .. }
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

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct ReplacementOption {
    pub description: String,
    pub source_name: String,
    /// The permanent or object that generates the effect when it is on the table, so that the
    /// player picks it there (rule 616.1). Empty for an emblem or an effect of a resolved spell.
    #[serde(default)]
    pub source: Option<GroupId>,
}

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
    TakeCompanion {
        group_id: GroupId,
    },
    Special {
        group_id: GroupId,
        special: SpecialActionKind,
    },
    ChooseDoor {
        #[ts(as = "usize")]
        door: crate::room::Door,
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
    ConvokeWith {
        group_id: GroupId,
    },
    PayMana {
        auto: bool,
    },
    PaySymbolWithLife {
        color: ManaColor,
    },
    ChooseColorChoice {
        choices: Vec<(ManaColor, Qty)>,
    },
    ChooseFace {
        choice_index: usize,
    },
    ChooseOutsideGameCard {
        choice_index: usize,
    },
    RevealDrawnCard {
        reveal: bool,
    },
    DeclareAttackers {
        attacks: Vec<(GroupId, Qty, crate::combat::AttackTarget)>,
        #[serde(default)]
        bands: Vec<Vec<usize>>,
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
    ChooseReplacement {
        option_index: usize,
    },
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
    /// Gives each creature of each group a sector (rule 704.5u).
    ChooseSector {
        #[ts(as = "Vec<(GroupId, Vec<u8>)>")]
        sectors: Vec<(GroupId, Vec<crate::sectors::Sector>)>,
    },
    /// Picks pile 0 or pile 1 (rule 700.3).
    ChoosePile {
        pile: usize,
    },
    ChooseX {
        x_value: Qty,
    },
    /// Divides the amount of a spell among its targets, one part for each (rule 601.2d).
    ChooseDivision {
        parts: Vec<u32>,
    },
    ChooseSacrifice {
        choices: Vec<(GroupId, Qty)>,
    },
    ChooseCrew {
        choices: Vec<(GroupId, Qty)>,
    },
    ChooseOptional {
        accept: bool,
    },
    PayWard {
        pay: bool,
    },
    PayUnless {
        pay: bool,
    },
    /// Chooses the permanent a copy enters as, or `None` to enter as itself (rule 614.12).
    ChooseCopy {
        choice: Option<GroupId>,
    },
    ChooseDamageSource {
        source: GroupId,
    },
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
    ChooseAttackTarget {
        target: crate::combat::AttackTarget,
    },
    /// The order of the cards put into a library together, top first (rule 401.4).
    OrderLibraryCards {
        order: Vec<GroupId>,
    },
    ArrangeLibraryTop {
        top: Vec<GroupId>,
        other: Vec<GroupId>,
    },
    ChooseLibraryCards {
        chosen: Vec<GroupId>,
    },
    ChooseBehold {
        choice: Option<GroupId>,
    },
    ChooseHandCards {
        choices: Vec<GroupId>,
    },
    ChooseProliferate {
        permanents: Vec<(GroupId, Qty)>,
        players: Vec<usize>,
    },
    ChoosePermanent {
        choice: GroupId,
    },
    ChooseExert {
        chosen: Vec<(GroupId, Qty)>,
    },
    ChoosePlayer {
        choice: usize,
    },
    ChooseVote {
        choice: Option<usize>,
    },
    ChooseEffectOption {
        choice: usize,
    },
    ChooseTimeTravel {
        choices: Vec<(GroupId, bool)>,
    },
    ChooseOptionalCosts {
        times: Vec<u32>,
    },
    ChooseWaterbend {
        choices: Vec<(GroupId, Qty)>,
    },
    /// The sticker to put on an object, by its number (rule 123.3).
    ChooseSticker {
        sticker: Option<u32>,
    },
    ChooseStickerTarget {
        target: GroupId,
    },
    /// How many words of the name come before a name sticker's word (rule 123.6b).
    ChooseStickerPosition {
        position: usize,
    },
    ChooseCommandZone {
        move_it: bool,
    },
    StartRecording,
    StopRecording,
    RepeatRecorded {
        times: Qty,
    },
    ChooseDungeon {
        card_id: String,
    },
    /// The room to move the venture marker into, an index into the rooms (rule 309.5a).
    ChooseRoom {
        room: usize,
    },
    AcceptShortcut,
    ShortenShortcut {
        times: Qty,
    },
    CallCoinFlip {
        side: mtg_ir::CoinSide,
    },
    /// Applies a die roll modifier (or `None` to skip this modifier phase) (rule 706.2).
    ModifyDieRoll {
        option_index: Option<usize>,
        die_index: usize,
    },
    IgnoreDieRoll {
        die_index: usize,
    },
    ChooseStoredDieRolls {
        indices: Vec<usize>,
    },
    MulliganExileAndDraw {
        card_id: GroupId,
    },
    /// Takes an opening-hand action on `card_id`, or `None` when done (rule 103.6).
    OpeningHandAction {
        card_id: Option<GroupId>,
    },
}

impl Decision {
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
                escalate: Vec::new(),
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
                assists: None,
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
                up_to: false,
                materials_at_least: None,
                options: Vec::new(),
                cancellable: true,
                source_name: String::new(),
                text: String::new(),
            },
            DecisionRequest::ChooseCrew {
                seat: 0,
                vehicle: gid(1),
                keyword: mtg_ir::KeywordId::Crew,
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
                band_rules: Vec::new(),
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
                doors: crate::room::Door::BOTH.to_vec(),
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
                if_paid: false,
                or_sacrifice_source: false,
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
                min_mana_value: 0,
                min_cards: 0,
                cost: false,
                purpose: GraveyardCardsPurpose::Exile,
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

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct StickerOption {
    pub sticker: mtg_ir::sticker::StickerDef,
    pub affordable: bool,
}
