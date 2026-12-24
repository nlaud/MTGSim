use crate::decision::{DecisionRequest, PermanentPickPurpose};
use crate::game::Game;
use crate::object::{GroupId, ObjectKind, ObjectState, PlayerId};
use crate::qty::Qty;
use crate::queued_choices::QueuedChoice;
use crate::resolution::{PendingResolutionChoice, ResolutionContext, StepResult};
use crate::zone::ZoneId;
use mtg_ir::ability::Ability;
use mtg_ir::card_type::CardType;
use mtg_ir::effect::{Affected, Effect};
use mtg_ir::filter::{Filter, TargetController};
use mtg_ir::keyword_action::KeywordAction;
use mtg_ir::obj_ref::{ObjRef, PlayerRef, Value};
use mtg_ir::trigger::{
    DamageTargetFilter, EventPattern, PlayerFilter, StepPattern, Trigger, TriggeredAbility,
};

pub const RING_EMBLEM_NAME: &str = "The Ring";

impl Game {
    pub(crate) fn action_ring_tempts(
        &mut self,
        eff: &Effect,
        controller: usize,
        context: &mut ResolutionContext,
        _step_res: &mut StepResult,
    ) {
        let Effect::RingTempts { player } = eff else {
            return;
        };
        let seats = self.eval_context_player(player, controller, context);
        for seat in self.apnap_order(seats) {
            context
                .queued_choices
                .push(QueuedChoice::RingTempts { seat });
        }
        self.run_queued_choices(context);
    }

    pub(crate) fn begin_ring_tempts(&mut self, seat: usize, context: &mut ResolutionContext) {
        self.players[seat].ring_tempted_count =
            self.players[seat].ring_tempted_count.saturating_add(1);
        self.sync_ring_emblem(seat);
        let options: Vec<GroupId> = self
            .battlefield
            .groups
            .iter()
            .filter(|g| {
                self.effective_controller(g) == seat
                    && self
                        .compute_characteristics(g)
                        .card_types
                        .contains(&CardType::Creature)
            })
            .map(|g| g.id)
            .collect();
        match options.as_slice() {
            [] => {
                self.keyword_action_done(KeywordAction::RingTempts, seat, None);
            }
            [only] => {
                self.finish_ring_bearer(seat, *only);
            }
            _ => {
                let asker = self.stack_group_asker(context.source);
                context.pending = Some(PendingResolutionChoice::RingBearer { seat });
                self.pending_request = Some(DecisionRequest::ChoosePermanent {
                    seat,
                    purpose: PermanentPickPurpose::RingBearer,
                    options,
                    cancellable: false,
                    source_name: asker.source_name,
                    text: asker.text,
                });
            }
        }
    }

    pub(crate) fn finish_ring_bearer(&mut self, seat: usize, chosen: GroupId) {
        self.set_ring_bearer(seat, chosen);
        self.keyword_action_done(KeywordAction::RingTempts, seat, Some(chosen));
    }

    pub(crate) fn set_ring_bearer(&mut self, seat: usize, chosen: GroupId) {
        let mut cleared = Vec::new();
        for g in &self.battlefield.groups {
            if g.state.ring_bearer_for == Some(seat) && g.id != chosen {
                cleared.push((g.id, g.qty.clone()));
            }
        }
        for (gid, qty) in cleared {
            self.modify_battlefield_state(gid, &qty, |s| {
                s.ring_bearer_for = None;
            });
        }
        let target = self
            .split_and_pin_one(ZoneId::Battlefield, chosen)
            .unwrap_or(chosen);
        self.modify_battlefield_state(target, &Qty::ONE, |s| {
            s.ring_bearer_for = Some(seat);
        });
        self.bump_characteristics_generation();
    }

