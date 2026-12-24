use crate::events::{GameEvent, GameEventKind, TriggerContext};
use crate::game::Game;
use crate::monarch::SPEED_SOURCE;
use crate::resolution::ResolutionContext;
use mtg_ir::effect::Effect;
use mtg_ir::obj_ref::PlayerRef;
use mtg_ir::player_stat::MAX_SPEED;
use mtg_ir::trigger::{EventPattern, PlayerFilter, Trigger};

impl Game {
    pub(crate) fn collect_speed_trigger(&mut self, event: &GameEvent) {
        let GameEventKind::LifeChange {
            player: loser,
            delta,
        } = event.kind
        else {
            return;
        };
        let seat = self.active_player;
        let Some(speed) = self.players[seat].speed else {
            return;
        };
        if delta >= 0
            || speed >= MAX_SPEED
            || self.players[seat].speed_triggered_turn == Some(self.turn_number)
            || !self.matches_player_filter(&PlayerFilter::Opponent, seat, loser)
        {
            return;
        }
        self.players[seat].speed_triggered_turn = Some(self.turn_number);
        self.push_inherent_trigger(
            SPEED_SOURCE,
            seat,
            Trigger::Event {
                event: EventPattern::LifeLost {
                    player: PlayerFilter::Opponent,
                },
                one_or_more: true,
            },
            vec![Effect::IncreaseSpeed {
                player: PlayerRef::You,
            }],
            TriggerContext {
                triggering_player: Some(loser),
                ..TriggerContext::default()
            },
        );
    }

    pub(crate) fn action_increase_speed(
        &mut self,
        eff: &Effect,
        controller: usize,
        context: &mut ResolutionContext,
    ) {
        let Effect::IncreaseSpeed { player } = eff else {
            return;
        };
        for p in self.eval_context_player(player, controller, context) {
            let speed = &mut self.players[p].speed;
            *speed = Some(speed.map_or(1, |s| (s + 1).min(MAX_SPEED)));
            self.bump_characteristics_generation();
        }
    }
}
