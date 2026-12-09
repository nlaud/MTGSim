use crate::catalog::TokenDef;
use crate::continuous::EffectId;
use crate::qty::Qty;
use crate::zone::ObjectSnapshot;
use mtg_ir::obj_ref::CounterKind;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fmt;

/// A sticker on an object. A name sticker remembers how many words of the name came before it
/// (rule 123.6c).
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct PlacedSticker {
    pub sticker: mtg_ir::sticker::StickerDef,
    pub position: usize,
    /// When the sticker got its place in the timestamp order (rule 613.7k).
    #[serde(default)]
    #[ts(skip)]
    pub stamp: Stamp,
}

impl ObjectState {
    /// Takes over the stickers of an object that became part of this one (rules 123.5a, 123.5b).
    /// All of them get a new timestamp, in the order they were put on (rule 613.7k).
    pub(crate) fn add_stickers(&mut self, stickers: Vec<PlacedSticker>) {
        self.stickers.extend(stickers);
        self.stickers.sort_by_key(|placed| placed.stamp.0);
        for placed in &mut self.stickers {
            placed.stamp = Stamp::default();
        }
    }
}

/// The timestamp of the keyword counters of each kind on an object, with the number of them
/// when it was given (rule 613.7c). Like [`Stamp`], it takes no part in equality.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(transparent)]
pub struct CounterStamps(pub Vec<(mtg_ir::keyword::KeywordId, Qty, u64)>);

impl CounterStamps {
    /// The number of counters of a kind and their timestamp, when they have one.
    pub fn get(&self, keyword: mtg_ir::keyword::KeywordId) -> Option<(Qty, u64)> {
        let entry = self.0.iter().find(|e| e.0 == keyword)?;
        Some((entry.1.clone(), entry.2))
    }
}

impl PartialEq for CounterStamps {
    fn eq(&self, _other: &Self) -> bool {
        true
    }
}

impl Eq for CounterStamps {}

impl std::hash::Hash for CounterStamps {
    fn hash<H: std::hash::Hasher>(&self, _state: &mut H) {}
}

/// Player / seat index in the game.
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

/// Unique identifier for a counted group in a zone.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, ts_rs::TS,
)]
#[ts(export)]
pub struct GroupId(#[ts(type = "number")] pub u64);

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

/// The kind of an ability on the stack (rule 113.3).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum AbilityKind {
    Activated,
    Triggered,
}

/// An ability on the stack (rules 113.7, 602, 603).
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

/// The nature of an object: a card from the catalog or a token definition.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[serde(tag = "kind", content = "value", rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum ObjectKind {
    Card(String),
    Token(TokenDef),
    Ability(AbilityOnStack),
}

/// A target chosen when casting a spell or activating an ability.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, ts_rs::TS,
)]
#[serde(tag = "kind", content = "value", rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum TargetChoice {
    Object(GroupId),
    Player(PlayerId),
}

/// When an object got its place in the timestamp order (rule 613.7). Zero means it has not got
/// one yet. Two objects that differ only in their timestamp are still identical for merging into
/// one pile, so the stamp never takes part in equality; a pile keeps the earliest one.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Stamp(pub u64);

impl PartialEq for Stamp {
    fn eq(&self, _other: &Self) -> bool {
        true
    }
}

impl Eq for Stamp {}

impl std::hash::Hash for Stamp {
    fn hash<H: std::hash::Hasher>(&self, _state: &mut H) {}
}

/// The bit of `ObjectState::unlocked` that marks a Room card on the battlefield: a Room
/// permanent has only its unlocked halves (rule 709.5), a Room card elsewhere has both (709.4).
pub const ROOM_PERMANENT: u8 = 4;

