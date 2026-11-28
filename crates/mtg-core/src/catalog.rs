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
        Self {
            card_id: card_id.into(),
            name,
            card_types,
            face: primary_face,
            faces,
            layout,
        }
    }

    /// The name of the face in use. A prototyped permanent keeps the name of the card (rule 718.3b).
    pub fn active_name(&self, state: &crate::object::ObjectState) -> &str {
        if self.layout == CardLayout::Prototype && !self.faces.is_empty() {
            return &self.faces[0].name;
        }
        &self.active_face(state).name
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
        }
    }

    pub fn is_creature(&self) -> bool {
        self.card_types.contains(&CardType::Creature)
    }
}

/// Trait for looking up card definitions.
pub trait CardCatalog: Send + Sync {
    fn get(&self, card_id: &str) -> Option<CardDef>;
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
}

impl CardCatalog for SimpleCatalog {
    fn get(&self, card_id: &str) -> Option<CardDef> {
        self.cards.get(card_id).cloned()
    }
}
