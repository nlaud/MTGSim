use crate::catalog::CardCatalog;
use crate::object::{GroupId, ObjectKind, ObjectState};
use mtg_ir::ability::Ability;
use mtg_ir::card_type::{CardType, SuperType};
use mtg_ir::continuous::{ContinuousModification, EffectDuration};
use mtg_ir::filter::Filter;
use mtg_ir::keyword::KeywordId;
use mtg_ir::mana::Color;
use mtg_ir::trigger::Condition;
use serde::{Deserialize, Serialize};

/// Unique identifier for an active continuous effect record.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, ts_rs::TS,
)]
#[ts(export, type = "number")]
pub struct EffectId(pub u64);

/// An active continuous effect in the game state (Rule 611, 613).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct ContinuousEffectRecord {
    pub id: EffectId,
    pub timestamp: u64,
    pub source: GroupId,
    pub controller: usize,
    pub duration: EffectDuration,
    pub modification: ContinuousModification,
    /// If Some, applies dynamically to objects matching this filter (Rule 611.3).
    /// If None, applies to locked-in objects whose state.applied_effects contains this record's id (Rule 611.2c).
    pub filter: Option<Filter>,
    pub condition: Option<Condition>,
}

/// The fully computed characteristics of an object after applying the Comprehensive Rules layer system (Rule 613).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct ComputedCharacteristics {
    pub name: String,
    pub card_types: Vec<CardType>,
    pub supertypes: Vec<SuperType>,
    pub subtypes: Vec<String>,
    pub colors: Vec<Color>,
    pub controller: usize,
    pub keywords: Vec<KeywordId>,
    pub abilities: Vec<Ability>,
    pub power: Option<i32>,
    pub toughness: Option<i32>,
    pub cant_attack: bool,
    pub cant_block: bool,
    pub cant_be_blocked: bool,
    pub attacks_each_combat_if_able: bool,
}

impl ComputedCharacteristics {
    /// Initial base characteristics of an object before applying layers (Layer 1 / Copiable values).
    pub fn from_base(state: &ObjectState, catalog: &dyn CardCatalog) -> Self {
        if state.face_down {
            // Rule 707.2: Face-down permanent is a 2/2 colorless creature with no name, types, or abilities.
            return Self {
                name: String::new(),
                card_types: vec![CardType::Creature],
                supertypes: Vec::new(),
                subtypes: Vec::new(),
                colors: Vec::new(),
                controller: state.controller.0,
                keywords: Vec::new(),
                abilities: Vec::new(),
                power: Some(2),
                toughness: Some(2),
                cant_attack: false,
                cant_block: false,
                cant_be_blocked: false,
                attacks_each_combat_if_able: false,
            };
        }

        match &state.kind {
            ObjectKind::Card(card_id) => {
                if let Some(def) = catalog.get(card_id) {
                    let mut keywords = Vec::new();
                    for ab in &def.face.abilities {
                        if let Ability::Keyword(kw) = ab {
                            if !keywords.contains(kw) {
                                keywords.push(*kw);
                            }
                        }
                    }
                    Self {
                        name: def.face.name.clone(),
                        card_types: def.face.card_types.clone(),
                        supertypes: def.face.supertypes.clone(),
                        subtypes: def.face.subtypes.clone(),
                        colors: def.face.colors(),
                        controller: state.controller.0,
                        keywords,
                        abilities: def.face.abilities.clone(),
                        power: def.face.power,
                        toughness: def.face.toughness,
                        cant_attack: false,
                        cant_block: false,
                        cant_be_blocked: false,
                        attacks_each_combat_if_able: false,
                    }
                } else {
                    Self::empty(state.controller.0)
                }
            }
            ObjectKind::Token(token) => {
                let keywords = token.keywords.clone();
                let mut abilities = Vec::new();
                for kw in &keywords {
                    abilities.push(Ability::Keyword(*kw));
                }
                Self {
                    name: token.name.clone(),
                    card_types: token.card_types.clone(),
                    supertypes: Vec::new(),
                    subtypes: token.subtypes.clone(),
                    colors: token.colors.clone(),
                    controller: state.controller.0,
                    keywords,
                    abilities,
                    power: token.power,
                    toughness: token.toughness,
                    cant_attack: false,
                    cant_block: false,
                    cant_be_blocked: false,
                    attacks_each_combat_if_able: false,
                }
            }
            ObjectKind::Ability(ab) => Self {
                name: "Ability".to_string(),
                card_types: Vec::new(),
                supertypes: Vec::new(),
                subtypes: Vec::new(),
                colors: Vec::new(),
                controller: ab.controller.0,
                keywords: Vec::new(),
                abilities: Vec::new(),
                power: None,
                toughness: None,
                cant_attack: false,
                cant_block: false,
                cant_be_blocked: false,
                attacks_each_combat_if_able: false,
            },
        }
    }

