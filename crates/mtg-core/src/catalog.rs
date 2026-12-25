use crate::keywords::with_every_creature_type;
pub use mtg_ir::card_type::{CardType, SuperType};
use mtg_ir::continuous::ContinuousModification;
use mtg_ir::keyword::KeywordId;
pub use mtg_ir::layout::CardLayout;
use mtg_ir::mana::{Color, ManaCost};
use mtg_ir::mentions::Variant;
use mtg_ir::{Ability, CardFace};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashMap};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct CardDef {
    pub card_id: String,
    pub name: String,
    pub card_types: Vec<CardType>,
    pub face: CardFace,
    #[serde(default)]
    pub faces: Vec<CardFace>,
    #[serde(default)]
    pub layout: CardLayout,
    #[serde(default)]
    #[ts(skip)]
    pub room_faces: Vec<CardFace>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(skip)]
    pub bestowed_face: Option<CardFace>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub interchangeable_key: Option<String>,
}

impl CardDef {
    pub fn new(
        card_id: impl Into<String>,
        name: impl Into<String>,
        card_types: Vec<CardType>,
    ) -> Self {
        let name_str = name.into();
        let face = CardFace {
            name: name_str.clone(),
            card_types: card_types.clone(),
            ..Default::default()
        };
        Self {
            card_id: card_id.into(),
            name: name_str,
            card_types,
            face: face.clone(),
            faces: vec![face],
            layout: CardLayout::Normal,
            room_faces: Vec::new(),
            bestowed_face: None,
            interchangeable_key: None,
        }
    }

    pub fn from_face(card_id: impl Into<String>, face: CardFace) -> Self {
        let face = with_every_creature_type(face);
        let bestowed_face = crate::keywords::bestowed_face(&face);
        Self {
            card_id: card_id.into(),
            name: face.name.clone(),
            card_types: face.card_types.clone(),
            face: face.clone(),
            faces: vec![face],
            layout: CardLayout::Normal,
            room_faces: Vec::new(),
            bestowed_face,
            interchangeable_key: None,
        }
    }

    pub fn with_faces(
        card_id: impl Into<String>,
        layout: CardLayout,
        faces: Vec<CardFace>,
    ) -> Self {
        let faces: Vec<CardFace> = faces.into_iter().map(with_every_creature_type).collect();
        let primary_face = if layout == CardLayout::Split && faces.len() >= 2 {
            CardFace::combine_split(&faces[0], &faces[1])
        } else {
            faces
                .first()
                .cloned()
                .unwrap_or_else(|| CardFace::inert("Unknown"))
        };
        let mut faces = faces;
        if layout == CardLayout::Flip
            && let [front, flipped, ..] = faces.as_mut_slice()
            && flipped.mana_cost.is_none()
        {
            flipped.mana_cost = front.mana_cost.clone();
        }
        let card_types = primary_face.card_types.clone();
        let name = primary_face.name.clone();
        let room_faces = if layout == CardLayout::Split && faces.len() >= 2 {
            CardFace::room_faces(&faces[0], &faces[1])
        } else {
            Vec::new()
        };
        Self {
            card_id: card_id.into(),
            name,
            card_types,
            face: primary_face.clone(),
            faces,
            layout,
            bestowed_face: crate::keywords::bestowed_face(&primary_face),
            room_faces,
            interchangeable_key: None,
        }
    }

    pub fn is_dungeon(&self) -> bool {
        self.card_types.contains(&mtg_ir::CardType::Dungeon)
    }

    pub fn is_dungeon_of_type(&self, subtype: Option<&str>) -> bool {
        let mut subtypes = self.face.subtypes.iter();
        self.is_dungeon()
            && match subtype {
                Some(want) => subtypes.any(|s| s.eq_ignore_ascii_case(want)),
                None => !subtypes.any(|s| mtg_ir::card_type::is_dungeon_type(s)),
            }
    }

