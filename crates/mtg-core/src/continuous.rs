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
    /// Canonical key shared by cards with interchangeable names (rule 201.3).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub interchangeable_key: Option<String>,
    pub card_types: Vec<CardType>,
    pub supertypes: Vec<SuperType>,
    pub subtypes: Vec<String>,
    pub colors: Vec<Color>,
    pub controller: usize,
    pub keywords: Vec<KeywordId>,
    pub abilities: Vec<Ability>,
    /// For each ability in `abilities` (by index), the object that granted it (rule 201.5a).
    /// Only the methods of this type change either list, so the two stay in step.
    #[serde(default)]
    pub ability_granters: Vec<Option<GroupId>>,
    /// For each ability in `abilities` (by index), the copy effect id that created it (rule 707.7).
    #[serde(default)]
    #[ts(skip)]
    pub ability_copies: Vec<Option<u64>>,
    pub power: Option<i32>,
    pub toughness: Option<i32>,
    /// The power and toughness as the setting effects left them, before the modifying effects
    /// and counters (rule 208.4b).
    #[serde(default)]
    pub base_power: Option<i32>,
    #[serde(default)]
    pub base_toughness: Option<i32>,
    pub mana_value: u32,
    /// The mana cost the object has, which devotion counts (rule 700.5).
    #[serde(default)]
    pub mana_cost: Option<mtg_ir::ManaCost>,
    /// What the enchant ability of an Aura allows it to enchant (rule 702.5a).
    #[serde(skip)]
    #[ts(skip)]
    pub enchant: Option<Box<mtg_ir::Filter>>,
    pub cant_attack: bool,
    #[serde(default)]
    pub cant_attack_alone: bool,
    #[serde(default)]
    pub cant_attack_players: Vec<usize>,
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
    /// Keyword abilities the object can't have (rule 113.11).
    #[serde(default)]
    pub cant_have: Vec<KeywordId>,
    pub attacks_each_combat_if_able: bool,
    /// It has the name of every nonlegendary creature card besides its own (rule 612.7).
    #[serde(default)]
    pub all_creature_names: bool,
    /// The timestamp of the effect that gave each ability in `abilities`, by index; missing or
    /// zero means the ability is the object's own (rule 613.7a).
    #[serde(skip)]
    #[ts(skip)]
    pub ability_stamps: Vec<u64>,
    /// True if an Equipment, or an Aura controlled by this permanent's controller, is attached
    /// (rule 700.9). Computed during layer evaluation.
    #[serde(skip)]
    #[ts(skip)]
    pub modified_by_attachment: bool,
    #[serde(default)]
    pub trace: Vec<LayerTraceStep>,
}

impl ComputedCharacteristics {
    /// The object that granted the ability at `index`, if one did.
    pub fn ability_granter(&self, index: usize) -> Option<GroupId> {
        self.ability_granters.get(index).copied().flatten()
    }

    /// The copy effect id that gave the ability at `index`, if a copy effect did (rule 707.7).
    pub fn ability_copy(&self, index: usize) -> Option<u64> {
        self.ability_copies.get(index).copied().flatten()
    }

    /// Adds an ability that `granter` gave to the object.
    pub fn push_ability(&mut self, ability: Ability, granter: Option<GroupId>) {
        self.abilities.push(ability);
        self.ability_granters.push(granter);
        self.ability_copies.push(None);
    }

    /// Replaces all abilities, as a copy effect does.
    pub fn set_abilities(&mut self, abilities: Vec<Ability>, granter: Option<GroupId>) {
        self.set_abilities_with_copy(abilities, granter, None);
    }

    /// Replaces all abilities with those from a copy effect (rule 707.7).
    pub fn set_abilities_with_copy(
        &mut self,
        abilities: Vec<Ability>,
        granter: Option<GroupId>,
        copy: Option<u64>,
    ) {
        self.ability_granters = vec![granter; abilities.len()];
        self.ability_copies = vec![copy; abilities.len()];
        self.abilities = abilities;
    }

