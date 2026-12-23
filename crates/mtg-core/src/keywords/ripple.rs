use crate::game::Game;
use crate::object::GroupId;
use crate::queued_choices::QueuedChoice;
use crate::resolution::{CastCopyState, PendingResolutionChoice, ResolutionContext};
use mtg_ir::effect::Effect;
use mtg_ir::obj_ref::Value;
use mtg_ir::trigger::TriggeredAbility;

pub(super) fn trigger(count: Value) -> TriggeredAbility {
    TriggeredAbility {
        optional: true,
        ..super::when_cast(vec![Effect::Ripple { count }])
    }
}

impl Game {
    pub(crate) fn ripple(
        &mut self,
        count: &Value,
        controller: usize,
        context: &mut ResolutionContext,
    ) {
        let count = self
            .eval_context_value(count, context)
            .to_usize()
            .unwrap_or(usize::MAX)
            .min(self.library_size(controller));
        let spell = context.source_permanent();
        let spell_name = self
            .stack
            .find(spell)
            .map(|group| &group.state)
            .or_else(|| self.lki.get(spell).map(|snapshot| &snapshot.state))
            .and_then(|state| self.get_card_def(&state.kind))
            .map(|def| def.name);
        let revealed = self.split_top_library_cards(controller, count);
        for (_, state) in &revealed {
            self.reveal_object_state(controller, state);
        }
        let cards: Vec<GroupId> = revealed.iter().map(|(card, _)| *card).collect();
        let queue = revealed
            .iter()
            .filter(|(_, state)| self.get_card_def(&state.kind).map(|def| def.name) == spell_name)
            .map(|(card, _)| *card)
            .collect();
        context.pending = Some(PendingResolutionChoice::CastCopy(CastCopyState {
            queue,
            free: true,
            only_playable: true,
            ..CastCopyState::default()
        }));
        context.queued_choices.insert(
            0,
            QueuedChoice::RippleRest {
                seat: controller,
                cards,
            },
        );
        self.ask_next_cast_copy(context, controller);
    }

    pub(crate) fn put_rippled_cards_on_bottom(&mut self, seat: usize, cards: &[GroupId]) {
        let uncast: Vec<_> = cards
            .iter()
            .filter_map(|card| self.players[seat].library.remove_group(*card))
            .collect();
        let mut landed = Vec::new();
        for group in uncast {
            landed.push(group.id);
            self.players[seat].library.push_bottom(group);
        }
        self.note_library_block(seat, &landed);
    }

    fn library_size(&self, seat: usize) -> usize {
        self.players[seat]
            .library
            .iter_top_to_bottom()
            .map(|group| group.qty.to_usize().unwrap_or(usize::MAX))
            .fold(0, usize::saturating_add)
    }
}
