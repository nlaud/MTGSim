use crate::events::{GameEvent, GameEventKind};
use crate::game::Game;
use crate::object::ObjectState;
use crate::resolution::ResolutionContext;
use mtg_ir::effect::Affected;
use mtg_ir::keyword::KeywordId;

pub(crate) fn saddled_it(creature: &ObjectState, mount: &ObjectState) -> bool {
    creature
        .crewed
        .iter()
        .any(|mark| mount.saddled_as.contains(mark))
}

impl Game {
    pub(crate) fn become_saddled(
        &mut self,
        target: &Affected,
        controller: usize,
        context: &mut ResolutionContext,
    ) {
        for (mount, qty, _) in self.get_affected_groups(target, controller, context) {
            let Some(mount) =
                self.modify_battlefield_state(mount, &qty, |state| state.saddled = true)
            else {
                continue;
            };
            self.game_events.push(GameEvent {
                kind: GameEventKind::KeywordDone {
                    keyword: KeywordId::Saddle,
                    object: mount,
                    other: None,
                },
                qty,
            });
        }
    }
}
