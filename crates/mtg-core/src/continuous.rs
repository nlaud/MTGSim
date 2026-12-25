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
use std::sync::Arc;

#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, ts_rs::TS,
)]
#[ts(export, type = "number")]
pub struct EffectId(pub u64);

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum EffectFilter {
    Matching(Filter),
    AppliedObjects,
}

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
    pub filter: EffectFilter,
    pub condition: Option<Condition>,
}

impl ContinuousEffectRecord {
    pub(crate) fn lasts_while_controlled(&self) -> bool {
        self.duration == EffectDuration::WhileSourceOnBattlefield
            && self.filter == EffectFilter::AppliedObjects
    }
}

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
    pub duration: Option<mtg_ir::continuous::EffectDuration>,
    pub granted_keywords: Vec<mtg_ir::keyword::KeywordAbility>,
}

fn default_ability_copies() -> i32 {
    1
}

fn is_single_copy(copies: &i32) -> bool {
    *copies == 1
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct ComputedAbility {
    pub ability: Ability,
    #[serde(default)]
    pub granter: Option<GroupId>,
    #[serde(default)]
    #[ts(skip)]
    pub copy_link: Option<u64>,
    #[serde(skip)]
    #[ts(skip)]
    pub stamp: u64,
    #[serde(
        default = "default_ability_copies",
        skip_serializing_if = "is_single_copy"
    )]
    #[ts(skip)]
    pub copies: i32,
    #[serde(skip)]
    #[ts(skip)]
    pub keeps_attachment: Option<mtg_ir::keyword::ProtectionKeep>,
}

