//! The Commander variant (rule 903): the command zone, commander tax, the choice to return a
//! commander to the command zone, and commander damage.

use crate::decision::{Decision, PriorityAction};
use crate::decision::{DecisionError, DecisionRequest};
use crate::game::{Game, LogEvent};
use crate::object::{GroupId, ObjectKind, ObjectState, PlayerId};
use crate::qty::Qty;
use crate::replacement::PendingEvent;
use crate::zone::ZoneId;
use mtg_ir::mana::ManaCost;
use serde::{Deserialize, Serialize};

/// A question about moving a commander to the command zone that waits for its owner, with the
/// zone change that waits behind it when the commander would go to a hand or library
/// (rule 903.9b). A commander already in a graveyard or exile has no event (rule 903.9a).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PendingCommandZone {
    pub seat: usize,
    pub object: GroupId,
    pub event: Option<PendingEvent>,
    /// Cards still to draw after the question, when the commander was drawn (rule 903.9b).
    pub draw_remaining: Option<usize>,
}

/// One commander as a seat sees it: whether it is in the command zone or not, its tax and the
/// combat damage each player has taken from it (rules 903.8 and 903.10a).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct CommanderView {
    /// The identity of the commander, as `ObjectState::commander` names it.
    pub commander: usize,
    pub owner: usize,
    pub card_id: String,
    /// How many times it has been cast from the command zone.
    pub cast_count: u32,
    /// The extra generic mana its next cast from the command zone costs.
    pub tax: Qty,
    /// The combat damage each player, by seat, has been dealt by this commander.
    pub damage_taken: Vec<Qty>,
}

impl Game {
    /// The commanders of the game in a fixed order: by seat, then as the seat listed them. A
    /// commander's identity is its position in this order.
    pub fn commander_slots(&self) -> Vec<(usize, String)> {
        self.commanders
            .iter()
            .enumerate()
            .flat_map(|(seat, ids)| ids.iter().map(move |id| (seat, id.clone())))
            .collect()
    }

    /// Puts each seat's commanders into the command zone, face up and owned by the seat
    /// (rule 903.6). Called once as the game is set up.
    pub(crate) fn place_commanders(&mut self) {
        let slots = self.commander_slots();
        self.commander_casts = vec![0; slots.len()];
        self.commander_damage = vec![vec![Qty::ZERO; self.players.len()]; slots.len()];
        for (index, (seat, card_id)) in slots.into_iter().enumerate() {
            let mut state = ObjectState::new_card(card_id, PlayerId(seat));
            state.commander = Some(index);
            let gid = self.gen_group_id();
            self.command.insert(state, Qty::ONE, false, gid);
        }
    }

    /// Puts each seat companion outside the game, revealed (rule 702.139a). Called once as the
    /// game is set up.
    pub(crate) fn place_companions(&mut self) {
        for seat in 0..self.players.len() {
            let Some(card_id) = self.companions.get(seat).cloned().flatten() else {
                continue;
            };
            let gid = self.gen_group_id();
            self.outside_game.insert(
                ObjectState::new_card(card_id, PlayerId(seat)),
                Qty::ONE,
                false,
                gid,
            );
        }
    }

    /// The cost of the special action that puts a companion into the hand (rule 702.139a).
    pub(crate) fn companion_cost() -> ManaCost {
        ManaCost {
            generic: 3,
            ..ManaCost::default()
        }
    }

    /// The companion of a seat that it has not taken yet.
    pub(crate) fn waiting_companion(&self, seat: usize) -> Option<GroupId> {
        if self.companion_used.get(seat).copied().unwrap_or(true) {
            return None;
        }
        self.outside_game
            .groups
            .iter()
            .find(|g| g.state.owner.0 == seat)
            .map(|g| g.id)
    }

    /// Whether a seat may take its companion now: any time it has priority with the stack empty
    /// during a main phase of its turn, once per game, for {3} (rule 116.2g).
    pub(crate) fn companion_action_legal(&self, seat: usize, group_id: GroupId) -> bool {
        self.waiting_companion(seat) == Some(group_id)
            && matches!(
                self.step,
                crate::turn::Step::PreCombatMain | crate::turn::Step::PostCombatMain
            )
            && seat == self.active_player
            && self.stack.runs.is_empty()
            && self.can_afford(seat, &Self::companion_cost())
    }