    /// Removes the abilities that `keep` rejects.
    pub fn retain_abilities(&mut self, keep: impl Fn(&Ability) -> bool) {
        let mut kept = self.abilities.iter().map(&keep);
        self.ability_granters
            .retain(|_| kept.next().unwrap_or(true));
        let mut kept = self.abilities.iter().map(&keep);
        self.ability_copies.retain(|_| kept.next().unwrap_or(true));
        let mut kept = self.abilities.iter().map(&keep);
        self.ability_stamps.retain(|_| kept.next().unwrap_or(true));
        self.abilities.retain(keep);
    }

    /// Removes every ability.
    pub fn clear_abilities(&mut self) {
        self.abilities.clear();
        self.ability_granters.clear();
        self.ability_copies.clear();
    }

    /// Initial base characteristics of an object before applying layers (Layer 1 / Copiable values).
    pub fn from_base(state: &ObjectState, catalog: &dyn CardCatalog) -> Self {
        let mut chars = Self::from_top_component(state, catalog);
        // A merged permanent has all abilities of each component; its other characteristics
        // come from the topmost one (rules 702.140e and 731.2a).
        if !state.merged.is_empty() && !state.face_down {
            for part in &state.merged {
                let mut component = state.clone();
                component.kind = part.kind.clone();
                component.current_face = part.current_face;
                component.face_down = part.face_down;
                component.merged = Vec::new();
                let other = Self::from_top_component(&component, catalog);
                chars.ability_granters.extend(other.ability_granters);
                chars.ability_copies.extend(other.ability_copies);
                chars.abilities.extend(other.abilities);
                for kw in other.keywords {
                    if !chars.keywords.contains(&kw) {
                        chars.keywords.push(kw);
                    }
                }
            }
        }
        chars
    }