impl ComputedAbility {
    pub fn new(ability: Ability, granter: Option<GroupId>) -> Self {
        Self {
            ability,
            granter,
            copy_link: None,
            stamp: 0,
            copies: 1,
            keeps_attachment: None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct ComputedCharacteristics {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub interchangeable_key: Option<String>,
    pub card_types: Vec<CardType>,
    pub supertypes: Vec<SuperType>,
    pub subtypes: Vec<String>,
    pub colors: Vec<Color>,
    pub controller: usize,
    pub keywords: Vec<KeywordId>,
    pub abilities: Vec<ComputedAbility>,
    pub power: Option<i32>,
    pub toughness: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub loyalty: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub defense: Option<i32>,
    #[serde(default)]
    pub base_power: Option<i32>,
    #[serde(default)]
    pub base_toughness: Option<i32>,
    pub mana_value: u32,
    #[serde(default)]
    pub mana_cost: Option<mtg_ir::ManaCost>,
    #[serde(skip)]
    #[ts(skip)]
    pub enchant: Option<Box<mtg_ir::Filter>>,
    pub cant_attack: bool,
    #[serde(default)]
    pub cant_attack_alone: bool,
    #[serde(default)]
    pub cant_attack_players: Vec<usize>,
    pub cant_block: bool,
    #[serde(default)]
    #[ts(skip)]
    pub crewing: crate::keywords::crew::Crewing,
    pub cant_be_blocked: bool,
    #[serde(default)]
    #[ts(skip)]
    pub as_though_without: Vec<(mtg_ir::KeywordAbility, Option<usize>)>,
    pub may_block_creatures_with: Vec<mtg_ir::KeywordId>,
    #[serde(default)]
    pub cant_be_blocked_by_more_than_one: bool,
    #[serde(default)]
    pub doesnt_untap: bool,
    #[serde(default)]
    #[ts(skip)]
    pub lost_all_abilities: bool,
    #[serde(default)]
    pub extra_land_plays: u32,
    #[serde(default)]
    pub attack_tax_players: u32,
    #[serde(default)]
    pub attack_tax_walkers: u32,
    #[serde(default)]
    pub block_tax: u32,
    #[serde(default)]
    pub blocks_each_combat_if_able: bool,
    #[serde(default)]
    pub must_block: Vec<GroupId>,
    #[serde(default)]
    pub cant_have: Vec<KeywordId>,
    pub attacks_each_combat_if_able: bool,
    #[serde(default)]
    pub goaded_by: Vec<usize>,
    pub attacks_players_if_able: Vec<usize>,
    #[serde(default)]
    pub detained: bool,
    #[serde(default)]
    pub cant_be_regenerated: bool,
    #[serde(default)]
    pub cant_transform: bool,
    pub cant_be_beamed_up: bool,
    #[serde(default)]
    pub is_transformed: bool,
    #[serde(default)]
    pub static_regenerate: bool,
    #[serde(default)]
    pub all_creature_names: bool,
    #[serde(skip)]
    #[ts(skip)]
    pub modified_by_attachment: bool,
    #[serde(default)]
    pub trace: Vec<LayerTraceStep>,
}

#[derive(Clone, Debug)]
pub struct AbilitiesInPlay(pub(crate) Arc<ComputedCharacteristics>);

impl AbilitiesInPlay {
    pub fn iter(&self) -> impl ExactSizeIterator<Item = &Ability> {
        self.0.iter_abilities()
    }

    pub fn get(&self, index: usize) -> Option<&Ability> {
        self.0.abilities.get(index).map(|entry| &entry.ability)
    }
}

impl<'a> IntoIterator for &'a AbilitiesInPlay {
    type Item = &'a Ability;
    type IntoIter = std::iter::Map<
        std::slice::Iter<'a, ComputedAbility>,
        fn(&'a ComputedAbility) -> &'a Ability,
    >;

    fn into_iter(self) -> Self::IntoIter {
        self.0.abilities.iter().map(|entry| &entry.ability)
    }
}

impl std::ops::Index<usize> for AbilitiesInPlay {
    type Output = Ability;

    fn index(&self, index: usize) -> &Ability {
        &self.0.abilities[index].ability
    }
}

impl ComputedCharacteristics {
    pub fn iter_abilities(&self) -> impl ExactSizeIterator<Item = &Ability> {
        self.abilities.iter().map(|entry| &entry.ability)
    }

    pub fn clone_abilities(&self) -> Vec<Ability> {
        self.iter_abilities().cloned().collect()
    }

    pub fn ability_granter(&self, index: usize) -> Option<GroupId> {
        self.abilities.get(index).and_then(|entry| entry.granter)
    }

    pub fn ability_copy(&self, index: usize) -> Option<u64> {
        self.abilities.get(index).and_then(|entry| entry.copy_link)
    }

    pub fn ability_copies(&self, index: usize) -> i32 {
        self.abilities.get(index).map_or(1, |entry| entry.copies)
    }

    pub fn push_ability(&mut self, ability: Ability, granter: Option<GroupId>) {
        self.push_ability_copies(ability, granter, 1);
    }

    pub fn push_ability_copies(&mut self, ability: Ability, granter: Option<GroupId>, copies: i32) {
        let mut entry = ComputedAbility::new(ability, granter);
        entry.copies = copies.max(1);
        self.abilities.push(entry);
    }

    pub fn set_abilities(&mut self, abilities: Vec<Ability>, granter: Option<GroupId>) {
        self.set_abilities_with_copy(abilities, granter, None);
    }

    pub fn set_abilities_with_copy(
        &mut self,
        abilities: Vec<Ability>,
        granter: Option<GroupId>,
        copy_link: Option<u64>,
    ) {
        self.abilities = abilities
            .into_iter()
            .map(|ability| ComputedAbility {
                ability,
                granter,
                copy_link,
                stamp: 0,
                copies: 1,
                keeps_attachment: None,
            })
            .collect();
    }

    pub fn retain_abilities(&mut self, mut keep: impl FnMut(&Ability) -> bool) {
        self.abilities.retain(|entry| keep(&entry.ability));
    }

    pub fn clear_abilities(&mut self) {
        self.abilities.clear();
    }

    pub fn has_keyword(&self, kind: KeywordId) -> bool {
        self.keywords.contains(&kind)
            || self
                .abilities
                .iter()
                .any(|entry| crate::keywords::is_keyword(&entry.ability, kind))
    }

    pub fn from_base(state: &ObjectState, catalog: &dyn CardCatalog) -> Self {
        let mut chars = Self::from_top_component(state, catalog);
        if !state.merged.is_empty() && !state.face_down {
            for part in &state.merged {
                let mut component = state.clone();
                component.kind = part.kind.clone();
                component.current_face = part.current_face;
                component.face_down = part.face_down;
                component.merged = Vec::new();
                let other = Self::from_top_component(&component, catalog);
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
                    vec![ComputedAbility::new(
                        Ability::KeywordWith(mtg_ir::KeywordAbility::with_cost(
                            mtg_ir::KeywordId::Ward,
                            vec![mtg_ir::cost::Cost::Mana(mtg_ir::mana::ManaCost {
                                generic: 2,
                                ..Default::default()
                            })],
                        )),
                        None,
                    )]
                } else {
                    Vec::new()
                },
                power: Some(2),
                toughness: Some(2),
                loyalty: None,
                defense: None,
                base_power: None,
                base_toughness: None,
                mana_value: 0,
                mana_cost: None,
                cant_attack: false,
                cant_attack_alone: false,
                cant_attack_players: Vec::new(),
                cant_block: false,
                crewing: Default::default(),
                cant_be_blocked: false,
                as_though_without: Vec::new(),
                may_block_creatures_with: Vec::new(),
                cant_be_blocked_by_more_than_one: false,
                doesnt_untap: false,
                lost_all_abilities: false,
                extra_land_plays: 0,
                attack_tax_players: 0,
                attack_tax_walkers: 0,
                block_tax: 0,
                blocks_each_combat_if_able: false,
                must_block: Vec::new(),
                cant_have: Vec::new(),
                attacks_each_combat_if_able: false,
                goaded_by: Vec::new(),
                attacks_players_if_able: Vec::new(),
                detained: false,
                cant_be_regenerated: false,
                cant_transform: false,
                cant_be_beamed_up: false,
                is_transformed: false,
                static_regenerate: false,
                all_creature_names: false,
                modified_by_attachment: false,
                trace: Vec::new(),
            };
        }

        if let Some(meld) = &state.melded
            && let ObjectKind::Card(front) = &state.kind
        {
            let mut as_card = state.clone();
            as_card.kind = ObjectKind::Card(meld.result.clone());
            as_card.melded = None;
            let mut chars = Self::from_base(&as_card, catalog);
            let front_value = |id: &str| {
                catalog
                    .peek(id)
                    .and_then(|d| d.face.mana_cost.as_ref().map(|c| c.mana_value()))
                    .unwrap_or(0)
            };
            chars.mana_value = front_value(front) + front_value(&meld.other);
            chars.is_transformed = false;
            return chars;
        }

        if let ObjectKind::Token(token) = &state.kind
            && let Some(room) = &token.room
        {
            let mut as_card = state.clone();
            as_card.kind = ObjectKind::Card(room.clone());
            return Self::from_base(&as_card, catalog);
        }

        match &state.kind {
            ObjectKind::Card(card_id) => {
                if let Some(def) = catalog.peek(card_id) {
                    let active = def.active_face(state);
                    let mut keywords = active.keywords.clone();
                    if active
                        .alternative_costs
                        .iter()
                        .any(|cost| matches!(cost, mtg_ir::cost::Cost::Mutate(_)))
                    {
                        keywords.push(mtg_ir::KeywordId::Mutate);
                    }
                    for ab in &active.abilities {
                        if let Ability::Keyword(kw) = ab {
                            if !keywords.contains(kw) {
                                keywords.push(*kw);
                            }
                        }
                    }

                    let mana_value =
                        if def.layout == mtg_ir::CardLayout::Transform && state.current_face == 1 {
                            def.faces
                                .first()
                                .and_then(|f| f.mana_cost.as_ref())
                                .map_or(0, |c| c.mana_value())
                        } else {
                            active.mana_cost.as_ref().map_or(0, |c| c.mana_value())
                        };

                    let (card_types, supertypes, subtypes, abilities) = (
                        active.card_types.clone(),
                        active.supertypes.clone(),
                        active.subtypes.clone(),
                        active.abilities.clone(),
                    );

                    let mut colors = active.colors();
                    if let Some(c) = state.pregame_color
                        && !colors.contains(&c)
                    {
                        colors.push(c);
                    }

                    let (mut power, mut toughness) = (active.power, active.toughness);
                    let mut subtypes = subtypes;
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

                    let abilities = abilities
                        .into_iter()
                        .map(|ab| ComputedAbility::new(ab, None))
                        .collect();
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
                        power,
                        toughness,
                        loyalty: active.loyalty,
                        defense: active.defense,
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
                        crewing: Default::default(),
                        cant_be_blocked: false,
                        as_though_without: Vec::new(),
                        may_block_creatures_with: Vec::new(),
                        cant_be_blocked_by_more_than_one: false,
                        doesnt_untap: false,
                        lost_all_abilities: false,
                        extra_land_plays: 0,
                        attack_tax_players: 0,
                        attack_tax_walkers: 0,
                        block_tax: 0,
                        blocks_each_combat_if_able: false,
                        must_block: Vec::new(),
                        cant_have: Vec::new(),
                        attacks_each_combat_if_able: false,
                        goaded_by: Vec::new(),
                        attacks_players_if_able: Vec::new(),
                        detained: false,
                        cant_be_regenerated: false,
                        cant_transform: false,
                        cant_be_beamed_up: false,
                        is_transformed: crate::multiface::is_transformed_permanent(catalog, state),
                        static_regenerate: false,
                        all_creature_names: false,
                        modified_by_attachment: false,
                        trace: Vec::new(),
                    }
                } else {
                    Self::empty(state.controller.0)
                }
            }
            ObjectKind::Token(token) => {
                let mana_value = token.mana_cost.as_ref().map_or(0, |cost| cost.mana_value());
                let token = token.face_up(state.current_face);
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
                let abilities = abilities
                    .into_iter()
                    .map(|ab| ComputedAbility::new(ab, token.granter))
                    .collect();
                let mut card_types = token.card_types.clone();
                let mut subtypes = token.subtypes.clone();
                let mut enchant = token.enchant.clone();
                if state.bestowed {
                    crate::keywords::bestow(&mut card_types, &mut subtypes, &mut enchant);
                }
                Self {
                    name: token.name.clone(),
                    interchangeable_key: token.interchangeable_key.clone(),
                    enchant,
                    card_types,
                    supertypes: token.supertypes.clone(),
                    subtypes,
                    colors: token.colors.clone(),
                    controller: state.controller.0,
                    keywords,
                    abilities,
                    power: token.power,
                    toughness: token.toughness,
                    loyalty: token.loyalty,
                    defense: token.defense,
                    base_power: None,
                    base_toughness: None,
                    mana_value,
                    mana_cost: token.mana_cost.clone(),
                    cant_attack: false,
                    cant_attack_alone: false,
                    cant_attack_players: Vec::new(),
                    cant_block: false,
                    crewing: Default::default(),
                    cant_be_blocked: false,
                    as_though_without: Vec::new(),
                    may_block_creatures_with: Vec::new(),
                    cant_be_blocked_by_more_than_one: false,
                    doesnt_untap: false,
                    lost_all_abilities: false,
                    extra_land_plays: 0,
                    attack_tax_players: 0,
                    attack_tax_walkers: 0,
                    block_tax: 0,
                    blocks_each_combat_if_able: false,
                    must_block: Vec::new(),
                    cant_have: Vec::new(),
                    attacks_each_combat_if_able: false,
                    goaded_by: Vec::new(),
                    attacks_players_if_able: Vec::new(),
                    detained: false,
                    cant_be_regenerated: false,
                    cant_transform: false,
                    cant_be_beamed_up: false,
                    is_transformed: crate::multiface::is_transformed_permanent(catalog, state),
                    static_regenerate: false,
                    all_creature_names: false,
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
                power: None,
                toughness: None,
                loyalty: None,
                defense: None,
                base_power: None,
                base_toughness: None,
                mana_value: 0,
                mana_cost: None,
                cant_attack: false,
                cant_attack_alone: false,
                cant_attack_players: Vec::new(),
                cant_block: false,
                crewing: Default::default(),
                cant_be_blocked: false,
                as_though_without: Vec::new(),
                may_block_creatures_with: Vec::new(),
                cant_be_blocked_by_more_than_one: false,
                doesnt_untap: false,
                lost_all_abilities: false,
                extra_land_plays: 0,
                attack_tax_players: 0,
                attack_tax_walkers: 0,
                block_tax: 0,
                blocks_each_combat_if_able: false,
                must_block: Vec::new(),
                cant_have: Vec::new(),
                attacks_each_combat_if_able: false,
                goaded_by: Vec::new(),
                attacks_players_if_able: Vec::new(),
                detained: false,
                cant_be_regenerated: false,
                cant_transform: false,
                cant_be_beamed_up: false,
                is_transformed: false,
                static_regenerate: false,
                all_creature_names: false,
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
            power: None,
            toughness: None,
            loyalty: None,
            defense: None,
            base_power: None,
            base_toughness: None,
            mana_value: 0,
            mana_cost: None,
            cant_attack: false,
            cant_attack_alone: false,
            cant_attack_players: Vec::new(),
            cant_block: false,
            crewing: Default::default(),
            cant_be_blocked: false,
            as_though_without: Vec::new(),
            may_block_creatures_with: Vec::new(),
            cant_be_blocked_by_more_than_one: false,
            doesnt_untap: false,
            lost_all_abilities: false,
            extra_land_plays: 0,
            attack_tax_players: 0,
            attack_tax_walkers: 0,
            block_tax: 0,
            blocks_each_combat_if_able: false,
            must_block: Vec::new(),
            cant_have: Vec::new(),
            attacks_each_combat_if_able: false,
            goaded_by: Vec::new(),
            attacks_players_if_able: Vec::new(),
            detained: false,
            cant_be_regenerated: false,
            cant_transform: false,
            cant_be_beamed_up: false,
            is_transformed: false,
            static_regenerate: false,
            all_creature_names: false,
            modified_by_attachment: false,
            trace: Vec::new(),
        }
    }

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
