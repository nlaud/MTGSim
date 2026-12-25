use crate::catalog::TokenDef;
use crate::continuous::EffectId;
use crate::qty::Qty;
use crate::zone::ObjectSnapshot;
use mtg_ir::obj_ref::CounterKind;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

/// A sticker on an object. A name sticker remembers how many words of the name came before it
/// (rule 123.6c).
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct PlacedSticker {
    pub sticker: mtg_ir::sticker::StickerDef,
    pub position: usize,
    #[serde(default)]
    #[ts(skip)]
    pub stamp: Stamp,
}

impl ObjectState {
    pub(crate) fn named_player(&self, player: &mtg_ir::PlayerRef) -> Option<usize> {
        match (player, &self.chosen) {
            (mtg_ir::PlayerRef::Enchanted, _) => self.attached_to_player,
            (mtg_ir::PlayerRef::DefendingPlayer(mtg_ir::ObjRef::Source), _) => self.last_defender,
            (mtg_ir::PlayerRef::Chosen, Some(mtg_ir::ChosenValue::Player { seat })) => Some(*seat),
            _ => None,
        }
    }

    pub(crate) fn add_stickers(&mut self, stickers: Vec<PlacedSticker>) {
        self.stickers.extend(stickers);
        self.stickers.sort_by_key(|placed| placed.stamp.0);
        for placed in &mut self.stickers {
            placed.stamp = Stamp::UNSTAMPED;
        }
    }
}

/// The timestamp of the keyword counters of one kind on a permanent, and how many there were
/// when it was given (rule 613.7k).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CounterStamp {
    pub keyword: mtg_ir::keyword::KeywordId,
    pub count: Qty,
    pub stamp: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Timestamps {
    pub object: Stamp,
    pub counters: Vec<CounterStamp>,
}

impl Timestamps {
    pub fn counter(&self, keyword: mtg_ir::keyword::KeywordId) -> Option<&CounterStamp> {
        self.counters.iter().find(|e| e.keyword == keyword)
    }

    pub fn await_new(&mut self) {
        self.object = Stamp::UNSTAMPED;
    }
}

#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, ts_rs::TS,
)]
#[ts(export)]
pub struct PlayerId(pub usize);

impl From<usize> for PlayerId {
    #[inline]
    fn from(id: usize) -> Self {
        PlayerId(id)
    }
}

impl fmt::Display for PlayerId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Seat({})", self.0)
    }
}

#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, ts_rs::TS,
)]
#[ts(export)]
pub struct GroupId(#[ts(type = "number")] pub u64);

#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, ts_rs::TS,
)]
#[ts(export)]
pub struct CommanderId(pub usize);

impl From<usize> for CommanderId {
    #[inline]
    fn from(id: usize) -> Self {
        CommanderId(id)
    }
}

impl fmt::Display for CommanderId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Commander({})", self.0)
    }
}

impl From<u64> for GroupId {
    #[inline]
    fn from(id: u64) -> Self {
        GroupId(id)
    }
}

impl fmt::Display for GroupId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Group({})", self.0)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum AbilityKind {
    Activated,
    Triggered,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct AbilityOnStack {
    pub source_group_id: GroupId,
    #[serde(default)]
    pub source_card_id: Option<String>,
    #[serde(default)]
    pub source_snapshot: Option<Box<ObjectSnapshot>>,
    #[serde(default)]
    pub ability_index: Option<usize>,
    #[serde(default)]
    pub ability: Option<mtg_ir::Ability>,
    pub kind: AbilityKind,
    pub controller: PlayerId,
    #[serde(default)]
    pub targets: Vec<TargetChoice>,
    #[serde(default)]
    pub chosen_modes: Vec<usize>,
    #[serde(default)]
    pub x_value: Option<Qty>,
    /// The object that granted this ability, when the ability names it (rule 201.5a).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub granter: Option<crate::granter::Granter>,
    /// The copy effect that gave this ability when it came from a copy (rule 707.7).
    #[serde(default)]
    #[ts(skip)]
    pub copy_link: Option<u64>,
    #[serde(default)]
    #[ts(skip)]
    pub joins_attack: Option<crate::combat::AttackTarget>,
    #[serde(default)]
    #[ts(skip)]
    pub stationed_by: Option<GroupId>,
    #[serde(default)]
    pub effects: Vec<mtg_ir::Effect>,
    #[serde(default)]
    pub trigger_context: Option<crate::events::TriggerContext>,
}

/// The pair of linked abilities that exiled a card (rules 406.6 and 607.5).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ExileLink {
    /// The object whose ability exiled the card.
    pub source: GroupId,
    /// The object that granted that ability, when another object granted it.
    #[serde(default)]
    pub grant: Option<GroupId>,
    /// The copy effect that created that pair of linked abilities (rule 707.7).
    #[serde(default)]
    pub copy: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[serde(tag = "kind", content = "value", rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum ObjectKind {
    Card(String),
    Token(TokenDef),
    Ability(AbilityOnStack),
}

#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, ts_rs::TS,
)]
#[serde(tag = "kind", content = "value", rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum TargetChoice {
    Object(GroupId),
    Player(PlayerId),
    Skipped,
}

