//! Effects that make a triggered ability trigger an additional time (rule 603.2d).

use crate::events::{GameEvent, GameEventKind};
use crate::game::Game;
use crate::object::{Group, ObjectState};
use crate::zone::ZoneId;
use mtg_ir::Ability;
use mtg_ir::continuous::{ContinuousModification, TriggerCause};

impl Game {
    /// How many additional times a triggered ability of the permanent `state` (on the
    /// battlefield as `group`, when it still is) triggers for `event`.
    ///
    /// Each effect adds one time. An effect works on the abilities the permanent has itself, so
    /// it does not apply to a delayed or reflexive triggered ability, and it does not count
    /// itself or another such effect over again (rule 603.2d): the number is worked out from
    /// the trigger as it first happened.
    pub(crate) fn additional_trigger_times(
        &self,
        group: Option<&Group>,
        state: &ObjectState,
        event: &GameEvent,
    ) -> u32 {
        let mut extra = 0;
        for source in &self.battlefield.groups {
            let controller = self.effective_controller(source);
            for ability in &self.abilities_in_play(source) {
                let Ability::Static(sa) = ability else {
                    continue;
                };
                for modification in &sa.modifications {
                    let ContinuousModification::TriggersAdditionalTime { cause } = modification
                    else {
                        continue;
                    };
                    let copies = match group {
                        Some(g) => self.static_copies_on(g, &sa.filter, source, controller),
                        None if self.state_matches_filter(state, &sa.filter, controller) => {
                            source.copies() as u32
                        }
                        None => 0,
                    };
                    if copies > 0 && self.trigger_cause_holds(cause, event, source.id, controller) {
                        extra += copies;
                    }
                }
            }
        }
        extra
    }

    fn trigger_cause_holds(
        &self,
        cause: &TriggerCause,
        event: &GameEvent,
        source: crate::object::GroupId,
        controller: usize,
    ) -> bool {
        match cause {
            TriggerCause::Any => true,
            TriggerCause::Enters(filter) => {
                let object = match &event.kind {
                    GameEventKind::ZoneChange {
                        object,
                        to: ZoneId::Battlefield,
                        ..
                    }
                    | GameEventKind::TokenCreated { object, .. } => *object,
                    _ => return false,
                };
                self.battlefield.find(object).is_some_and(|g| {
                    self.matches_static_ability_filter(g, filter, source, controller)
                })
            }
            TriggerCause::Dies(filter) => {
                let object = match &event.kind {
                    GameEventKind::Death { object } => *object,
                    GameEventKind::ZoneChange {
                        object,
                        from: ZoneId::Battlefield,
                        to: ZoneId::Graveyard(_),
                    } => *object,
                    _ => return false,
                };
                self.lki.get(object).is_some_and(|snapshot| {
                    self.state_matches_filter(&snapshot.state, filter, controller)
                })
            }
        }
    }
}
