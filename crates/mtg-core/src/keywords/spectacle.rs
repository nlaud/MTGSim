use crate::game::Game;
use mtg_ir::filter::{Filter, TargetController};
use mtg_ir::obj_ref::PlayerRef;
use mtg_ir::player_stat::PlayerStat;

impl Game {
    pub(crate) fn an_opponent_lost_life(&self, seat: usize) -> bool {
        self.eval_player_stat(
            &PlayerStat::LifeLostThisTurn,
            &PlayerRef::Each(Filter::Controller(TargetController::Opponent)),
            seat,
        )
        .is_positive()
    }
}