    pub fn is_attraction(&self) -> bool {
        self.face
            .subtypes
            .iter()
            .any(|s| s.eq_ignore_ascii_case("Attraction"))
    }

    pub fn is_room(&self) -> bool {
        !self.room_faces.is_empty()
    }

    pub fn active_name(&self, state: &crate::object::ObjectState) -> &str {
        if self.layout == CardLayout::Prototype && !self.faces.is_empty() {
            return &self.faces[0].name;
        }
        &self.active_face(state).name
    }

    pub fn has_pregame_color_choice(&self) -> bool {
        self.face.has_pregame_color_choice()
            || self.faces.iter().any(|f| f.has_pregame_color_choice())
    }

    pub fn color_identity(&self) -> Vec<Color> {
        let mut cols = Vec::new();
        for f in std::iter::once(&self.face).chain(self.faces.iter()) {
            for c in f.color_identity() {
                if !cols.contains(&c) {
                    cols.push(c);
                }
            }
        }
        cols
    }

    pub fn has_omen(&self) -> bool {
        self.layout == CardLayout::Adventure
            && self
                .faces
                .get(1)
                .is_some_and(|f| f.subtypes.iter().any(|t| t.eq_ignore_ascii_case("Omen")))
    }

    pub fn has_adventure(&self) -> bool {
        self.layout == CardLayout::Adventure && !self.has_omen()
    }

    pub fn active_face_index(&self, state: &crate::object::ObjectState) -> usize {
        match self.layout {
            CardLayout::Prototype => {
                if state.cast_prototyped && self.faces.len() > 1 {
                    1
                } else {
                    0
                }
            }
            CardLayout::Split
                if self.is_room()
                    && !state.half_chosen
                    && (state.room.is_permanent()
                        || matches!(state.kind, crate::object::ObjectKind::Token(_))) =>
            {
                match state.room.room_face() {
                    2 => 1,
                    _ => 0,
                }
            }
            CardLayout::Split => {
                if state.is_fused || !state.half_chosen {
                    0
                } else if state.current_face < self.faces.len() {
                    state.current_face
                } else {
                    0
                }
            }
            CardLayout::Adventure => {
                if state.cast_as_adventure && self.faces.len() > 1 {
                    1
                } else {
                    0
                }
            }
            CardLayout::Prepare | CardLayout::Flip | CardLayout::Transform => {
                if state.current_face == 1 && self.faces.len() > 1 {
                    1
                } else {
                    0
                }
            }
            _ => {
                if !self.faces.is_empty() && state.current_face < self.faces.len() {
                    state.current_face
                } else {
                    0
                }
            }
        }
    }

