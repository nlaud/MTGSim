use crate::combat_entry::{PendingCombat, PendingCombatEntry};
use crate::decision::DecisionRequest;
use crate::game::Game;
use crate::object::GroupId;
use crate::qty::Qty;
use crate::resolution::{PendingResolutionChoice, ResolutionContext, StepResult};
use crate::triggers::DelayedTrigger;
use crate::zone::ZoneId;
use mtg_ir::effect::{Affected, Effect};
use mtg_ir::filter::Filter;
use mtg_ir::obj_ref::ObjRef;
use mtg_ir::trigger::{EventPattern, PlayerFilter, StepPattern, Trigger, TriggeredAbility};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MyriadOffer {
    pub controller: usize,
    pub not_asked: Vec<usize>,
    pub attacked: Vec<usize>,
}

pub(super) fn trigger() -> TriggeredAbility {
    super::event_trigger(
        EventPattern::Attacks {
            filter: Filter::SelfRef,
            alone: false,
        },
        vec![Effect::Myriad],
    )
}

pub(super) fn exile_at_end_of_combat() -> TriggeredAbility {
    TriggeredAbility {
        trigger: Trigger::Phase {
            step: StepPattern::EndOfCombat,
            whose: PlayerFilter::Any,
        },
        effects: vec![Effect::Exile {
            target: Affected::Filtered(Filter::CreatedWithSource),
            until: None,
        }],
        optional: false,
        intervening_if: None,
        limit: None,
        functions_in: None,
    }
}

pub(super) fn exiles_the_tokens(trigger: &TriggeredAbility) -> bool {
    *trigger == exile_at_end_of_combat()
}

impl Game {
    pub(crate) fn begin_myriad(&mut self, controller: usize, context: &mut ResolutionContext) {
        let defending = self.defending_player_of(&ObjRef::Source, context);
        let not_asked = (0..self.players.len())
            .filter(|&seat| seat != controller && Some(seat) != defending)
            .filter(|&seat| !self.players[seat].lost)
            .collect();
        let offer = MyriadOffer {
            controller,
            not_asked,
            attacked: Vec::new(),
        };
        self.ask_myriad(offer, context);
    }

    fn ask_myriad(&mut self, offer: MyriadOffer, context: &mut ResolutionContext) {
        let Some(&seat) = offer.not_asked.first() else {
            self.make_myriad_tokens(&offer, context);
            return;
        };
        let asker = self.stack_group_asker(context.source);
        self.pending_request = Some(DecisionRequest::ChooseOptional {
            seat: offer.controller,
            ability: context.source,
            source_name: asker.source_name,
            text: format!("Create a token that attacks Seat {}?", seat + 1),
            skips_step: false,
        });
        context.pending = Some(PendingResolutionChoice::Myriad(offer));
    }

    pub(crate) fn answer_myriad(&mut self, mut offer: MyriadOffer, accept: bool) {
        let seat = offer.not_asked.remove(0);
        if accept {
            offer.attacked.push(seat);
        }
        if let Some(mut res) = self.pending_resolution.take() {
            self.ask_myriad(offer, &mut res.context);
            self.pending_resolution = Some(res);
        }
    }

    fn make_myriad_tokens(&mut self, offer: &MyriadOffer, context: &mut ResolutionContext) {
        let source = context.source_permanent();
        let mut made = StepResult::default();
        for &seat in &offer.attacked {
            let before = made.objects.len();
            self.create_token_copy_of(offer.controller, source, context, &mut made);
            let tokens: Vec<(GroupId, Qty)> = made.objects[before..]
                .iter()
                .map(|item| (item.group_id, item.qty.clone()))
                .collect();
            for (token, qty) in tokens {
                self.send_myriad_token(token, qty, seat, context);
            }
        }
        if made.objects.is_empty() {
            return;
        }
        let id = self.gen_group_id().0;
        self.delayed_triggers.push(DelayedTrigger {
            id,
            source: context.source,
            controller: offer.controller,
            ability: exile_at_end_of_combat(),
            one_shot: true,
            until_end_of_turn: false,
            object: self
                .snapshot_object(context.source, ZoneId::Stack)
                .map(Box::new),
            x_value: None,
            granter: None,
        });
        if let Some(step) = context.steps.last_mut() {
            step.objects.append(&mut made.objects);
        }
    }

    fn send_myriad_token(
        &mut self,
        token: GroupId,
        qty: Qty,
        seat: usize,
        context: &ResolutionContext,
    ) {
        let made_by = context.source;
        let Some(token) = self.modify_battlefield_state(token, &qty, |state| {
            state.tapped = true;
            state.put_with = Some(made_by);
        }) else {
            return;
        };
        let Some(group) = self.battlefield.find(token) else {
            return;
        };
        let joins = self.combat_in_progress()
            && self.can_join_combat(token)
            && self.effective_controller(group) == self.active_player;
        if joins {
            self.pending_combat_entries.push(PendingCombatEntry {
                group: token,
                qty,
                kind: PendingCombat::AttackSeat(seat),
            });
        }
    }
}