    fn from_top_component(state: &ObjectState, catalog: &dyn CardCatalog) -> Self {
        if state.face_down {
            // Rule 707.2: Face-down permanent is a 2/2 colorless creature with no name, types, or abilities.
            return Self {
                name: String::new(),
                interchangeable_key: None,
                enchant: None,
                card_types: vec![CardType::Creature],
                supertypes: Vec::new(),
                subtypes: Vec::new(),
                colors: Vec::new(),
                controller: state.controller.0,
                keywords: Vec::new(),
                abilities: if state.face_down_ward {
                    vec![Ability::Ward(vec![mtg_ir::cost::Cost::Mana(
                        mtg_ir::mana::ManaCost {
                            generic: 2,
                            ..Default::default()
                        },
                    )])]
                } else {
                    Vec::new()
                },
                ability_granters: Vec::new(),
                ability_copies: Vec::new(),
                power: Some(2),
                toughness: Some(2),
                base_power: None,
                base_toughness: None,
                mana_value: 0,
                mana_cost: None,
                cant_attack: false,
                cant_attack_alone: false,
                cant_attack_players: Vec::new(),
                cant_block: false,
                cant_be_blocked: false,
                cant_be_blocked_by_more_than_one: false,
                doesnt_untap: false,
                extra_land_plays: 0,
                attack_tax_players: 0,
                attack_tax_walkers: 0,
                block_tax: 0,
                blocks_each_combat_if_able: false,
                cant_have: Vec::new(),
                attacks_each_combat_if_able: false,
                all_creature_names: false,
                ability_stamps: Vec::new(),
                modified_by_attachment: false,
                trace: Vec::new(),
            };
        }

        // A melded permanent has only the characteristics of the combined back face, and its
        // mana value is the sum of the mana values of its front faces (rule 713.5c).
        if let Some(meld) = &state.melded
            && let ObjectKind::Card(front) = &state.kind
        {
            let mut as_card = state.clone();
            as_card.kind = ObjectKind::Card(meld.result.clone());
            as_card.melded = None;
            let mut chars = Self::from_base(&as_card, catalog);
            let front_value = |id: &str| {
                catalog
                    .get(id)
                    .and_then(|d| d.face.mana_cost.as_ref().map(|c| c.mana_value()))
                    .unwrap_or(0)
            };
            chars.mana_value = front_value(front) + front_value(&meld.other);
            return chars;
        }

        // A token that is a copy of a Room has both halves like the card (rule 709.5b).
        if let ObjectKind::Token(token) = &state.kind
            && let Some(room) = &token.room
        {
            let mut as_card = state.clone();
            as_card.kind = ObjectKind::Card(room.clone());
            return Self::from_base(&as_card, catalog);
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

                    let mut colors = active.colors();
                    if let Some(c) = state.pregame_color
                        && !colors.contains(&c)
                    {
                        colors.push(c);
                    }

                    let (mut power, mut toughness) = (active.power, active.toughness);
                    let mut subtypes = subtypes;
                    // Rule 208.2b: an "as this enters / is turned face up" P/T choice sets copiable
                    // characteristics while on the battlefield, and is 0/0 off the battlefield.
                    if !state.face_down
                        && let Some(mtg_ir::ChosenValue::Characteristics { option, .. }) =
                            &state.chosen
                    {
                        power = Some(option.power);
                        toughness = Some(option.toughness);
                        if !option.colors.is_empty() {
                            colors = option.colors.clone();
                        }
                        for st in &option.subtypes {
                            if !subtypes.iter().any(|s| s.eq_ignore_ascii_case(st)) {
                                subtypes.push(st.clone());
                            }
                        }
                        for kw in &option.keywords {
                            if !keywords.contains(kw) {
                                keywords.push(*kw);
                            }
                        }
                    }

                    let ability_granters = vec![None; abilities.len()];
                    let ability_copies = vec![None; abilities.len()];
                    Self {
                        name: def.active_name(state).to_string(),
                        interchangeable_key: def.interchangeable_key.clone(),
                        enchant: active.enchant_filter.clone().map(Box::new),
                        card_types,
                        supertypes,
                        subtypes,
                        colors,
                        controller: state.controller.0,
                        keywords,
                        abilities,
                        ability_granters,
                        ability_copies,
                        power,
                        toughness,
                        base_power: None,
                        base_toughness: None,
                        mana_value,
                        mana_cost: if def.layout == mtg_ir::CardLayout::Transform
                            && state.current_face == 1
                        {
                            None
                        } else {
                            active.mana_cost.clone()
                        },
                        cant_attack: false,
                        cant_attack_alone: false,
                        cant_attack_players: Vec::new(),
                        cant_block: false,
                        cant_be_blocked: false,
                        cant_be_blocked_by_more_than_one: false,
                        doesnt_untap: false,
                        extra_land_plays: 0,
                        attack_tax_players: 0,
                        attack_tax_walkers: 0,
                        block_tax: 0,
                        blocks_each_combat_if_able: false,
                        cant_have: Vec::new(),
                        attacks_each_combat_if_able: false,
                        all_creature_names: false,
                        ability_stamps: Vec::new(),
                        modified_by_attachment: false,
                        trace: Vec::new(),
                    }
                } else {
                    Self::empty(state.controller.0)
                }
            }
            ObjectKind::Token(token) => {
                // A double-faced token shows the face that is up (rule 707.10g).
                let token = match (&token.back, state.current_face) {
                    (Some(back), 1) => back.as_ref(),
                    _ => token,
                };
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
                // The names in a token's abilities mean the object that made it (rule 201.5a).
                let ability_granters = vec![token.granter; abilities.len()];
                let ability_copies = vec![None; abilities.len()];
                Self {
                    name: token.name.clone(),
                    interchangeable_key: token.interchangeable_key.clone(),
                    enchant: token.enchant.clone(),
                    card_types: token.card_types.clone(),
                    supertypes: token.supertypes.clone(),
                    subtypes: token.subtypes.clone(),
                    colors: token.colors.clone(),
                    controller: state.controller.0,
                    keywords,
                    abilities,
                    ability_granters,
                    ability_copies,
                    power: token.power,
                    toughness: token.toughness,
                    base_power: None,
                    base_toughness: None,
                    mana_value: 0,
                    mana_cost: None,
                    cant_attack: false,
                    cant_attack_alone: false,
                    cant_attack_players: Vec::new(),
                    cant_block: false,
                    cant_be_blocked: false,
                    cant_be_blocked_by_more_than_one: false,
                    doesnt_untap: false,
                    extra_land_plays: 0,
                    attack_tax_players: 0,
                    attack_tax_walkers: 0,
                    block_tax: 0,
                    blocks_each_combat_if_able: false,
                    cant_have: Vec::new(),
                    attacks_each_combat_if_able: false,
                    all_creature_names: false,
                    ability_stamps: Vec::new(),
                    modified_by_attachment: false,
                    trace: Vec::new(),
                }
            }
            ObjectKind::Ability(ab) => Self {
                name: "Ability".to_string(),
                interchangeable_key: None,
                enchant: None,
                card_types: Vec::new(),
                supertypes: Vec::new(),
                subtypes: Vec::new(),
                colors: Vec::new(),
                controller: ab.controller.0,
                keywords: Vec::new(),
                abilities: Vec::new(),
                ability_granters: Vec::new(),
                ability_copies: Vec::new(),
                power: None,
                toughness: None,
                base_power: None,
                base_toughness: None,
                mana_value: 0,
                mana_cost: None,
                cant_attack: false,
                cant_attack_alone: false,
                cant_attack_players: Vec::new(),
                cant_block: false,
                cant_be_blocked: false,
                cant_be_blocked_by_more_than_one: false,
                doesnt_untap: false,
                extra_land_plays: 0,
                attack_tax_players: 0,
                attack_tax_walkers: 0,
                block_tax: 0,
                blocks_each_combat_if_able: false,
                cant_have: Vec::new(),
                attacks_each_combat_if_able: false,
                all_creature_names: false,
                ability_stamps: Vec::new(),
                modified_by_attachment: false,
                trace: Vec::new(),
            },
        }
    }

    fn empty(controller: usize) -> Self {
        Self {
            name: String::new(),
            interchangeable_key: None,
            enchant: None,
            card_types: Vec::new(),
            supertypes: Vec::new(),
            subtypes: Vec::new(),
            colors: Vec::new(),
            controller,
            keywords: Vec::new(),
            abilities: Vec::new(),
            ability_granters: Vec::new(),
            ability_copies: Vec::new(),
            power: None,
            toughness: None,
            base_power: None,
            base_toughness: None,
            mana_value: 0,
            mana_cost: None,
            cant_attack: false,
            cant_attack_alone: false,
            cant_attack_players: Vec::new(),
            cant_block: false,
            cant_be_blocked: false,
            cant_be_blocked_by_more_than_one: false,
            doesnt_untap: false,
            extra_land_plays: 0,
            attack_tax_players: 0,
            attack_tax_walkers: 0,
            block_tax: 0,
            blocks_each_combat_if_able: false,
            cant_have: Vec::new(),
            attacks_each_combat_if_able: false,
            all_creature_names: false,
            ability_stamps: Vec::new(),
            modified_by_attachment: false,
            trace: Vec::new(),
        }
    }

    /// The key that names this object for rules comparing names (rules 201.2, 201.3a, 704.5j).
    /// Face-down objects have no name (rule 201.2a).
    pub fn name_key(&self) -> Option<String> {
        if self.name.is_empty() {
            return None;
        }
        Some(
            self.interchangeable_key
                .as_deref()
                .unwrap_or(&self.name)
                .to_lowercase(),
        )
    }
}
