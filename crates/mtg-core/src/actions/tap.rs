use crate::events::{GameEvent, GameEventKind};
use crate::game::Game;
use crate::object::GroupId;
use crate::qty::Qty;
use crate::resolution::{ResolutionContext, StepResult, StepResultItem};
use crate::zone::{ObjectSnapshot, ZoneId};
use mtg_ir::effect::Effect;
use mtg_ir::obj_ref::CounterKind;

impl Game {
    /// `qty` objects of the pile `object` became tapped, so each of them triggers the abilities
    /// that watch for it (rule 603.2). A permanent that was already tapped, or that entered tapped,
    /// never gets here (rule 701.26a).
    pub(crate) fn emit_becomes_tapped(&mut self, object: GroupId, qty: Qty) {
        // A condition can read what is tapped ("as long as you control no untapped lands"), and
        // a permanent tapped in place leaves the pile count the layers cache is keyed on as it was.
        self.bump_characteristics_generation();
        self.game_events.push(GameEvent {
            kind: GameEventKind::BecomesTapped { object },
            qty,
        });
    }

    /// `qty` objects of the pile `object` became untapped, so each of them triggers the abilities
    /// that watch for it (rule 603.2). A permanent that was already untapped never gets here.
    pub(crate) fn emit_becomes_untapped(&mut self, object: GroupId, qty: Qty) {
        self.bump_characteristics_generation();
        self.game_events.push(GameEvent {
            kind: GameEventKind::BecomesUntapped { object },
            qty,
        });
    }

    pub(crate) fn action_tap_or_untap(
        &mut self,
        eff: &Effect,
        controller: usize,
        context: &mut ResolutionContext,
        step_res: &mut StepResult,
    ) {
        let (Effect::Tap { target } | Effect::Untap { target }) = eff else {
            return;
        };
        let tapped = matches!(eff, Effect::Tap { .. });
        let affected = self.get_affected_groups(target, controller, context);
        for (gid, qty, state) in affected {
            let taps = tapped && !state.tapped;
            let untaps = !tapped
                && state.tapped
                && state
                    .counters
                    .get(&CounterKind::Stun)
                    .is_none_or(|n| *n <= Qty::ZERO);
            let snapshot = ObjectSnapshot {
                old_group_id: gid,
                state,
                zone: ZoneId::Battlefield,
                types: self.types_in_play(gid),
            };
            step_res.objects.push(StepResultItem {
                group_id: gid,
                qty,
                snapshot,
            });
            let tap_qty = step_res
                .objects
                .last()
                .map(|o| o.qty.clone())
                .unwrap_or(Qty::ONE);
            let now = self.modify_battlefield_state(gid, &tap_qty, |state| {
                let stun = state.counters.get(&CounterKind::Stun).cloned();
                match stun {
                    Some(n) if !tapped && n > Qty::ZERO => {
                        let next = &n - &Qty::ONE;
                        if next.is_zero() {
                            state.counters.remove(&CounterKind::Stun);
                        } else {
                            state.counters.insert(CounterKind::Stun, next);
                        }
                    }
                    _ => state.tapped = tapped,
                }
            });
            if let Some(now) = now {
                if taps {
                    self.emit_becomes_tapped(now, tap_qty);
                } else if untaps {
                    self.emit_becomes_untapped(now, tap_qty);
                }
            }
        }
    }
}
