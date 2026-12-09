pub use mtg_ir::card_type::{CardType, SuperType};
use mtg_ir::keyword::KeywordId;
pub use mtg_ir::layout::CardLayout;
use mtg_ir::mana::{Color, ManaCost};
use mtg_ir::{Ability, CardFace};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// Minimal definition of a card needed by the engine.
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
    /// For a Room: the face the permanent has for each combination of unlocked halves, indexed
    /// by the designations (bit 0 left half, bit 1 right half). Empty for any other card
    /// (rule 709.5).
    #[serde(default)]
    #[ts(skip)]
    pub room_faces: Vec<CardFace>,
    /// Canonical key shared by cards with interchangeable names (rule 201.3).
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
            interchangeable_key: None,
        }
    }

    pub fn from_face(card_id: impl Into<String>, face: CardFace) -> Self {
        Self {
            card_id: card_id.into(),
            name: face.name.clone(),
            card_types: face.card_types.clone(),
            face: face.clone(),
            faces: vec![face],
            layout: CardLayout::Normal,
            room_faces: Vec::new(),
            interchangeable_key: None,
        }
    }

    pub fn with_faces(
        card_id: impl Into<String>,
        layout: CardLayout,
        faces: Vec<CardFace>,
    ) -> Self {
        let primary_face = if layout == CardLayout::Split && faces.len() >= 2 {
            CardFace::combine_split(&faces[0], &faces[1])
        } else {
            faces
                .first()
                .cloned()
                .unwrap_or_else(|| CardFace::inert("Unknown"))
        };
        // A flipped permanent keeps the color and mana cost of the card (rule 710.1c).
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
            face: primary_face,
            faces,
            layout,
            room_faces,
            interchangeable_key: None,
        }
    }

    /// Whether this is a dungeon card (rule 309.1).
    pub fn is_dungeon(&self) -> bool {
        self.card_types.contains(&mtg_ir::CardType::Dungeon)
    }

    /// Whether this is a dungeon card with the dungeon type, or with no dungeon type when none is
    /// given (rules 205.3p, 701.49a, 701.49d).
    pub fn is_dungeon_of_type(&self, subtype: Option<&str>) -> bool {
        let mut subtypes = self.face.subtypes.iter();
        self.is_dungeon()
            && match subtype {
                Some(want) => subtypes.any(|s| s.eq_ignore_ascii_case(want)),
                None => !subtypes.any(|s| mtg_ir::card_type::is_dungeon_type(s)),
            }
    }

    /// Whether this is an Attraction card, which has an Astrotorium card back (rule 718.1).
    pub fn is_attraction(&self) -> bool {
        self.face
            .subtypes
            .iter()
            .any(|s| s.eq_ignore_ascii_case("Attraction"))
    }

    /// Whether this is a Room: a split card whose halves share one permanent type line
    /// (rule 709.5).
    pub fn is_room(&self) -> bool {
        !self.room_faces.is_empty()
    }

    /// The name of the face in use. A prototyped permanent keeps the name of the card (rule 718.3b).
    pub fn active_name(&self, state: &crate::object::ObjectState) -> &str {
        if self.layout == CardLayout::Prototype && !self.faces.is_empty() {
            return &self.faces[0].name;
        }
        &self.active_face(state).name
    }

    /// Whether the card has a static ability choosing a color before the game begins (rule 903.4b).
    pub fn has_pregame_color_choice(&self) -> bool {
        self.face.has_pregame_color_choice()
            || self.faces.iter().any(|f| f.has_pregame_color_choice())
    }

    /// Colors in this card's color identity across its faces and alternative characteristics
    /// (rules 903.4, 903.4c, 903.4d, 903.4e).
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

    /// Whether the card's second face is an Omen (rule 721.2a).
    pub fn has_omen(&self) -> bool {
        self.layout == CardLayout::Adventure
            && self
                .faces
                .get(1)
                .is_some_and(|f| f.subtypes.iter().any(|t| t.eq_ignore_ascii_case("Omen")))
    }

    /// Whether the card's second face is an Adventure (rule 716.2a).
    pub fn has_adventure(&self) -> bool {
        self.layout == CardLayout::Adventure && !self.has_omen()
    }

    pub fn active_face<'a>(&'a self, state: &crate::object::ObjectState) -> &'a CardFace {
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
                    && (state.unlocked & crate::object::ROOM_PERMANENT != 0
                        || matches!(state.kind, crate::object::ObjectKind::Token(_))) =>
            {
                // A Room permanent has the halves that are unlocked (rule 709.5). A Room card
                // anywhere else has both halves, like any split card (rule 709.4).
                &self.room_faces[usize::from(state.unlocked & 3)]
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
                // A preparation card has only its normal characteristics everywhere; only the
                // copy of its prepare spell uses the second face (rules 723.3c and 723.4).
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

/// Definition of a token.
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
    pub keywords: Vec<KeywordId>,
    #[serde(default)]
    pub abilities: Vec<Ability>,
    #[serde(default)]
    pub mana_cost: Option<ManaCost>,
    /// What an Aura token can enchant, for a copy of an Aura (rule 702.5a).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub enchant: Option<Box<mtg_ir::Filter>>,
    /// The card whose ability created the token, so the table can show the token art that
    /// card uses. It is not a characteristic (rule 111.4): tokens from different cards play
    /// the same, but each card's tokens stay in a pile of their own.
    #[serde(default)]
    pub source: Option<String>,
    /// For a token that is a copy of another object: the object whose art the token shows.
    /// It is not a characteristic.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub copy_art: Option<Box<crate::copy::ArtSource>>,
    /// The back face of a double-faced token, such as a copy of a double-faced permanent spell
    /// (rule 707.10g). The token shows it when its current face is the second.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub back: Option<Box<TokenDef>>,
    /// For a token that is a copy of a Room: the Room card. Both halves are part of its
    /// copiable values (rule 709.5b), and the token starts with neither half unlocked.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub room: Option<String>,
    /// Canonical key shared by objects with interchangeable names (rule 201.3).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub interchangeable_key: Option<String>,
    /// The object that the names in the token's abilities mean: the one whose effect gave the
    /// token an ability that names it (rule 201.5a).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub granter: Option<crate::object::GroupId>,
}

