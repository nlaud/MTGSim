use crate::continuous::{ContinuousEffectRecord, EffectFilter};
use crate::game::Game;
use crate::object::{Group, ObjectKind, ObjectState, PlayerId};
use crate::resolution::{ResolutionContext, StepResult};
use mtg_ir::ability::Ability;
use mtg_ir::continuous::EffectDuration;
use mtg_ir::effect::Effect;

impl Game {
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
        let mut def = crate::catalog::TokenDef::new("Emblem", Vec::new(), None, None);
        def.abilities = abilities.clone();
        def.source = source;
        def.is_emblem = true;
        let mut state = ObjectState::new_token(def, PlayerId(seat));
        state.summoning_sick = false;
        let timestamp = self.gen_timestamp();
        let new_id = self.gen_group_id();
        let gid = self.command.insert_group(
            Group::new(new_id, crate::qty::Qty::ONE, state)
                .with_timestamp(crate::object::Stamp(timestamp)),
            crate::PilePin::Unpinned,
        );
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
                    filter: EffectFilter::Matching(sa.filter.clone()),
                    condition: sa.condition.clone(),
                });
            }
        }
        self.bump_characteristics_generation();
    }

    pub fn is_emblem(&self, state: &ObjectState) -> bool {
        matches!(&state.kind, ObjectKind::Token(def) if def.is_emblem)
            && self.command.groups.iter().any(|g| g.state == *state)
    }
}
