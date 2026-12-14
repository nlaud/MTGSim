use crate::events::{GameEvent, GameEventKind, TriggerContext};
use crate::game::Game;
use crate::object::GroupId;
use crate::qty::Qty;
use crate::resolution::ResolutionContext;
use crate::triggers::PendingTrigger;
use crate::turn::Step;
use mtg_ir::effect::Effect;
use mtg_ir::obj_ref::CounterKind;
use mtg_ir::obj_ref::{PlayerRef, Value};
use mtg_ir::trigger::{PlayerFilter, StepPattern, Trigger, TriggeredAbility};

pub const MONARCH_SOURCE: GroupId = GroupId(u64::MAX - 1);
pub const RAD_SOURCE: GroupId = GroupId(u64::MAX - 2);
pub const INITIATIVE_SOURCE: GroupId = GroupId(u64::MAX - 3);
pub const SPEED_SOURCE: GroupId = GroupId(u64::MAX - 4);

pub(crate) fn inherent_trigger_text(
    source: GroupId,
    ability: &TriggeredAbility,
) -> Option<&'static str> {
    let on_damage = matches!(
        ability.trigger,
        Trigger::Event {
            event: mtg_ir::trigger::EventPattern::DealsDamage { .. },
            ..
        }
    );
    let text = if source == MONARCH_SOURCE {
        if on_damage {
            "A creature dealt combat damage to the monarch, so its controller becomes the monarch."
        } else {
            "The monarch draws a card as their end step begins."
        }
    } else if source == RAD_SOURCE {
        "The active player mills one card for each of their rad counters. For each nonland card milled, they lose 1 life and one rad counter."
    } else if source == INITIATIVE_SOURCE {
        match &ability.trigger {
            _ if on_damage => {
                "A creature dealt combat damage to the player with the initiative, so its controller takes the initiative."
            }
            Trigger::Phase { .. } => {
                "The player with the initiative ventures into Undercity as their upkeep begins."
            }
            _ => "The player who took the initiative ventures into Undercity.",
        }
    } else if source == SPEED_SOURCE {
        "An opponent lost life during this turn, so the active player's speed goes up by 1. This happens only once each turn."
    } else {
        return None;
    };
    Some(text)
}

impl Game {
    pub fn monarch_seat(&self) -> Option<usize> {
        self.monarch
    }

