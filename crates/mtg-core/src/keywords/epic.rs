use crate::game::Game;
use crate::object::{Group, ObjectKind, ObjectState};
use crate::zone::{ObjectSnapshot, ZoneId};
use mtg_ir::Ability;
use mtg_ir::effect::{Affected, Effect};
use mtg_ir::keyword::KeywordId;
use mtg_ir::obj_ref::{ObjRef, Value};

impl Game {
    fn is_epic_spell(&self, state: &ObjectState) -> bool {
        matches!(state.kind, ObjectKind::Card(_))
            && !state.without_epic
            && self.get_card_def(&state.kind).is_some_and(|def| {
                def.active_face(state)
                    .abilities
                    .contains(&Ability::Keyword(KeywordId::Epic))
            })
    }

    pub(crate) fn begin_epic(&mut self, spell: &Group) {
        if !self.is_epic_spell(&spell.state) {
            return;
        }
        let controller = spell.state.controller.0;
        self.players[controller].casts_no_more_spells = true;
        let mut state = spell.state.clone();
        state.without_epic = true;
        let copy = vec![Effect::CopySpellTimes {
            target: Affected::Ref(ObjRef::Triggering),
            count: Value::Fixed(spell.qty.clone()),
            choose_new_targets: true,
        }];
        let id = self.next_effect_id;
        self.next_effect_id += 1;
        self.delayed_triggers.push(crate::triggers::DelayedTrigger {
            id,
            source: spell.id,
            controller,
            ability: super::at_your_upkeep(copy, None),
            one_shot: false,
            until_end_of_turn: false,
            object: Some(Box::new(ObjectSnapshot {
                old_group_id: spell.id,
                state,
                zone: ZoneId::Stack,
                types: None,
            })),
            x_value: None,
            granter: None,
        });
    }
}
