use crate::decision::{DecisionRequest, LibraryArrangeKind, PermanentPickPurpose};
use crate::events::{GameEvent, GameEventKind};
use crate::game::Game;
use crate::library_actions::PendingArrange;
use crate::object::GroupId;
use crate::qty::Qty;
use crate::queued_choices::QueuedChoice;
use crate::replacement::PendingEvent;
use crate::resolution::{PendingResolutionChoice, ResolutionContext, StepResult};
use crate::zone::ZoneId;
use mtg_ir::card_type::CardType;
use mtg_ir::effect::{Affected, Effect};
use mtg_ir::obj_ref::{CounterKind, ObjRef};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Explorer {
    pub object: GroupId,
    pub seat: usize,
}

impl Game {
    pub(crate) fn action_explore(
        &mut self,
        eff: &Effect,
        controller: usize,
        context: &mut ResolutionContext,
        _step_res: &mut StepResult,
    ) {
        let Effect::Explore { target } = eff else {
            return;
        };
        let mut explorers = Vec::new();
        for (gid, qty, _) in self.get_affected_groups(target, controller, context) {
            let Some(seat) = self
                .battlefield
                .find(gid)
                .map(|g| self.effective_controller(g))
            else {
                continue;
            };
            for _ in 0..qty.to_usize().unwrap_or(1) {
                let object = self
                    .split_and_pin_one(ZoneId::Battlefield, gid)
                    .unwrap_or(gid);
                explorers.push(Explorer { object, seat });
            }
        }
        if explorers.is_empty()
            && let Some(object) = departed_explorer(target, context)
            && let Some(seat) = self.lki.get(object).map(|s| s.state.controller.0)
        {
            explorers.push(Explorer { object, seat });
        }
        self.explore_next(explorers, context);
    }

    pub(crate) fn explore_next(
        &mut self,
        explorers: Vec<Explorer>,
        context: &mut ResolutionContext,
    ) {
        let seats = self.apnap_order(explorers.iter().map(|e| e.seat).collect());
        let Some(&seat) = seats.first() else {
            return;
        };
        let options: Vec<GroupId> = explorers
            .iter()
            .filter(|e| e.seat == seat && self.battlefield.find(e.object).is_some())
            .map(|e| e.object)
            .collect();
        match options.as_slice() {
            [_, _, ..] => {
                let asker = self.stack_group_asker(context.source);
                context.pending = Some(PendingResolutionChoice::Explore { explorers });
                self.pending_request = Some(DecisionRequest::ChoosePermanent {
                    seat,
                    purpose: PermanentPickPurpose::Explore,
                    options,
                    cancellable: false,
                    source_name: asker.source_name,
                    text: asker.text,
                });
            }
            _ => {
                if let Some(first) = explorers.iter().find(|e| e.seat == seat) {
                    let object = first.object;
                    self.explore_with(object, explorers, context);
                }
            }
        }
    }

    pub(crate) fn explore_with(
        &mut self,
        object: GroupId,
        mut explorers: Vec<Explorer>,
        context: &mut ResolutionContext,
    ) {
        let Some(place) = explorers.iter().position(|e| e.object == object) else {
            return;
        };
        let seat = explorers.remove(place).seat;
        context.queued_choices.insert(
            0,
            QueuedChoice::Explored {
                object,
                remaining: explorers,
            },
        );
        let Some((top, state)) = self.split_top_library_cards(seat, 1).pop() else {
            return;
        };
        self.reveal_object_state(seat, &state);
        let is_land = self
            .get_card_def(&state.kind)
            .is_some_and(|d| d.face.card_types.contains(&CardType::Land));
        if is_land {
            self.apply_and_execute_event(PendingEvent::ZoneChange {
                object: top,
                from: ZoneId::Library(seat),
                to: ZoneId::Hand(seat),
                qty: Qty::ONE,
                under: None,
            });
            return;
        }
        if let Some(holder) = self
            .battlefield
            .find(object)
            .map(|g| self.effective_controller(g))
        {
            self.apply_and_execute_event(PendingEvent::PutCounters {
                object,
                controller: holder,
                counter: CounterKind::P1P1,
                count: Qty::from(self.counters_put_factor(seat, CounterKind::P1P1)),
                qty: Qty::ONE,
            });
        }
        self.start_arrange_batch(
            vec![PendingArrange {
                seat,
                library_owner: seat,
                kind: LibraryArrangeKind::Explore,
                cards: vec![(top, state)],
                answer: None,
            }],
            context,
        );
    }

    pub(crate) fn finish_explore(
        &mut self,
        object: GroupId,
        remaining: Vec<Explorer>,
        context: &mut ResolutionContext,
    ) {
        self.game_events.push(GameEvent {
            kind: GameEventKind::Explore { object },
            qty: Qty::ONE,
        });
        self.explore_next(remaining, context);
    }
}

fn departed_explorer(target: &Affected, context: &ResolutionContext) -> Option<GroupId> {
    match target {
        Affected::Ref(ObjRef::Source) => Some(context.source_permanent()),
        Affected::Ref(ObjRef::Triggering) => context
            .trigger_context
            .as_ref()
            .and_then(|tc| tc.triggering_object.as_ref())
            .map(|snap| snap.old_group_id),
        _ => None,
    }
}
