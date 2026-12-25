use crate::game::Game;
use crate::object::{ObjectKind, ObjectState};
use crate::qty::Qty;
use crate::replacement::PendingEvent;
use crate::zone::ZoneId;

pub fn attraction_deck_problem(names: &[String], limited: bool) -> Option<String> {
    if limited {
        return (names.len() < 3)
            .then(|| format!("{} Attraction cards. The minimum is 3.", names.len()));
    }
    if names.len() < 10 {
        return Some(format!(
            "{} Attraction cards. The minimum is 10.",
            names.len()
        ));
    }
    let mut seen = std::collections::HashSet::new();
    names
        .iter()
        .find(|n| !seen.insert(n.to_lowercase()))
        .map(|n| format!("Attraction cards need different names, but {n} is repeated."))
}

impl Game {
    pub fn attraction_deck_problem_of(&self, seat: usize, limited: bool) -> Option<String> {
        attraction_deck_problem(&self.attraction_deck_names(seat), limited)
    }

    pub fn attraction_deck_names(&self, seat: usize) -> Vec<String> {
        self.attraction_decks[seat]
            .iter()
            .filter_map(|st| self.get_card_def(&st.kind).map(|d| d.name.clone()))
            .collect()
    }

    pub fn open_attraction(&mut self, seat: usize) {
        if self.attraction_decks[seat].is_empty() {
            return;
        }
        let candidate = crate::object::Group::new(
            crate::object::GroupId(0),
            Qty::ONE,
            self.attraction_decks[seat][0].clone(),
        );
        if self.cant_enter_battlefield(&candidate, seat) {
            return;
        }
        let state: ObjectState = self.attraction_decks[seat].remove(0);
        let new_gid = self.gen_group_id();
        let gid = self
            .command
            .insert(state, Qty::ONE, crate::PilePin::Unpinned, new_gid);
        let prev_events = self.game_events.len();
        self.apply_and_execute_event(PendingEvent::ZoneChange {
            under: None,
            object: gid,
            from: ZoneId::Command,
            to: ZoneId::Battlefield,
            qty: Qty::ONE,
        });
        let entered_battlefield =
            self.game_events[prev_events..]
                .iter()
                .find_map(|ev| match ev.kind {
                    crate::events::GameEventKind::ZoneChange {
                        object,
                        from: ZoneId::Command,
                        to: ZoneId::Battlefield,
                    } => Some(object),
                    _ => None,
                });
        if let Some(object) = entered_battlefield {
            self.keyword_action_done(mtg_ir::KeywordAction::OpenAttraction, seat, Some(object));
        }
    }

    pub(crate) fn astrotorium_redirect(&self, event: PendingEvent) -> PendingEvent {
        let PendingEvent::ZoneChange {
            object,
            from,
            to,
            qty,
            ..
        } = &event
        else {
            return event;
        };
        if matches!(to, ZoneId::Battlefield | ZoneId::Exile | ZoneId::Command) {
            return event;
        }
        let state = match from {
            ZoneId::Battlefield => self.battlefield.find(*object).map(|g| &g.state),
            ZoneId::Stack => self.stack.find(*object).map(|g| &g.state),
            ZoneId::Hand(s) => self.players[*s].hand.find(*object).map(|g| &g.state),
            ZoneId::Graveyard(s) => self.players[*s].graveyard.find(*object).map(|g| &g.state),
            ZoneId::Library(s) => self.players[*s].library.find(*object).map(|g| &g.state),
            ZoneId::Exile => self.exile.find(*object).map(|g| &g.state),
            ZoneId::Command => None,
        };
        let is_attraction = state.is_some_and(|st| {
            matches!(st.kind, ObjectKind::Card(_))
                && self
                    .get_card_def(&st.kind)
                    .is_some_and(|d| d.is_attraction())
        });
        if is_attraction {
            PendingEvent::ZoneChange {
                under: None,
                object: *object,
                from: *from,
                to: ZoneId::Command,
                qty: qty.clone(),
            }
        } else {
            event
        }
    }

    pub(crate) fn roll_to_visit_attractions(&mut self) {
        let active = self.active_player;
        let has_attraction = self.battlefield.groups.iter().any(|g| {
            self.effective_controller(g) == active
                && self
                    .compute_characteristics(g)
                    .subtypes
                    .iter()
                    .any(|s| s.eq_ignore_ascii_case("Attraction"))
        });
        if !has_attraction || self.players[active].lost {
            return;
        }
        self.begin_visit_die_roll(active);
    }
}
