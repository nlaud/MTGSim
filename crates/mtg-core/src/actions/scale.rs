use crate::continuous::{ContinuousEffectRecord, EffectFilter};
use crate::game::Game;
use crate::qty::Qty;
use crate::replacement::PendingEvent;
use crate::resolution::{ResolutionContext, StepResult};
use mtg_ir::continuous::ContinuousModification;
use mtg_ir::effect::Effect;
use mtg_ir::mana::ManaColor;

impl Game {
    pub(crate) fn action_scale_pt(
        &mut self,
        eff: &Effect,
        controller: usize,
        context: &mut ResolutionContext,
        _step_res: &mut StepResult,
    ) {
        let Effect::ScalePt {
            target,
            factor,
            power,
            toughness,
            duration,
        } = eff
        else {
            return;
        };
        let mult = factor - 1;
        let source = context.source_permanent();
        let affected = self.get_affected_groups(target, controller, context);
        for (gid, qty, _) in affected {
            let Some(group) = self.battlefield.find(gid) else {
                continue;
            };
            let (p, t) = self
                .with_characteristics(group, |c| (c.power.unwrap_or(0), c.toughness.unwrap_or(0)));
            let dp = if *power { p.saturating_mul(mult) } else { 0 };
            let dt = if *toughness {
                t.saturating_mul(mult)
            } else {
                0
            };
            let eid = self.gen_effect_id();
            self.modify_battlefield_state(gid, &qty, |state| {
                if !state.applied_effects.contains(&eid) {
                    state.applied_effects.push(eid);
                }
            });
            let timestamp = self.gen_timestamp();
            self.continuous_effects.push(ContinuousEffectRecord {
                id: eid,
                timestamp,
                source,
                controller,
                duration: *duration,
                modification: ContinuousModification::ModifyPt {
                    power: dp,
                    toughness: dt,
                },
                filter: EffectFilter::AppliedObjects,
                condition: None,
            });
            self.bump_characteristics_generation();
        }
    }

    pub(crate) fn action_double_life(
        &mut self,
        eff: &Effect,
        controller: usize,
        context: &mut ResolutionContext,
        _step_res: &mut StepResult,
    ) {
        let Effect::DoubleLife { player } = eff else {
            return;
        };
        for p in self.eval_context_player(player, controller, context) {
            let cur = self.players[p].life.clone();
            if cur.is_positive() {
                self.apply_and_execute_event(PendingEvent::LifeGain {
                    player: p,
                    amount: cur,
                });
            } else if cur.is_negative() {
                let loss = -cur;
                self.lose_life(p, &loss, Qty::ONE);
            }
        }
    }

    pub(crate) fn action_double_counters(
        &mut self,
        eff: &Effect,
        controller: usize,
        context: &mut ResolutionContext,
        _step_res: &mut StepResult,
    ) {
        let Effect::DoubleCounters { target, counter } = eff else {
            return;
        };
        let affected = self.get_affected_groups(target, controller, context);
        for (gid, qty, _) in affected {
            let Some(group) = self.battlefield.find(gid) else {
                continue;
            };
            let holder = self.effective_controller(group);
            let existing: Vec<_> = group
                .state
                .counters
                .iter()
                .filter(|(k, q)| q.is_positive() && counter.is_none_or(|want| **k == want))
                .map(|(k, q)| (*k, q.clone()))
                .collect();
            for (kind, have) in existing {
                let add = &have * &Qty::from(self.counters_put_factor(controller, kind));
                self.apply_and_execute_event(PendingEvent::PutCounters {
                    object: gid,
                    controller: holder,
                    counter: kind,
                    count: add,
                    qty: qty.clone(),
                });
            }
        }
    }

    pub(crate) fn action_double_mana(
        &mut self,
        eff: &Effect,
        controller: usize,
        context: &mut ResolutionContext,
        _step_res: &mut StepResult,
    ) {
        let Effect::DoubleMana { player } = eff else {
            return;
        };
        let colors = [
            ManaColor::White,
            ManaColor::Blue,
            ManaColor::Black,
            ManaColor::Red,
            ManaColor::Green,
            ManaColor::Colorless,
        ];
        for p in self.eval_context_player(player, controller, context) {
            let pool = &mut self.players[p].mana_pool;
            let adds: Vec<_> = colors
                .into_iter()
                .map(|c| (c, pool.get(c).clone()))
                .filter(|(_, q)| q.is_positive())
                .collect();
            for (color, amt) in adds {
                pool.add(color, &amt);
            }
            if pool.snow.is_positive() {
                pool.snow = &pool.snow + &pool.snow;
            }
        }
    }
}