impl TargetChoice {
    pub fn is_chosen(&self) -> bool {
        *self != Self::Skipped
    }
}

#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
#[serde(transparent)]
pub struct Stamp(pub u64);

impl Stamp {
    pub const UNSTAMPED: Self = Self(0);

    pub fn is_unstamped(self) -> bool {
        self.0 == 0
    }
}

/// The full state that decides whether two objects are identical.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct Paired {
    pub with: GroupId,
    pub seat: usize,
    pub number: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Devoured {
    pub card_types: Vec<mtg_ir::card_type::CardType>,
    pub subtypes: Vec<String>,
    pub qty: Qty,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct ObjectState {
    pub kind: ObjectKind,
    pub owner: PlayerId,
    pub controller: PlayerId,
    pub tapped: bool,
    pub face_down: bool,
    pub summoning_sick: bool,
    /// Another player's effect controls this permanent, so it became summoning sick the moment
    /// control changed (rule 302.6).
    #[serde(default)]
    #[ts(skip)]
    pub control_shifted: bool,
    /// The player who exiled this card face down and may look at it there (rule 601.3f).
    #[serde(default)]
    #[ts(skip)]
    pub face_down_viewers: Vec<PlayerId>,
    /// For the full view only: the object whose art this permanent shows when it copies
    /// another. The game never sets it on a real object.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub art_source: Option<crate::copy::ArtSource>,
    pub counters: BTreeMap<CounterKind, Qty>,
    /// The stickers on this object, in the order they were put on (rule 123).
    #[serde(default)]
    pub stickers: Vec<PlacedSticker>,
    pub marked_damage: i32,
    pub deathtouch_damage: bool,
    #[serde(default)]
    pub regeneration_shields: u32,
    #[serde(default)]
    pub applied_effects: Vec<EffectId>,
    pub targets: Vec<TargetChoice>,
    pub attacking: Option<crate::combat::AttackTarget>,
    #[serde(default)]
    pub band: Option<u32>,
    /// The seat of the defending player this creature attacked this combat, kept after it
    /// leaves combat (rule 508.5).
    #[serde(default)]
    #[ts(skip)]
    pub last_defender: Option<usize>,
    #[serde(default)]
    #[ts(skip)]
    pub unblocked: bool,
    /// An effect required this creature to attack when attackers were declared (rule 506.7).
    #[serde(default)]
    #[ts(skip)]
    pub had_to_attack: bool,
    #[serde(default)]
    #[ts(skip)]
    pub echo_upkeep: Option<u64>,
    /// The creature had first strike or double strike as the first-strike combat damage step
    /// of this combat began (rule 510.4).
    #[serde(default)]
    #[ts(skip)]
    pub struck_first: bool,
    pub blocking: Option<GroupId>,
    #[serde(default)]
    pub attached_to: Option<GroupId>,
    #[serde(default)]
    pub attached_to_player: Option<usize>,
    #[serde(default)]
    pub protector: Option<usize>,
    #[serde(default)]
    #[ts(as = "Option<u8>")]
    pub sector: Option<crate::sectors::Sector>,
    /// A Siege battle whose defeat has been announced and that waits for its triggered
    /// abilities to leave the stack (rule 704.5v).
    #[serde(default)]
    pub defeated: bool,
    #[serde(default)]
    pub activations_this_turn: BTreeMap<usize, u32>,
    #[serde(default)]
    pub loyalty_activated_this_turn: bool,
    #[serde(default)]
    #[ts(skip)]
    pub attacked_this_turn: bool,
    #[serde(default)]
    pub triggers_this_turn: BTreeMap<usize, u32>,
    #[serde(default)]
    pub is_copy: bool,
    #[serde(default)]
    pub chosen_modes: Vec<usize>,
    #[serde(default)]
    pub x_value: Option<Qty>,
    /// How a spell's divided amount is split among its targets, one part per target
    /// (rule 601.2d).
    #[serde(default)]
    pub division: Vec<u32>,
    #[serde(default)]
    pub cast_for: Option<mtg_ir::KeywordId>,
    #[serde(default)]
    pub cast_from_hand: bool,
    #[serde(default)]
    pub optional_costs_paid: Vec<crate::optional_costs::PaidCost>,
    #[serde(default)]
    pub spliced: Vec<crate::keywords::splice::SplicedCard>,
    #[serde(default)]
    pub additional_cost_paid: Option<mtg_ir::KeywordAction>,
    #[serde(default)]
    #[ts(skip)]
    pub colors_spent: BTreeSet<mtg_ir::mana::Color>,
    #[serde(default)]
    #[ts(skip)]
    pub spells_cast_before: u32,
    #[serde(default)]
    #[ts(skip)]
    pub convoke_mark: Option<GroupId>,
    #[serde(default)]
    #[ts(skip)]
    pub phyrexian_paid_with_life: u32,
    #[serde(default)]
    #[ts(skip)]
    pub mana_spent: u64,
    #[serde(default)]
    #[ts(skip)]
    pub convoked: BTreeSet<GroupId>,
    #[serde(default)]
    #[ts(skip)]
    pub crewed: BTreeSet<GroupId>,
    #[serde(default)]
    #[ts(skip)]
    pub crewed_as: BTreeSet<GroupId>,
    #[serde(default)]
    pub saddled: bool,
    #[serde(default)]
    #[ts(skip)]
    pub saddled_as: BTreeSet<GroupId>,
    #[serde(default)]
    #[ts(skip)]
    pub only_once_used: BTreeMap<usize, u32>,
    #[serde(default)]
    #[ts(skip)]
    pub entered_this_turn: bool,
    #[serde(default)]
    #[ts(skip)]
    pub current_face: usize,
    #[serde(default)]
    pub monstrous: bool,
    #[serde(default)]
    pub renowned: bool,
    pub paired: Option<Paired>,
    #[serde(default)]
    #[ts(skip)]
    pub devoured: Vec<Devoured>,
    #[serde(default)]
    pub exerted_by: Vec<usize>,
    #[serde(default)]
    pub ring_bearer_for: Option<usize>,
    #[serde(default)]
    pub suspected: bool,
    #[serde(default)]
    pub unearthed: bool,
    #[serde(default)]
    pub harnessed: bool,
    #[serde(default)]
    #[ts(skip)]
    pub transform_count: u32,
    #[serde(default)]
    #[ts(skip)]
    pub cast_prototyped: bool,
    #[serde(default)]
    #[ts(skip)]
    pub bestowed: bool,
    #[serde(default)]
    #[ts(skip)]
    pub reconfigured: Option<EffectId>,
    #[serde(default)]
    #[ts(skip)]
    pub cast_as_adventure: bool,
    #[serde(default)]
    #[ts(skip)]
    pub on_an_adventure: bool,
    #[serde(default)]
    #[ts(skip)]
    pub foretold: Option<crate::keywords::foretell::Foretold>,
    #[serde(default)]
    #[ts(skip)]
    pub plotted: Option<u32>,
    #[serde(default)]
    #[ts(skip)]
    pub warped: Option<u32>,
    #[serde(default)]
    #[ts(skip)]
    pub discarded: Option<u32>,
    #[serde(default)]
    #[ts(skip)]
    pub sneaks_at: Option<crate::combat::AttackTarget>,
    #[serde(default)]
    pub is_fused: bool,
    /// A split card on the stack was cast as one half (rule 709.3); off the stack it has both halves.
    #[serde(default)]
    #[ts(skip)]
    pub half_chosen: bool,
    #[serde(default, rename = "unlocked")]
    #[ts(rename = "unlocked", as = "u8")]
    pub room: crate::room::RoomDoors,
    /// The level of a Class (rule 717.2b). It is not a copiable value. A permanent with no
    /// level counts as level 1 (rule 717.2d).
    #[serde(default)]
    pub class_level: u32,
    /// The solved designation of a Case (rule 720.3b): it stays until the permanent leaves the
    /// battlefield and is not a copiable value.
    #[serde(default)]
    pub solved: bool,
    #[serde(default)]
    pub prepared: bool,
    /// A copy of a prepare spell that waits in exile for as long as its permanent is prepared
    /// (rule 723.3c).
    #[serde(default)]
    pub prepare_copy: bool,
    /// A melded permanent: the other card of the pair and the combined back face it has
    /// (rule 713.1a). The permanent is one object represented by two cards.
    #[serde(default)]
    #[ts(skip)]
    pub melded: Option<MeldInfo>,
    /// The other components of a merged permanent, from the one just under the topmost down
    /// to the bottom. `kind` is the topmost component (rule 731.2).
    #[serde(default)]
    #[ts(skip)]
    pub merged: Vec<MergedComponent>,
    /// A creature spell cast with mutate: it targets a creature to merge with (rule 702.140a).
    #[serde(default)]
    #[ts(skip)]
    pub mutating: bool,
    /// A face-down permanent that was manifested or cloaked: it can be turned face up for its
    /// mana cost when it is a creature card (rule 701.40).
    #[serde(default)]
    #[ts(skip)]
    pub manifested: bool,
    /// A face-down permanent with ward {2}: a disguised or cloaked one (rules 702.168, 701.58).
    #[serde(default)]
    #[ts(skip)]
    pub face_down_ward: bool,
    /// Which commander this card is (rule 903.3): an index into the commanders of the game.
    /// The designation stays with the card through every zone change, and a copy of the card
    /// never has it (rule 903.3d).
    #[serde(default)]
    pub commander: Option<CommanderId>,
    /// For a dungeon card in the command zone: the room the venture marker is in, as an index
    /// into the rooms of the card (rule 309.4).
    #[serde(default)]
    pub venture_room: Option<usize>,
    /// For a card in exile: the linked abilities that share it, which "exiled with this" finds
    /// (rules 406.6 and 607).
    #[serde(default)]
    #[ts(skip)]
    pub exiled_with: Option<ExileLink>,
    /// For a card in exile: the seat that may cast it for as long as it stays there (rules
    /// 400.7h and 406.3a).
    #[serde(default)]
    #[ts(skip)]
    pub may_cast_by: Option<usize>,
    /// Optional alternate mana cost for casting a card exiled with `may_cast_by` (e.g., `{2}` for
    /// airbend, rule 701.65a).
    #[serde(default)]
    #[ts(skip)]
    pub may_cast_alt_cost: Option<mtg_ir::mana::ManaCost>,
    #[serde(default)]
    #[ts(skip)]
    pub may_play: Option<crate::play_permission::PlayPermit>,
    /// What this permanent chose as it entered, for its linked abilities (rule 607.2d). A
    /// new object remembers no choice (rule 400.7).
    #[serde(default)]
    #[ts(skip)]
    pub chosen: Option<mtg_ir::ChosenValue>,
    /// What the static copy effect of this permanent copies, captured when it first started to
    /// apply (rule 707.2c).
    #[serde(default)]
    #[ts(skip)]
    pub chosen_copy: Option<Box<crate::copy::FixedCopy>>,
    /// The permanent whose ability put this permanent onto the battlefield or created it
    /// (rule 607.2c).
    #[serde(default)]
    #[ts(skip)]
    pub put_with: Option<GroupId>,
    #[serde(default)]
    #[ts(skip)]
    pub assimilated_with: Option<GroupId>,
    #[serde(default)]
    pub haunted_by: Vec<GroupId>,
    #[serde(default)]
    pub encoded_by: Vec<GroupId>,
    #[serde(default)]
    #[ts(skip)]
    pub encodes_on: Option<GroupId>,
    #[serde(default)]
    #[ts(skip)]
    pub without_epic: bool,
    /// An exiled card that returns to the battlefield when this permanent leaves it
    /// ("exile ... until ~ leaves the battlefield", rule 610.3).
    #[serde(default)]
    #[ts(skip)]
    pub held_by: Option<GroupId>,
    /// Color chosen for this commander before the game begins (rule 903.4b). Stays across zone changes.
    #[serde(default)]
    #[ts(skip)]
    pub pregame_color: Option<mtg_ir::mana::Color>,
    /// Die roll results stored on this permanent, as `(sides, result)` pairs (rule 706.8a).
    #[serde(default)]
    pub stored_die_rolls: Vec<(u32, u32)>,
    /// The card whose name this permanent noted (rule 707.14).
    #[serde(default)]
    #[ts(skip)]
    pub noted_card: Option<String>,
    /// An Aura that entered the battlefield attached to nothing and has yet to be given what
    /// it enchants (rule 303.4f). An Aura that becomes unattached later never has this.
    #[serde(default)]
    #[ts(skip)]
    pub awaiting_attachment: bool,
    /// Groups cards exiled together face down without looking, so an instruction picking a card
    /// from exile treats each pile separately and chooses at random inside it (rule 406.4).
    #[serde(default)]
    #[ts(skip)]
    pub exile_pile: Option<u64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(optional, as = "Option<Vec<u32>>")]
    pub attraction_lights: Vec<u32>,
}

