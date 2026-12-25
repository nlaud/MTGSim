use crate::ZoneId;
use crate::ability_text::Asker;
use crate::decision::{Decision, DecisionError, DecisionRequest};
use crate::game::Game;
use crate::object::{Group, GroupId, ObjectKind, ObjectState};
use crate::qty::Qty;
use crate::replacement::PendingEvent;
use crate::resolution::ResolutionContext;
use mtg_ir::card_type::CardType;
use mtg_ir::mana::{Color, ManaColor};
use mtg_ir::replacement::{AsEntersChoice, ReplacementKind};
use mtg_ir::{Ability, ChosenValue};

impl Game {
    /// What a permanent's abilities read as its choice: its own, or else that of a permanent
    /// attached to it that grants it an ability, which counts as printed on the granter
    /// (rule 607.1a).
    pub(crate) fn ability_chosen(
        &self,
        group_id: crate::object::GroupId,
        state: &ObjectState,
    ) -> Option<ChosenValue> {
        state.chosen.clone().or_else(|| {
            self.battlefield
                .groups
                .iter()
                .find(|g| g.state.attached_to == Some(group_id) && g.state.chosen.is_some())
                .and_then(|g| g.state.chosen.clone())
        })
    }

    pub(crate) fn source_chosen(&self, context: &ResolutionContext) -> Option<ChosenValue> {
        if let Some(group) = self
            .battlefield
            .find(context.source_permanent())
            .or_else(|| self.battlefield.find(context.source))
        {
            return group.state.chosen.clone();
        }
        context
            .source_snapshot
            .as_ref()
            .and_then(|snap| snap.state.chosen.clone())
    }
}

const MOST_SUGGESTED_NAMES: usize = 32;

impl Game {
    /// The names of the cards that every player sees come first. A name out of a hidden zone must
    /// not be in the list only because the card is in the game.
    fn suggested_card_names(
        &self,
        filter: Option<&mtg_ir::Filter>,
    ) -> Vec<crate::catalog::CardNameMatch> {
        let graveyards = self
            .players
            .iter()
            .flat_map(|player| player.graveyard.iter_top_to_bottom());
        let seen = self
            .battlefield
            .groups
            .iter()
            .chain(self.stack.iter_top_to_bottom())
            .chain(graveyards)
            .chain(&self.exile.groups)
            .chain(&self.command.groups)
            .filter(|group| !group.state.face_down);
        let mut names: Vec<crate::catalog::CardNameMatch> = Vec::new();
        for group in seen {
            let ObjectKind::Card(card_id) = &group.state.kind else {
                continue;
            };
            let Some(def) = self.catalog.peek(card_id) else {
                continue;
            };
            names.extend(crate::catalog::choosable_names_of_def(def, filter));
        }
        names.extend(self.catalog.sample_card_names(filter, MOST_SUGGESTED_NAMES));
        let mut known = std::collections::HashSet::new();
        names.retain(|name| known.insert(name.canonical_name.to_lowercase()));
        names.truncate(MOST_SUGGESTED_NAMES);
        names
    }

