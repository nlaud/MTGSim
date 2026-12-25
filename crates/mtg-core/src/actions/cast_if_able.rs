use crate::game::{Game, LogEvent};
use crate::object::{GroupId, ObjectKind};
use crate::qty::Qty;
use crate::replacement::PendingEvent;
use crate::resolution::{CastCopyState, PendingResolutionChoice, ResolutionContext};
use crate::zone::ZoneId;
use mtg_ir::cost::Cost;
use mtg_ir::effect::CardToPlay;
use mtg_ir::obj_ref::PlayerRef;

impl Game {
    pub(crate) fn play_card_if_able(
        &mut self,
        player: &PlayerRef,
        from: CardToPlay,
        controller: usize,
        context: &mut ResolutionContext,
    ) {
        for seat in self.eval_context_player(player, controller, context) {
            let found = match from {
                CardToPlay::RandomInHand => self.reveal_random_hand_card(seat),
                CardToPlay::TopOfLibrary => {
                    self.exile_top_card(seat).map(|card| (card, ZoneId::Exile))
                }
            };
            let Some((card, zone)) = found else {
                continue;
            };
            if let Some(group) = self.find_pending_spell_group(seat, card, false) {
                let state = group.state.clone();
                self.lki.record(card, state, zone);
            }
            if self.is_land_card(seat, card) {
                self.apply_and_execute_event(PendingEvent::ZoneChange {
                    under: Some(seat),
                    object: card,
                    from: zone,
                    to: ZoneId::Battlefield,
                    qty: Qty::ONE,
                });
                continue;
            }
            context.pending = Some(PendingResolutionChoice::CastCopy(CastCopyState {
                queue: vec![card],
                free: true,
                only_playable: true,
                must_cast_as: Some(seat),
                ..CastCopyState::default()
            }));
            self.ask_next_cast_copy(context, seat);
        }
    }

    fn reveal_random_hand_card(&mut self, seat: usize) -> Option<(GroupId, ZoneId)> {
        let count = self.players[seat].hand.total_count().to_usize()?;
        if count == 0 {
            return None;
        }
        let mut place = self.rng.next_bounded(count as u64) as usize;
        let group = self.players[seat].hand.groups.iter().find(|group| {
            let copies = group.qty.to_usize().unwrap_or(usize::MAX);
            let here = place < copies;
            place = place.saturating_sub(copies);
            here
        })?;
        let card = group.id;
        if let ObjectKind::Card(card_id) = &group.state.kind {
            let card_id = card_id.clone();
            self.log_events.push(LogEvent::Reveal { seat, card_id });
        }
        Some((card, ZoneId::Hand(seat)))
    }

    pub(crate) fn may_refuse_required_cast(&self, seat: usize, card: GroupId) -> bool {
        self.find_pending_spell_group(seat, card, false)
            .and_then(|group| self.get_card_def(&group.state.kind))
            .is_some_and(|def| {
                def.face
                    .additional_costs
                    .iter()
                    .any(|cost| matches!(cost, Cost::HandCard { .. }))
            })
    }

    pub(crate) fn start_required_cast(&mut self) {
        let Some(PendingResolutionChoice::CastCopy(state)) = self
            .pending_resolution
            .as_ref()
            .and_then(|res| res.context.pending.as_ref())
        else {
            return;
        };
        let (Some(seat), Some(card)) = (state.must_cast_as, state.asked) else {
            return;
        };
        if self.may_refuse_required_cast(seat, card) {
            return;
        }
        self.pending_request = None;
        self.cast_checkpoint = None;
        self.start_resolution_cast(seat, card);
    }
}
