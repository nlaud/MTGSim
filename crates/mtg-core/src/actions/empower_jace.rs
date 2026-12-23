use crate::catalog::TokenDef;
use crate::decision::{DecisionRequest, PermanentPickPurpose};
use crate::game::Game;
use crate::object::{GroupId, ObjectKind};
use crate::qty::Qty;
use crate::queued_choices::QueuedChoice;
use crate::replacement::PendingEvent;
use crate::resolution::{PendingResolutionChoice, ResolutionContext, StepResult};
use crate::zone::ZoneId;
use mtg_ir::ability::Ability;
use mtg_ir::card_type::CardType;
use mtg_ir::cost::Cost;
use mtg_ir::effect::Effect;
use mtg_ir::mana::Color;
use mtg_ir::obj_ref::{CounterKind, PlayerRef, Value};

impl Game {
    pub(crate) fn action_empower_jace(
        &mut self,
        eff: &Effect,
        controller: usize,
        context: &mut ResolutionContext,
        _step_res: &mut StepResult,
    ) {
        let Effect::EmpowerJace { player, count } = eff else {
            return;
        };
        let seats = self.eval_context_player(player, controller, context);
        let amount = self
            .eval_context_value(count, context)
            .to_i64()
            .unwrap_or(0)
            .max(0) as u32;
        for seat in self.apnap_order(seats) {
            context.queued_choices.push(QueuedChoice::EmpowerJace {
                seat,
                count: amount,
            });
        }
        self.run_queued_choices(context);
    }

    fn jace_planeswalker_tokens(&self, seat: usize) -> Vec<GroupId> {
        self.battlefield
            .groups
            .iter()
            .filter(|g| {
                self.effective_controller(g) == seat
                    && matches!(g.state.kind, ObjectKind::Token(_))
                    && self.with_characteristics(g, |c| {
                        c.card_types.contains(&CardType::Planeswalker)
                            && c.subtypes.iter().any(|s| s.eq_ignore_ascii_case("Jace"))
                    })
            })
            .map(|g| g.id)
            .collect()
    }

    fn make_jace_token() -> TokenDef {
        TokenDef {
            subtypes: vec!["Jace".to_string()],
            colors: vec![Color::Blue],
            abilities: vec![
                Ability::Activated {
                    costs: vec![Cost::Loyalty(-1)],
                    effects: vec![Effect::Surveil {
                        player: PlayerRef::You,
                        count: Value::Fixed(Qty::ONE),
                    }],
                    is_mana_ability: false,
                    restrictions: Vec::new(),
                    keyword: None,
                },
                Ability::Activated {
                    costs: vec![Cost::Loyalty(-3)],
                    effects: vec![Effect::Draw {
                        player: PlayerRef::You,
                        count: Value::Fixed(Qty::ONE),
                    }],
                    is_mana_ability: false,
                    restrictions: Vec::new(),
                    keyword: None,
                },
            ],
            ..TokenDef::new("Jace", vec![CardType::Planeswalker], None, None)
        }
    }

    pub(crate) fn begin_empower_jace(
        &mut self,
        seat: usize,
        count: u32,
        context: &mut ResolutionContext,
    ) {
        let mut tokens = self.jace_planeswalker_tokens(seat);
        if tokens.is_empty() {
            self.create_tokens_for(seat, Self::make_jace_token(), Qty::ONE);
            tokens = self.jace_planeswalker_tokens(seat);
        }
        match tokens.as_slice() {
            [] => {}
            [only] => {
                self.finish_empower_jace(*only, seat, count);
            }
            _ => {
                let asker = self.stack_group_asker(context.source);
                context.pending = Some(PendingResolutionChoice::EmpowerJace { seat, count });
                self.pending_request = Some(DecisionRequest::ChoosePermanent {
                    seat,
                    purpose: PermanentPickPurpose::JaceToken { count },
                    options: tokens,
                    cancellable: false,
                    source_name: asker.source_name,
                    text: asker.text,
                });
            }
        }
    }

    pub(crate) fn finish_empower_jace(&mut self, gid: GroupId, seat: usize, count: u32) {
        if count == 0 {
            return;
        }
        let Some(pinned) = self.split_and_pin_one(ZoneId::Battlefield, gid) else {
            return;
        };
        let amount =
            Qty::from(i64::from(count) * self.counters_put_factor(seat, CounterKind::Loyalty));
        self.apply_and_execute_event(PendingEvent::PutCounters {
            object: pinned,
            controller: seat,
            counter: CounterKind::Loyalty,
            count: amount,
            qty: Qty::ONE,
        });
    }
}
