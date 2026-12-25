use crate::events::{GameEvent, GameEventKind};
use crate::game::Game;
use crate::object::{GroupId, TargetChoice};
use crate::qty::Qty;
use crate::replacement::PendingEvent;
use crate::resolution::{ResolutionContext, StepResult};
use mtg_ir::card_type::CardType;
use mtg_ir::effect::{Affected, Effect};

impl Game {
    pub(crate) fn affected_pair(
        &self,
        first: &Affected,
        second: &Affected,
        controller: usize,
        context: &ResolutionContext,
    ) -> (Option<GroupId>, Option<GroupId>) {
        let target_at = |slot: usize| match context.current_targets.get(slot) {
            Some(TargetChoice::Object(gid)) if !context.is_illegal_target(slot) => Some(*gid),
            _ => None,
        };
        let resolve = |aff: &Affected, slot: usize| match aff {
            Affected::Target(_) => target_at(slot),
            _ => self
                .get_affected_groups(aff, controller, context)
                .into_iter()
                .next()
                .map(|(gid, _, _)| gid),
        };
        match (first, second) {
            (Affected::Target(spec), Affected::Ref(_)) if spec.count >= 2 => {
                (target_at(0), target_at(1))
            }
            _ => {
                let first_slots = first.target_spec().map_or(0, |s| s.count.max(1) as usize);
                (resolve(first, 0), resolve(second, first_slots))
            }
        }
    }

    pub(crate) fn action_fight(
        &mut self,
        eff: &Effect,
        controller: usize,
        context: &mut ResolutionContext,
        _step_res: &mut StepResult,
    ) {
        let Effect::Fight { first, second } = eff else {
            return;
        };
        let (Some(a), Some(b)) = self.affected_pair(first, second, controller, context) else {
            return;
        };
        let (Some(a_power), Some(b_power)) = (self.fighter_power(a), self.fighter_power(b)) else {
            return;
        };
        let fights = if a == b {
            vec![(a, a, a_power * 2)]
        } else {
            vec![(a, b, a_power), (b, a, b_power)]
        };
        for (fighter, _, _) in &fights {
            self.game_events.push(GameEvent {
                kind: GameEventKind::Fight { object: *fighter },
                qty: Qty::ONE,
            });
        }
        for (source, target, power) in fights {
            if power > 0 {
                self.apply_and_execute_event(PendingEvent::Damage {
                    source,
                    target: TargetChoice::Object(target),
                    amount: Qty::from(i64::from(power)),
                    is_combat: false,
                    qty: Qty::ONE,
                });
            }
        }
    }

    fn fighter_power(&self, id: GroupId) -> Option<i32> {
        let group = self.battlefield.find(id)?;
        self.with_characteristics(group, |c| {
            c.card_types
                .contains(&CardType::Creature)
                .then(|| c.power.unwrap_or(0))
        })
    }
}
