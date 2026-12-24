use crate::game::Game;
use crate::object::GroupId;
use mtg_ir::cost::Cost;
use mtg_ir::effect::{Affected, Effect};
use mtg_ir::keyword::KeywordId;
use mtg_ir::obj_ref::ObjRef;
use mtg_ir::trigger::{Condition, TriggeredAbility};

pub(super) fn trigger(cost: &[Cost]) -> TriggeredAbility {
    super::at_your_upkeep(
        vec![Effect::UnlessPays {
            cost: cost.to_vec(),
            effects: vec![Effect::Sacrifice {
                target: Affected::Ref(ObjRef::Source),
                by_its_controller: false,
            }],
            if_paid: false,
            otherwise: Vec::new(),
        }],
        Some(Condition::EchoDue),
    )
}

impl Game {
    pub(crate) fn echo_is_due(&self, id: GroupId) -> bool {
        self.battlefield
            .find(id)
            .map(|g| g.state.echo_upkeep)
            .or_else(|| self.lki.get(id).map(|s| s.state.echo_upkeep))
            .is_some_and(|settled| settled.is_none_or(|upkeep| upkeep == self.upkeeps_begun))
    }

    pub(crate) fn settle_echo(&mut self) {
        let settled: Vec<GroupId> = self
            .battlefield
            .groups
            .iter()
            .filter(|g| {
                self.effective_controller(g) == self.active_player
                    && self.with_characteristics(g, |c| c.has_keyword(KeywordId::Echo))
            })
            .map(|g| g.id)
            .collect();
        for id in settled {
            if let Some(group) = self.battlefield.find_mut(id) {
                group.state.echo_upkeep = Some(self.upkeeps_begun);
            }
        }
    }

    pub(crate) fn forget_echo(&mut self, id: GroupId) {
        if let Some(group) = self.battlefield.find_mut(id) {
            group.state.echo_upkeep = None;
        }
    }
}