    pub(crate) fn as_enters_choice_options(
        &self,
        choice: &AsEntersChoice,
        controller: usize,
    ) -> Vec<ChosenValue> {
        match choice {
            AsEntersChoice::Color => [
                Color::White,
                Color::Blue,
                Color::Black,
                Color::Red,
                Color::Green,
            ]
            .into_iter()
            .map(|color| ChosenValue::Color { color })
            .collect(),
            AsEntersChoice::CardType => [
                CardType::Artifact,
                CardType::Battle,
                CardType::Creature,
                CardType::Enchantment,
                CardType::Instant,
                CardType::Land,
                CardType::Planeswalker,
                CardType::Sorcery,
            ]
            .into_iter()
            .map(|card_type| ChosenValue::CardType { card_type })
            .collect(),
            AsEntersChoice::CreatureType => self
                .catalog
                .catalog_creature_subtypes()
                .into_iter()
                .map(|creature_type| ChosenValue::CreatureType { creature_type })
                .collect(),
            AsEntersChoice::CardName { filter } => self
                .suggested_card_names(filter.as_ref())
                .into_iter()
                .map(|m| ChosenValue::CardName {
                    name: m.canonical_name,
                    interchangeable_key: m.interchangeable_key,
                })
                .collect(),
            AsEntersChoice::CharacteristicOptions { options, .. } => options
                .iter()
                .enumerate()
                .map(|(index, option)| ChosenValue::Characteristics {
                    index,
                    option: option.clone(),
                })
                .collect(),
            AsEntersChoice::Words { words } => words
                .iter()
                .enumerate()
                .map(|(index, word)| ChosenValue::Word {
                    index,
                    word: word.clone(),
                })
                .collect(),
            AsEntersChoice::PayAnyLife
            | AsEntersChoice::ExileFromGraveyard { .. }
            | AsEntersChoice::Permanent { .. } => Vec::new(),
            AsEntersChoice::MayPayLife { amount, .. } => {
                let can_pay = self.players[controller].life >= Qty::from(i64::from(*amount))
                    && !self.event_is_prohibited(
                        mtg_ir::replacement::ProhibitedEvent::PayLife,
                        controller,
                    );
                let mut options = Vec::new();
                if can_pay {
                    options.push(ChosenValue::Paid { paid: true });
                }
                options.push(ChosenValue::Paid { paid: false });
                options
            }
            AsEntersChoice::Player | AsEntersChoice::Opponent => (0..self.players.len())
                .filter(|&seat| {
                    (seat != controller || *choice == AsEntersChoice::Player)
                        && !self.players[seat].lost
                })
                .map(|seat| ChosenValue::Player { seat })
                .collect(),
        }
    }

    pub(crate) fn chosen_text(&self, state: &ObjectState) -> Option<String> {
        if state.face_down {
            return None;
        }
        match state.chosen.as_ref()? {
            ChosenValue::Color { .. } => None,
            ChosenValue::CardType { card_type } => Some(format!("{card_type:?}")),
            ChosenValue::CreatureType { creature_type } => Some(creature_type.clone()),
            ChosenValue::CardName { name, .. } => Some(name.clone()),
            ChosenValue::Player { seat } => Some(format!("Seat {}", seat + 1)),
            ChosenValue::Word { word, .. } => Some(word.clone()),
            ChosenValue::Amount { amount } => Some(amount.to_string()),
            ChosenValue::Object { id } => self
                .battlefield
                .find(GroupId(*id))
                .map(|g| self.permanent_name(&g.state)),
            ChosenValue::Sector { sector } => Some(sector.name().to_string()),
            ChosenValue::Paid { .. } | ChosenValue::Characteristics { .. } => None,
        }
    }

    /// The colors the table shows on a permanent: the color it chose as it entered, or the colors
    /// circled for it in the decklist.
    pub(crate) fn chosen_colors(&self, group: &Group) -> Vec<ManaColor> {
        if group.state.face_down {
            return Vec::new();
        }
        match group.state.chosen {
            Some(ChosenValue::Color { color }) => color.to_mana_color().into_iter().collect(),
            _ => self.shown_circled_colors(group),
        }
    }

    pub(crate) fn noted_card_name(&self, state: &ObjectState) -> Option<String> {
        if state.face_down {
            return None;
        }
        let def = self.catalog.peek(state.noted_card.as_ref()?)?;
        Some(def.name.clone())
    }

    pub(crate) fn enters_choose_asker(&self, state: &ObjectState) -> Asker {
        let text = self
            .get_card_def(&state.kind)
            .and_then(|def| {
                let face = def.active_face(state);
                face.abilities
                    .iter()
                    .zip(&face.ability_texts)
                    .find(|(ability, _)| {
                        matches!(ability, Ability::Static(sa) if sa.replacement.as_ref().is_some_and(
                            |r| matches!(r.kind, ReplacementKind::AsEntersChoose { .. })
                        ))
                    })
                    .map(|(_, text)| text.clone())
            })
            .unwrap_or_default();
        Asker {
            source_name: self.permanent_name(state),
            text,
        }
    }