impl TokenDef {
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
        }
    }

    pub fn is_creature(&self) -> bool {
        self.card_types.contains(&CardType::Creature)
    }
}

/// Result of validating a chosen card name against the card reference (rules 201.4, 201.4g).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CardNameMatch {
    pub canonical_name: String,
    pub interchangeable_key: Option<String>,
}

/// Whether a card name choice can be limited by this filter: every part of it must be a
/// characteristic that [`face_matches_oracle_filter`] can read from a card (rule 201.4a).
pub fn oracle_filter_supported(filter: &mtg_ir::Filter) -> bool {
    use mtg_ir::Filter;
    use mtg_ir::obj_ref::{ObjProperty, Value};
    match filter {
        Filter::HasType(_)
        | Filter::HasSupertype(_)
        | Filter::HasSubtype(_)
        | Filter::SubtypeBatch(_)
        | Filter::Color(_)
        | Filter::Historic
        | Filter::Worthy
        | Filter::HasAdventure
        | Filter::HasOmen
        | Filter::HasPrepareSpell => true,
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

/// Checks whether a card face's Oracle characteristics match a characteristic filter
/// (rule 201.4a). `mana_cost_override` and `colors_override` supply the card's front-face mana
/// cost/colors for flip card alternative faces (rule 201.4c).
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
    let mana_cost = mana_cost_override.or(face.mana_cost.as_ref());
    match filter {
        Filter::HasType(t) => face.card_types.contains(t),
        Filter::HasSupertype(s) => face.supertypes.contains(s),
        Filter::HasSubtype(st) => face
            .subtypes
            .iter()
            .any(|s| s.eq_ignore_ascii_case(st) || s == mtg_ir::continuous::ALL_CREATURE_TYPES),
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
        // Not in `oracle_filter_supported`, so no card that uses it is playable.
        _ => false,
    }
}

/// A face of a card with the mana cost and colors it borrows from another face, if any.
type NameCandidate<'a> = (&'a CardFace, Option<&'a ManaCost>, Option<Vec<Color>>);

/// Returns every choosable face name on `def` along with whether it passes `filter`
/// (rules 201.4a-201.4f). Split, double-faced, flip, adventure, omen, and prepare cards expose
/// their individual face names and never the combined `"A // B"` name.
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
                    let mc = face.mana_cost.as_ref().or(front.mana_cost.as_ref());
                    let cols = if face.colors().is_empty() {
                        Some(front.colors())
                    } else {
                        None
                    };
                    (face, mc, cols)
                } else {
                    (face, None, None)
                }
            })
            .collect()
    } else {
        vec![(&def.face, None, None)]
    };

    for (face, mc_override, cols_override) in candidates {
        if face.name.is_empty() {
            continue;
        }
        if let Some(f) = filter
            && !face_matches_oracle_filter(def, face, f, mc_override, cols_override.as_deref())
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

/// Checks whether `name` is a valid choice on `def` (rules 201.4a-201.4g).
pub fn validate_card_def_name(
    def: &CardDef,
    name: &str,
    filter: Option<&mtg_ir::Filter>,
) -> Result<CardNameMatch, String> {
    let trimmed = name.trim();
    if def.faces.len() >= 2 && def.name.eq_ignore_ascii_case(trimmed) {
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

/// Trait for looking up card definitions.
pub trait CardCatalog: Send + Sync {
    /// The card without a copy of it. Code that only reads, and runs for each card at each
    /// decision, must use this: a copy of a card is costly.
    fn peek(&self, card_id: &str) -> Option<&CardDef>;

    fn get(&self, card_id: &str) -> Option<CardDef> {
        self.peek(card_id).cloned()
    }

    /// The card with this name in the card reference (rules 111.11 and 707.13).
    fn get_by_name(&self, _name: &str) -> Option<CardDef> {
        None
    }

    /// Validates a chosen card name against the Oracle card reference and optional
    /// characteristics filter (rules 201.4 and 201.4a-201.4g).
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

    /// Returns up to `limit` valid card names matching `filter`, for bot and legal-decision
    /// generation.
    fn sample_card_names(
        &self,
        _filter: Option<&mtg_ir::Filter>,
        _limit: usize,
    ) -> Vec<CardNameMatch> {
        Vec::new()
    }

    /// Returns creature subtypes known to this catalog (rule 205.3e).
    fn catalog_creature_subtypes(&self) -> Vec<String> {
        Vec::new()
    }

    /// The ids of the dungeon cards of this catalog that have the dungeon type (rule 205.3p), or
    /// that have no dungeon type, in a fixed order.
    fn dungeons(&self, _subtype: Option<&str>) -> Vec<String> {
        Vec::new()
    }
}

/// In-memory card catalog for tests and synthetic cards.
#[derive(Clone, Default, Debug)]
pub struct SimpleCatalog {
    cards: HashMap<String, CardDef>,
}

impl SimpleCatalog {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn add(&mut self, def: CardDef) {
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

    fn get_by_name(&self, name: &str) -> Option<CardDef> {
        // A player naming a split or double-faced card chooses the name of one face, and the
        // card has the chosen name (rules 709.4a, 712.16).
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
            if def.faces.len() >= 2 && def.name.eq_ignore_ascii_case(trimmed) {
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
                        if !out.iter().any(|s: &String| s.eq_ignore_ascii_case(st)) {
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