    /// Pays {3} and puts the companion into the hand (rules 702.139a and 116.2g).
    pub(crate) fn take_companion(
        &mut self,
        seat: usize,
        group_id: GroupId,
    ) -> Result<(), DecisionError> {
        self.auto_pay_mana(seat, &Self::companion_cost(), &[])?;
        let Some(pos) = self
            .outside_game
            .groups
            .iter()
            .position(|g| g.id == group_id)
        else {
            return Err(DecisionError::ObjectNotFound(group_id.0));
        };
        let group = self.outside_game.groups.remove(pos);
        self.companion_used[seat] = true;
        let name = match &group.state.kind {
            ObjectKind::Card(id) => self.card_name(id),
            _ => String::new(),
        };
        let new_gid = self.gen_group_id();
        self.players[seat]
            .hand
            .insert(group.state, group.qty, false, new_gid);
        self.log_events.push(LogEvent::Note(format!(
            "Seat {} pays {{3}} and puts their companion {name} into their hand",
            seat + 1
        )));
        Ok(())
    }

    /// The extra generic mana a commander costs to cast from the command zone now (rule 903.8).
    pub fn commander_tax(&self, commander: usize) -> u32 {
        let Some(rules) = &self.config.commander else {
            return 0;
        };
        let casts = self.commander_casts.get(commander).copied().unwrap_or(0);
        let per_cast = rules.tax_per_cast.to_i64().unwrap_or(0).max(0) as u32;
        per_cast.saturating_mul(casts)
    }

    /// The commander tax added to a spell cast from the command zone, or nothing when the spell
    /// is cast from anywhere else.
    pub(crate) fn commander_tax_cost(&self, spell: GroupId) -> ManaCost {
        let generic = self
            .command
            .find(spell)
            .and_then(|g| g.state.commander)
            .map(|c| self.commander_tax(c))
            .unwrap_or(0);
        ManaCost {
            generic,
            ..ManaCost::default()
        }
    }

    /// Counts a cast of a commander from the command zone toward its tax (rule 903.8).
    pub(crate) fn record_commander_cast(&mut self, seat: usize, commander: usize, card_id: &str) {
        let tax = self.commander_tax(commander);
        if let Some(casts) = self.commander_casts.get_mut(commander) {
            *casts += 1;
        }
        if tax > 0 {
            let name = self.card_name(card_id);
            self.log_events.push(LogEvent::Note(format!(
                "Seat {} casts their commander {name} from the command zone, paying {{{tax}}} extra",
                seat + 1
            )));
        }
    }

    /// Adds combat damage a commander dealt to a player (rule 903.10a).
    pub(crate) fn record_commander_damage(&mut self, source: GroupId, player: usize, amount: &Qty) {
        let commander = self
            .battlefield
            .find(source)
            .map(|g| g.state.commander)
            .or_else(|| self.lki.get(source).map(|s| s.state.commander))
            .flatten();
        let Some(commander) = commander else {
            return;
        };
        if let Some(slot) = self
            .commander_damage
            .get_mut(commander)
            .and_then(|row| row.get_mut(player))
        {
            *slot += amount;
        }
    }

    /// A player who has been dealt enough combat damage by one commander loses (rule 704.6c).
    /// Returns the seats that lose now.
    pub(crate) fn commander_damage_losers(&self) -> Vec<usize> {
        let Some(limit) = self
            .config
            .commander
            .as_ref()
            .and_then(|r| r.damage_to_lose.as_ref())
        else {
            return Vec::new();
        };
        let mut losers = Vec::new();
        for row in &self.commander_damage {
            for (seat, dealt) in row.iter().enumerate() {
                if dealt >= limit && !self.players[seat].lost && !losers.contains(&seat) {
                    losers.push(seat);
                }
            }
        }
        losers
    }

