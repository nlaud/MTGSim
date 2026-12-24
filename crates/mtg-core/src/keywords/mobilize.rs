use crate::game::Game;
use crate::resolution::ResolutionContext;
use mtg_ir::effect::{Affected, CombatEntry, DefenderSpec, Effect};
use mtg_ir::filter::Filter;
use mtg_ir::mana::Color;
use mtg_ir::obj_ref::{ObjRef, PlayerRef, Value};
use mtg_ir::trigger::{EventPattern, TriggeredAbility};

pub(super) fn trigger(count: Value) -> TriggeredAbility {
    super::event_trigger(
        EventPattern::Attacks {
            filter: Filter::SelfRef,
            alone: false,
        },
        vec![
            Effect::CreateToken {
                count,
                power: 1,
                toughness: 1,
                colors: vec![Color::Red],
                subtypes: vec!["Warrior".to_string()],
                card_types: Vec::new(),
                keywords: Vec::new(),
                abilities: Vec::new(),
                player: PlayerRef::You,
                name: None,
                supertypes: Vec::new(),
            },
            Effect::EnterCombat {
                object: Affected::Ref(ObjRef::Result(0)),
                entry: CombatEntry::Attacking {
                    tapped: true,
                    defender: DefenderSpec::Choose,
                },
            },
            Effect::SacrificeAtTheEndStep {
                object: ObjRef::Result(0),
            },
        ],
    )
}

impl Game {
    pub(crate) fn sacrifice_at_the_end_step(
        &mut self,
        object: &ObjRef,
        controller: usize,
        context: &ResolutionContext,
    ) {
        let made: Vec<_> = context
            .result_objects(object)
            .iter()
            .map(|item| item.group_id)
            .collect();
        let mark = self.gen_effect_id();
        let mut marked = false;
        for token in made {
            if let Some(group) = self.battlefield.find_mut(token) {
                group.state.applied_effects.push(mark);
                marked = true;
            }
        }
        if marked {
            self.sacrifice_marked_at_the_end_step(mark, controller, context);
        }
    }
}