/// A component of a merged permanent other than the topmost one (rule 731.2). Each keeps the
/// face it shows and whether it is face down (rules 731.2e, 731.2h and 731.2i).
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct MergedComponent {
    pub kind: ObjectKind,
    pub current_face: usize,
    pub face_down: bool,
    /// Which commander this component card is, if any (rules 903.3c and 903.9c).
    #[serde(default)]
    pub commander: Option<CommanderId>,
}

/// The two cards of a melded permanent and its combined face (rule 713).
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct MeldInfo {
    /// The card that is not the one named by the permanent's kind.
    pub other: String,
    /// The card whose face is the combined back face.
    pub result: String,
    /// Which commander the other card is, if any (rules 903.3b and 903.9c).
    #[serde(default)]
    pub other_commander: Option<CommanderId>,
}

impl ObjectState {
    pub(crate) fn chose_word(&self, word: &str) -> bool {
        matches!(&self.chosen, Some(mtg_ir::ChosenValue::Word { word: chosen, .. })
            if chosen.eq_ignore_ascii_case(word))
    }

    pub fn has_counters(&self) -> bool {
        self.counters.values().any(|q| !q.is_zero())
    }

    pub fn commander_ids(&self) -> Vec<CommanderId> {
        let mut ids = Vec::new();
        if let Some(c) = self.commander {
            ids.push(c);
        }
        if let Some(ref m) = self.melded
            && let Some(c) = m.other_commander
            && !ids.contains(&c)
        {
            ids.push(c);
        }
        for part in &self.merged {
            if let Some(c) = part.commander
                && !ids.contains(&c)
            {
                ids.push(c);
            }
        }
        ids
    }