    /// Remembers what the entering permanent chose. A paid cost is paid now, and an unpaid cost
    /// may make the permanent enter tapped (rule 607.2g).
    pub(crate) fn record_enter_choice(&mut self, ev: &mut PendingEvent, value: ChosenValue) {
        let PendingEvent::EntersBattlefield {
            chosen,
            tapped,
            controller,
            as_enters_choice,
            ..
        } = ev
        else {
            return;
        };
        *chosen = Some(value.clone());
        if let (Some(AsEntersChoice::PayAnyLife), ChosenValue::Amount { amount }) =
            (as_enters_choice.as_ref(), &value)
        {
            let seat = *controller;
            self.pay_life(seat, &Qty::from(i64::from(*amount)));
        }
        if let (
            Some(AsEntersChoice::MayPayLife {
                amount,
                tapped_if_unpaid,
            }),
            ChosenValue::Paid { paid },
        ) = (as_enters_choice.as_ref(), &value)
        {
            if *paid {
                let (seat, amount) = (*controller, *amount);
                self.pay_life(seat, &Qty::from(i64::from(amount)));
            } else if *tapped_if_unpaid {
                *tapped = true;
            }
        }
    }

    pub(crate) fn apply_enter_pay_amount(&mut self, amount: Qty) -> Result<(), DecisionError> {
        let Some(DecisionRequest::ChooseX { min, max, .. }) = &self.pending_request else {
            return Err(DecisionError::InvalidDecision(
                "Not choosing an amount".to_string(),
            ));
        };
        if &amount < min || max.as_ref().is_some_and(|m| &amount > m) {
            return Err(DecisionError::InvalidDecision(
                "That amount is out of bounds".to_string(),
            ));
        }
        let paid = u32::try_from(amount.to_i64().unwrap_or(0)).unwrap_or(0);
        let pending = self
            .pending_enter_copy
            .take()
            .ok_or_else(|| DecisionError::InvalidDecision("No choice is pending".to_string()))?;
        let mut ev = pending.event;
        self.record_enter_choice(&mut ev, ChosenValue::Amount { amount: paid });
        self.execute_final_event(ev);
        self.pending_request = None;
        self.after_enter_answer();
        self.decision_log
            .push(Decision::ChooseX { x_value: amount });
        self.priority_player = Some(self.active_player);
        Ok(())
    }

