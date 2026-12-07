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
    #[serde(default)]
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
            CardLayout::Split if self.is_room() && !state.half_chosen => {
                // A Room permanent has the halves that are unlocked (rule 709.5).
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
    /// The card whose ability created the token, so the table can show the token art that
    /// card uses. It is not a characteristic (rule 111.4): tokens from different cards play
    /// the same, but each card's tokens stay in a pile of their own.
    #[serde(default)]
    pub source: Option<String>,
    /// For a token that is a copy of another object: the object whose art the token shows.
    /// It is not a characteristic.
    #[serde(default)]
    #[ts(optional)]
    pub copy_art: Option<Box<crate::copy::ArtSource>>,
    /// The back face of a double-faced token, such as a copy of a double-faced permanent spell
    /// (rule 707.10g). The token shows it when its current face is the second.
    #[serde(default)]
    #[ts(optional)]
    pub back: Option<Box<TokenDef>>,
    /// For a token that is a copy of a Room: the Room card. Both halves are part of its
    /// copiable values (rule 709.5b), and the token starts with neither half unlocked.
    #[serde(default)]
    #[ts(optional)]
    pub room: Option<String>,
    /// Canonical key shared by objects with interchangeable names (rule 201.3).
    #[serde(default)]
    #[ts(optional)]
    pub interchangeable_key: Option<String>,
    /// The object that the names in the token's abilities mean: the one whose effect gave the
    /// token an ability that names it (rule 201.5a).
    #[serde(default)]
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
}