    /// The commanders of a graveyard or exile that may move to the command zone now, the first
    /// of them as a request to its owner (rule 903.9a). A commander the owner chose to leave
    /// where it is, is not asked again until it moves.
    pub(crate) fn commander_zone_request(&mut self) -> Option<DecisionRequest> {
        let player_count = self.players.len();
        self.commander_declined.retain(|gid| {
            self.exile.find(*gid).is_some()
                || self
                    .players
                    .iter()
                    .any(|p| p.graveyard.find(*gid).is_some())
        });
        for i in 0..player_count {
            let seat = (self.active_player + i) % player_count;
            if self.players[seat].lost {
                continue;
            }
            let in_graveyard = self.players[seat]
                .graveyard
                .runs
                .iter()
                .filter(|g| g.state.owner.0 == seat)
                .map(|g| (g, ZoneId::Graveyard(seat)));
            let in_exile = self
                .exile
                .groups
                .iter()
                .filter(|g| g.state.owner.0 == seat && !g.state.on_an_adventure)
                .map(|g| (g, ZoneId::Exile));
            let found = in_graveyard.chain(in_exile).find(|(g, _)| {
                g.state.commander.is_some() && !self.commander_declined.contains(&g.id)
            });
            if let Some((group, zone)) = found {
                let object = group.id;
                let commander = group.state.commander.unwrap_or(0);
                self.pending_command_zone = Some(PendingCommandZone {
                    seat,
                    object,
                    event: None,
                    draw_remaining: None,
                });
                return Some(DecisionRequest::ChooseCommandZone {
                    seat,
                    object,
                    commander,
                    zone,
                });
            }
        }
        None
    }

    /// Whether a zone change puts a commander into its owner's hand or library, where its owner
    /// may put it into the command zone instead (rule 903.9b). Returns the owner and which
    /// commander it is.
    fn commander_going_to_hand_or_library(
        &self,
        object: GroupId,
        from: ZoneId,
        to: ZoneId,
    ) -> Option<(usize, usize)> {
        let (ZoneId::Hand(owner) | ZoneId::Library(owner)) = to else {
            return None;
        };
        let state = match from {
            ZoneId::Battlefield => self.battlefield.find(object).map(|g| &g.state),
            ZoneId::Stack => self.stack.find(object).map(|g| &g.state),
            ZoneId::Hand(s) => self.players[s].hand.find(object).map(|g| &g.state),
            ZoneId::Graveyard(s) => self.players[s].graveyard.find(object).map(|g| &g.state),
            ZoneId::Library(s) => self.players[s].library.find(object).map(|g| &g.state),
            ZoneId::Exile => self.exile.find(object).map(|g| &g.state),
            ZoneId::Command => return None,
        }?;
        let commander = state.commander?;
        (state.owner.0 == owner && !matches!(state.kind, ObjectKind::Token(_)))
            .then_some((owner, commander))
    }

    /// Asks the owner of a commander that would go to a hand or library whether it goes to the
    /// command zone instead (rule 903.9b). Returns the event when no question is needed.
    pub(crate) fn intercept_commander_zone_change(
        &mut self,
        event: PendingEvent,
    ) -> Option<PendingEvent> {
        let PendingEvent::ZoneChange {
            object, from, to, ..
        } = &event
        else {
            return Some(event);
        };
        let (object, from, to) = (*object, *from, *to);
        let Some((seat, commander)) = self.commander_going_to_hand_or_library(object, from, to)
        else {
            return Some(event);
        };
        if self.players[seat].lost {
            return Some(event);
        }
        self.pending_command_zone = Some(PendingCommandZone {
            seat,
            object,
            event: Some(event),
            draw_remaining: None,
        });
        self.pending_request = Some(DecisionRequest::ChooseCommandZone {
            seat,
            object,
            commander,
            zone: to,
        });
        None
    }