    pub(crate) fn validate_creature_type(&self, raw: &str) -> Result<String, DecisionError> {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return Err(DecisionError::InvalidDecision(
                "Choose a creature type".to_string(),
            ));
        }
        if !mtg_ir::card_type::subtype_fits(trimmed, &[CardType::Creature]) {
            return Err(DecisionError::InvalidDecision(format!(
                "'{trimmed}' is not a creature type"
            )));
        }
        let known = self.catalog.catalog_creature_subtypes();
        if let Some(found) = known.into_iter().find(|s| s.eq_ignore_ascii_case(trimmed)) {
            return Ok(found);
        }
        Err(DecisionError::InvalidDecision(format!(
            "'{trimmed}' is not a creature type"
        )))
    }

    pub(crate) fn apply_choose_named(
        &mut self,
        choice: usize,
        name: Option<String>,
    ) -> Result<(), DecisionError> {
        let Some(DecisionRequest::ChooseNamed {
            options,
            words: _,
            choice_kind,
            ..
        }) = self.pending_request.clone()
        else {
            return Err(DecisionError::InvalidDecision(
                "Not choosing a value".to_string(),
            ));
        };
        let (value, recorded_name) = match name {
            Some(text) => self.named_value(&text, choice_kind)?,
            None => {
                let value = options.get(choice).cloned().ok_or_else(|| {
                    DecisionError::InvalidDecision("That is not one of the options".to_string())
                })?;
                let name = crate::decision::name_to_record(&value, choice_kind.as_ref());
                (value, name)
            }
        };
        if let Some(battle) = self.pending_protector.take()
            && let ChosenValue::Player { seat } = value
        {
            self.apply_choose_protector(battle, seat, choice);
            return Ok(());
        }
        let answer = Decision::ChooseNamed {
            choice,
            name: recorded_name,
        };
        if self.pending_enter_copy.is_none()
            && self.turn_up_choices.is_empty()
            && let Some(res) = self.pending_resolution.take()
        {
            let chosen_word = match &value {
                ChosenValue::Word { word, .. } => Some(word.clone()),
                _ => None,
            };
            match chosen_word {
                Some(word) if res.next > 0 => self.answer_changed_word(res, word, answer),
                _ => self.answer_resolution_choice(res, value, answer),
            }
            return Ok(());
        }
        if !self.turn_up_choices.is_empty() {
            self.decision_log.push(answer);
            self.answer_turn_up_choice(value);
            return Ok(());
        }
        self.answer_enter_choice(value, answer)
    }

    fn named_value(
        &self,
        text: &str,
        choice_kind: Option<mtg_ir::NamedChoiceKind>,
    ) -> Result<(ChosenValue, Option<String>), DecisionError> {
        match choice_kind {
            Some(mtg_ir::NamedChoiceKind::CardName { filter }) => {
                let matched = self
                    .catalog
                    .validate_card_name(text, filter.as_ref())
                    .map_err(DecisionError::InvalidDecision)?;
                Ok((
                    ChosenValue::CardName {
                        name: matched.canonical_name.clone(),
                        interchangeable_key: matched.interchangeable_key,
                    },
                    Some(matched.canonical_name),
                ))
            }
            Some(mtg_ir::NamedChoiceKind::CreatureType) => {
                let creature_type = self.validate_creature_type(text)?;
                Ok((
                    ChosenValue::CreatureType {
                        creature_type: creature_type.clone(),
                    },
                    Some(creature_type),
                ))
            }
            Some(mtg_ir::NamedChoiceKind::Protector) | None => Err(DecisionError::InvalidDecision(
                "This choice must pick one of the listed options".to_string(),
            )),
        }
    }

    fn resolution_effects(&self, res: &crate::game::PendingResolution) -> Vec<mtg_ir::Effect> {
        if res.effects.is_empty() {
            self.catalog
                .peek(&res.card_id)
                .map(|def| def.face.spell_effects().into_iter().cloned().collect())
                .unwrap_or_default()
        } else {
            res.effects.clone()
        }
    }

    fn answer_changed_word(
        &mut self,
        mut res: crate::game::PendingResolution,
        word: String,
        answer: Decision,
    ) {
        let mut all = self.resolution_effects(&res);
        if let Some(mtg_ir::Effect::ChangeText { from, to, .. }) = all.get_mut(res.next - 1) {
            if from.is_none() {
                *from = Some(word);
            } else {
                *to = Some(word);
            }
            res.next -= 1;
        }
        res.effects = all;
        self.pending_request = None;
        self.decision_log.push(answer);
        self.pending_resolution = Some(res);
        self.continue_resolution();
        self.release_pins();
        if self.pending_request.is_none() {
            self.priority_player = Some(self.active_player);
            self.consecutive_passes = 0;
        }
    }

    fn answer_resolution_choice(
        &mut self,
        mut res: crate::game::PendingResolution,
        value: ChosenValue,
        answer: Decision,
    ) {
        if matches!(
            value,
            ChosenValue::Color { .. } | ChosenValue::Sector { .. }
        ) {
            let mut all = self.resolution_effects(&res);
            for effect in all.iter_mut().skip(res.next) {
                bake_chosen_value(effect, &value);
            }
            res.effects = all;
        }
        self.pending_request = None;
        self.decision_log.push(answer);
        self.pending_resolution = Some(res);
        self.continue_resolution();
        self.release_pins();
    }

    fn answer_enter_choice(
        &mut self,
        value: ChosenValue,
        answer: Decision,
    ) -> Result<(), DecisionError> {
        let pending = self
            .pending_enter_copy
            .take()
            .ok_or_else(|| DecisionError::InvalidDecision("No choice is pending".to_string()))?;
        let mut ev = pending.event;
        self.record_enter_choice(&mut ev, value);
        self.execute_final_event(ev);
        self.pending_request = None;
        self.after_enter_answer();
        self.decision_log.push(answer);
        self.priority_player = Some(self.active_player);
        self.consecutive_passes = 0;
        Ok(())
    }
}

fn bake_chosen_value(effect: &mut mtg_ir::Effect, value: &ChosenValue) {
    struct BakeChosenValue<'a>(&'a ChosenValue);

    impl mtg_ir::visit::VisitMut for BakeChosenValue<'_> {
        fn visit_filter(&mut self, filter: &mut mtg_ir::Filter) {
            match (&*filter, self.0) {
                (mtg_ir::Filter::ChosenColor, ChosenValue::Color { color }) => {
                    *filter = mtg_ir::Filter::Color(*color);
                }
                (mtg_ir::Filter::InChosenSector, ChosenValue::Sector { sector }) => {
                    *filter = mtg_ir::Filter::InSector(*sector);
                }
                _ => mtg_ir::visit::visit_filter_mut(self, filter),
            }
        }
    }

    mtg_ir::visit::VisitMut::visit_effect(&mut BakeChosenValue(value), effect);
}