    pub fn times_mutated(&self) -> i64 {
        i64::try_from(self.merged.len()).unwrap_or(i64::MAX)
    }

    pub fn mana_spent_to_cast(&self) -> i64 {
        i64::try_from(self.mana_spent).unwrap_or(i64::MAX)
    }

    pub fn commander_id(&self) -> Option<CommanderId> {
        self.commander
            .or_else(|| self.melded.as_ref().and_then(|m| m.other_commander))
            .or_else(|| self.merged.iter().find_map(|c| c.commander))
    }

    pub fn reset_face(&mut self) {
        self.current_face = 0;
        self.cast_prototyped = false;
        self.cast_as_adventure = false;
        self.is_fused = false;
        self.half_chosen = false;
        self.room = crate::room::RoomDoors::default();
        self.on_an_adventure = false;
    }

    pub fn become_new_object(&mut self) {
        let old = std::mem::replace(self, Self::new_card(String::new(), self.owner));
        self.kind = old.kind;
        self.is_copy = old.is_copy;
        self.commander = old.commander;
        self.pregame_color = old.pregame_color;
        self.stickers = old.stickers;
        self.attraction_lights = old.attraction_lights;
    }

    pub fn new_card(card_id: impl Into<String>, owner: PlayerId) -> Self {
        Self {
            kind: ObjectKind::Card(card_id.into()),
            owner,
            controller: owner,
            tapped: false,
            face_down: false,
            summoning_sick: false,
            control_shifted: false,
            face_down_viewers: Vec::new(),
            art_source: None,
            counters: BTreeMap::new(),
            stickers: Vec::new(),
            marked_damage: 0,
            deathtouch_damage: false,
            regeneration_shields: 0,
            applied_effects: Vec::new(),
            targets: Vec::new(),
            attacking: None,
            band: None,
            last_defender: None,
            unblocked: false,
            had_to_attack: false,
            echo_upkeep: None,
            struck_first: false,
            blocking: None,
            attached_to: None,
            attached_to_player: None,
            protector: None,
            sector: None,
            defeated: false,
            activations_this_turn: BTreeMap::new(),
            loyalty_activated_this_turn: false,
            attacked_this_turn: false,
            triggers_this_turn: BTreeMap::new(),
            is_copy: false,
            chosen_modes: Vec::new(),
            x_value: None,
            division: Vec::new(),
            cast_for: None,
            cast_from_hand: false,
            optional_costs_paid: Vec::new(),
            spliced: Vec::new(),
            additional_cost_paid: None,
            colors_spent: BTreeSet::new(),
            spells_cast_before: 0,
            convoke_mark: None,
            phyrexian_paid_with_life: 0,
            mana_spent: 0,
            convoked: BTreeSet::new(),
            crewed: BTreeSet::new(),
            crewed_as: BTreeSet::new(),
            saddled: false,
            saddled_as: BTreeSet::new(),
            only_once_used: BTreeMap::new(),
            entered_this_turn: false,
            current_face: 0,
            monstrous: false,
            renowned: false,
            paired: None,
            devoured: Vec::new(),
            exerted_by: Vec::new(),
            ring_bearer_for: None,
            suspected: false,
            unearthed: false,
            harnessed: false,
            transform_count: 0,
            cast_prototyped: false,
            bestowed: false,
            reconfigured: None,
            cast_as_adventure: false,
            on_an_adventure: false,
            foretold: None,
            plotted: None,
            warped: None,
            discarded: None,
            sneaks_at: None,
            is_fused: false,
            half_chosen: false,
            chosen: None,
            chosen_copy: None,
            put_with: None,
            assimilated_with: None,
            haunted_by: Vec::new(),
            encoded_by: Vec::new(),
            encodes_on: None,
            without_epic: false,
            held_by: None,
            room: crate::room::RoomDoors::default(),
            class_level: 0,
            solved: false,
            prepared: false,
            prepare_copy: false,
            melded: None,
            merged: Vec::new(),
            mutating: false,
            manifested: false,
            face_down_ward: false,
            commander: None,
            venture_room: None,
            exiled_with: None,
            may_cast_by: None,
            may_cast_alt_cost: None,
            may_play: None,
            pregame_color: None,
            stored_die_rolls: Vec::new(),
            noted_card: None,
            awaiting_attachment: false,
            exile_pile: None,
            attraction_lights: Vec::new(),
        }
    }

