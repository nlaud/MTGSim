use crate::decision::DecisionRequest;
use crate::game::Game;
use crate::qty::Qty;
use crate::resolution::ResolutionContext;
use mtg_ir::Filter;

#[derive(Clone, Debug, PartialEq)]
pub enum QueuedChoice {
    Discard {
        seat: usize,
        count: usize,
    },
    Sacrifice {
        seat: usize,
        filter: Filter,
        count: Qty,
    },
    OutsideCard {
        seat: usize,
        filter: Filter,
    },
    Sticker {
        seat: usize,
        class: mtg_ir::sticker::StickerClass,
        filter: Filter,
    },
}

impl Game {
    pub(crate) fn apnap_order(&self, mut seats: Vec<usize>) -> Vec<usize> {
        let n = self.players.len().max(1);
        let active = self.active_player;
        seats.sort_by_key(|s| (s + n - active) % n);
        seats.dedup();
        seats
    }

    pub(crate) fn run_queued_choices(&mut self, context: &mut ResolutionContext) {
        while !context.queued_choices.is_empty() {
            let choice = context.queued_choices.remove(0);
            match choice {
                QueuedChoice::Discard { seat, count } => self.discard_from_hand(seat, count),
                QueuedChoice::Sacrifice {
                    seat,
                    filter,
                    count,
                } => self.sacrifice_choice(seat, &filter, count, context),
                QueuedChoice::OutsideCard { seat, filter } => {
                    self.outside_card_choice(seat, &filter, context.source_permanent());
                }
                QueuedChoice::Sticker {
                    seat,
                    class,
                    filter,
                } => self.sticker_choice(seat, class, &filter, context.source_permanent()),
            }
            if self.pending_request.is_some() {
                return;
            }
        }
    }

    fn sacrifice_choice(
        &mut self,
        seat: usize,
        filter: &Filter,
        count: Qty,
        context: &ResolutionContext,
    ) {
        let options = self.sacrifice_options(seat, context.source, filter);
        let mut available = Qty::ZERO;
        for (_, q) in &options {
            available += q;
        }
        if available.is_zero() || count.is_zero() {
            return;
        }
        if available <= count {
            for (gid, q) in options {
                self.sacrifice_permanent(gid, &q);
            }
            return;
        }
        self.pending_request = Some(DecisionRequest::ChooseSacrifice {
            seat,
            filter: filter.clone(),
            count,
            options,
            cancellable: false,
            source_name: String::new(),
            text: String::new(),
        });
    }

    pub(crate) fn action_sacrifice_choice(
        &mut self,
        eff: &mtg_ir::effect::Effect,
        controller: usize,
        context: &mut ResolutionContext,
    ) {
        let mtg_ir::effect::Effect::SacrificeChoice {
            player,
            filter,
            count,
        } = eff
        else {
            return;
        };
        let total = &self.eval_context_value(count, context) * &context.batch_qty;
        let seats = self.eval_context_player(player, controller, context);
        for seat in self.apnap_order(seats) {
            context.queued_choices.push(QueuedChoice::Sacrifice {
                seat,
                filter: filter.clone(),
                count: total.clone(),
            });
        }
        self.run_queued_choices(context);
    }
}
