use crate::decision::{Decision, PriorityAction};
use crate::decision::{DecisionError, DecisionRequest};
use crate::game::{Game, LogEvent};
use crate::mana_by_hand::Payment;
use crate::object::{CommanderId, GroupId, ObjectKind, ObjectState, PlayerId};
use crate::qty::Qty;
use crate::replacement::PendingEvent;
use crate::zone::ZoneId;
use mtg_ir::mana::ManaCost;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PendingCommandZone {
    pub seat: usize,
    pub object: GroupId,
    pub event: Option<PendingEvent>,
    pub interrupted_draw: Option<crate::draw::InterruptedDraw>,
}

struct CommanderLeaving {
    owner: usize,
    commander: CommanderId,
}

pub(crate) struct CommanderInLibrary {
    pub cards_above: usize,
    pub group: GroupId,
    pub card_id: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct CommanderView {
    pub commander: CommanderId,
    pub owner: usize,
    pub card_id: String,
    pub cast_count: u32,
    pub tax: Qty,
    pub damage_taken: Vec<Qty>,
}

impl Game {
    pub fn commander_slots(&self) -> Vec<(usize, String)> {
        self.commanders
            .iter()
            .enumerate()
            .flat_map(|(seat, ids)| ids.iter().map(move |id| (seat, id.clone())))
            .collect()
    }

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
            state.commander = Some(CommanderId(index));

