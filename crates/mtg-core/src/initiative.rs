//! The initiative (rule 727): a designation of one player, with three inherent triggered
//! abilities that have no source.

use crate::events::{CombatDamageTarget, GameEvent, GameEventKind, TriggerContext};
use crate::game::Game;
use crate::monarch::INITIATIVE_SOURCE;
use crate::resolution::ResolutionContext;
use crate::turn::Step;
use mtg_ir::card_type::{CardType, UNDERCITY};
use mtg_ir::effect::Effect;
use mtg_ir::filter::Filter;
use mtg_ir::obj_ref::PlayerRef;
use mtg_ir::trigger::{DamageTargetFilter, EventPattern, PlayerFilter, StepPattern, Trigger};

/// What the first and the third inherent ability do (rule 727.2).
fn venture_into_undercity() -> Vec<Effect> {
    vec![Effect::VentureInto {
        subtype: UNDERCITY.to_string(),
    }]
}

impl Game {
    /// The player who has the initiative, if any (rule 727.1).
    pub fn initiative_seat(&self) -> Option<usize> {
        self.initiative
    }

    /// The player takes the initiative. Whoever had it does not any more (rule 727.3). The
    /// third inherent ability triggers even when the player already had it (rule 727.5).
    pub(crate) fn take_initiative(&mut self, seat: usize) {
        if self.players[seat].lost {
            return;
        }
        self.initiative = Some(seat);
        self.bump_characteristics_generation();
        self.push_inherent_trigger(
            INITIATIVE_SOURCE,
            seat,
            Trigger::Event {
                event: EventPattern::TakeInitiative {
                    player: PlayerFilter::You,
                },
                one_or_more: false,
            },
            venture_into_undercity(),
            TriggerContext {
                triggering_player: Some(seat),
                ..TriggerContext::default()
            },
        );
    }

    /// "You take the initiative" (rule 727.1).
    pub(crate) fn action_take_initiative(
        &mut self,
        eff: &Effect,
        controller: usize,
        context: &mut ResolutionContext,
    ) {
        let Effect::TakeInitiative { player } = eff else {
            return;
        };
        for p in self.eval_context_player(player, controller, context) {
            self.take_initiative(p);
        }
    }

    /// When the player with the initiative leaves the game, the active player takes it; when
    /// the active player is the one leaving, the next player in turn order does (rule 727.4).
    pub(crate) fn initiative_leaves_game(&mut self, seat: usize) {
        if self.initiative != Some(seat) {
            return;
        }
        self.initiative = None;
        self.bump_characteristics_generation();
        let heir = if self.active_player != seat && !self.players[self.active_player].lost {
            Some(self.active_player)
        } else {
            let next = self.next_alive(seat);
            (next != seat && !self.players[next].lost).then_some(next)
        };
        if let Some(heir) = heir {
            self.take_initiative(heir);
        }
    }

    /// The first inherent ability: the player with the initiative ventures into the Undercity
    /// at the beginning of their upkeep (rule 727.2).
    pub(crate) fn check_initiative_step_triggers(&mut self, step: Step) {
        let active = self.active_player;
        if step != Step::Upkeep || self.initiative != Some(active) {
            return;
        }
        self.push_inherent_trigger(
            INITIATIVE_SOURCE,
            active,
            Trigger::Phase {
                step: StepPattern::BeginningOfUpkeep,
                whose: PlayerFilter::You,
            },
            venture_into_undercity(),
            TriggerContext::default(),
        );
    }

    /// The second inherent ability: when creatures of a player deal combat damage to the player
    /// with the initiative, their controller takes it. It triggers once for each such
    /// controller, however many of their creatures dealt the damage (rule 727.2).
    pub(crate) fn collect_initiative_event_triggers(&mut self, event: &GameEvent) {
        let GameEventKind::CombatDamage(cde) = &event.kind else {
            return;
        };
        let CombatDamageTarget::Player(victim) = cde.target else {
            return;
        };
        if self.initiative != Some(victim) || cde.amount.to_i64().is_some_and(|n| n <= 0) {
            return;
        }
        let controller = match self.battlefield.find(cde.source) {
            Some(g) => Some(self.effective_controller(g)),
            None => self.lki.get(cde.source).map(|s| s.state.controller.0),
        };
        let Some(controller) = controller else {
            return;
        };
        let already_waiting = self.pending_triggers.iter().any(|waiting| {
            waiting.source_group_id == INITIATIVE_SOURCE
                && waiting.trigger_context.triggering_player == Some(controller)
                && matches!(
                    waiting.ability.trigger,
                    Trigger::Event {
                        event: EventPattern::DealsDamage { .. },
                        ..
                    }
                )
        });
        if already_waiting {
            return;
        }
        self.push_inherent_trigger(
            INITIATIVE_SOURCE,
            victim,
            Trigger::Event {
                event: EventPattern::DealsDamage {
                    source: Filter::HasType(CardType::Creature),
                    target: DamageTargetFilter::Player(PlayerFilter::You),
                    combat_only: true,
                },
                one_or_more: true,
            },
            vec![Effect::TakeInitiative {
                player: PlayerRef::TriggeringPlayer,
            }],
            TriggerContext {
                triggering_player: Some(controller),
                ..TriggerContext::default()
            },
        );
    }
}
