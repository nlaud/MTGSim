//! Copiable values and Layer 1 copy effects (Rule 707).

use crate::catalog::TokenDef;
use crate::continuous::{ComputedCharacteristics, ContinuousEffectRecord, EffectId};
use crate::decision::{Decision, DecisionError, DecisionRequest};
use crate::game::Game;
use crate::object::{Group, GroupId, ObjectKind};
use mtg_ir::continuous::{ContinuousModification, EffectDuration};
use serde::{Deserialize, Serialize};

/// The object whose art a copy shows (rule 707.2: a copy has the copiable values of what it copies).
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[serde(
    tag = "kind",
    content = "value",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
#[ts(export, rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum ArtSource {
    /// A card, and the face of it that was copied.
    Card { oracle_id: String, face: usize },
    /// A token, which has its own art.
    Token(Box<TokenDef>),
}

/// What a static copy effect copies, fixed when it first started to apply (rule 707.2c).
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct FixedCopy {
    pub values: mtg_ir::CopiableValues,
    pub art: Option<ArtSource>,
}

impl FixedCopy {
    /// The copy effect with these values.
    pub(crate) fn modification(&self) -> ContinuousModification {
        ContinuousModification::Copy {
            values: Box::new(self.values.clone()),
            exceptions: Vec::new(),
        }
    }
}

impl Game {
    /// Whether a static ability of `source` makes `target` a copy of what `source` chose.
    pub(crate) fn static_copy_applies(&self, source: &Group, target: &Group) -> bool {
        let chars = self.compute_characteristics(source);
        chars.abilities.iter().any(|ability| {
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

    /// The permanents whose static copy effect applies to `target`.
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

    /// The art of the object a permanent or token shows when it is not a copy of anything:
    /// the art of the object itself, or the art that a token copy was made to show.
    pub fn art_source_of_object(&self, group_id: GroupId) -> Option<ArtSource> {
        let group = self.battlefield.find(group_id)?;
        if group.state.face_down {
            return None;
        }
        if let Some(copied) = self.copy_effect_art(group_id) {
            return Some(copied);
        }
        match &group.state.kind {
            ObjectKind::Card(oracle_id) => Some(ArtSource::Card {
                oracle_id: oracle_id.clone(),
                face: group.state.current_face,
            }),
            ObjectKind::Token(token) => Some(match &token.copy_art {
                Some(art) => (**art).clone(),
                None => ArtSource::Token(Box::new(token.clone())),
            }),
            ObjectKind::Ability(_) => None,
        }
    }

    /// The art a view shows for a permanent that is a copy of another object: what a copy
    /// effect on it copies, or what a token copy was made to show. None for a permanent that
    /// shows its own art.
    pub fn displayed_copy_art(&self, group: &crate::object::Group) -> Option<ArtSource> {
        if group.state.face_down {
            return None;
        }
        if let Some(art) = self.copy_effect_art(group.id) {
            return Some(art);
        }
        match &group.state.kind {
            ObjectKind::Token(token) => token.copy_art.as_deref().cloned(),
            _ => None,
        }
    }

    /// The art of what the permanent is a copy of: the source of the layer 1 copy effect with
    /// the latest timestamp that applies to it (rules 613.2 and 707.3). None when no copy
    /// effect applies, or when the effect did not record what it copied.
    pub fn copy_effect_art(&self, group_id: GroupId) -> Option<ArtSource> {
        let group = self.battlefield.find(group_id)?;
        if group.state.face_down {
            return None;
        }
        let from_effect = self
            .continuous_effects
            .iter()
            .filter(|rec| rec.modification.layer() == mtg_ir::Layer::Copy)
            .filter(|rec| rec.filter.is_none() && group.state.applied_effects.contains(&rec.id))
            .max_by_key(|rec| rec.timestamp)
            .map(|rec| {
                let art = self.copy_art.iter().find(|(id, _)| *id == rec.id);
                (rec.timestamp, art.map(|(_, art)| art.clone()))
            });
        let from_static = self
            .static_copy_sources(group)
            .map(|(source, copy)| (source.state.timestamp.0, copy.art.clone()));
        from_static
            .chain(from_effect)
            .max_by_key(|(timestamp, _)| *timestamp)
            .and_then(|(_, art)| art)
    }

    /// A copy of a permanent spell that resolves, as the token it becomes (rule 707.10f). The
    /// token has the copiable values of the spell and shows the art of the card that was
    /// copied. None when the spell is not a card.
    pub(crate) fn token_from_spell_copy(
        &self,
        state: &crate::object::ObjectState,
    ) -> Option<crate::object::ObjectState> {
        let ObjectKind::Card(oracle_id) = &state.kind else {
            return None;
        };
        let def = self.catalog.get(oracle_id)?;
        let make = |face_state: &crate::object::ObjectState| {
            let chars = ComputedCharacteristics::from_base(face_state, self.catalog.as_ref());
            TokenDef {
                name: chars.name,
                card_types: chars.card_types,
                supertypes: chars.supertypes,
                subtypes: chars.subtypes,
                colors: chars.colors,
                power: chars.power,
                toughness: chars.toughness,
                keywords: chars.keywords,
                abilities: chars.abilities,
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
            }
        };
        let double_faced = def.layout == mtg_ir::CardLayout::Transform && def.faces.len() >= 2;
        let mut token = make(state);
        if double_faced {
            // The copy of a double-faced permanent spell has both faces, and the face that
            // is up stays up (rule 707.10g). The token keeps the front face as its own
            // characteristics and the other as its back.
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
        let face_up = made.current_face;
        made.reset_face();
        if double_faced {
            made.current_face = face_up;
        }
        Some(made)
    }

    /// Extracts the copiable values of an object on the battlefield (Rule 707.2).
    /// Copiable values include base characteristics modified ONLY by Layer 1 copy effects.
    pub fn copiable_values_of(&self, group_id: GroupId) -> Option<mtg_ir::CopiableValues> {
        let group = self.battlefield.find(group_id)?;
        let mut chars = ComputedCharacteristics::from_base(&group.state, self.catalog.as_ref());
        let mut effects: Vec<ContinuousEffectRecord> = self
            .continuous_effects
            .iter()
            .filter(|rec| rec.modification.layer() == mtg_ir::Layer::Copy)
            .filter(|rec| rec.filter.is_some() || group.state.applied_effects.contains(&rec.id))
            .cloned()
            .collect();
        effects.extend(self.static_copy_sources(group).map(|(source, copy)| {
            ContinuousEffectRecord {
                id: EffectId(0),
                timestamp: source.state.timestamp.0,
                source: source.id,
                controller: self.effective_controller(source),
                duration: EffectDuration::WhileSourceOnBattlefield,
                modification: copy.modification(),
                filter: None,
                condition: None,
            }
        }));
        // A face-down permanent that became a copy is still a face-down 2/2 (rule 708.10).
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
            // A copy has the mana cost that it copied, and so does a copy of it (rule 707.3).
            _ if is_copy => chars.mana_cost.clone(),
            // A copy of a melded permanent has mana value 0 (rule 713.5c).
            ObjectKind::Card(_) if group.state.melded.is_some() => None,
            ObjectKind::Card(card_id) => self
                .catalog
                .get(card_id)
                .and_then(|c| c.active_face(&group.state).mana_cost.clone()),
            ObjectKind::Token(token) => token.mana_cost.clone(),
            _ => None,
        };
        // An ability that names its granter keeps meaning that object on a copy (rule 201.5a).
        let granter = chars
            .abilities
            .iter()
            .zip(&chars.ability_granters)
            .find_map(|(a, g)| g.filter(|_| crate::granter::names_granter(a)))
            .map(|g| g.0);
        Some(mtg_ir::CopiableValues {
            granter,
            name: chars.name,
            card_types: chars.card_types,
            supertypes: chars.supertypes,
            subtypes: chars.subtypes,
            colors: chars.colors,
            power: chars.power,
            toughness: chars.toughness,
            keywords: chars.keywords,
            abilities: chars.abilities,
            mana_cost,
            enchant: chars.enchant,
            interchangeable_key: chars.interchangeable_key,
        })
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