            let def_opt = self.catalog.peek(&card_id);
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
            self.command
                .insert(state, Qty::ONE, crate::PilePin::Unpinned, gid);
        }
    }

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

    pub(crate) fn place_companions(&mut self) {
        for seat in 0..self.players.len() {
            let Some(card_id) = self.companions.get(seat).cloned().flatten() else {
                continue;
            };
            let gid = self.gen_group_id();
            self.outside_game.insert(
                ObjectState::new_card(card_id, PlayerId(seat)),
                Qty::ONE,
                crate::PilePin::Unpinned,
                gid,
            );
        }
    }

    pub(crate) fn companion_cost() -> ManaCost {
        ManaCost {
            generic: 3,
            ..ManaCost::default()
        }
    }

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
            .chain(self.phased_out.iter().map(|p| &p.group))
            .chain(self.command.groups.iter())
            .chain(self.exile.groups.iter())
            .chain(self.stack.iter_top_to_bottom())
            .chain(self.players.iter().flat_map(|p| {
                p.hand
                    .groups
                    .iter()
                    .chain(p.graveyard.iter_top_to_bottom())
                    .chain(p.library.iter_top_to_bottom())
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
            .peek(card_id)
            .map(|d| d.color_identity())
            .unwrap_or_default();
        card_cols.iter().all(|c| cmd_cols.contains(c))
    }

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
            && self.stack.is_empty()
            && self.can_afford(seat, &Self::companion_cost())
    }

    pub(crate) fn take_companion(
        &mut self,
        seat: usize,
        group_id: GroupId,
    ) -> Result<Payment, DecisionError> {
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
        if self.pay_for_action(seat, &Self::companion_cost(), action)? == Payment::ByHand {
            return Ok(Payment::ByHand);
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
            .insert(group.state, group.qty, crate::PilePin::Unpinned, new_gid);
        self.log_events.push(LogEvent::Note(format!(
            "Seat {} pays {{3}} and puts their companion {name} into their hand",
            seat + 1
        )));
        Ok(Payment::Paid)
    }

    pub fn commander_tax(&self, commander: CommanderId) -> u32 {
        let Some(rules) = &self.config.commander else {
            return 0;
        };
        let casts = self.commander_casts.get(commander.0).copied().unwrap_or(0);
        let per_cast = rules.tax_per_cast.to_i64().unwrap_or(0).max(0) as u32;
        per_cast.saturating_mul(casts)
    }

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

    pub(crate) fn record_commander_cast(
        &mut self,
        seat: usize,
        commander: CommanderId,
        card_id: &str,
    ) {
        let tax = self.commander_tax(commander);
        if let Some(casts) = self.commander_casts.get_mut(commander.0) {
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
                .get_mut(commander.0)
                .and_then(|row| row.get_mut(player))
            {
                *slot += amount;
            }
        }
    }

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

    pub(crate) fn ask_command_zone_for_moved_commander(&mut self) -> bool {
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
                .iter_top_to_bottom()
                .filter(|g| g.state.owner.0 == seat)
                .map(|g| (g, ZoneId::Graveyard(seat)));
            let in_exile = self
                .exile
                .groups
                .iter()
                .filter(|g| g.state.owner.0 == seat && !g.state.on_an_adventure)
                .map(|g| (g, ZoneId::Exile));
            let found = in_graveyard.chain(in_exile).find_map(|(g, zone)| {
                let commander = g.state.commander?;
                (!self.commander_declined.contains(&g.id)).then_some((g.id, zone, commander))
            });
            if let Some((object, zone, commander)) = found {
                self.pending_command_zone = Some(PendingCommandZone {
                    seat,
                    object,
                    event: None,
                    interrupted_draw: None,
                });
                self.pending_request = Some(DecisionRequest::ChooseCommandZone {
                    seat,
                    object,
                    commander,
                    zone,
                });
                return true;
            }
        }
        false
    }

    fn commander_going_to_hand_or_library(
        &self,
        object: GroupId,
        from: ZoneId,
        to: ZoneId,
    ) -> Option<CommanderLeaving> {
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
        let is_card = !state.merged.is_empty() || !matches!(state.kind, ObjectKind::Token(_));
        (state.owner.0 == owner && is_card).then_some(CommanderLeaving { owner, commander })
    }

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
        let Some(CommanderLeaving { owner: seat, .. }) =
            self.commander_going_to_hand_or_library(object, from, to)
        else {
            return Some(event);
        };
        if self.players[seat].lost {
            return Some(event);
        }
        let question = PendingCommandZone {
            seat,
            object,
            event: Some(event),
            interrupted_draw: None,
        };
        if self.pending_command_zone.is_some() {
            self.queued_command_zone.push(question);
        } else {
            self.ask_command_zone(question);
        }
        None
    }

    fn ask_command_zone(&mut self, question: PendingCommandZone) {
        let Some(PendingEvent::ZoneChange {
            object, from, to, ..
        }) = question.event
        else {
            return;
        };
        let Some(CommanderLeaving {
            owner: seat,
            commander,
        }) = self.commander_going_to_hand_or_library(object, from, to)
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

    pub(crate) fn last_command_zone_question_mut(&mut self) -> Option<&mut PendingCommandZone> {
        match self.queued_command_zone.last_mut() {
            Some(question) => Some(question),
            None => self.pending_command_zone.as_mut(),
        }
    }

    pub(crate) fn resume_after_command_zone(&mut self) {
        while self.pending_command_zone.is_none() && !self.queued_command_zone.is_empty() {
            let question = self.queued_command_zone.remove(0);
            self.ask_command_zone(question);
        }
        if self.pending_command_zone.is_none() {
            self.resume_after_replacement();
        }
    }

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
            .get(commander.0)
            .map(|(_, id)| self.card_name(id))
            .unwrap_or_default();
        match pending.event {
            Some(PendingEvent::ZoneChange {
                object,
                from,
                to,
                qty,
                ..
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
                    self.execute_event_after_command_zone_choice(PendingEvent::ZoneChange {
                        under: None,
                        object,
                        from,
                        to,
                        qty,
                    });
                }
            }
            Some(other) => self.execute_event_after_command_zone_choice(other),
            None => {
                if move_it {
                    self.log_commander_to_command_zone(pending.seat, &name);
                    self.apply_and_execute_event(PendingEvent::ZoneChange {
                        under: None,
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
        if let Some(draw) = pending.interrupted_draw {
            self.finish_interrupted_draw(pending.seat, draw);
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

    fn redirect_composite_commander_to_command_zone(
        &mut self,
        object: GroupId,
        original_to: ZoneId,
        qty: Qty,
    ) {
        self.note_left_battlefield(object);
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
                    Some(
                        self.command
                            .insert(group.state, group.qty, crate::PilePin::Unpinned, gid),
                    )
                }
                ZoneId::Hand(s) => {
                    let gid = self.gen_group_id();
                    Some(self.players[s].hand.insert(
                        group.state,
                        group.qty,
                        crate::PilePin::Unpinned,
                        gid,
                    ))
                }
                ZoneId::Library(s) => {
                    self.players[s].library.push_top(group);
                    self.players[s].library.top().map(|r| r.id)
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

    pub(crate) fn commander_in_top_of_library(
        &self,
        seat: usize,
        count: usize,
    ) -> Option<CommanderInLibrary> {
        self.config.commander.as_ref()?;
        let mut above = 0usize;
        for run in self.players[seat].library.iter_top_to_bottom() {
            if above >= count {
                break;
            }
            if run.state.commander.is_some()
                && run.state.owner.0 == seat
                && let ObjectKind::Card(card_id) = &run.state.kind
            {
                return Some(CommanderInLibrary {
                    cards_above: above,
                    group: run.id,
                    card_id: card_id.clone(),
                });
            }
            above = above.saturating_add(run.qty.to_usize().unwrap_or(usize::MAX));
        }
        None
    }

    fn zone_of_object(&self, object: GroupId) -> ZoneId {
        for p in &self.players {
            if p.graveyard.find(object).is_some() {
                return ZoneId::Graveyard(p.seat);
            }
        }
        ZoneId::Exile
    }

    pub fn commander_damage_limit(&self) -> Option<Qty> {
        self.config
            .commander
            .as_ref()
            .and_then(|rules| rules.damage_to_lose.clone())
    }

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
            .chain(self.stack.iter_top_to_bottom())
            .chain(self.exile.groups.iter())
            .chain(zones.hand.groups.iter())
            .chain(zones.graveyard.iter_top_to_bottom())
            .chain(zones.library.iter_top_to_bottom());
        let on_battlefield = self
            .battlefield
            .groups
            .iter()
            .filter(|g| g.state.owner.0 == seat && !g.state.commander_ids().is_empty())
            .map(|g| self.commander_property_of(g, prop.clone()));
        let off_battlefield = elsewhere
            .filter(|g| g.state.owner.0 == seat && !g.state.commander_ids().is_empty())
            .map(|g| self.commander_property_off_battlefield(g, prop.clone()));
        on_battlefield
            .chain(off_battlefield)
            .max()
            .map_or(Qty::ZERO, Qty::from)
    }

    pub(crate) fn stat_off_battlefield(
        &self,
        group: &crate::object::Group,
        prop: mtg_ir::obj_ref::ObjProperty,
    ) -> Option<i32> {
        i32::try_from(self.commander_property_off_battlefield(group, prop)).ok()
    }

    fn commander_property_off_battlefield(
        &self,
        group: &crate::object::Group,
        prop: mtg_ir::obj_ref::ObjProperty,
    ) -> i64 {
        use mtg_ir::obj_ref::ObjProperty;
        let defined_pt = self
            .compute_characteristics(group)
            .iter_abilities()
            .find_map(|ability| match ability {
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
            });
        let owner = group.state.owner.0;
        match (prop, defined_pt) {
            (ObjProperty::Power, Some((power, _))) => {
                self.eval_board_value(&power, owner, group.id)
            }
            (ObjProperty::Toughness, Some((_, toughness))) => {
                self.eval_board_value(&toughness, owner, group.id)
            }
            (prop, _) => self.commander_property_of(group, prop),
        }
    }

    fn commander_property_of(
        &self,
        group: &crate::object::Group,
        prop: mtg_ir::obj_ref::ObjProperty,
    ) -> i64 {
        use mtg_ir::obj_ref::ObjProperty;
        let chars = self.compute_characteristics(group);
        match prop {
            ObjProperty::Power => i64::from(chars.power.unwrap_or(0)),
            ObjProperty::Toughness => i64::from(chars.toughness.unwrap_or(0)),
            ObjProperty::ManaValue => i64::from(chars.mana_value),
            other => self.get_object_property(&group.state, other),
        }
    }

    pub fn commander_views(&self) -> Vec<CommanderView> {
        self.commander_slots()
            .into_iter()
            .enumerate()
            .map(|(index, (owner, card_id))| {
                let commander = CommanderId(index);
                CommanderView {
                    commander,
                    owner,
                    card_id,
                    cast_count: self.commander_casts.get(index).copied().unwrap_or(0),
                    tax: Qty::from(i64::from(self.commander_tax(commander))),
                    damage_taken: self
                        .commander_damage
                        .get(index)
                        .cloned()
                        .unwrap_or_default(),
                }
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
        if self.take_companion(seat, group_id)? == Payment::Paid {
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
