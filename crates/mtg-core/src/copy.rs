//! Copiable values and Layer 1 copy effects (Rule 707).

use crate::catalog::TokenDef;
use crate::continuous::ComputedCharacteristics;
use crate::game::Game;
use crate::object::{GroupId, ObjectKind};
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

impl Game {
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

    /// The art of what the permanent is a copy of: the source of the layer 1 copy effect with
    /// the latest timestamp that applies to it (rules 613.2 and 707.3). None when no copy
    /// effect applies, or when the effect did not record what it copied.
    pub fn copy_effect_art(&self, group_id: GroupId) -> Option<ArtSource> {
        let group = self.battlefield.find(group_id)?;
        if group.state.face_down {
            return None;
        }
        let latest = self
            .continuous_effects
            .iter()
            .filter(|rec| rec.modification.layer() == mtg_ir::Layer::Copy)
            .filter(|rec| match &rec.filter {
                Some(_) => false,
                None => group.state.applied_effects.contains(&rec.id),
            })
            .max_by_key(|rec| rec.timestamp)?;
        self.copy_art
            .iter()
            .find(|(id, _)| *id == latest.id)
            .map(|(_, art)| art.clone())
    }

    /// Extracts the copiable values of an object on the battlefield (Rule 707.2).
    /// Copiable values include base characteristics modified ONLY by Layer 1 copy effects.
    pub fn copiable_values_of(&self, group_id: GroupId) -> Option<mtg_ir::CopiableValues> {
        let group = self.battlefield.find(group_id)?;
        let mut chars = ComputedCharacteristics::from_base(&group.state, self.catalog.as_ref());
        for rec in &self.continuous_effects {
            if rec.modification.layer() == mtg_ir::Layer::Copy {
                if let Some(ref filter) = rec.filter {
                    if crate::layers::chars_match_filter(
                        &chars,
                        group,
                        filter,
                        group.id,
                        chars.controller,
                        &self.battlefield.groups,
                    ) {
                        crate::layers::apply_continuous_modification(
                            &mut chars,
                            &rec.modification,
                            None,
                            None,
                        );
                    }
                } else if group.state.applied_effects.contains(&rec.id) {
                    crate::layers::apply_continuous_modification(
                        &mut chars,
                        &rec.modification,
                        None,
                        None,
                    );
                }
            }
        }
        let mana_cost = match &group.state.kind {
            ObjectKind::Card(card_id) => self
                .catalog
                .get(card_id)
                .and_then(|c| c.active_face(&group.state).mana_cost.clone()),
            ObjectKind::Token(token) => token.mana_cost.clone(),
            _ => None,
        };
        Some(mtg_ir::CopiableValues {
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
        })
    }
}