impl Game {
    pub(crate) fn can_pay_life(&self, seat: usize, amount: &Qty) -> bool {
        *amount <= Qty::ZERO
            || (self.players[seat].life >= *amount
                && !self.player_cant_lose_life(seat)
                && !self.event_is_prohibited(mtg_ir::replacement::ProhibitedEvent::PayLife, seat))
    }

    /// Pays life for a cost or as a permanent enters (rule 119.4). A "would pay life" replacement
    /// effect exiles cards from the top of the library instead. A card that is entering is not in
    /// the library any more, so it is not among them even when it came from there (rule 614.13b).
    pub(crate) fn pay_life(&mut self, seat: usize, amount: &Qty) {
        if *amount <= Qty::ZERO {
            return;
        }
        let replaced = crate::replacement::collect_active_replacement_effects(self, None)
            .iter()
            .any(|r| {
                matches!(
                    &r.effect.kind,
                    mtg_ir::replacement::ReplacementKind::PayLifeExileTop { player }
                        if crate::replacement::player_filter_matches(r.controller, player, seat)
                )
            })
            && self.players[seat].library.total_count() >= *amount;
        if replaced {
            for _ in 0..amount.to_i64().unwrap_or(0) {
                let Some(top) = self.players[seat].library.top().map(|g| g.id) else {
                    break;
                };
                self.apply_and_execute_event(crate::replacement::PendingEvent::ZoneChange {
                    under: None,
                    object: top,
                    from: ZoneId::Library(seat),
                    to: ZoneId::Exile,
                    qty: Qty::ONE,
                });
            }
            return;
        }
        self.players[seat].life -= amount;
        self.record_life_change(seat, -amount);
        self.game_events.push(crate::events::GameEvent {
            kind: crate::events::GameEventKind::LifeChange {
                player: seat,
                delta: -amount.to_i64().unwrap_or(i64::MAX),
            },
            qty: Qty::ONE,
        });
    }
}

#[cfg(test)]
mod tests {
    use crate::{
        CardDef, Decision, FormatConfig, Game, PilePin, PlayerId, SeatDeck, SimpleCatalog,
    };
    use mtg_ir::replacement::AsEntersChoice;
    use mtg_ir::{CardFace, ChosenValue, NamedChoiceKind};

    #[test]
    fn a_card_on_the_battlefield_is_the_first_suggested_name_and_the_answer_records_it() {
        let mut catalog = SimpleCatalog::new();
        for (id, name) in [("a", "Test Hidden Card"), ("b", "Test Seen Card")] {
            catalog.add(CardDef::from_face(
                id,
                CardFace {
                    name: name.to_string(),
                    ..Default::default()
                },
            ));
        }
        let mut game = Game::new(
            FormatConfig::default(),
            SeatDeck::from_mains(vec![vec!["a".to_string(); 40]; 2]),
            1,
            std::sync::Arc::new(catalog),
        )
        .unwrap();
        let id = game.gen_group_id();
        game.battlefield.insert(
            crate::object::ObjectState::new_card("b", PlayerId(1)),
            crate::Qty::ONE,
            PilePin::Unpinned,
            id,
        );

        let options = game.as_enters_choice_options(&AsEntersChoice::CardName { filter: None }, 0);
        assert!(
            matches!(&options[0], ChosenValue::CardName { name, .. } if name == "Test Seen Card")
        );

        let request = crate::DecisionRequest::ChooseNamed {
            seat: 0,
            object: id,
            options,
            words: Vec::new(),
            choice_kind: Some(NamedChoiceKind::CardName { filter: None }),
            source_name: String::new(),
            text: String::new(),
        };
        assert_eq!(
            request.named_choices()[0],
            Decision::ChooseNamed {
                choice: 0,
                name: Some("Test Seen Card".to_string()),
            }
        );
    }
}