/// The full state that decides whether two objects are identical.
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
    pub face_down_viewer: Option<PlayerId>,
    /// For the full view only: the object whose art this permanent shows when it copies
    /// another. The game never sets it on a real object.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub art_source: Option<crate::copy::ArtSource>,
    pub counters: BTreeMap<CounterKind, Qty>,
    /// The stickers on this object, in the order they were put on (rule 123).
    #[serde(default)]
    pub stickers: Vec<PlacedSticker>,
    #[serde(default)]
    #[ts(skip)]
    pub counter_stamps: CounterStamps,
    pub marked_damage: i32,
    pub deathtouch_damage: bool,
    #[serde(default)]
    pub applied_effects: Vec<EffectId>,
    #[serde(default)]
    #[ts(type = "number")]
    pub timestamp: Stamp,
    pub targets: Vec<TargetChoice>,
    pub attacking: Option<crate::combat::AttackTarget>,
    /// The seat of the defending player this creature attacked this combat, kept after it
    /// leaves combat (rule 508.5).
    #[serde(default)]
    #[ts(skip)]
    pub last_defender: Option<usize>,
    /// An effect required this creature to attack when attackers were declared (rule 506.7).
    #[serde(default)]
    #[ts(skip)]
    pub had_to_attack: bool,
    /// The creature had first strike or double strike as the first-strike combat damage step
    /// of this combat began (rule 510.4).
    #[serde(default)]
    #[ts(skip)]
    pub struck_first: bool,
    pub blocking: Option<GroupId>,
    #[serde(default)]
    pub attached_to: Option<GroupId>,
    #[serde(default)]
    pub protector: Option<usize>,
    /// The sector designation of a creature: 0 alpha, 1 beta, 2 gamma (rule 702.158b).
    #[serde(default)]
    pub sector: Option<u8>,
    /// A Siege battle whose defeat has been announced and that waits for its triggered
    /// abilities to leave the stack (rule 704.5v).
    #[serde(default)]
    pub defeated: bool,
    #[serde(default)]
    pub activations_this_turn: BTreeMap<usize, u32>,
    #[serde(default)]
    pub loyalty_activated_this_turn: bool,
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
    pub cast_with_flashback: bool,
    #[serde(default)]
    pub kicker_paid: bool,
    #[serde(default)]
    #[ts(skip)]
    pub current_face: usize,
    #[serde(default)]
    #[ts(skip)]
    pub cast_prototyped: bool,
    #[serde(default)]
    #[ts(skip)]
    pub cast_as_adventure: bool,
    #[serde(default)]
    #[ts(skip)]
    pub on_an_adventure: bool,
    #[serde(default)]
    #[ts(skip)]
    pub is_fused: bool,
    /// A split card on the stack was cast as one half (rule 709.3); off the stack it has both halves.
    #[serde(default)]
    #[ts(skip)]
    pub half_chosen: bool,
    /// For a Room: which halves have the unlocked designation, bit 0 for the left half and bit 1
    /// for the right (rule 709.5c). Bit 2 (`ROOM_PERMANENT`) marks a Room card that is a
    /// permanent, which has only its unlocked halves.
    #[serde(default)]
    pub unlocked: u8,
    /// The level of a Class (rule 717.2b). It is not a copiable value. A permanent with no
    /// level counts as level 1 (rule 717.2d).
    #[serde(default)]
    pub class_level: u32,
    /// The solved designation of a Case (rule 720.3b): it stays until the permanent leaves the
    /// battlefield and is not a copiable value.
    #[serde(default)]
    pub solved: bool,
    /// The prepared designation of a permanent with a prepare spell (rule 723.3a).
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
    pub commander: Option<usize>,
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
    pub commander: Option<usize>,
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
    pub other_commander: Option<usize>,
}

impl ObjectState {
    /// Whether any kind of counter is on the object (rule 122.1).
    pub fn has_counters(&self) -> bool {
        self.counters.values().any(|q| !q.is_zero())
    }

