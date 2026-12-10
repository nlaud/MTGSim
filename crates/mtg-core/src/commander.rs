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

    /// Puts each seat's commanders into the command zone, face up and owned by the seat, and
    /// establishes each seat's commander color identity and pre-game color choices
    /// (rules 903.4, 903.4a, 903.4b, 903.6). Called once as the game is set up.
    pub(crate) fn place_commanders(&mut self, seat_decks: &[crate::replay::SeatDeck]) {
        let slots = self.commander_slots();
        self.commander_casts = vec![0; slots.len()];
        self.commander_damage = vec![vec![Qty::ZERO; self.players.len()]; slots.len()];
        self.commander_color_identity = vec![None; self.players.len()];
        let mut seat_cmd_idx = vec![0usize; self.players.len()];
        for (index, (seat, card_id)) in slots.into_iter().enumerate() {
            let local_idx = seat_cmd_idx[seat];
            seat_cmd_idx[seat] += 1;

            let chosen_color = seat_decks
                .get(seat)
                .and_then(|d| d.commander_colors.get(local_idx))
                .copied()
                .flatten();

            let mut state = ObjectState::new_card(card_id.clone(), PlayerId(seat));
            state.commander = Some(index);

            let def_opt = self.catalog.get(&card_id);
            let mut identity = def_opt
                .as_ref()
                .map(|d| d.color_identity())
                .unwrap_or_default();
            if let Some(chosen) = chosen_color
                && def_opt
                    .as_ref()
                    .is_some_and(|d| d.has_pregame_color_choice())
            {
                state.pregame_color = Some(chosen);
                if !identity.contains(&chosen) {
                    identity.push(chosen);
                }
                let card_name = def_opt
                    .as_ref()
                    .map_or(card_id.as_str(), |d| d.name.as_str());
                let color_word = match chosen {
                    mtg_ir::mana::Color::White => "white",
                    mtg_ir::mana::Color::Blue => "blue",
                    mtg_ir::mana::Color::Black => "black",
                    mtg_ir::mana::Color::Red => "red",
                    mtg_ir::mana::Color::Green => "green",
                };
                self.log_events.push(LogEvent::Note(format!(
                    "Seat {} reveals {color_word} as the chosen color for {card_name}.",
                    seat + 1
                )));
            }

            let seat_entry = self.commander_color_identity[seat].get_or_insert_with(Vec::new);
            for col in identity {
                if !seat_entry.contains(&col) {
                    seat_entry.push(col);
                }
            }

            let gid = self.gen_group_id();
            self.command.insert(state, Qty::ONE, false, gid);
        }
    }

    /// Mana colors in `seat`'s commander's color identity established before the game begins
    /// (rules 903.4 and 903.4a). Empty if the seat has no commander or a colorless commander.
    pub fn commander_mana_options(&self, seat: usize) -> Vec<mtg_ir::mana::ManaColor> {
        let Some(Some(cols)) = self.commander_color_identity.get(seat) else {
            return Vec::new();
        };
        let mut opts: Vec<mtg_ir::mana::ManaColor> =
            cols.iter().filter_map(|c| c.to_mana_color()).collect();
        opts.sort();
        opts.dedup();
        opts
    }

    /// Number of colors in the seat's commander's color identity, or `None` if that player has no
    /// commander so the quality is undefined (rule 903.4f).
    pub fn commander_color_identity_count(
        &self,
        player: &mtg_ir::obj_ref::PlayerRef,
        controller: usize,
    ) -> Option<Qty> {
        let seat = match player {
            mtg_ir::obj_ref::PlayerRef::You => controller,
            _ => return None,
        };
        self.commander_color_identity
            .get(seat)
            .and_then(|opt| opt.as_ref())
            .map(|cols| Qty::from(cols.len() as i64))
    }

    /// Evaluates a `Value` for cost/effect checks, returning `None` when it refers to an undefined
    /// commander quality (rule 903.4f).
    pub fn eval_defined_simple_value(
        &self,
        val: &mtg_ir::obj_ref::Value,
        controller: usize,
    ) -> Option<Qty> {
        use mtg_ir::obj_ref::Value;
        match val {
            Value::CommanderColorIdentityCount(player) => {
                self.commander_color_identity_count(player, controller)
            }
            Value::Sum(a, b) => Some(
                &self.eval_defined_simple_value(a, controller)?
                    + &self.eval_defined_simple_value(b, controller)?,
            ),
            Value::Product(a, b) => Some(
                &self.eval_defined_simple_value(a, controller)?
                    * &self.eval_defined_simple_value(b, controller)?,
            ),
            Value::Difference(a, b) => Some(
                &self.eval_defined_simple_value(a, controller)?
                    - &self.eval_defined_simple_value(b, controller)?,
            ),
            Value::Fixed(q) => Some(q.clone()),
            _ => Some(Qty::ZERO),
        }
    }

    /// Whether `val` contains an undefined commander color identity reference (rule 903.4f).
    pub fn has_undefined_commander_quality(
        &self,
        val: &mtg_ir::obj_ref::Value,
        controller: usize,
    ) -> bool {
        use mtg_ir::obj_ref::Value;
        match val {
            Value::CommanderColorIdentityCount(player) => self
                .commander_color_identity_count(player, controller)
                .is_none(),
            Value::Sum(a, b) | Value::Product(a, b) | Value::Difference(a, b) => {
                self.has_undefined_commander_quality(a, controller)
                    || self.has_undefined_commander_quality(b, controller)
            }
            _ => false,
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

    /// Whether bringing `card_id` from outside the game into `seat`'s Commander game obeys rule
    /// 903.11a: it cannot share a name with a card in `seat`'s starting deck or a card `seat` owns
    /// in the current game, nor have a color outside `seat`'s commander's color identity.
    pub(crate) fn can_bring_into_commander_game(&self, seat: usize, card_id: &str) -> bool {
        if self.config.commander.is_none() {
            return true;
        }
        let target_name = self.card_name(card_id);
        let name_matches = |other_id: &str| {
            other_id == card_id || self.card_name(other_id).eq_ignore_ascii_case(&target_name)
        };
        if self
            .decks
            .get(seat)
            .is_some_and(|d| d.iter().any(|c| name_matches(c)))
            || self
                .commanders
                .get(seat)
                .is_some_and(|d| d.iter().any(|c| name_matches(c)))
        {
            return false;
        }
        let owner = PlayerId(seat);
        let in_current_game = self
            .battlefield
            .groups
            .iter()
            .chain(self.command.groups.iter())
            .chain(self.exile.groups.iter())
            .chain(self.stack.runs.iter())
            .chain(self.players.iter().flat_map(|p| {
                p.hand
                    .groups
                    .iter()
                    .chain(p.graveyard.runs.iter())
                    .chain(p.library.runs.iter())
            }))
            .any(|g| {
                g.state.owner == owner
                    && matches!(&g.state.kind, ObjectKind::Card(id) if name_matches(id))
            });
        if in_current_game {
            return false;
        }
        let Some(Some(cmd_cols)) = self.commander_color_identity.get(seat) else {
            return false;
        };
        let card_cols = self
            .catalog
            .get(card_id)
            .map(|d| d.color_identity())
            .unwrap_or_default();
        card_cols.iter().all(|c| cmd_cols.contains(c))
    }

    /// Whether a seat may take its companion now: any time it has priority with the stack empty
    /// during a main phase of its turn, once per game, for {3} (rule 116.2g, and 903.11a in
    /// Commander games).
    pub(crate) fn companion_action_legal(&self, seat: usize, group_id: GroupId) -> bool {
        let Some(group) = self.outside_game.find(group_id) else {
            return false;
        };
        let card_ok = match &group.state.kind {
            ObjectKind::Card(card_id) => self.can_bring_into_commander_game(seat, card_id),
            _ => false,
        };
        self.waiting_companion(seat) == Some(group_id)
            && card_ok
            && matches!(
                self.step,
                crate::turn::Step::PreCombatMain | crate::turn::Step::PostCombatMain
            )
            && seat == self.active_player
            && self.stack.runs.is_empty()
            && self.can_afford(seat, &Self::companion_cost())
    }

    /// Pays {3} and puts the companion into the hand (rules 702.139a and 116.2g). Returns false
    /// while the player still has to pay.
    pub(crate) fn take_companion(
        &mut self,
        seat: usize,
        group_id: GroupId,
    ) -> Result<bool, DecisionError> {
        let card_id_check = self
            .outside_game
            .find(group_id)
            .and_then(|g| match &g.state.kind {
                ObjectKind::Card(id) => Some(id.clone()),
                _ => None,
            })
            .ok_or(DecisionError::ObjectNotFound(group_id.0))?;
        if !self.can_bring_into_commander_game(seat, &card_id_check) {
            return Err(DecisionError::InvalidDecision(
                "Outside card cannot be brought into this Commander game (rule 903.11a)"
                    .to_string(),
            ));
        }
        let action = Decision::TakeCompanion { group_id };
        if !self.pay_for_action(seat, &Self::companion_cost(), action)? {
            return Ok(false);
        }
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
        Ok(true)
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
        let commanders = self
            .battlefield
            .find(source)
            .map(|g| g.state.commander_ids())
            .or_else(|| self.lki.get(source).map(|s| s.state.commander_ids()))
            .unwrap_or_default();
        for commander in commanders {
            if let Some(slot) = self
                .commander_damage
                .get_mut(commander)
                .and_then(|row| row.get_mut(player))
            {
                *slot += amount;
            }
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
        let commander = state.commander_id()?;
        // A merged permanent with a token on top still holds its commander card (rule 903.3c).
        let is_card = !state.merged.is_empty() || !matches!(state.kind, ObjectKind::Token(_));
        (state.owner.0 == owner && is_card).then_some((owner, commander))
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
        let Some((seat, _)) = self.commander_going_to_hand_or_library(object, from, to) else {
            return Some(event);
        };
        if self.players[seat].lost {
            return Some(event);
        }
        let question = PendingCommandZone {
            seat,
            object,
            event: Some(event),
            draw_remaining: None,
        };
        // One effect may move several commanders, and each owner answers in turn.
        if self.pending_command_zone.is_some() {
            self.queued_command_zone.push(question);
        } else {
            self.ask_command_zone(question);
        }
        None
    }

    /// Asks about a commander whose move to a hand or library waits.
    fn ask_command_zone(&mut self, question: PendingCommandZone) {
        let Some(PendingEvent::ZoneChange {
            object, from, to, ..
        }) = question.event
        else {
            return;
        };
        let Some((seat, commander)) = self.commander_going_to_hand_or_library(object, from, to)
        else {
            return;
        };
        self.pending_command_zone = Some(question);
        self.pending_request = Some(DecisionRequest::ChooseCommandZone {
            seat,
            object,
            commander,
            zone: to,
        });
    }

    /// The question about the last commander whose move was held back.
    pub(crate) fn last_command_zone_question_mut(&mut self) -> Option<&mut PendingCommandZone> {
        match self.queued_command_zone.last_mut() {
            Some(question) => Some(question),
            None => self.pending_command_zone.as_mut(),
        }
    }

    /// After an answer, asks the next waiting question, or lets the spell or ability that moved
    /// the commanders go on (rule 608.2c).
    pub(crate) fn resume_after_command_zone(&mut self) {
        while self.pending_command_zone.is_none() && !self.queued_command_zone.is_empty() {
            let question = self.queued_command_zone.remove(0);
            self.ask_command_zone(question);
        }
        if self.pending_command_zone.is_none() {
            self.resume_after_replacement();
        }
    }

    /// Forgets the questions of a player who left the game (rule 800.4a).
    pub(crate) fn drop_command_zone_questions(&mut self, seat: usize) {
        self.queued_command_zone.retain(|q| q.seat != seat);
        if self
            .pending_command_zone
            .as_ref()
            .is_some_and(|p| p.seat == seat)
        {
            self.pending_command_zone = None;
            self.resume_after_command_zone();
        }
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
                if move_it
                    && from == ZoneId::Battlefield
                    && let Some((melded, merged)) = self
                        .battlefield
                        .find(object)
                        .map(|g| (g.state.melded.is_some(), !g.state.merged.is_empty()))
                    && (melded || merged)
                {
                    self.log_commander_to_command_zone(pending.seat, &name);
                    self.redirect_composite_commander_to_command_zone(object, to, qty);
                } else {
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
        self.resume_after_command_zone();
        Ok(())
    }

    fn log_commander_to_command_zone(&mut self, seat: usize, name: &str) {
        self.log_events.push(LogEvent::Note(format!(
            "Seat {} puts their commander {name} into the command zone",
            seat + 1
        )));
    }

    /// Moves a melded or merged permanent leaving the battlefield for a hand or library so
    /// that each card representing a commander goes to the command zone and every other
    /// component goes to `original_to` (rule 903.9c).
    fn redirect_composite_commander_to_command_zone(
        &mut self,
        object: GroupId,
        original_to: ZoneId,
        qty: Qty,
    ) {
        let new_split_id = self.gen_group_id();
        let Some(mut group) = self.battlefield.split_off(object, &qty, new_split_id) else {
            return;
        };
        self.reveal_if_face_down(&group.state);
        let melded_partner = group.state.melded.clone();
        let merged_components = group.state.merged.clone();
        let merged_top_is_token = matches!(group.state.kind, ObjectKind::Token(_));
        let owner = group.state.owner.0;
        group.state.become_new_object();
        let top_to = if group.state.commander.is_some() {
            ZoneId::Command
        } else {
            original_to
        };
        let landed = if merged_top_is_token && top_to != ZoneId::Command {
            None
        } else {
            match top_to {
                ZoneId::Command => {
                    let gid = self.gen_group_id();
                    Some(self.command.insert(group.state, group.qty, false, gid))
                }
                ZoneId::Hand(s) => {
                    let gid = self.gen_group_id();
                    Some(
                        self.players[s]
                            .hand
                            .insert(group.state, group.qty, false, gid),
                    )
                }
                ZoneId::Library(s) => {
                    self.players[s].library.push_top(group);
                    self.players[s].library.runs.first().map(|r| r.id)
                }
                _ => None,
            }
        };
        if let Some(gid) = landed {
            self.lki.record_move(object, top_to, gid);
        }
        if let Some(info) = melded_partner {
            let partner_to = if info.other_commander.is_some() {
                ZoneId::Command
            } else {
                original_to
            };
            self.place_meld_partner(&info, owner, partner_to);
        }
        if !merged_components.is_empty() {
            let (cmd_parts, other_parts): (Vec<_>, Vec<_>) = merged_components
                .into_iter()
                .partition(|part| part.commander.is_some());
            if !cmd_parts.is_empty() {
                self.place_merged_components(&cmd_parts, owner, ZoneId::Command);
            }
            if !other_parts.is_empty() {
                self.place_merged(&other_parts, owner, original_to, merged_top_is_token, None);
            }
        }
        self.game_events.push(crate::events::GameEvent {
            kind: crate::events::GameEventKind::ZoneChange {
                object,
                from: ZoneId::Battlefield,
                to: top_to,
            },
            qty,
        });
        self.bump_characteristics_generation();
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

    /// The value of a property of `player`'s commander in any zone, as continuous effects and
    /// its characteristic-defining abilities make it there (rules 903.3e and 604.3). With two
    /// commanders the greater value counts, and without one the value is nothing.
    pub(crate) fn commander_property(
        &self,
        player: &mtg_ir::obj_ref::PlayerRef,
        controller: usize,
        prop: mtg_ir::obj_ref::ObjProperty,
    ) -> Qty {
        let seat = match player {
            mtg_ir::obj_ref::PlayerRef::You => controller,
            _ => return Qty::ZERO,
        };
        let Some(zones) = self.players.get(seat) else {
            return Qty::ZERO;
        };
        let elsewhere = self
            .command
            .groups
            .iter()
            .chain(self.stack.runs.iter())
            .chain(self.exile.groups.iter())
            .chain(zones.hand.groups.iter())
            .chain(zones.graveyard.runs.iter())
            .chain(zones.library.runs.iter());
        self.battlefield
            .groups
            .iter()
            .map(|g| (g, true))
            .chain(elsewhere.map(|g| (g, false)))
            .filter(|(g, _)| g.state.owner.0 == seat && !g.state.commander_ids().is_empty())
            .map(|(g, on_battlefield)| {
                self.commander_group_property(g, on_battlefield, prop.clone())
            })
            .max()
            .map_or(Qty::ZERO, Qty::from)
    }

    /// One property of one commander where it is now.
    fn commander_group_property(
        &self,
        group: &crate::object::Group,
        on_battlefield: bool,
        prop: mtg_ir::obj_ref::ObjProperty,
    ) -> i64 {
        use mtg_ir::obj_ref::ObjProperty;
        let chars = self.compute_characteristics(group);
        // On the battlefield the layers applied the characteristic-defining ability already.
        let defined = if on_battlefield {
            None
        } else {
            chars.abilities.iter().find_map(|ability| match ability {
                mtg_ir::ability::Ability::Static(sa) => {
                    sa.modifications.iter().find_map(|m| match m {
                        mtg_ir::continuous::ContinuousModification::SetPtCda {
                            power,
                            toughness,
                        } => Some((power.clone(), toughness.clone())),
                        _ => None,
                    })
                }
                _ => None,
            })
        };
        let owner = group.state.owner.0;
        match prop {
            ObjProperty::Power => match defined {
                Some((power, _)) => self.eval_board_value(&power, owner, group.id),
                None => i64::from(chars.power.unwrap_or(0)),
            },
            ObjProperty::Toughness => match defined {
                Some((_, toughness)) => self.eval_board_value(&toughness, owner, group.id),
                None => i64::from(chars.toughness.unwrap_or(0)),
            },
            ObjProperty::ManaValue => i64::from(chars.mana_value),
            other => self.get_object_property(&group.state, other),
        }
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
        if self.take_companion(seat, group_id)? {
            self.decision_log.push(Decision::TakeCompanion { group_id });
        }
        Ok(())
    }

    pub(crate) fn apply_choose_command_zone(&mut self, move_it: bool) -> Result<(), DecisionError> {
        self.answer_command_zone(move_it)?;
        self.decision_log
            .push(Decision::ChooseCommandZone { move_it });
        Ok(())
    }
}
