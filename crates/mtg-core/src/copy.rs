use crate::catalog::TokenDef;
use crate::continuous::{ComputedCharacteristics, EffectFilter};
use crate::decision::{Decision, DecisionError, DecisionRequest};
use crate::game::Game;
use crate::object::{Group, GroupId, ObjectKind};
use crate::qty::Qty;
use mtg_ir::continuous::ContinuousModification;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[serde(
    tag = "kind",
    content = "value",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
#[ts(export, rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum ArtSource {
    Card { oracle_id: String, face: usize },
    Token(Box<TokenDef>),
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct FixedCopy {
    pub values: mtg_ir::CopiableValues,
    pub art: Option<ArtSource>,
}

impl FixedCopy {
    pub(crate) fn modification(&self) -> ContinuousModification {
        ContinuousModification::Copy {
            values: Box::new(self.values.clone()),
            exceptions: Vec::new(),
        }
    }
}

impl Game {
    pub(crate) fn static_copy_applies(&self, source: &Group, target: &Group) -> bool {
        let chars = self.compute_characteristics(source);
        chars.iter_abilities().any(|ability| {
            let mtg_ir::Ability::Static(sa) = ability else {
                return false;
            };
            sa.modifications
                .contains(&ContinuousModification::CopyChosenObject)
                && sa.condition.as_ref().is_none_or(|condition| {
                    self.evaluate_condition_from(
                        condition,
                        chars.controller,
                        Some(source.id),
                        &crate::events::TriggerContext::default(),
                    )
                })
                && self.chars_match(
                    &self.compute_characteristics(target),
                    target,
                    &sa.filter,
                    source.id,
                    chars.controller,
                )
        })
    }

    fn static_copy_sources<'a>(
        &'a self,
        target: &'a Group,
    ) -> impl Iterator<Item = (&'a Group, &'a FixedCopy)> {
        self.battlefield.groups.iter().filter_map(move |source| {
            let copy = source.state.chosen_copy.as_deref()?;
            self.static_copy_applies(source, target)
                .then_some((source, copy))
        })
    }

    pub fn art_source_of_object(&self, group_id: GroupId) -> Option<ArtSource> {
        self.art_source_of_group(self.battlefield.find(group_id)?)
    }

    pub(crate) fn art_source_of_group(&self, group: &Group) -> Option<ArtSource> {
        if group.state.face_down {
            return None;
        }
        self.copied_art(group).or_else(|| match &group.state.kind {
            ObjectKind::Card(oracle_id) => Some(ArtSource::Card {
                oracle_id: oracle_id.clone(),
                face: group.state.current_face,
            }),
            ObjectKind::Token(token) => Some(ArtSource::Token(Box::new(token.clone()))),
            ObjectKind::Ability(_) => None,
        })
    }

    pub fn copied_art(&self, group: &crate::object::Group) -> Option<ArtSource> {
        if group.state.face_down {
            return None;
        }
        if let Some(art) = self.copy_effect_art(group.id) {
            return Some(art);
        }
        match &group.state.kind {
            ObjectKind::Token(token) => token
                .face_up(group.state.current_face)
                .copy_art
                .as_deref()
                .cloned(),
            _ => None,
        }
    }

    pub fn copy_effect_art(&self, group_id: GroupId) -> Option<ArtSource> {
        let group = self.battlefield.find(group_id)?;
        if group.state.face_down {
            return None;
        }
        self.latest_copy_effect(group)?
    }

    /// What the latest copy effect on the permanent copies, whether or not the permanent is face
    /// down. The inner value is empty when the copied object has no art of its own.
    pub(crate) fn latest_copy_effect(&self, group: &Group) -> Option<Option<ArtSource>> {
        let from_effect = self
            .continuous_effects
            .iter()
            .filter(|rec| rec.modification.layer() == mtg_ir::Layer::Copy)
            .filter(|rec| {
                matches!(rec.filter, EffectFilter::AppliedObjects)
                    && group.state.applied_effects.contains(&rec.id)
            })
            .max_by_key(|rec| rec.timestamp)
            .map(|rec| {
                let art = self.copy_art.iter().find(|(id, _)| *id == rec.id);
                (rec.timestamp, art.map(|(_, art)| art.clone()))
            });
        let from_static = self
            .static_copy_sources(group)
            .map(|(source, copy)| (source.timestamps.object.0, copy.art.clone()));
        from_static
            .chain(from_effect)
            .max_by_key(|(timestamp, _)| *timestamp)
            .map(|(_, art)| art)
    }

    pub(crate) fn token_from_spell_copy(
        &self,
        state: &crate::object::ObjectState,
    ) -> Option<crate::object::ObjectState> {
        let ObjectKind::Card(oracle_id) = &state.kind else {
            return None;
        };
        let def = self.catalog.peek(oracle_id)?;
        let make = |face_state: &crate::object::ObjectState| {
            let mut unbestowed = face_state.clone();
            unbestowed.bestowed = false;
            let chars = ComputedCharacteristics::from_base(&unbestowed, self.catalog.as_ref());
            let abilities = chars
                .abilities
                .into_iter()
                .map(|entry| entry.ability)
                .collect();
            TokenDef {
                name: chars.name,
                card_types: chars.card_types,
                supertypes: chars.supertypes,
                subtypes: chars.subtypes,
                colors: chars.colors,
                power: chars.power,
                toughness: chars.toughness,
                loyalty: chars.loyalty,
                defense: chars.defense,
                keywords: chars.keywords,
                abilities,
                mana_cost: def.active_face(face_state).mana_cost.clone(),
                source: Some(oracle_id.clone()),
                copy_art: Some(Box::new(ArtSource::Card {
                    oracle_id: oracle_id.clone(),
                    face: face_state.current_face,
                })),
                interchangeable_key: chars.interchangeable_key,
                enchant: chars.enchant,
                granter: None,
                back: None,
                room: None,
                is_emblem: false,
            }
        };
        let double_faced = def.layout == mtg_ir::CardLayout::Transform && def.faces.len() >= 2;
        let mut token = make(state);
        if double_faced {
            let mut front = state.clone();
            front.current_face = 0;
            let mut back = state.clone();
            back.current_face = 1;
            token = make(&front);
            token.back = Some(Box::new(make(&back)));
        }
        let mut made = state.clone();
        made.kind = ObjectKind::Token(token);
        made.is_copy = false;
        made.commander = None;
        made.attraction_lights.clear();
        let face_up = made.current_face;
        made.reset_face();
        if double_faced {
            made.current_face = face_up;
        }
        Some(made)
    }

    pub(crate) fn last_copiable_values_of(
        &self,
        group_id: GroupId,
    ) -> Option<mtg_ir::CopiableValues> {
        self.copiable_values_of_group(&self.permanent_as_it_last_was(group_id)?)
    }

    pub(crate) fn permanent_as_it_last_was(&self, group_id: GroupId) -> Option<Group> {
        self.battlefield.find(group_id).cloned().or_else(|| {
            let state = self.lki.get(group_id)?.state.clone();
            Some(Group::new(group_id, Qty::ONE, state))
        })
    }

    pub fn copiable_values_of(&self, group_id: GroupId) -> Option<mtg_ir::CopiableValues> {
        self.copiable_values_of_group(self.battlefield.find(group_id)?)
    }

    pub(crate) fn copiable_values_of_group(&self, group: &Group) -> Option<mtg_ir::CopiableValues> {
        let mut unbestowed = group.state.clone();
        unbestowed.bestowed = false;
        let mut chars = ComputedCharacteristics::from_base(&unbestowed, self.catalog.as_ref());
        struct CopyStep {
            timestamp: u64,
            source: GroupId,
            controller: usize,
            modification: ContinuousModification,
            filter: Option<mtg_ir::Filter>,
        }
        let mut effects: Vec<CopyStep> = self
            .continuous_effects
            .iter()
            .filter(|rec| rec.modification.layer() == mtg_ir::Layer::Copy)
            .filter(|rec| match &rec.filter {
                EffectFilter::Matching(_) => true,
                EffectFilter::AppliedObjects => group.state.applied_effects.contains(&rec.id),
            })
            .map(|rec| CopyStep {
                timestamp: rec.timestamp,
                source: rec.source,
                controller: rec.controller,
                modification: rec.modification.clone(),
                filter: match &rec.filter {
                    EffectFilter::Matching(f) => Some(f.clone()),
                    EffectFilter::AppliedObjects => None,
                },
            })
            .collect();
        effects.extend(
            self.static_copy_sources(group)
                .map(|(source, copy)| CopyStep {
                    timestamp: source.timestamps.object.0,
                    source: source.id,
                    controller: self.effective_controller(source),
                    modification: copy.modification(),
                    filter: None,
                }),
        );
        if group.state.face_down {
            effects.retain(|rec| !matches!(rec.modification, ContinuousModification::Copy { .. }));
        }
        effects.sort_by_key(|rec| rec.timestamp);
        let mut is_copy = false;
        for rec in &effects {
            if let Some(filter) = &rec.filter {
                let src_key = chars.name_key();
                if !crate::layers::chars_match_filter(
                    &chars,
                    group,
                    filter,
                    group.id,
                    src_key.as_deref(),
                    chars.controller,
                    &self.battlefield.groups,
                ) {
                    continue;
                }
            }
            is_copy |= matches!(rec.modification, ContinuousModification::Copy { .. });
            crate::layers::apply_continuous_modification(
                &mut chars,
                &rec.modification,
                None,
                None,
                Some(rec.source),
                Some(rec.controller),
            );
        }
        let mana_cost = match &group.state.kind {
            _ if is_copy => chars.mana_cost.clone(),
            ObjectKind::Card(_) if group.state.melded.is_some() => None,
            ObjectKind::Card(card_id) => self
                .catalog
                .peek(card_id)
                .and_then(|c| c.active_face(&group.state).mana_cost.clone()),
            ObjectKind::Token(token) => token.mana_cost.clone(),
            _ => None,
        };
        Some(copiable_values(chars, mana_cost))
    }

    pub(crate) fn copiable_values_of_card(
        &self,
        card: &crate::object::ObjectState,
    ) -> mtg_ir::CopiableValues {
        let mana_cost = self
            .get_card_def(&card.kind)
            .and_then(|def| def.active_face(card).mana_cost.clone());
        copiable_values(
            ComputedCharacteristics::from_base(card, self.catalog.as_ref()),
            mana_cost,
        )
    }
}

fn copiable_values(
    chars: ComputedCharacteristics,
    mana_cost: Option<mtg_ir::ManaCost>,
) -> mtg_ir::CopiableValues {
    let granter = chars
        .abilities
        .iter()
        .find_map(|entry| {
            entry
                .granter
                .filter(|_| crate::granter::needs_granter(&entry.ability))
        })
        .map(|g| g.0);
    let abilities = chars
        .abilities
        .into_iter()
        .map(|entry| entry.ability)
        .collect();
    mtg_ir::CopiableValues {
        granter,
        name: chars.name,
        card_types: chars.card_types,
        supertypes: chars.supertypes,
        subtypes: chars.subtypes,
        colors: chars.colors,
        power: chars.power,
        toughness: chars.toughness,
        loyalty: chars.loyalty,
        defense: chars.defense,
        keywords: chars.keywords,
        abilities,
        mana_cost,
        enchant: chars.enchant,
        interchangeable_key: chars.interchangeable_key,
    }
}

impl Game {
    pub(crate) fn apply_choose_copy(
        &mut self,
        choice: Option<crate::object::GroupId>,
    ) -> Result<(), DecisionError> {
        if !matches!(
            self.pending_request,
            Some(DecisionRequest::ChooseCopy { .. })
        ) {
            return Err(DecisionError::InvalidDecision(
                "Not choosing what to copy".to_string(),
            ));
        }
        self.finish_enter_copy(choice)?;
        self.decision_log.push(Decision::ChooseCopy { choice });
        Ok(())
    }
}