    pub fn new_token(token: TokenDef, owner: PlayerId) -> Self {
        Self {
            kind: ObjectKind::Token(token),
            owner,
            controller: owner,
            tapped: false,
            face_down: false,
            summoning_sick: true,
            control_shifted: false,
            face_down_viewers: Vec::new(),
            art_source: None,
            counters: BTreeMap::new(),
            stickers: Vec::new(),
            marked_damage: 0,
            deathtouch_damage: false,
            regeneration_shields: 0,
            applied_effects: Vec::new(),
            targets: Vec::new(),
            attacking: None,
            band: None,
            last_defender: None,
            unblocked: false,
            had_to_attack: false,
            echo_upkeep: None,
            struck_first: false,
            blocking: None,
            attached_to: None,
            attached_to_player: None,
            protector: None,
            sector: None,
            defeated: false,
            activations_this_turn: BTreeMap::new(),
            loyalty_activated_this_turn: false,
            attacked_this_turn: false,
            triggers_this_turn: BTreeMap::new(),
            is_copy: false,
            chosen_modes: Vec::new(),
            x_value: None,
            division: Vec::new(),
            cast_for: None,
            cast_from_hand: false,
            optional_costs_paid: Vec::new(),
            spliced: Vec::new(),
            additional_cost_paid: None,
            colors_spent: BTreeSet::new(),
            spells_cast_before: 0,
            convoke_mark: None,
            phyrexian_paid_with_life: 0,
            mana_spent: 0,
            convoked: BTreeSet::new(),
            crewed: BTreeSet::new(),
            crewed_as: BTreeSet::new(),
            saddled: false,
            saddled_as: BTreeSet::new(),
            only_once_used: BTreeMap::new(),
            entered_this_turn: false,
            current_face: 0,
            monstrous: false,
            renowned: false,
            paired: None,
            devoured: Vec::new(),
            exerted_by: Vec::new(),
            ring_bearer_for: None,
            suspected: false,
            unearthed: false,
            harnessed: false,
            transform_count: 0,
            cast_prototyped: false,
            bestowed: false,
            reconfigured: None,
            cast_as_adventure: false,
            on_an_adventure: false,
            foretold: None,
            plotted: None,
            warped: None,
            discarded: None,
            sneaks_at: None,
            is_fused: false,
            half_chosen: false,
            chosen: None,
            chosen_copy: None,
            put_with: None,
            assimilated_with: None,
            haunted_by: Vec::new(),
            encoded_by: Vec::new(),
            encodes_on: None,
            without_epic: false,
            held_by: None,
            room: crate::room::RoomDoors::default(),
            class_level: 0,
            solved: false,
            prepared: false,
            prepare_copy: false,
            melded: None,
            merged: Vec::new(),
            mutating: false,
            manifested: false,
            face_down_ward: false,
            commander: None,
            venture_room: None,
            exiled_with: None,
            may_cast_by: None,
            may_cast_alt_cost: None,
            may_play: None,
            pregame_color: None,
            stored_die_rolls: Vec::new(),
            noted_card: None,
            awaiting_attachment: false,
            exile_pile: None,
            attraction_lights: Vec::new(),
        }
    }