    pub(crate) fn check_ring_bearer_control(&mut self) -> bool {
        let stale: Vec<GroupId> = self
            .battlefield
            .groups
            .iter()
            .filter_map(|g| {
                let owner = g.state.ring_bearer_for?;
                (self.effective_controller(g) != owner).then_some(g.id)
            })
            .collect();
        if stale.is_empty() {
            return false;
        }
        for gid in stale {
            if let Some(g) = self.battlefield.find_mut(gid) {
                g.state.ring_bearer_for = None;
            }
        }
        self.bump_characteristics_generation();
        true
    }

    pub(crate) fn sync_ring_emblem(&mut self, seat: usize) {
        let level = self.players[seat].ring_tempted_count;
        if level == 0 {
            return;
        }
        let abilities = ring_emblem_abilities(level);
        if let Some(g) = self.command.groups.iter_mut().find(|g| {
            g.state.owner == PlayerId(seat)
                && matches!(&g.state.kind, ObjectKind::Token(def) if def.is_emblem && def.name == RING_EMBLEM_NAME)
        }) && let ObjectKind::Token(def) = &mut g.state.kind
        {
            def.abilities = abilities;
            return;
        }
        let mut def = crate::catalog::TokenDef::new(RING_EMBLEM_NAME, Vec::new(), None, None);
        def.abilities = abilities;
        def.is_emblem = true;
        let mut state = ObjectState::new_token(def, PlayerId(seat));
        state.summoning_sick = false;
        let timestamp = self.gen_timestamp();
        let new_id = self.gen_group_id();
        self.command.insert_group(
            crate::object::Group::new(new_id, Qty::ONE, state)
                .with_timestamp(crate::object::Stamp(timestamp)),
            crate::PilePin::Unpinned,
        );
        self.bump_characteristics_generation();
    }
}

fn ring_emblem_abilities(level: u32) -> Vec<Ability> {
    let mut abilities = Vec::new();
    if level >= 2 {
        abilities.push(Ability::Triggered(TriggeredAbility {
            trigger: Trigger::Event {
                event: EventPattern::Attacks {
                    filter: Filter::RingBearer,
                    alone: false,
                },
                one_or_more: false,
            },
            effects: vec![
                Effect::Draw {
                    count: Value::Fixed(Qty::ONE),
                    player: PlayerRef::You,
                },
                Effect::Discard {
                    count: Value::Fixed(Qty::ONE),
                    player: PlayerRef::You,
                },
            ],
            optional: false,
            intervening_if: None,
            limit: None,
            functions_in: None,
        }));
    }
    if level >= 3 {
        abilities.push(Ability::Triggered(TriggeredAbility {
            trigger: Trigger::Event {
                event: EventPattern::BecomesBlocked {
                    attacker: Filter::RingBearer,
                    blocker: Some(Filter::HasType(CardType::Creature)),
                    count: None,
                },
                one_or_more: false,
            },
            effects: vec![Effect::CreateDelayedTrigger {
                ability: Box::new(TriggeredAbility {
                    trigger: Trigger::Phase {
                        step: StepPattern::EndOfCombat,
                        whose: PlayerFilter::Any,
                    },
                    effects: vec![Effect::Sacrifice {
                        target: Affected::Ref(ObjRef::Triggering),
                        by_its_controller: true,
                    }],
                    optional: false,
                    intervening_if: None,
                    limit: None,
                    functions_in: None,
                }),
                one_shot: true,
                until_end_of_turn: true,
            }],
            optional: false,
            intervening_if: None,
            limit: None,
            functions_in: None,
        }));
    }
    if level >= 4 {
        abilities.push(Ability::Triggered(TriggeredAbility {
            trigger: Trigger::Event {
                event: EventPattern::DealsDamage {
                    source: Filter::RingBearer,
                    target: DamageTargetFilter::Player(PlayerFilter::Any),
                    combat_only: true,
                },
                one_or_more: false,
            },
            effects: vec![Effect::LoseLife {
                player: PlayerRef::Each(Filter::Controller(TargetController::Opponent)),
                amount: Value::Fixed(Qty::Small(3)),
            }],
            optional: false,
            intervening_if: None,
            limit: None,
            functions_in: None,
        }));
    }
    abilities
}
