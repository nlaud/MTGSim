use crate::game::Game;
use crate::object::{Group, GroupId};
use crate::triggers::DelayedTrigger;
use mtg_ir::effect::Effect;
use mtg_ir::keyword::KeywordId;
use mtg_ir::trigger::{PlayerFilter, StepPattern, Trigger, TriggeredAbility};

pub(super) fn cast_it_next_upkeep() -> TriggeredAbility {
    TriggeredAbility {
        trigger: Trigger::Phase {
            step: StepPattern::BeginningOfUpkeep,
            whose: PlayerFilter::You,
        },
        effects: vec![Effect::PlayExiled { suspended: true }],
        optional: false,
        intervening_if: None,
        limit: None,
        functions_in: None,
    }
}

pub(super) fn casts_again(trigger: &TriggeredAbility) -> bool {
    *trigger == cast_it_next_upkeep()
}

impl Game {
    pub(crate) fn rebounds(&self, spell: &Group) -> bool {
        spell.state.cast_from_hand
            && self
                .compute_characteristics(spell)
                .keywords
                .contains(&KeywordId::Rebound)
    }

    pub(crate) fn cast_again_next_upkeep(&mut self, exiled: GroupId, controller: usize) {
        let id = self.gen_group_id().0;
        self.delayed_triggers.push(DelayedTrigger {
            object: None,
            id,
            source: exiled,
            controller,
            ability: cast_it_next_upkeep(),
            one_shot: true,
            until_end_of_turn: false,
            x_value: None,
            granter: None,
        });
    }
}
