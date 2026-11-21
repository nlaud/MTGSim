//! Copiable values and Layer 1 copy effects (Rule 707).

use crate::continuous::ComputedCharacteristics;
use crate::game::Game;
use crate::object::{GroupId, ObjectKind};

impl Game {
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
