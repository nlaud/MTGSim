use crate::events::TriggerContext;
use crate::game::Game;
use crate::object::GroupId;
use mtg_ir::ability::ActivationRestriction;

impl Game {
    pub(crate) fn activation_condition_holds(
        &self,
        seat: usize,
        source: GroupId,
        restriction: &ActivationRestriction,
    ) -> bool {
        match restriction {
            ActivationRestriction::OnlyIf(condition) => self.evaluate_condition_from(
                condition,
                seat,
                Some(source),
                &TriggerContext::default(),
            ),
            _ => true,
        }
    }

    pub(crate) fn activation_conditions_hold(
        &self,
        seat: usize,
        source: GroupId,
        restrictions: &[ActivationRestriction],
    ) -> bool {
        restrictions
            .iter()
            .all(|restriction| self.activation_condition_holds(seat, source, restriction))
    }
}
