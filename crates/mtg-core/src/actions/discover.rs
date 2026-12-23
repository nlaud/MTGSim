use crate::decision::DecisionRequest;
use crate::game::Game;
use crate::object::{Group, GroupId, ObjectState};
use crate::qty::Qty;
use crate::queued_choices::QueuedChoice;
use crate::replacement::PendingEvent;
use crate::resolution::{
    CastCopyState, PendingResolutionChoice, ResolutionContext, StepResult, StepResultItem,
};
use crate::zone::{ObjectSnapshot, ZoneId};
use mtg_ir::card_type::CardType;
use mtg_ir::effect::Effect;
use mtg_ir::keyword_action::KeywordAction;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Discovery {
    pub seat: usize,
    pub card: Option<GroupId>,
    pub rest: Vec<GroupId>,
    pub max_mana_value: u32,
}

impl Game {
    pub(crate) fn action_discover(
        &mut self,
        eff: &Effect,
        controller: usize,
        context: &mut ResolutionContext,
        step_res: &mut StepResult,
    ) {
        let Effect::Discover { player, value } = eff else {
            return;
        };
        let max_mana_value = self
            .eval_context_value(value, context)
            .to_usize()
            .map_or(u32::MAX, |n| u32::try_from(n).unwrap_or(u32::MAX));
        let seats = self.eval_context_player(player, controller, context);
        let Some(&seat) = seats.first() else {
            return;
        };
        step_res.action = Some(KeywordAction::Discover);
        let mut discovery = Discovery {
            seat,
            card: None,
            rest: Vec::new(),
            max_mana_value,
        };
        while let Some(exiled) = self.exile_top_card(seat) {
            if self.is_discoverable(exiled, max_mana_value) {
                discovery.card = Some(exiled);
                break;
            }
            discovery.rest.push(exiled);
        }
        let Some((card, state)) = discovery
            .card
            .and_then(|id| Some((id, self.exile.find(id)?.state.clone())))
        else {
            self.finish_discovery(discovery);
            return;
        };
        let name = self.public_object_name(&state);
        step_res.objects.push(StepResultItem {
            group_id: card,
            qty: Qty::ONE,
            snapshot: ObjectSnapshot {
                old_group_id: card,
                state,
                zone: ZoneId::Exile,
                types: None,
            },
        });
        if !self.can_cast_free(seat, card, Some(max_mana_value)) {
            self.finish_discovery(discovery);
            return;
        }
        let asker = self.stack_group_asker(context.source);
        context.pending = Some(PendingResolutionChoice::Discover(discovery));
        self.pending_request = Some(DecisionRequest::ChooseEffectOption {
            seat,
            title: format!("Discover {max_mana_value}"),
            options: vec![
                format!("Cast {name} without paying its mana cost"),
                format!("Put {name} into your hand"),
            ],
            cancellable: false,
            source_name: asker.source_name,
            text: asker.text,
        });
    }

    pub(crate) fn exile_top_card(&mut self, seat: usize) -> Option<GroupId> {
        let top = self.players[seat].library.top().map(|g| g.id)?;
        self.apply_and_execute_event(PendingEvent::ZoneChange {
            under: None,
            object: top,
            from: ZoneId::Library(seat),
            to: ZoneId::Exile,
            qty: Qty::ONE,
        });
        let Some((ZoneId::Exile, landed)) = self.lki.moved_to(top) else {
            return None;
        };
        let pinned = self.split_and_pin_one(ZoneId::Exile, landed)?;
        if let Some(state) = self.exile.find(pinned).map(|g| g.state.clone()) {
            self.reveal_object_state(seat, &state);
        }
        Some(pinned)
    }

    fn is_discoverable(&self, card: GroupId, max_mana_value: u32) -> bool {
        self.exile
            .find(card)
            .and_then(|g| self.get_card_def(&g.state.kind))
            .is_some_and(|def| {
                !def.face.card_types.contains(&CardType::Land)
                    && def.face.mana_cost.as_ref().map_or(0, |m| m.mana_value()) <= max_mana_value
            })
    }

    pub(crate) fn answer_discover(
        &mut self,
        choice: usize,
        discovery: Discovery,
        context: &mut ResolutionContext,
    ) -> Option<GroupId> {
        let cast = discovery.card.filter(|_| choice == 0);
        if cast.is_some() {
            context.pending = Some(PendingResolutionChoice::CastCopy(CastCopyState {
                free: true,
                max_mana_value: Some(discovery.max_mana_value),
                ..CastCopyState::default()
            }));
        }
        context
            .queued_choices
            .insert(0, QueuedChoice::Discovered(discovery));
        cast
    }

    pub(crate) fn finish_discovery(&mut self, discovery: Discovery) {
        let Discovery {
            seat, card, rest, ..
        } = discovery;
        let uncast = card.and_then(|id| Some((id, self.exile.find(id)?.state.clone())));
        if let Some((card, state)) = uncast {
            self.lki.record(card, state, ZoneId::Exile);
            self.apply_and_execute_event(PendingEvent::ZoneChange {
                under: None,
                object: card,
                from: ZoneId::Exile,
                to: ZoneId::Hand(seat),
                qty: Qty::ONE,
            });
        }
        self.put_exiled_on_bottom_at_random(seat, rest);
        self.keyword_action_done(KeywordAction::Discover, seat, card);
    }

    pub(crate) fn put_exiled_on_bottom_at_random(&mut self, seat: usize, exiled: Vec<GroupId>) {
        let mut cards: Vec<ObjectState> = Vec::new();
        for id in exiled {
            let split = self.gen_group_id();
            if let Some(group) = self.exile.split_off(id, &Qty::ONE, split) {
                self.lki.record(id, group.state.clone(), ZoneId::Exile);
                cards.push(group.state);
            }
        }
        for i in (1..cards.len()).rev() {
            let j = self.rng.next_bounded(i as u64 + 1) as usize;
            cards.swap(i, j);
        }
        for mut state in cards {
            state.become_new_object();
            let new_id = self.gen_group_id();
            self.players[seat]
                .library
                .push_bottom(Group::new(new_id, Qty::ONE, state));
        }
    }
}
