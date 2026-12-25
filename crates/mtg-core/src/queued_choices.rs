use crate::actions::connive::Conniver;
use crate::actions::explore::Explorer;
use crate::decision::DecisionRequest;
use crate::game::Game;
use crate::object::GroupId;
use crate::qty::Qty;
use crate::resolution::{ResolutionContext, StepResultItem};
use crate::zone::ZoneId;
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
    /// What the players before this entry chose leaves at the same time, after the last of them
    /// has chosen (rule 101.4).
    SacrificeTogether {
        chosen: Vec<(GroupId, Qty)>,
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
    Parts(PartsToRun),
    RollAgain {
        roll: Box<crate::die::PendingDieRoll>,
        controller: usize,
    },
}

/// The modes of a spell, or what the sides of a coin and the rows of a die table do. A part starts
/// when the part before it is done, also when that one waits for a choice.
#[derive(Clone, Debug, PartialEq)]
pub struct PartsToRun {
    pub parts: std::collections::VecDeque<Part>,
    pub controller: usize,
    /// The first target slot of the text around the parts, for parts with targets of their own.
    pub outer_base: Option<usize>,
    pub activity_branches: Vec<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Part {
    pub effects: Vec<mtg_ir::effect::Effect>,
    pub label: String,
}

impl ResolutionContext {
    /// Keeps the choice of one player until every player of the same instruction has chosen.
    pub(crate) fn sacrifice_later(&mut self, choices: &[(GroupId, Qty)]) -> bool {
        let next = self
            .queued_choices
            .iter_mut()
            .find(|queued| !matches!(queued, QueuedChoice::Sacrifice { .. }));
        let Some(QueuedChoice::SacrificeTogether { chosen }) = next else {
            return false;
        };
        chosen.extend_from_slice(choices);
        true
    }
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

    pub(crate) fn run_parts(&mut self, mut run: PartsToRun, context: &mut ResolutionContext) {
        let later = std::mem::take(&mut context.queued_choices);
        let track = context.activity_tracker.is_some();
        let mut waits = false;
        while !waits
            && !context.stop
            && let Some(part) = run.parts.pop_front()
        {
            if run.outer_base.is_some() {
                context.target_base = context.target_cursor;
            }
            let around = track.then(|| {
                let mut branches = run.activity_branches.clone();
                branches.push(part.label);
                std::mem::replace(&mut context.activity_branches, branches)
            });
            if track && run.outer_base.is_some() {
                let full = crate::activity::join_branch(&context.activity_branches);
                self.record_tracker_branch_chance(context.activity_tracker.as_deref_mut(), &full);
            }
            let asked = self.pending_request.clone();
            self.run_effects(&part.effects, run.controller, context);
            waits = self.pending_request != asked || !context.queued_choices.is_empty();
            if let Some(around) = around {
                context.activity_branches = around;
            }
        }
        if waits {
            context.queued_choices.push(QueuedChoice::Parts(run));
        } else if let Some(base) = run.outer_base {
            context.target_base = base;
        }
        context.queued_choices.extend(later);
    }

    /// An effect that waited for an answer is checked before the next effects change more. Only
    /// other effects may still be queued: any other entry is a part of the effect itself.
    fn check_effects_before_the_rest(&mut self, context: &mut ResolutionContext) {
        let only_effects = context.queued_choices.iter().all(|queued| {
            matches!(
                queued,
                QueuedChoice::Effects { .. } | QueuedChoice::Parts(_)
            )
        });
        if !self.verify_effects || !only_effects {
            return;
        }
        let queued = std::mem::take(&mut context.queued_choices);
        if !self.has_pending_effect_wait(context) {
            self.flush_deferred_effect_checks(context);
        }
        context.queued_choices = queued;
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
                QueuedChoice::SacrificeTogether { chosen } => {
                    self.sacrifice_together(chosen, context);
                }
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
                } => {
                    context.record_late_objects();
                    self.check_effects_before_the_rest(context);
                    self.run_effects(&effects, controller, context);
                }
                QueuedChoice::Parts(run) => {
                    context.record_late_objects();
                    self.check_effects_before_the_rest(context);
                    self.run_parts(run, context);
                }
                QueuedChoice::RollAgain { roll, controller } => {
                    self.roll_again(&roll, controller, context);
                }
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

    pub(crate) fn as_acted_on(&self, permanent: GroupId, qty: &Qty) -> Option<StepResultItem> {
        Some(StepResultItem {
            group_id: permanent,
            qty: qty.clone(),
            snapshot: self.snapshot_object(permanent, ZoneId::Battlefield)?,
        })
    }

    fn sacrifice_choice(
        &mut self,
        seat: usize,
        filter: &Filter,
        count: Qty,
        context: &mut ResolutionContext,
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
            if !context.sacrifice_later(&options) {
                self.sacrifice_together(options, context);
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

    pub(crate) fn sacrifice_together(
        &mut self,
        chosen: Vec<(GroupId, Qty)>,
        context: &mut ResolutionContext,
    ) {
        let leaving: Vec<_> = chosen
            .into_iter()
            .filter_map(|(id, qty)| {
                let state = self.battlefield.find(id)?.state.clone();
                Some((id, qty, state))
            })
            .collect();
        for (id, qty, _) in &leaving {
            context.acted_on_late.extend(self.as_acted_on(*id, qty));
        }
        self.sacrifice_at_once(leaving);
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
        context
            .queued_choices
            .push(QueuedChoice::SacrificeTogether { chosen: Vec::new() });
        self.run_queued_choices(context);
    }
}