    pub fn commander_ids(&self) -> Vec<usize> {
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

    /// The primary commander index represented by this object, if any (rules 903.3, 903.3b, 903.3c).
    pub fn commander_id(&self) -> Option<usize> {
        self.commander
            .or_else(|| self.melded.as_ref().and_then(|m| m.other_commander))
            .or_else(|| self.merged.iter().find_map(|c| c.commander))
    }

    /// Forgets which face or half was chosen when casting, as the object leaves the stack or
    /// battlefield for another zone (rules 709.4, 712.8a, 718.3).
    pub fn reset_face(&mut self) {
        self.current_face = 0;
        self.cast_prototyped = false;
        self.cast_as_adventure = false;
        self.is_fused = false;
        self.half_chosen = false;
        self.unlocked = 0;
        self.on_an_adventure = false;
    }

    /// Makes this the new object a card becomes as it moves to another zone (rule 400.7). It
    /// has no memory of its old one: no status, damage, counters, combat role, attachment,
    /// controller other than its owner, or choices made while casting it. Its card, owner and
    /// whether it is a copy stay.
    pub fn become_new_object(&mut self) {
        let old = std::mem::replace(self, Self::new_card(String::new(), self.owner));
        self.kind = old.kind;
        self.is_copy = old.is_copy;
        self.commander = old.commander;
        self.pregame_color = old.pregame_color;
        // Stickers follow an object between public zones (rules 123.5 and 400.7m). A move
        // into a hidden zone takes them off.
        self.stickers = old.stickers;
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
            face_down_viewer: None,
            art_source: None,
            counters: BTreeMap::new(),
            stickers: Vec::new(),
            counter_stamps: CounterStamps::default(),
            marked_damage: 0,
            deathtouch_damage: false,
            applied_effects: Vec::new(),
            timestamp: Stamp(0),
            targets: Vec::new(),
            attacking: None,
            last_defender: None,
            had_to_attack: false,
            struck_first: false,
            blocking: None,
            attached_to: None,
            protector: None,
            sector: None,
            defeated: false,
            activations_this_turn: BTreeMap::new(),
            loyalty_activated_this_turn: false,
            triggers_this_turn: BTreeMap::new(),
            is_copy: false,
            chosen_modes: Vec::new(),
            x_value: None,
            division: Vec::new(),
            cast_with_flashback: false,
            kicker_paid: false,
            current_face: 0,
            cast_prototyped: false,
            cast_as_adventure: false,
            on_an_adventure: false,
            is_fused: false,
            half_chosen: false,
            chosen: None,
            chosen_copy: None,
            put_with: None,
            held_by: None,
            unlocked: 0,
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
            pregame_color: None,
            stored_die_rolls: Vec::new(),
            noted_card: None,
            awaiting_attachment: false,
            exile_pile: None,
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
            face_down_viewer: None,
            art_source: None,
            counters: BTreeMap::new(),
            stickers: Vec::new(),
            counter_stamps: CounterStamps::default(),
            marked_damage: 0,
            deathtouch_damage: false,
            applied_effects: Vec::new(),
            timestamp: Stamp(0),
            targets: Vec::new(),
            attacking: None,
            last_defender: None,
            had_to_attack: false,
            struck_first: false,
            blocking: None,
            attached_to: None,
            protector: None,
            sector: None,
            defeated: false,
            activations_this_turn: BTreeMap::new(),
            loyalty_activated_this_turn: false,
            triggers_this_turn: BTreeMap::new(),
            is_copy: false,
            chosen_modes: Vec::new(),
            x_value: None,
            division: Vec::new(),
            cast_with_flashback: false,
            kicker_paid: false,
            current_face: 0,
            cast_prototyped: false,
            cast_as_adventure: false,
            on_an_adventure: false,
            is_fused: false,
            half_chosen: false,
            chosen: None,
            chosen_copy: None,
            put_with: None,
            held_by: None,
            unlocked: 0,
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
            pregame_color: None,
            stored_die_rolls: Vec::new(),
            noted_card: None,
            awaiting_attachment: false,
            exile_pile: None,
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
            face_down_viewer: None,
            art_source: None,
            counters: BTreeMap::new(),
            stickers: Vec::new(),
            counter_stamps: CounterStamps::default(),
            marked_damage: 0,
            deathtouch_damage: false,
            applied_effects: Vec::new(),
            timestamp: Stamp(0),
            targets: Vec::new(),
            attacking: None,
            last_defender: None,
            had_to_attack: false,
            struck_first: false,
            blocking: None,
            attached_to: None,
            protector: None,
            sector: None,
            defeated: false,
            activations_this_turn: BTreeMap::new(),
            loyalty_activated_this_turn: false,
            triggers_this_turn: BTreeMap::new(),
            is_copy: false,
            chosen_modes: Vec::new(),
            x_value: None,
            division: Vec::new(),
            cast_with_flashback: false,
            kicker_paid: false,
            current_face: 0,
            cast_prototyped: false,
            cast_as_adventure: false,
            on_an_adventure: false,
            is_fused: false,
            half_chosen: false,
            chosen: None,
            chosen_copy: None,
            put_with: None,
            held_by: None,
            unlocked: 0,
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
            pregame_color: None,
            stored_die_rolls: Vec::new(),
            noted_card: None,
            awaiting_attachment: false,
            exile_pile: None,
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
}

impl Group {
    /// The number of objects in this group, at most `i32::MAX`.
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
        }
    }

    pub fn pinned(id: GroupId, state: ObjectState) -> Self {
        Self {
            id,
            qty: Qty::ONE,
            pinned: true,
            state,
        }
    }
}

impl crate::game::Game {
    /// Counts distinct two-color pairs among battlefield permanents matching `filter` (rule 105.5).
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
            for c in chars.colors {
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

    /// Resolves dynamic `Cost::ManaCostOf` references (rule 107.3h: X is 0 unless on the stack).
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
                other => other.clone(),
            })
            .collect()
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
            mtg_ir::obj_ref::ObjRef::Result(step) => context
                .steps
                .get(*step)
                .and_then(|r| r.objects.first())
                .map(|item| (&item.snapshot.state, false)),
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