    pub fn new_ability(ability: AbilityOnStack, controller: PlayerId) -> Self {
        Self {
            kind: ObjectKind::Ability(ability),
            owner: controller,
            controller,
            tapped: false,
            face_down: false,
            summoning_sick: false,
            control_shifted: false,
            face_down_viewers: Vec::new(),
            art_source: None,
            counters: BTreeMap::new(),
            stickers: Vec::new(),
            marked_damage: 0,
            deathtouch_damage: false,
            regeneration_shields: 0,
            applied_effects: Vec::new(),
            targets: Vec::new(),
            attacking: None,
            band: None,
            last_defender: None,
            unblocked: false,
            had_to_attack: false,
            echo_upkeep: None,
            struck_first: false,
            blocking: None,
            attached_to: None,
            attached_to_player: None,
            protector: None,
            sector: None,
            defeated: false,
            activations_this_turn: BTreeMap::new(),
            loyalty_activated_this_turn: false,
            attacked_this_turn: false,
            triggers_this_turn: BTreeMap::new(),
            is_copy: false,
            chosen_modes: Vec::new(),
            x_value: None,
            division: Vec::new(),
            cast_for: None,
            cast_from_hand: false,
            optional_costs_paid: Vec::new(),
            spliced: Vec::new(),
            additional_cost_paid: None,
            colors_spent: BTreeSet::new(),
            spells_cast_before: 0,
            convoke_mark: None,
            phyrexian_paid_with_life: 0,
            mana_spent: 0,
            convoked: BTreeSet::new(),
            crewed: BTreeSet::new(),
            crewed_as: BTreeSet::new(),
            saddled: false,
            saddled_as: BTreeSet::new(),
            only_once_used: BTreeMap::new(),
            entered_this_turn: false,
            current_face: 0,
            monstrous: false,
            renowned: false,
            paired: None,
            devoured: Vec::new(),
            exerted_by: Vec::new(),
            ring_bearer_for: None,
            suspected: false,
            unearthed: false,
            harnessed: false,
            transform_count: 0,
            cast_prototyped: false,
            bestowed: false,
            reconfigured: None,
            cast_as_adventure: false,
            on_an_adventure: false,
            foretold: None,
            plotted: None,
            warped: None,
            discarded: None,
            sneaks_at: None,
            is_fused: false,
            half_chosen: false,
            chosen: None,
            chosen_copy: None,
            put_with: None,
            assimilated_with: None,
            haunted_by: Vec::new(),
            encoded_by: Vec::new(),
            encodes_on: None,
            without_epic: false,
            held_by: None,
            room: crate::room::RoomDoors::default(),
            class_level: 0,
            solved: false,
            prepared: false,
            prepare_copy: false,
            melded: None,
            merged: Vec::new(),
            mutating: false,
            manifested: false,
            face_down_ward: false,
            commander: None,
            venture_room: None,
            exiled_with: None,
            may_cast_by: None,
            may_cast_alt_cost: None,
            may_play: None,
            pregame_color: None,
            stored_die_rolls: Vec::new(),
            noted_card: None,
            awaiting_attachment: false,
            exile_pile: None,
            attraction_lights: Vec::new(),
        }
    }

