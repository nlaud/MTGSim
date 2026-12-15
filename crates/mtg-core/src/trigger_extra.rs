use crate::events::{GameEvent, GameEventKind};
use crate::game::Game;
use crate::object::{Group, ObjectState};
use crate::zone::ZoneId;
use mtg_ir::Ability;
use mtg_ir::continuous::{ContinuousModification, TriggerCause};

impl Game {
    pub(crate) fn additional_trigger_times(
        &self,
        group: Option<&Group>,
        state: &ObjectState,
        event: &GameEvent,
    ) -> u32 {
        let mut extra = 0;
        for source in &self.battlefield.groups {
            let controller = self.effective_controller(source);
            for (ab_idx, entry) in self
                .compute_characteristics(source)
                .abilities
                .iter()
                .enumerate()
            {
                let Ability::Static(sa) = &entry.ability else {
                    continue;
                };
                for modification in &sa.modifications {
                    let ContinuousModification::TriggersAdditionalTime { cause } = modification
                    else {
                        continue;
                    };
                    let copies = match group {
                        Some(g) => self.static_copies_on(g, &sa.filter, source, controller),
                        None if self.state_matches_filter(
                            state,
                            &sa.filter,
                            Some(source.id),
                            controller,
                        ) =>
                        {
                            source.copies() as u32
                        }
                        None => 0,
                    };
                    if copies > 0 && self.trigger_cause_holds(cause, event, source.id, controller) {
                        extra += copies.saturating_mul(entry.copies.max(1) as u32);
                        self.record_static_rule_hit_by_group(source.id, ab_idx);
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
                    self.state_matches_filter(&snapshot.state, filter, Some(source), controller)
                })
            }
        }
    }
}
