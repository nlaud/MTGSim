use crate::game::Game;
use crate::object::GroupId;
use crate::queued_choices::QueuedChoice;
use crate::resolution::{CastCopyState, PendingResolutionChoice, ResolutionContext, StepResult};
use mtg_ir::effect::Effect;

impl Game {
    pub(crate) fn action_draw_and_reveal(
        &mut self,
        eff: &Effect,
        controller: usize,
        context: &mut ResolutionContext,
        _step_res: &mut StepResult,
    ) {
        let Effect::DrawAndReveal {
            count,
            player,
            may_cast_one_free,
        } = eff
        else {
            return;
        };
        let n = self.eval_amount(count, context).to_usize().unwrap_or(0);
        let seats = self.eval_context_player(player, controller, context);
        for seat in seats {
            let before: Vec<_> = self.players[seat]
                .hand
                .groups
                .iter()
                .map(|g| g.id)
                .collect();
            self.draw_cards(seat, n);
            let drawn: Vec<_> = self.players[seat]
                .hand
                .groups
                .iter()
                .filter(|g| !before.contains(&g.id))
                .map(|g| g.id)
                .collect();
            for gid in &drawn {
                if let Some(g) = self.players[seat].hand.find(*gid) {
                    let state = g.state.clone();
                    self.reveal_object_state(seat, &state);
                }
            }
            if *may_cast_one_free && !drawn.is_empty() {
                self.players[seat]
                    .revealed_draw_cards
                    .extend(drawn.iter().copied());
                self.offer_one_free_cast(drawn, seat, context);
            }
        }
    }

    /// Offers the drawn cards for one free cast.
    fn offer_one_free_cast(
        &mut self,
        cards: Vec<GroupId>,
        seat: usize,
        context: &mut ResolutionContext,
    ) {
        let queue = cards
            .into_iter()
            .filter(|card| !self.is_land_card(seat, *card))
            .collect();
        context.pending = Some(PendingResolutionChoice::CastCopy(CastCopyState {
            queue,
            free: true,
            only_playable: true,
            only_one: true,
            ..CastCopyState::default()
        }));
        self.ask_next_cast_copy(context, seat);
    }

    pub(crate) fn action_each_player_loses_life_unless(
        &mut self,
        eff: &Effect,
        controller: usize,
        context: &mut ResolutionContext,
        _step_res: &mut StepResult,
    ) {
        let Effect::EachPlayerLosesLifeUnless {
            life,
            discard,
            sacrifice_filter,
        } = eff
        else {
            return;
        };
        let loss = self.eval_amount(life, context);
        let seats: Vec<usize> = (0..self.players.len())
            .filter(|s| !self.players[*s].lost)
            .collect();
        for seat in self.apnap_order(seats) {
            if *discard {
                if self.players[seat].hand.total_count().is_zero() {
                    self.lose_life(seat, &loss, crate::qty::Qty::ONE);
                } else {
                    context
                        .queued_choices
                        .push(QueuedChoice::Discard { seat, count: 1 });
                }
            } else if let Some(filter) = sacrifice_filter {
                let opts = self.sacrifice_options(seat, context.source_permanent(), filter);
                if opts.is_empty() {
                    self.lose_life(seat, &loss, crate::qty::Qty::ONE);
                } else {
                    context.queued_choices.push(QueuedChoice::Sacrifice {
                        seat,
                        filter: filter.clone(),
                        count: crate::qty::Qty::ONE,
                    });
                }
            } else {
                let _ = controller;
                self.lose_life(seat, &loss, crate::qty::Qty::ONE);
            }
        }
        self.run_queued_choices(context);
    }
}