    pub fn effective_power(&self, base_power: i32) -> i32 {
        let p1 = self
            .counters
            .get(&CounterKind::P1P1)
            .and_then(|q| q.to_i64())
            .unwrap_or(0) as i32;
        let m1 = self
            .counters
            .get(&CounterKind::M1M1)
            .and_then(|q| q.to_i64())
            .unwrap_or(0) as i32;
        base_power + p1 - m1
    }

    pub fn effective_toughness(&self, base_toughness: i32) -> i32 {
        let p1 = self
            .counters
            .get(&CounterKind::P1P1)
            .and_then(|q| q.to_i64())
            .unwrap_or(0) as i32;
        let m1 = self
            .counters
            .get(&CounterKind::M1M1)
            .and_then(|q| q.to_i64())
            .unwrap_or(0) as i32;
        base_toughness + p1 - m1
    }
}

/// A counted group of identical objects within a zone.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct Group {
    pub id: GroupId,
    pub qty: Qty,
    pub pinned: bool,
    pub state: ObjectState,
    #[serde(skip)]
    pub timestamps: Timestamps,
}

impl Group {
    pub fn copies(&self) -> i32 {
        self.qty
            .to_i64()
            .and_then(|n| i32::try_from(n).ok())
            .unwrap_or(i32::MAX)
    }

    pub fn new(id: GroupId, qty: Qty, state: ObjectState) -> Self {
        Self {
            id,
            qty,
            pinned: false,
            state,
            timestamps: Timestamps::default(),
        }
    }

    pub fn pinned(id: GroupId, state: ObjectState) -> Self {
        Self {
            id,
            qty: Qty::ONE,
            pinned: true,
            state,
            timestamps: Timestamps::default(),
        }
    }

    pub fn with_timestamp(mut self, stamp: Stamp) -> Self {
        self.timestamps.object = stamp;
        self
    }

    pub(crate) fn split(&self, id: GroupId, qty: Qty, state: ObjectState) -> Self {
        Self {
            id,
            qty,
            pinned: false,
            state,
            timestamps: self.timestamps.clone(),
        }
    }
}

impl crate::game::Game {
    pub(crate) fn count_color_pairs(
        &self,
        filter: &mtg_ir::filter::Filter,
        viewer: usize,
        source: GroupId,
    ) -> Qty {
        let mut pairs = std::collections::HashSet::new();
        for g in &self.battlefield.groups {
            if !self.matches_static_ability_filter(g, filter, source, viewer) {
                continue;
            }
            let chars = self.compute_characteristics(g);
            let mut cols: Vec<mtg_ir::mana::Color> = Vec::new();
            for &c in &chars.colors {
                if !cols.contains(&c) {
                    cols.push(c);
                }
            }
            if cols.len() == 2 {
                let (a, b) = (cols[0], cols[1]);
                let pair = if a <= b { (a, b) } else { (b, a) };
                pairs.insert(pair);
            }
        }
        Qty::from(pairs.len())
    }

