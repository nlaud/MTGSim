use crate::continuous::ComputedCharacteristics;
use crate::decision::DecisionError;
use crate::game::{DecisionOutcome, Game};
use crate::object::GroupId;
use crate::replacement::{
    EnterAsk, EnterCounters, PendingEnterCopy, PendingEvent, collect_active_replacement_effects,
    replacement_applies_to_event, replacement_copies,
};
use mtg_ir::keyword::KeywordId;
use mtg_ir::obj_ref::{CounterKind, Value};
use mtg_ir::replacement::ReplacementKind;

pub(super) enum Asked {
    Nothing,
    Candidates(Vec<GroupId>),
}

fn asks_for_each(chars: &ComputedCharacteristics) -> bool {
    chars.keywords.contains(&KeywordId::Unleash)
        || [
            KeywordId::Amplify,
            KeywordId::Devour,
            KeywordId::Riot,
            KeywordId::Tribute,
        ]
        .into_iter()
        .any(|kind| {
            super::keyword_abilities(&chars.abilities, kind)
                .next()
                .is_some()
        })
}

impl Game {
    pub(crate) fn each_asks_as_it_enters(&self, object: GroupId) -> bool {
        self.battlefield
            .find(object)
            .is_some_and(|group| self.with_characteristics(group, asks_for_each))
    }

    pub(crate) fn ask_as_it_enters(&mut self, mut event: PendingEvent) -> Option<PendingEvent> {
        loop {
            let PendingEvent::EntersBattlefield {
                object,
                controller,
                asks,
                ..
            } = &mut event
            else {
                return Some(event);
            };
            let (object, seat) = (*object, *controller);
            let asked = match asks.first() {
                None => return Some(event),
                Some(EnterAsk::Amplify(_)) => self.ask_amplify(object, seat),
                Some(EnterAsk::Devour { filter, .. }) => {
                    let filter = filter.clone();
                    self.ask_devour(object, seat, &filter)
                }
                Some(EnterAsk::Unleash) => self.ask_unleash(object, seat),
                Some(EnterAsk::Tribute { count, opponent }) => {
                    let (count, opponent) = (count.clone(), *opponent);
                    self.ask_tribute(object, seat, &count, opponent)
                }
                Some(EnterAsk::Riot) => self.ask_riot(object, seat),
            };
            match asked {
                Asked::Nothing => {
                    asks.remove(0);
                }
                Asked::Candidates(candidates) => {
                    self.pending_enter_copy = Some(PendingEnterCopy {
                        event,
                        exceptions: Vec::new(),
                        candidates,
                        choice_options: Vec::new(),
                        held_counters: Vec::new(),
                        held_linked: Vec::new(),
                    });
                    return None;
                }
            }
        }
    }

    pub(super) fn entering_asker(&self, object: GroupId) -> crate::ability_text::Asker {
        self.battlefield
            .find(object)
            .map(|g| self.enters_choose_asker(&g.state))
            .unwrap_or_default()
    }

    pub(super) fn take_enter_ask(&mut self) -> Result<(PendingEvent, EnterAsk), DecisionError> {
        let nothing_enters =
            || DecisionError::InvalidDecision("No permanent asks as it enters".to_string());
        let mut pending = self.pending_enter_copy.take().ok_or_else(nothing_enters)?;
        match &mut pending.event {
            PendingEvent::EntersBattlefield { asks, .. } if !asks.is_empty() => {
                let ask = asks.remove(0);
                self.pending_request = None;
                Ok((pending.event, ask))
            }
            _ => {
                self.pending_enter_copy = Some(pending);
                Err(nothing_enters())
            }
        }
    }

    pub(crate) fn finish_enter_option(
        &mut self,
        choice: usize,
    ) -> Result<DecisionOutcome, DecisionError> {
        match self.take_enter_ask()? {
            (event, EnterAsk::Riot) => self.finish_riot(choice, event),
            (event, _) => self.finish_unleash(choice, event),
        }
    }

    pub(super) fn resume_enter(&mut self, event: PendingEvent) {
        self.ask_enters_choices(event);
        self.after_enter_answer();
        self.priority_player = Some(self.active_player);
        self.consecutive_passes = 0;
    }

    pub(super) fn add_enter_counters(
        &self,
        event: &mut PendingEvent,
        kind: CounterKind,
        count: Value,
    ) {
        let PendingEvent::EntersBattlefield { counters, .. } = event else {
            return;
        };
        let before = std::mem::replace(counters, vec![EnterCounters::new(kind, count)]);
        for change in collect_active_replacement_effects(self, None) {
            let ReplacementKind::Counters { modification, .. } = change.effect.kind else {
                continue;
            };
            if !replacement_applies_to_event(self, &change, event) {
                continue;
            }
            let times = replacement_copies(self, &change);
            if let PendingEvent::EntersBattlefield { counters, .. } = event {
                for entering in counters {
                    entering.changes.extend((0..times).map(|_| modification));
                }
            }
        }
        if let PendingEvent::EntersBattlefield { counters, .. } = event {
            counters.splice(0..0, before);
        }
    }
}
