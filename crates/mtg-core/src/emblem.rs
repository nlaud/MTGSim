//! Emblems (rule 114): objects in the command zone that have only abilities.

use crate::continuous::ContinuousEffectRecord;
use crate::game::Game;
use crate::object::{ObjectKind, ObjectState, PlayerId};
use crate::resolution::{ResolutionContext, StepResult};
use mtg_ir::ability::Ability;
use mtg_ir::continuous::EffectDuration;
use mtg_ir::effect::Effect;

impl Game {
    /// A player gets an emblem: it goes to the command zone with the abilities, and the player
    /// controls and owns it (rules 114.1, 114.2, 109.4c).
    pub(crate) fn action_create_emblem(
        &mut self,
        eff: &Effect,
        controller: usize,
        context: &mut ResolutionContext,
        _step_res: &mut StepResult,
    ) {
        let Effect::CreateEmblem { player, abilities } = eff else {
            return;
        };
        // The card that made the emblem, so the table can show its text (rule 114.1).
        let source = context
            .source_snapshot
            .as_ref()
            .and_then(|snap| match &snap.state.kind {
                ObjectKind::Card(card_id) => Some(card_id.clone()),
                ObjectKind::Token(_) => None,
                ObjectKind::Ability(ab) => ab.source_card_id.clone(),
            });
        for seat in self.eval_context_player(player, controller, context) {
            self.put_emblem_in_command_zone(seat, abilities.clone(), source.clone());
        }
    }

    pub(crate) fn put_emblem_in_command_zone(
        &mut self,
        seat: usize,
        abilities: Vec<Ability>,
        source: Option<String>,
    ) {
        // An emblem has no characteristics other than its abilities (rule 114.3). The card that
        // made it is not a characteristic: it is there for the table to show.
        let mut def = crate::catalog::TokenDef::new("Emblem", Vec::new(), None, None);
        def.abilities = abilities.clone();
        def.source = source;
        let mut state = ObjectState::new_token(def, PlayerId(seat));
        state.summoning_sick = false;
        let timestamp = self.gen_timestamp();
        state.timestamp = crate::object::Stamp(timestamp);
        let gid = self.gen_group_id();
        self.command.insert(state, crate::qty::Qty::ONE, false, gid);
        // Its static abilities work for as long as the game lasts (rule 114.4).
        for ability in abilities {
            let Ability::Static(sa) = ability else {
                continue;
            };
            for modification in sa.modifications {
                let id = self.gen_effect_id();
                self.continuous_effects.push(ContinuousEffectRecord {
                    id,
                    timestamp,
                    source: gid,
                    controller: seat,
                    duration: EffectDuration::Indefinite,
                    modification,
                    filter: Some(sa.filter.clone()),
                    condition: sa.condition.clone(),
                });
            }
        }
        self.bump_characteristics_generation();
    }

    /// Whether the object is an emblem.
    pub fn is_emblem(&self, state: &ObjectState) -> bool {
        matches!(&state.kind, ObjectKind::Token(def) if def.name == "Emblem")
            && self.command.groups.iter().any(|g| g.state == *state)
    }
}