    pub(crate) fn resolve_effect_costs(
        &self,
        costs: &[mtg_ir::cost::Cost],
        context: &crate::resolution::ResolutionContext,
    ) -> Vec<mtg_ir::cost::Cost> {
        costs
            .iter()
            .map(|c| match c {
                mtg_ir::cost::Cost::ManaCostOf(obj_ref) => {
                    mtg_ir::cost::Cost::Mana(self.mana_cost_of_ref(obj_ref, context))
                }
                mtg_ir::cost::Cost::GenericMana(value) => {
                    mtg_ir::cost::Cost::Mana(mtg_ir::mana::ManaCost {
                        generic: self
                            .eval_context_value(value, context)
                            .to_i64()
                            .map_or(u32::MAX, |amount| {
                                u32::try_from(amount.max(0)).unwrap_or(u32::MAX)
                            }),
                        ..Default::default()
                    })
                }
                mtg_ir::cost::Cost::PayLife(value) => mtg_ir::cost::Cost::PayLife(
                    mtg_ir::obj_ref::Value::Fixed(self.eval_amount(value, context)),
                ),
                mtg_ir::cost::Cost::DiscardCard(value) => mtg_ir::cost::Cost::DiscardCard(
                    mtg_ir::obj_ref::Value::Fixed(self.eval_amount(value, context)),
                ),
                mtg_ir::cost::Cost::Sacrifice { filter, count } => mtg_ir::cost::Cost::Sacrifice {
                    filter: filter.clone(),
                    count: mtg_ir::obj_ref::Value::Fixed(self.eval_amount(count, context)),
                },
                mtg_ir::cost::Cost::PerCounter { counter, cost } => {
                    let count = self
                        .source_counters(context.source_permanent(), *counter)
                        .to_i64()
                        .map_or(u32::MAX, |n| u32::try_from(n.max(0)).unwrap_or(u32::MAX));
                    let resolved = self.resolve_effect_costs(std::slice::from_ref(cost), context);
                    crate::keywords::cost_times(resolved, count)
                }
                other => other.clone(),
            })
            .collect()
    }

    /// An amount that an effect or a cost uses: a negative result counts as zero (rule 107.1b).
    pub(crate) fn eval_amount(
        &self,
        value: &mtg_ir::obj_ref::Value,
        context: &crate::resolution::ResolutionContext,
    ) -> Qty {
        self.eval_context_value(value, context).max(Qty::ZERO)
    }

    fn mana_cost_of_ref(
        &self,
        obj_ref: &mtg_ir::obj_ref::ObjRef,
        context: &crate::resolution::ResolutionContext,
    ) -> mtg_ir::mana::ManaCost {
        let state_on_stack = |gid: GroupId| -> Option<(&ObjectState, bool)> {
            if let Some(g) = self.stack.find(gid) {
                return Some((&g.state, true));
            }
            if let Some(g) = self.battlefield.find(gid) {
                return Some((&g.state, false));
            }
            if let Some(snap) = self.lki.get(gid) {
                return Some((&snap.state, snap.zone == crate::zone::ZoneId::Stack));
            }
            None
        };
        let resolved: Option<(&ObjectState, bool)> = match obj_ref {
            mtg_ir::obj_ref::ObjRef::Source => state_on_stack(context.source_permanent())
                .or_else(|| state_on_stack(context.source)),
            mtg_ir::obj_ref::ObjRef::Target(i) => match context.target_at(*i) {
                Some(TargetChoice::Object(gid)) => state_on_stack(*gid),
                _ => None,
            },
            mtg_ir::obj_ref::ObjRef::Triggering => context
                .trigger_context
                .as_ref()
                .and_then(|tc| tc.triggering_object.as_ref())
                .map(|snap| (&snap.state, snap.zone == crate::zone::ZoneId::Stack)),
            mtg_ir::obj_ref::ObjRef::Result(_) | mtg_ir::obj_ref::ObjRef::ActedOn(_) => context
                .result_objects(obj_ref)
                .first()
                .map(|item| (&item.snapshot.state, false)),
            mtg_ir::obj_ref::ObjRef::AttachedTo => {
                self.attached_object(context).and_then(state_on_stack)
            }
            mtg_ir::obj_ref::ObjRef::Granter => context.granter.and_then(|g| {
                self.granter_object(g)
                    .map(|found| (&found.state, g.zone == crate::zone::ZoneId::Stack))
                    .or_else(|| self.lki.get(g.group).map(|snap| (&snap.state, false)))
            }),
        };
        let Some((state, on_stack)) = resolved else {
            return mtg_ir::mana::ManaCost::default();
        };
        let Some(def) = self.get_card_def(&state.kind) else {
            return mtg_ir::mana::ManaCost::default();
        };
        let Some(mc) = def.active_face(state).mana_cost.as_ref() else {
            return mtg_ir::mana::ManaCost::default();
        };
        let x_u32 = if on_stack {
            state
                .x_value
                .as_ref()
                .and_then(|q| q.to_i64())
                .unwrap_or(0)
                .max(0) as u32
        } else {
            0
        };
        mc.apply_x(x_u32)
    }
}
