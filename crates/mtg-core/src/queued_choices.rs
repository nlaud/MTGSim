use crate::actions::connive::Conniver;
use crate::actions::explore::Explorer;
use crate::decision::DecisionRequest;
use crate::game::Game;
use crate::object::GroupId;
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
    Explored {
        object: GroupId,
        remaining: Vec<Explorer>,
    },
    ConniveAfterDiscard {
        object: GroupId,
        seat: usize,
        remaining: Vec<Conniver>,
    },
    Recruit {
        seat: usize,
    },
    RecruitAfterDiscard {
        seat: usize,
    },
    VillainousNext(crate::actions::villainous::PendingVillainous),
    Discovered(crate::actions::discover::Discovery),
    DiscardUncast {
        card: GroupId,
    },
    RippleRest {
        seat: usize,
        cards: Vec<GroupId>,
    },
    CascadeRest {
        seat: usize,
        cards: Vec<GroupId>,
    },
    RingTempts {
        seat: usize,
    },
    EmpowerJace {
        seat: usize,
        count: u32,
    },
    ManifestDread {
        seat: usize,
    },
    Blight {
        seat: usize,
        count: u32,
    },
    Effects {
        effects: Vec<mtg_ir::effect::Effect>,
        controller: usize,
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

    pub(crate) fn run_effects(
        &mut self,
        effects: &[mtg_ir::effect::Effect],
        controller: usize,
        context: &mut ResolutionContext,
    ) {
        let later = std::mem::take(&mut context.queued_choices);
        for (place, effect) in effects.iter().enumerate() {
            if context.stop {
                break;
            }
            let asked = self.pending_request.clone();
            self.execute_effect(effect, controller, context);
            let rest = &effects[place + 1..];
            if self.pending_request != asked || !context.queued_choices.is_empty() {
                if !rest.is_empty() {
                    context.queued_choices.push(QueuedChoice::Effects {
                        effects: rest.to_vec(),
                        controller,
                    });
                }
                break;
            }
        }
        context.queued_choices.extend(later);
    }

    pub(crate) fn run_queued_choices(&mut self, context: &mut ResolutionContext) {
        if self.pending_request.is_some() {
            return;
        }
        while !context.queued_choices.is_empty() {
            let choice = context.queued_choices.remove(0);
            match choice {
                QueuedChoice::Discard { seat, count } => {
                    context.last_nonland_discarded = self.discard_from_hand_tracking(seat, count);
                }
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
                QueuedChoice::Explored { object, remaining } => {
                    self.finish_explore(object, remaining, context);
                }
                QueuedChoice::ConniveAfterDiscard {
                    object,
                    seat,
                    remaining,
                } => {
                    self.finish_connive(object, seat, remaining, context);
                }
                QueuedChoice::Recruit { seat } => self.begin_recruit(seat, context),
                QueuedChoice::RecruitAfterDiscard { seat } => {
                    self.finish_recruit(seat, context);
                }
                QueuedChoice::VillainousNext(state) => {
                    self.ask_next_villainous(state, context);
                }
                QueuedChoice::Blight { seat, count } => {
                    self.blight_player(seat, count, context);
                }
                QueuedChoice::Effects {
                    effects,
                    controller,
                } => self.run_effects(&effects, controller, context),
                QueuedChoice::Discovered(discovery) => self.finish_discovery(discovery),
                QueuedChoice::DiscardUncast { card } => self.discard_uncast(card),
                QueuedChoice::RippleRest { seat, cards } => {
                    self.put_rippled_cards_on_bottom(seat, &cards);
                }
                QueuedChoice::CascadeRest { seat, cards } => {
                    self.put_exiled_on_bottom_at_random(seat, cards);
                }
                QueuedChoice::RingTempts { seat } => self.begin_ring_tempts(seat, context),
                QueuedChoice::EmpowerJace { seat, count } => {
                    self.begin_empower_jace(seat, count, context);
                }
                QueuedChoice::ManifestDread { seat } => self.begin_manifest_dread(seat, context),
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
        let options = self.sacrifice_options(seat, context.source_permanent(), filter);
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
            up_to: false,
            materials_at_least: None,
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
        let total = &self.eval_amount(count, context) * &context.batch_qty;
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