    /// Carries out the answer to a command zone question (rules 903.9a and 903.9b).
    pub(crate) fn answer_command_zone(&mut self, move_it: bool) -> Result<(), DecisionError> {
        let Some(DecisionRequest::ChooseCommandZone { commander, .. }) =
            self.pending_request.clone()
        else {
            return Err(DecisionError::InvalidDecision(
                "Not choosing whether a commander goes to the command zone".to_string(),
            ));
        };
        let Some(pending) = self.pending_command_zone.take() else {
            return Err(DecisionError::InvalidDecision(
                "No commander is waiting for the command zone".to_string(),
            ));
        };
        self.pending_request = None;
        let name = self
            .commander_slots()
            .get(commander)
            .map(|(_, id)| self.card_name(id))
            .unwrap_or_default();
        match pending.event {
            Some(PendingEvent::ZoneChange {
                object,
                from,
                to,
                qty,
            }) => {
                let to = if move_it { ZoneId::Command } else { to };
                if move_it {
                    self.log_commander_to_command_zone(pending.seat, &name);
                }
                self.execute_final_event_inner(PendingEvent::ZoneChange {
                    object,
                    from,
                    to,
                    qty,
                });
            }
            Some(other) => self.execute_final_event_inner(other),
            None => {
                if move_it {
                    self.log_commander_to_command_zone(pending.seat, &name);
                    self.apply_and_execute_event(PendingEvent::ZoneChange {
                        object: pending.object,
                        from: self.zone_of_object(pending.object),
                        to: ZoneId::Command,
                        qty: Qty::ONE,
                    });
                } else {
                    self.commander_declined.push(pending.object);
                }
            }
        }
        if let Some(remaining) = pending.draw_remaining {
            // The commander was the card being drawn, wherever it went.
            self.note_drawn(pending.seat, Vec::new(), 1);
            self.raw_draw_cards(pending.seat, remaining);
        }
        Ok(())
    }

    fn log_commander_to_command_zone(&mut self, seat: usize, name: &str) {
        self.log_events.push(LogEvent::Note(format!(
            "Seat {} puts their commander {name} into the command zone",
            seat + 1
        )));
    }

    /// Where a commander lies among the next `count` cards of a library, as the number of cards
    /// above it and its group (rule 903.9b: it may be drawn).
    pub(crate) fn commander_in_top_of_library(
        &self,
        seat: usize,
        count: usize,
    ) -> Option<(usize, GroupId)> {
        self.config.commander.as_ref()?;
        let mut above = 0usize;
        for run in &self.players[seat].library.runs {
            if above >= count {
                break;
            }
            if run.state.commander.is_some()
                && run.state.owner.0 == seat
                && !matches!(run.state.kind, ObjectKind::Token(_))
            {
                return Some((above, run.id));
            }
            above = above.saturating_add(run.qty.to_usize().unwrap_or(usize::MAX));
        }
        None
    }

    /// The zone a graveyard or exile object is in.
    fn zone_of_object(&self, object: GroupId) -> ZoneId {
        for p in &self.players {
            if p.graveyard.find(object).is_some() {
                return ZoneId::Graveyard(p.seat);
            }
        }
        ZoneId::Exile
    }

    /// The commander damage from one commander that makes a player lose (rule 903.10a).
    pub fn commander_damage_limit(&self) -> Option<Qty> {
        self.config
            .commander
            .as_ref()
            .and_then(|rules| rules.damage_to_lose.clone())
    }

    /// The commanders for a view: the casts, the tax and the damage of each.
    pub fn commander_views(&self) -> Vec<CommanderView> {
        self.commander_slots()
            .into_iter()
            .enumerate()
            .map(|(index, (owner, card_id))| CommanderView {
                commander: index,
                owner,
                card_id,
                cast_count: self.commander_casts.get(index).copied().unwrap_or(0),
                tax: Qty::from(i64::from(self.commander_tax(index))),
                damage_taken: self
                    .commander_damage
                    .get(index)
                    .cloned()
                    .unwrap_or_default(),
            })
            .collect()
    }
}

impl Game {
    pub(crate) fn apply_take_companion(
        &mut self,
        group_id: crate::object::GroupId,
    ) -> Result<(), DecisionError> {
        let Some(DecisionRequest::Priority { seat, actions, .. }) = self.pending_request.clone()
        else {
            return Err(DecisionError::InvalidDecision(
                "A companion can only be taken with priority".to_string(),
            ));
        };
        if !actions.contains(&PriorityAction::TakeCompanion { group_id }) {
            return Err(DecisionError::InvalidDecision(
                "Cannot take the companion right now".to_string(),
            ));
        }
        self.take_companion(seat, group_id)?;
        self.decision_log.push(Decision::TakeCompanion { group_id });
        Ok(())
    }

    pub(crate) fn apply_choose_command_zone(&mut self, move_it: bool) -> Result<(), DecisionError> {
        self.answer_command_zone(move_it)?;
        self.decision_log
            .push(Decision::ChooseCommandZone { move_it });
        Ok(())
    }
}