    pub fn active_face<'a>(&'a self, state: &crate::object::ObjectState) -> &'a CardFace {
        if state.bestowed
            && let Some(face) = &self.bestowed_face
        {
            return face;
        }
        match self.layout {
            CardLayout::Prototype => {
                if state.cast_prototyped && self.faces.len() > 1 {
                    &self.faces[1]
                } else if !self.faces.is_empty() {
                    &self.faces[0]
                } else {
                    &self.face
                }
            }
            CardLayout::Split
                if self.is_room()
                    && !state.half_chosen
                    && (state.room.is_permanent()
                        || matches!(state.kind, crate::object::ObjectKind::Token(_))) =>
            {
                &self.room_faces[state.room.room_face()]
            }
            CardLayout::Split => {
                if state.is_fused || !state.half_chosen {
                    &self.face
                } else if state.current_face < self.faces.len() {
                    &self.faces[state.current_face]
                } else {
                    &self.face
                }
            }
            CardLayout::Adventure => {
                if state.cast_as_adventure && self.faces.len() > 1 {
                    &self.faces[1]
                } else if !self.faces.is_empty() {
                    &self.faces[0]
                } else {
                    &self.face
                }
            }
            CardLayout::Prepare => {
                if state.current_face == 1 && self.faces.len() > 1 {
                    &self.faces[1]
                } else if !self.faces.is_empty() {
                    &self.faces[0]
                } else {
                    &self.face
                }
            }
            CardLayout::Flip => {
                if state.current_face == 1 && self.faces.len() > 1 {
                    &self.faces[1]
                } else if !self.faces.is_empty() {
                    &self.faces[0]
                } else {
                    &self.face
                }
            }
            CardLayout::Transform => {
                if state.current_face == 1 && self.faces.len() > 1 {
                    &self.faces[1]
                } else if !self.faces.is_empty() {
                    &self.faces[0]
                } else {
                    &self.face
                }
            }
            CardLayout::ModalDfc => {
                if state.current_face < self.faces.len() {
                    &self.faces[state.current_face]
                } else {
                    &self.face
                }
            }
            _ => {
                if !self.faces.is_empty() && state.current_face < self.faces.len() {
                    &self.faces[state.current_face]
                } else {
                    &self.face
                }
            }
        }
    }

    pub fn is_land(&self) -> bool {
        self.face.is_land()
    }

    pub fn is_creature(&self) -> bool {
        self.face.is_creature()
    }

    pub fn is_instant(&self) -> bool {
        self.face.is_instant()
    }

    pub fn is_sorcery(&self) -> bool {
        self.face.is_sorcery()
    }

    pub fn is_permanent(&self) -> bool {
        self.face.is_permanent()
    }

    pub fn has_flash(&self) -> bool {
        self.face.has_flash()
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct TokenDef {
    pub name: String,
    pub card_types: Vec<CardType>,
    pub supertypes: Vec<SuperType>,
    pub subtypes: Vec<String>,
    pub colors: Vec<Color>,
    pub power: Option<i32>,
    pub toughness: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub loyalty: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub defense: Option<i32>,
    pub keywords: Vec<KeywordId>,
    #[serde(default)]
    pub abilities: Vec<Ability>,
    #[serde(default)]
    pub mana_cost: Option<ManaCost>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub enchant: Option<Box<mtg_ir::Filter>>,
    #[serde(default)]
    pub source: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub copy_art: Option<Box<crate::copy::ArtSource>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub back: Option<Box<TokenDef>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub room: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub interchangeable_key: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub granter: Option<crate::object::GroupId>,
    /// An emblem is no token, but it is kept as one so that the command zone can show it
    /// (rule 114).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[ts(skip)]
    pub is_emblem: bool,
}

impl TokenDef {
    pub(crate) fn copying(values: mtg_ir::CopiableValues) -> Self {
        Self {
            name: values.name,
            card_types: values.card_types,
            supertypes: values.supertypes,
            subtypes: values.subtypes,
            colors: values.colors,
            power: values.power,
            toughness: values.toughness,
            loyalty: values.loyalty,
            defense: values.defense,
            keywords: values.keywords,
            abilities: values.abilities,
            mana_cost: values.mana_cost,
            enchant: values.enchant,
            source: None,
            copy_art: None,
            back: None,
            room: None,
            interchangeable_key: values.interchangeable_key,
            granter: values.granter.map(crate::object::GroupId),
            is_emblem: false,
        }
    }

    pub(crate) fn card(&self) -> Option<String> {
        match self.copy_art.as_deref() {
            Some(crate::copy::ArtSource::Card { oracle_id, .. }) => Some(oracle_id.clone()),
            Some(crate::copy::ArtSource::Token(token)) => token.card(),
            None => self.source.clone(),
        }
    }

    pub(crate) fn face_up(&self, face: usize) -> &TokenDef {
        match &self.back {
            Some(back) if face == 1 => back,
            _ => self,
        }
    }

    pub fn new(
        name: impl Into<String>,
        card_types: Vec<CardType>,
        power: Option<i32>,
        toughness: Option<i32>,
    ) -> Self {
        Self {
            name: name.into(),
            card_types,
            supertypes: Vec::new(),
            subtypes: Vec::new(),
            colors: Vec::new(),
            power,
            toughness,
            loyalty: None,
            defense: None,
            keywords: Vec::new(),
            abilities: Vec::new(),
            mana_cost: None,
            enchant: None,
            source: None,
            copy_art: None,
            back: None,
            room: None,
            interchangeable_key: None,
            granter: None,
            is_emblem: false,
        }
    }

    pub fn creature(
        subtypes: &[&str],
        color: mtg_ir::mana::Color,
        power: i32,
        toughness: i32,
    ) -> Self {
        Self {
            subtypes: subtypes.iter().map(ToString::to_string).collect(),
            colors: vec![color],
            ..Self::new(
                subtypes.join(" "),
                vec![CardType::Creature],
                Some(power),
                Some(toughness),
            )
        }
    }

    pub fn is_creature(&self) -> bool {
        self.card_types.contains(&CardType::Creature)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CardNameMatch {
    pub canonical_name: String,
    pub interchangeable_key: Option<String>,
}

impl CardDef {
    pub(crate) fn mana_cost_valued<'a>(&'a self, face: &'a CardFace) -> Option<&'a ManaCost> {
        face.mana_cost.as_ref().or_else(|| {
            self.face
                .mana_cost
                .as_ref()
                .filter(|_| self.layout == CardLayout::Transform && !face.name.is_empty())
        })
    }
}

pub fn oracle_filter_supported(filter: &mtg_ir::Filter) -> bool {
    use mtg_ir::Filter;
    use mtg_ir::obj_ref::{ObjProperty, Value};
    match filter {
        Filter::HasType(_)
        | Filter::HasSupertype(_)
        | Filter::HasSubtype(_)
        | Filter::Named(_)
        | Filter::SubtypeBatch(_)
        | Filter::Color(_)
        | Filter::Historic
        | Filter::Worthy
        | Filter::HasAdventure
        | Filter::HasOmen
        | Filter::HasPrepareSpell
        | Filter::TougherThanPower => true,
        Filter::PropertyCompare { prop, value, .. } => {
            matches!(value.as_ref(), Value::Fixed(_))
                && matches!(
                    prop,
                    ObjProperty::ManaValue
                        | ObjProperty::Power
                        | ObjProperty::BasePower
                        | ObjProperty::Toughness
                        | ObjProperty::BaseToughness
                )
        }
        Filter::And(parts) | Filter::Or(parts) => parts.iter().all(oracle_filter_supported),
        Filter::Not(inner) => oracle_filter_supported(inner),
        _ => false,
    }
}

pub fn face_matches_oracle_filter(
    def: &CardDef,
    face: &CardFace,
    filter: &mtg_ir::Filter,
    mana_cost_override: Option<&ManaCost>,
    colors_override: Option<&[Color]>,
) -> bool {
    use mtg_ir::Filter;
    use mtg_ir::obj_ref::{ObjProperty, Value};
    let colors = colors_override
        .map(|c| c.to_vec())
        .unwrap_or_else(|| face.colors());
    let mana_cost = mana_cost_override.or_else(|| def.mana_cost_valued(face));
    match filter {
        Filter::HasType(t) => face.card_types.contains(t),
        Filter::HasSupertype(s) => face.supertypes.contains(s),
        Filter::Named(name) => face.name.eq_ignore_ascii_case(name),
        Filter::HasSubtype(st) => face.subtypes.iter().any(|s| {
            s.eq_ignore_ascii_case(st)
                || (s == mtg_ir::continuous::ALL_CREATURE_TYPES
                    && mtg_ir::card_type::is_creature_type(st))
        }),
        Filter::SubtypeBatch(mtg_ir::SubtypeBatchKind::Outlaw) => {
            mtg_ir::card_type::is_outlaw(&face.subtypes)
        }
        Filter::Color(c) => colors.contains(c),
        Filter::Historic => {
            face.supertypes.contains(&SuperType::Legendary)
                || face.card_types.contains(&CardType::Artifact)
                || face.subtypes.iter().any(|s| s.eq_ignore_ascii_case("Saga"))
        }
        Filter::Worthy => {
            face.supertypes.contains(&SuperType::Legendary)
                && !face
                    .subtypes
                    .iter()
                    .any(|s| s.eq_ignore_ascii_case("Villain"))
                && (colors.contains(&Color::Red) || colors.contains(&Color::White))
        }
        Filter::TougherThanPower => face.toughness.unwrap_or(0) > face.power.unwrap_or(0),
        Filter::HasAdventure => def.has_adventure(),
        Filter::HasOmen => def.has_omen(),
        Filter::HasPrepareSpell => def.layout == CardLayout::Prepare,
        Filter::PropertyCompare { prop, cmp, value } => {
            let Value::Fixed(q) = value.as_ref() else {
                return false;
            };
            let wanted = q.to_i64().unwrap_or(0);
            let actual = match prop {
                ObjProperty::ManaValue => i64::from(mana_cost.map_or(0, |c| c.mana_value())),
                ObjProperty::Power | ObjProperty::BasePower => i64::from(face.power.unwrap_or(0)),
                ObjProperty::Toughness | ObjProperty::BaseToughness => {
                    i64::from(face.toughness.unwrap_or(0))
                }
                _ => return false,
            };
            cmp.compare_i64(actual, wanted)
        }
        Filter::And(parts) => parts
            .iter()
            .all(|f| face_matches_oracle_filter(def, face, f, mana_cost_override, colors_override)),
        Filter::Or(parts) => parts
            .iter()
            .any(|f| face_matches_oracle_filter(def, face, f, mana_cost_override, colors_override)),
        Filter::Not(inner) => {
            !face_matches_oracle_filter(def, face, inner, mana_cost_override, colors_override)
        }
        _ => false,
    }
}

struct NameCandidate<'a> {
    face: &'a CardFace,
    mana_cost_from_front: Option<&'a ManaCost>,
    colors_from_front: Option<Vec<Color>>,
}

impl<'a> NameCandidate<'a> {
    fn own(face: &'a CardFace) -> Self {
        Self {
            face,
            mana_cost_from_front: None,
            colors_from_front: None,
        }
    }
}

pub fn choosable_names_of_def(
    def: &CardDef,
    filter: Option<&mtg_ir::Filter>,
) -> Vec<CardNameMatch> {
    let mut out = Vec::new();
    let multi = def.faces.len() >= 2;
    let candidates: Vec<NameCandidate> = if multi {
        def.faces
            .iter()
            .enumerate()
            .map(|(idx, face)| {
                if def.layout == CardLayout::Flip && idx == 1 {
                    let front = &def.faces[0];
                    NameCandidate {
                        face,
                        mana_cost_from_front: face.mana_cost.as_ref().or(front.mana_cost.as_ref()),
                        colors_from_front: face.colors().is_empty().then(|| front.colors()),
                    }
                } else {
                    NameCandidate::own(face)
                }
            })
            .collect()
    } else {
        vec![NameCandidate::own(&def.face)]
    };

    for candidate in candidates {
        let face = candidate.face;
        if face.name.is_empty() {
            continue;
        }
        if let Some(f) = filter
            && !face_matches_oracle_filter(
                def,
                face,
                f,
                candidate.mana_cost_from_front,
                candidate.colors_from_front.as_deref(),
            )
        {
            continue;
        }
        if !out
            .iter()
            .any(|m: &CardNameMatch| m.canonical_name.eq_ignore_ascii_case(&face.name))
        {
            out.push(CardNameMatch {
                canonical_name: face.name.clone(),
                interchangeable_key: def.interchangeable_key.clone(),
            });
        }
    }
    out
}

fn is_joined_name(def: &CardDef, name: &str) -> bool {
    let names: Vec<&str> = def.faces.iter().map(|face| face.name.as_str()).collect();
    names.len() >= 2 && names.join(" // ").eq_ignore_ascii_case(name)
}

pub fn validate_card_def_name(
    def: &CardDef,
    name: &str,
    filter: Option<&mtg_ir::Filter>,
) -> Result<CardNameMatch, String> {
    let trimmed = name.trim();
    if is_joined_name(def, trimmed) {
        return Err(format!(
            "Choose the name of one face or half, not '{trimmed}'"
        ));
    }
    if let Some(found) = choosable_names_of_def(def, None)
        .into_iter()
        .find(|m| m.canonical_name.eq_ignore_ascii_case(trimmed))
    {
        if filter.is_some()
            && !choosable_names_of_def(def, filter)
                .iter()
                .any(|m| m.canonical_name.eq_ignore_ascii_case(trimmed))
        {
            return Err(format!(
                "'{trimmed}' does not have the required characteristics"
            ));
        }
        return Ok(found);
    }
    Err(format!("'{trimmed}' is not a card name"))
}

pub trait CardCatalog: Send + Sync {
    fn peek(&self, card_id: &str) -> Option<&CardDef>;

    fn get_by_name(&self, _name: &str) -> Option<CardDef> {
        None
    }

    fn validate_card_name(
        &self,
        name: &str,
        filter: Option<&mtg_ir::Filter>,
    ) -> Result<CardNameMatch, String> {
        let trimmed = name.trim();
        let Some(def) = self.get_by_name(trimmed) else {
            return Err(format!("'{trimmed}' is not a recognized card name"));
        };
        validate_card_def_name(&def, trimmed, filter)
    }

    fn sample_card_names(
        &self,
        _filter: Option<&mtg_ir::Filter>,
        _limit: usize,
    ) -> Vec<CardNameMatch> {
        Vec::new()
    }

    fn catalog_creature_subtypes(&self) -> Vec<String> {
        Vec::new()
    }

    fn dungeons(&self, _subtype: Option<&str>) -> Vec<String> {
        Vec::new()
    }

    fn all_cards(&self) -> Vec<&CardDef> {
        Vec::new()
    }

    fn may_have_keyword(&self, _kind: KeywordId) -> bool {
        true
    }

    /// Whether the text of one card names the keyword. Rules that write to the game state ask this
    /// about the cards of the game, because a catalog can also hold the cards of other games.
    fn card_names_keyword(&self, _card_id: &str, _kind: KeywordId) -> bool {
        true
    }

    fn may_give_cards_abilities(&self) -> bool {
        true
    }
}

#[derive(Clone, Default, Debug)]
pub struct RulesText {
    keywords: BTreeSet<KeywordId>,
    gives_cards_abilities: bool,
}

impl RulesText {
    pub fn read<T: Serialize>(&mut self, printed: &T) {
        mtg_ir::mentions::keywords_in(printed, |kind| {
            self.keywords.insert(kind);
        });
        self.gives_cards_abilities |= mtg_ir::mentions::mentions(
            printed,
            &[Variant::of(&ContinuousModification::CardsHave {
                zone: None,
                of_each_player: false,
                abilities: Vec::new(),
            })],
        );
    }

    fn include(&mut self, other: &Self) {
        self.keywords.extend(other.keywords.iter().copied());
        self.gives_cards_abilities |= other.gives_cards_abilities;
    }

    pub fn has_keyword(&self, kind: KeywordId) -> bool {
        self.keywords.contains(&kind)
    }

    pub fn gives_cards_abilities(&self) -> bool {
        self.gives_cards_abilities
    }
}

#[derive(Clone, Default, Debug)]
pub struct SimpleCatalog {
    cards: HashMap<String, CardDef>,
    text: RulesText,
    text_by_card: HashMap<String, RulesText>,
}

impl SimpleCatalog {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn add(&mut self, def: CardDef) {
        let mut text = RulesText::default();
        for face in std::iter::once(&def.face).chain(&def.faces) {
            text.read(face);
        }
        self.text.include(&text);
        self.text_by_card.insert(def.card_id.clone(), text);
        self.cards.insert(def.card_id.clone(), def);
    }

    pub fn set_interchangeable_key(&mut self, card_id: &str, key: String) {
        if let Some(def) = self.cards.get_mut(card_id) {
            def.interchangeable_key = Some(key);
        }
    }
}

impl CardCatalog for SimpleCatalog {
    fn dungeons(&self, subtype: Option<&str>) -> Vec<String> {
        let mut ids: Vec<String> = self
            .cards
            .iter()
            .filter(|(_, def)| def.is_dungeon_of_type(subtype))
            .map(|(id, _)| id.clone())
            .collect();
        ids.sort();
        ids
    }

    fn peek(&self, card_id: &str) -> Option<&CardDef> {
        self.cards.get(card_id)
    }

    fn may_have_keyword(&self, kind: KeywordId) -> bool {
        self.text.has_keyword(kind)
    }

    fn card_names_keyword(&self, card_id: &str, kind: KeywordId) -> bool {
        self.text_by_card
            .get(card_id)
            .is_some_and(|text| text.has_keyword(kind))
    }

    fn may_give_cards_abilities(&self) -> bool {
        self.text.gives_cards_abilities()
    }

    fn all_cards(&self) -> Vec<&CardDef> {
        self.cards.values().collect()
    }

    fn get_by_name(&self, name: &str) -> Option<CardDef> {
        self.cards
            .values()
            .find(|d| {
                d.faces.len() >= 2 && d.faces.iter().any(|f| f.name.eq_ignore_ascii_case(name))
            })
            .or_else(|| {
                self.cards
                    .values()
                    .find(|d| d.name.eq_ignore_ascii_case(name))
            })
            .cloned()
    }

    fn validate_card_name(
        &self,
        name: &str,
        filter: Option<&mtg_ir::Filter>,
    ) -> Result<CardNameMatch, String> {
        let trimmed = name.trim();
        let mut any_def: Option<&CardDef> = None;
        for def in self.cards.values() {
            if is_joined_name(def, trimmed) {
                any_def = Some(def);
                continue;
            }
            if choosable_names_of_def(def, None)
                .iter()
                .any(|m| m.canonical_name.eq_ignore_ascii_case(trimmed))
            {
                if let Ok(m) = validate_card_def_name(def, trimmed, filter) {
                    return Ok(m);
                }
                any_def = Some(def);
            }
        }
        match any_def {
            Some(def) => validate_card_def_name(def, trimmed, filter),
            None => Err(format!("'{trimmed}' is not a recognized card name")),
        }
    }

    fn sample_card_names(
        &self,
        filter: Option<&mtg_ir::Filter>,
        limit: usize,
    ) -> Vec<CardNameMatch> {
        let mut out = Vec::new();
        let mut ids: Vec<&String> = self.cards.keys().collect();
        ids.sort();
        for id in ids {
            let def = &self.cards[id];
            for m in choosable_names_of_def(def, filter) {
                if !out.iter().any(|e: &CardNameMatch| {
                    e.canonical_name.eq_ignore_ascii_case(&m.canonical_name)
                }) {
                    out.push(m);
                    if out.len() >= limit {
                        return out;
                    }
                }
            }
        }
        out
    }

    fn catalog_creature_subtypes(&self) -> Vec<String> {
        let mut out = Vec::new();
        for def in self.cards.values() {
            for face in std::iter::once(&def.face).chain(def.faces.iter()) {
                if face.card_types.contains(&CardType::Creature)
                    || face.card_types.contains(&CardType::Kindred)
                {
                    for st in &face.subtypes {
                        if mtg_ir::card_type::is_creature_type(st)
                            && !out.iter().any(|s: &String| s.eq_ignore_ascii_case(st))
                        {
                            out.push(st.clone());
                        }
                    }
                }
            }
        }
        out.sort();
        out
    }
}
