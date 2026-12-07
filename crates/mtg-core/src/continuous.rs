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

/// A single trace step in the layer computation for the "why" inspector (Rule 613).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct LayerTraceStep {
    pub layer: mtg_ir::continuous::Layer,
    pub effect_id: Option<EffectId>,
    pub source_group: Option<GroupId>,
    pub source_name: Option<String>,
    pub timestamp: u64,
    pub characteristic: String,
    pub value_after: String,
    /// How long the effect lasts; none for the printed values and for counters.
    pub duration: Option<mtg_ir::continuous::EffectDuration>,
    /// The keywords this step added to the object.
    pub granted_keywords: Vec<KeywordId>,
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
    pub mana_value: u32,
    pub cant_attack: bool,
    pub cant_block: bool,
    pub cant_be_blocked: bool,
    /// It can be blocked by at most one creature (rule 509.1b).
    #[serde(default)]
    pub cant_be_blocked_by_more_than_one: bool,
    /// It does not untap during its controller's untap step (rule 502.3).
    #[serde(default)]
    pub doesnt_untap: bool,
    /// How many more lands its controller may play each turn (rule 305.2).
    #[serde(default)]
    pub extra_land_plays: u32,
    /// Generic mana each creature must cost to attack its controller (rule 508.1h).
    #[serde(default)]
    pub attack_tax_players: u32,
    /// Generic mana each creature must cost to attack its controller's planeswalkers.
    #[serde(default)]
    pub attack_tax_walkers: u32,
    /// Generic mana each creature must cost to block (rule 509.1d).
    #[serde(default)]
    pub block_tax: u32,
    /// It must block if able (rule 509.1c).
    #[serde(default)]
    pub blocks_each_combat_if_able: bool,
    pub attacks_each_combat_if_able: bool,
    /// It has the name of every nonlegendary creature card besides its own (rule 612.7).
    #[serde(default)]
    pub all_creature_names: bool,
    /// The timestamp of the effect that gave each ability in `abilities`, by index; missing or
    /// zero means the ability is the object's own (rule 613.7a).
    #[serde(skip)]
    #[ts(skip)]
    pub ability_stamps: Vec<u64>,
    #[serde(default)]
    pub trace: Vec<LayerTraceStep>,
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
                mana_value: 0,
                cant_attack: false,
                cant_block: false,
                cant_be_blocked: false,
                cant_be_blocked_by_more_than_one: false,
                doesnt_untap: false,
                extra_land_plays: 0,
                attack_tax_players: 0,
                attack_tax_walkers: 0,
                block_tax: 0,
                blocks_each_combat_if_able: false,
                attacks_each_combat_if_able: false,
                all_creature_names: false,
                ability_stamps: Vec::new(),
                trace: Vec::new(),
            };
        }

        match &state.kind {
            ObjectKind::Card(card_id) => {
                if let Some(def) = catalog.get(card_id) {
                    let active = def.active_face(state);
                    let mut keywords = active.keywords.clone();
                    for ab in &active.abilities {
                        if let Ability::Keyword(kw) = ab {
                            if !keywords.contains(kw) {
                                keywords.push(*kw);
                            }
                        }
                    }

                    // Rule 712.8e: While a transforming double-faced card is on the stack or
                    // battlefield with its back face up, it has no mana cost, but its mana value
                    // is the mana value of its front face.
                    let mana_value =
                        if def.layout == mtg_ir::CardLayout::Transform && state.current_face == 1 {
                            def.faces
                                .first()
                                .and_then(|f| f.mana_cost.as_ref())
                                .map_or(0, |c| c.mana_value())
                        } else {
                            active.mana_cost.as_ref().map_or(0, |c| c.mana_value())
                        };

                    // Rule 718.3 & 718.4: Prototyped card has prototype cost, colors, power, and toughness;
                    // retains card types, supertypes, subtypes, and abilities from normal face.
                    let (card_types, supertypes, subtypes, abilities) = if def.layout
                        == mtg_ir::CardLayout::Prototype
                        && state.cast_prototyped
                        && !def.faces.is_empty()
                    {
                        let base = &def.faces[0];
                        (
                            base.card_types.clone(),
                            base.supertypes.clone(),
                            base.subtypes.clone(),
                            base.abilities.clone(),
                        )
                    } else {
                        (
                            active.card_types.clone(),
                            active.supertypes.clone(),
                            active.subtypes.clone(),
                            active.abilities.clone(),
                        )
                    };

                    Self {
                        name: def.active_name(state).to_string(),
                        card_types,
                        supertypes,
                        subtypes,
                        colors: active.colors(),
                        controller: state.controller.0,
                        keywords,
                        abilities,
                        power: active.power,
                        toughness: active.toughness,
                        mana_value,
                        cant_attack: false,
                        cant_block: false,
                        cant_be_blocked: false,
                        cant_be_blocked_by_more_than_one: false,
                        doesnt_untap: false,
                        extra_land_plays: 0,
                        attack_tax_players: 0,
                        attack_tax_walkers: 0,
                        block_tax: 0,
                        blocks_each_combat_if_able: false,
                        attacks_each_combat_if_able: false,
                        all_creature_names: false,
                        ability_stamps: Vec::new(),
                        trace: Vec::new(),
                    }
                } else {
                    Self::empty(state.controller.0)
                }
            }
            ObjectKind::Token(token) => {
                let mut keywords = token.keywords.clone();
                let mut abilities = token.abilities.clone();
                for kw in &keywords {
                    if !abilities.contains(&Ability::Keyword(*kw)) {
                        abilities.push(Ability::Keyword(*kw));
                    }
                }
                for ab in &abilities {
                    if let Ability::Keyword(kw) = ab {
                        if !keywords.contains(kw) {
                            keywords.push(*kw);
                        }
                    }
                }
                Self {
                    name: token.name.clone(),
                    card_types: token.card_types.clone(),
                    supertypes: token.supertypes.clone(),
                    subtypes: token.subtypes.clone(),
                    colors: token.colors.clone(),
                    controller: state.controller.0,
                    keywords,
                    abilities,
                    power: token.power,
                    toughness: token.toughness,
                    mana_value: 0,
                    cant_attack: false,
                    cant_block: false,
                    cant_be_blocked: false,
                    cant_be_blocked_by_more_than_one: false,
                    doesnt_untap: false,
                    extra_land_plays: 0,
                    attack_tax_players: 0,
                    attack_tax_walkers: 0,
                    block_tax: 0,
                    blocks_each_combat_if_able: false,
                    attacks_each_combat_if_able: false,
                    all_creature_names: false,
                    ability_stamps: Vec::new(),
                    trace: Vec::new(),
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
                mana_value: 0,
                cant_attack: false,
                cant_block: false,
                cant_be_blocked: false,
                cant_be_blocked_by_more_than_one: false,
                doesnt_untap: false,
                extra_land_plays: 0,
                attack_tax_players: 0,
                attack_tax_walkers: 0,
                block_tax: 0,
                blocks_each_combat_if_able: false,
                attacks_each_combat_if_able: false,
                all_creature_names: false,
                ability_stamps: Vec::new(),
                trace: Vec::new(),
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
            mana_value: 0,
            cant_attack: false,
            cant_block: false,
            cant_be_blocked: false,
            cant_be_blocked_by_more_than_one: false,
            doesnt_untap: false,
            extra_land_plays: 0,
            attack_tax_players: 0,
            attack_tax_walkers: 0,
            block_tax: 0,
            blocks_each_combat_if_able: false,
            attacks_each_combat_if_able: false,
            all_creature_names: false,
            ability_stamps: Vec::new(),
            trace: Vec::new(),
        }
    }
}
