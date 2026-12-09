//! Speed (rule 702.179): a number a player has once a permanent with start your engines!
//! gives it to them, which an inherent triggered ability raises up to 4.

use crate::events::{GameEvent, GameEventKind, TriggerContext};
use crate::game::Game;
use crate::monarch::SPEED_SOURCE;
use crate::resolution::ResolutionContext;
use mtg_ir::effect::Effect;
use mtg_ir::obj_ref::PlayerRef;
use mtg_ir::trigger::{EventPattern, PlayerFilter, Trigger};

/// The speed of a player who has max speed (rule 702.179e).
pub const MAX_SPEED: u32 = 4;

impl Game {
    /// The inherent triggered ability of speed: when opponents of the active player lose life,
    /// that player's speed goes up by 1 if it is below 4, at most once each turn. The ability
    /// has no source, and the player with the speed controls it (rule 702.179d).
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

    /// The player's speed increases by 1, up to 4. A player with no speed gets speed 1 (rule
    /// 702.179c), and one whose speed reached 4 meanwhile keeps it (rule 702.179d).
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
        }
    }
}
