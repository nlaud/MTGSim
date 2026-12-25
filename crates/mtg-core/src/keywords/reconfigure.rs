use crate::game::Game;
use crate::object::{Group, GroupId};
use mtg_ir::Ability;
use mtg_ir::card_type::CardType;
use mtg_ir::continuous::{ContinuousModification, EffectDuration};
use mtg_ir::keyword::KeywordId;

impl Game {
    pub(crate) fn can_be_reconfigured(&self, group: &Group) -> bool {
        self.with_characteristics(group, |c| {
            c.abilities.iter().any(|entry| {
                matches!(
                    entry.ability,
                    Ability::Activated {
                        keyword: Some(KeywordId::Reconfigure),
                        ..
                    }
                )
            })
        })
    }

    pub(crate) fn stop_being_a_creature_while_attached(&mut self, equipment: GroupId) {
        let Some(group) = self.battlefield.find(equipment) else {
            return;
        };
        if group.state.reconfigured.is_some() || !self.can_be_reconfigured(group) {
            return;
        }
        let controller = self.effective_controller(group);
        let effect = self.apply_effect_to_objects(
            &[equipment],
            ContinuousModification::RemoveType(CardType::Creature),
            EffectDuration::Indefinite,
            equipment,
            controller,
        );
        if let Some(group) = self.battlefield.find_mut(equipment) {
            group.state.reconfigured = effect;
        }
    }

    pub(crate) fn be_a_creature_again(&mut self, equipment: GroupId) {
        let Some(group) = self.battlefield.find_mut(equipment) else {
            return;
        };
        let Some(effect) = group.state.reconfigured.take() else {
            return;
        };
        group.state.applied_effects.retain(|id| *id != effect);
        let still_used = self
            .battlefield
            .groups
            .iter()
            .any(|group| group.state.applied_effects.contains(&effect));
        if !still_used {
            self.continuous_effects.retain(|e| e.id != effect);
        }
        self.bump_characteristics_generation();
    }
}