    pub(crate) fn inherent_source_name(source: GroupId) -> Option<&'static str> {
        if source == MONARCH_SOURCE {
            Some("The monarch")
        } else if source == RAD_SOURCE {
            Some("Rad counters")
        } else if source == INITIATIVE_SOURCE {
            Some("The initiative")
        } else if source == SPEED_SOURCE {
            Some("Speed")
        } else {
            None
        }
    }

    pub fn become_monarch(&mut self, seat: usize) {
        if self.players[seat].lost || self.monarch == Some(seat) {
            return;
        }
        self.monarch = Some(seat);
        self.bump_characteristics_generation();
    }

    pub(crate) fn action_become_monarch(
        &mut self,
        eff: &Effect,
        controller: usize,
        context: &mut ResolutionContext,
    ) {
        let Effect::BecomeMonarch { player } = eff else {
            return;
        };
        for p in self.eval_context_player(player, controller, context) {
            self.become_monarch(p);
        }
    }

    pub(crate) fn monarch_leaves_game(&mut self, seat: usize) {
        if self.monarch != Some(seat) {
            return;
        }
        self.monarch = None;
        let heir = if self.active_player != seat && !self.players[self.active_player].lost {
            Some(self.active_player)
        } else {
            let next = self.next_alive(seat);
            (next != seat && !self.players[next].lost).then_some(next)
        };
        if let Some(heir) = heir {
            self.become_monarch(heir);
        }
        self.bump_characteristics_generation();
    }

    pub(crate) fn rad_counters(&self, seat: usize) -> u32 {
        self.players[seat]
            .counters
            .get(&CounterKind::Rad)
            .and_then(|q| q.to_usize())
            .map_or(0, |n| u32::try_from(n).unwrap_or(u32::MAX))
    }

    pub(crate) fn action_radiation_check(
        &mut self,
        eff: &Effect,
        controller: usize,
        context: &mut ResolutionContext,
    ) {
        let Effect::RadiationCheck { player } = eff else {
            return;
        };
        for p in self.eval_context_player(player, controller, context) {
            let counters = self.rad_counters(p);
            if counters == 0 {
                continue;
            }
            let mut nonland = 0u32;
            for _ in 0..counters {
                let Some(top) = self.players[p].library.runs.first() else {
                    break;
                };
                let is_land = self
                    .get_card_def(&top.state.kind)
                    .is_some_and(|def| def.is_land());
                self.mill_cards(p, 1);
                if !is_land {
                    nonland += 1;
                }
            }
            if nonland == 0 {
                continue;
            }
            self.players[p].counters.insert(
                CounterKind::Rad,
                Qty::from(i64::from(counters.saturating_sub(nonland))),
            );
            self.lose_life_from_radiation(p, nonland);
        }
    }

    fn lose_life_from_radiation(&mut self, seat: usize, amount: u32) {
        let amount = Qty::from(i64::from(amount));
        let gains = crate::replacement::collect_active_replacement_effects(self, None)
            .iter()
            .any(|rec| {
                rec.controller == seat
                    && matches!(
                        rec.effect.kind,
                        mtg_ir::replacement::ReplacementKind::RadiationGain
                    )
            });
        if gains {
            self.apply_and_execute_event(crate::replacement::PendingEvent::LifeGain {
                player: seat,
                amount,
            });
        } else {
            self.lose_life(seat, &amount, Qty::ONE);
        }
    }

    pub(crate) fn push_inherent_trigger(
        &mut self,
        source: GroupId,
        controller: usize,
        trigger: Trigger,
        effects: Vec<Effect>,
        trigger_context: TriggerContext,
    ) {
        if self.players[controller].lost {
            return;
        }
        self.pending_triggers.push(PendingTrigger {
            source_group_id: source,
            source_card_id: None,
            source_snapshot: None,
            ability_index: 0,
            ability: TriggeredAbility {
                trigger,
                effects,
                optional: false,
                intervening_if: None,
                limit: None,
                functions_in: None,
            },
            controller,
            trigger_context,
            qty: Qty::ONE,
            ordered: false,
            x_value: None,
            granter: None,
            copy_link: None,
        });
    }

    pub(crate) fn check_inherent_step_triggers(&mut self, step: Step) {
        let active = self.active_player;
        match step {
            Step::EndStep if self.monarch == Some(active) => {
                self.push_inherent_trigger(
                    MONARCH_SOURCE,
                    active,
                    Trigger::Phase {
                        step: StepPattern::BeginningOfEndStep,
                        whose: PlayerFilter::You,
                    },
                    vec![Effect::Draw {
                        count: Value::Fixed(Qty::ONE),
                        player: PlayerRef::You,
                    }],
                    TriggerContext::default(),
                );
            }
            Step::PreCombatMain if self.rad_counters(active) > 0 => {
                self.push_inherent_trigger(
                    RAD_SOURCE,
                    active,
                    Trigger::Phase {
                        step: StepPattern::BeginningOfPreCombatMain,
                        whose: PlayerFilter::You,
                    },
                    vec![Effect::RadiationCheck {
                        player: PlayerRef::You,
                    }],
                    TriggerContext::default(),
                );
            }
            _ => {}
        }
    }

    pub(crate) fn collect_inherent_event_triggers(&mut self, event: &GameEvent) {
        let GameEventKind::CombatDamage(cde) = &event.kind else {
            return;
        };
        let crate::events::CombatDamageTarget::Player(victim) = cde.target else {
            return;
        };
        if self.monarch != Some(victim) || cde.amount.to_i64().is_some_and(|n| n <= 0) {
            return;
        }
        let controller = match self.battlefield.find(cde.source) {
            Some(g) => Some(self.effective_controller(g)),
            None => self.lki.get(cde.source).map(|s| s.state.controller.0),
        };
        let Some(controller) = controller else {
            return;
        };
        self.push_inherent_trigger(
            MONARCH_SOURCE,
            victim,
            Trigger::Event {
                event: mtg_ir::trigger::EventPattern::DealsDamage {
                    source: mtg_ir::filter::Filter::HasType(mtg_ir::card_type::CardType::Creature),
                    target: mtg_ir::trigger::DamageTargetFilter::Player(PlayerFilter::You),
                    combat_only: true,
                },
                one_or_more: false,
            },
            vec![Effect::BecomeMonarch {
                player: PlayerRef::TriggeringPlayer,
            }],
            TriggerContext {
                triggering_player: Some(controller),
                ..TriggerContext::default()
            },
        );
    }
}