    fn empty(controller: usize) -> Self {
        Self {
            name: String::new(),
            card_types: Vec::new(),
            supertypes: Vec::new(),
            subtypes: Vec::new(),
            colors: Vec::new(),
            controller,
            keywords: Vec::new(),
            abilities: Vec::new(),
            power: None,
            toughness: None,
            cant_attack: false,
            cant_block: false,
            cant_be_blocked: false,
            attacks_each_combat_if_able: false,
        }
    }
}

/// Checks whether effect B depends on effect A within the same layer (Rule 613.8).
pub fn effect_depends_on(b: &ContinuousEffectRecord, a: &ContinuousEffectRecord) -> bool {
    if b.modification.layer() != a.modification.layer() {
        return false;
    }

    // CDAs never depend on anything (613.8c)
    if matches!(b.modification, ContinuousModification::SetPtCda { .. })
        || matches!(a.modification, ContinuousModification::SetPtCda { .. })
    {
        return false;
    }

    if let Some(ref b_filter) = b.filter {
        match &a.modification {
            ContinuousModification::AddType(_)
            | ContinuousModification::SetType(_)
            | ContinuousModification::AddSubtype(_)
            | ContinuousModification::SetSubtype(_) => {
                if filter_references_types(b_filter) {
                    return true;
                }
            }
            ContinuousModification::AddColor(_) | ContinuousModification::SetColors(_) => {
                if filter_references_colors(b_filter) {
                    return true;
                }
            }
            ContinuousModification::ChangeController(_) => {
                if filter_references_controller(b_filter) {
                    return true;
                }
            }
            _ => {}
        }
    }

    false
}

fn filter_references_types(filter: &Filter) -> bool {
    match filter {
        Filter::HasType(_)
        | Filter::HasSupertype(_)
        | Filter::HasSubtype(_)
        | Filter::SubtypeBatch(_) => true,
        Filter::And(parts) | Filter::Or(parts) => parts.iter().any(filter_references_types),
        Filter::Not(inner) => filter_references_types(inner),
        _ => false,
    }
}

fn filter_references_colors(filter: &Filter) -> bool {
    match filter {
        Filter::Color(_) => true,
        Filter::And(parts) | Filter::Or(parts) => parts.iter().any(filter_references_colors),
        Filter::Not(inner) => filter_references_colors(inner),
        _ => false,
    }
}

fn filter_references_controller(filter: &Filter) -> bool {
    match filter {
        Filter::Controller(_) => true,
        Filter::And(parts) | Filter::Or(parts) => parts.iter().any(filter_references_controller),
        Filter::Not(inner) => filter_references_controller(inner),
        _ => false,
    }
}

/// Sorts continuous effect records within a layer by dependency (Rule 613.8) then timestamp (Rule 613.7).
pub fn sort_layer_records(records: &mut [ContinuousEffectRecord]) {
    records.sort_by(|a, b| {
        let b_dep_a = effect_depends_on(b, a);
        let a_dep_b = effect_depends_on(a, b);

        if b_dep_a && !a_dep_b {
            std::cmp::Ordering::Less
        } else if a_dep_b && !b_dep_a {
            std::cmp::Ordering::Greater
        } else {
            a.timestamp.cmp(&b.timestamp)
        }
    });
}
