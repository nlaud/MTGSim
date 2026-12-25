use crate::decision::AbilityBlock;
use crate::events::TriggerContext;
use crate::game::Game;
use crate::object::{Group, GroupId};
use crate::turn::Step;
use mtg_ir::KeywordId;
use mtg_ir::ability::ActivationRestriction;
use mtg_ir::obj_ref::CounterKind;

impl Game {
    pub(crate) fn is_sorcery_time(&self, seat: usize) -> bool {
        matches!(self.step, Step::PreCombatMain | Step::PostCombatMain)
            && seat == self.active_player
            && self.stack.is_empty()
            && self.pending_cast.is_none()
    }

    /// The restriction that keeps the ability of this permanent from being activated now. It is the
    /// same for mana abilities and for all others (rule 602.5).
    pub(crate) fn restriction_blocker(
        &self,
        seat: usize,
        group: &Group,
        index: usize,
        restrictions: &[ActivationRestriction],
        keyword: Option<KeywordId>,
    ) -> Option<AbilityBlock> {
        use ActivationRestriction as R;
        let state = &group.state;
        let blocked = restrictions.iter().find_map(|restriction| {
            let (allowed, block) = match restriction {
                R::SorcerySpeed => (self.is_sorcery_time(seat), AbilityBlock::WrongTiming),
                R::YourUpkeep => (self.is_upkeep_of(seat), AbilityBlock::WrongTiming),
                R::CombatTiming(timing) => {
                    (self.combat_timing_allows(timing), AbilityBlock::WrongTiming)
                }
                R::OncePerTurn => (
                    state
                        .activations_this_turn
                        .get(&index)
                        .is_none_or(|n| *n == 0),
                    AbilityBlock::OncePerTurn,
                ),
                R::ClassLevelIs(level) => (
                    state.class_level.max(1) == *level,
                    AbilityBlock::ConditionNotMet,
                ),
                R::ClassLevelAtLeast(level) => (
                    state.class_level.max(1) >= *level,
                    AbilityBlock::ConditionNotMet,
                ),
                R::Solved => (state.solved, AbilityBlock::ConditionNotMet),
                R::ChargeAtLeast(count) => (
                    state
                        .counters
                        .get(&CounterKind::Charge)
                        .is_some_and(|charge| *charge >= crate::qty::Qty::from(u64::from(*count))),
                    AbilityBlock::ConditionNotMet,
                ),
                R::AttackedThisTurn => (state.attacked_this_turn, AbilityBlock::ConditionNotMet),
                R::OnlyIf(_) => (
                    self.activation_condition_holds(seat, group.id, restriction),
                    AbilityBlock::ConditionNotMet,
                ),
                R::OnlyOnce | R::AsInstant => return None,
            };
            (!allowed).then_some(block)
        });
        blocked.or_else(|| {
            self.is_used_up(seat, group, index, restrictions, keyword)
                .then_some(AbilityBlock::AlreadyUsed)
        })
    }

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
