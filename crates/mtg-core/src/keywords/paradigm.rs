use crate::game::Game;
use crate::object::{Group, ObjectState};
use crate::triggers::DelayedTrigger;
use crate::zone::{ObjectSnapshot, ZoneId};
use mtg_ir::Ability;
use mtg_ir::effect::{Affected, Effect};
use mtg_ir::keyword::KeywordId;
use mtg_ir::obj_ref::ObjRef;
use mtg_ir::trigger::{PlayerFilter, StepPattern, Trigger, TriggeredAbility};

fn cast_a_copy() -> TriggeredAbility {
    TriggeredAbility {
        trigger: Trigger::Phase {
            step: StepPattern::BeginningOfPreCombatMain,
            whose: PlayerFilter::You,
        },
        effects: vec![Effect::CastCopy {
            cards: Affected::Ref(ObjRef::Triggering),
            without_paying: true,
            transformed: false,
        }],
        optional: false,
        intervening_if: None,
        limit: None,
        functions_in: None,
    }
}

pub(super) fn casts_a_copy(trigger: &TriggeredAbility) -> bool {
    *trigger == cast_a_copy()
}

impl Game {
    pub(crate) fn has_paradigm(&self, spell: &ObjectState) -> bool {
        self.may_have_keyword(KeywordId::Paradigm)
            && self.get_card_def(&spell.kind).is_some_and(|def| {
                def.active_face(spell)
                    .abilities
                    .contains(&Ability::Keyword(KeywordId::Paradigm))
            })
    }

    fn spell_name(&self, spell: &ObjectState) -> Option<String> {
        self.get_card_def(&spell.kind)
            .map(|def| def.active_name(spell).to_string())
    }

    pub(crate) fn begin_paradigm(&mut self, spell: &Group) {
        if !self.has_paradigm(&spell.state) {
            return;
        }
        let controller = spell.state.controller.0;
        let name = self.spell_name(&spell.state);
        let resolved_before = self.delayed_triggers.iter().any(|delayed| {
            delayed.controller == controller
                && casts_a_copy(&delayed.ability)
                && delayed
                    .object
                    .as_ref()
                    .is_some_and(|object| self.spell_name(&object.state) == name)
        });
        if resolved_before {
            return;
        }
        let id = self.gen_group_id().0;
        self.delayed_triggers.push(DelayedTrigger {
            id,
            source: spell.id,
            controller,
            ability: cast_a_copy(),
            one_shot: false,
            until_end_of_turn: false,
            object: Some(Box::new(ObjectSnapshot {
                old_group_id: spell.id,
                state: spell.state.clone(),
                zone: ZoneId::Stack,
                types: None,
            })),
            x_value: None,
            granter: None,
        });
    }
}
