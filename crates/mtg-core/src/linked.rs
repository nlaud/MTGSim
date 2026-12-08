//! Linked abilities (rule 607): what an object remembers for its other abilities.

use crate::ZoneId;
use crate::ability_text::Asker;
use crate::decision::{Decision, DecisionError, DecisionRequest};
use crate::game::Game;
use crate::object::{GroupId, ObjectState};
use crate::qty::Qty;
use crate::replacement::PendingEvent;
use crate::resolution::ResolutionContext;
use mtg_ir::card_type::CardType;
use mtg_ir::mana::Color;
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

    /// What the source of the ability being resolved chose as it entered the battlefield, if
    /// it is still the same object (rule 607.2d).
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

impl Game {
    /// The values the controller of an entering permanent may choose from (rule 607.2d).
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
                .catalog
                .sample_card_names(filter.as_ref(), 32)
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
            AsEntersChoice::Words { words } => (0..words.len())
                .map(|index| ChosenValue::Word { index })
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
            AsEntersChoice::Opponent => (0..self.players.len())
                .filter(|&seat| seat != controller && !self.players[seat].lost)
                .map(|seat| ChosenValue::Player { seat })
                .collect(),
        }
    }

    /// Whether the object chose this word as it entered (rule 607.2f). The words come from the
    /// "choose <word> or <word>" ability printed on the object.
    pub(crate) fn chose_word(&self, state: &ObjectState, word: &str) -> bool {
        self.chosen_word(state)
            .is_some_and(|w| w.eq_ignore_ascii_case(word))
    }

    /// The word the object chose as it entered, if it chose between words.
    fn chosen_word(&self, state: &ObjectState) -> Option<String> {
        let Some(ChosenValue::Word { index }) = state.chosen else {
            return None;
        };
        self.get_card_def(&state.kind)?
            .active_face(state)
            .abilities
            .iter()
            .find_map(|ability| match ability {
                Ability::Static(sa) => match sa.replacement.as_ref().map(|r| &r.kind) {
                    Some(ReplacementKind::AsEntersChoose {
                        choice: AsEntersChoice::Words { words },
                    }) => words.get(index).cloned(),
                    _ => None,
                },
                _ => None,
            })
    }

    /// What the permanent chose, in the words the table shows on it. A payment and a set of
    /// characteristics are left out: the permanent itself shows them.
    pub(crate) fn chosen_text(&self, state: &ObjectState) -> Option<String> {
        if state.face_down {
            return None;
        }
        match state.chosen.as_ref()? {
            ChosenValue::Color { color } => Some(format!("{color:?}")),
            ChosenValue::CardType { card_type } => Some(format!("{card_type:?}")),
            ChosenValue::CreatureType { creature_type } => Some(creature_type.clone()),
            ChosenValue::CardName { name, .. } => Some(name.clone()),
            ChosenValue::Player { seat } => Some(format!("Seat {}", seat + 1)),
            ChosenValue::Word { .. } => self.chosen_word(state),
            ChosenValue::Amount { amount } => Some(amount.to_string()),
            ChosenValue::Object { id } => self
                .battlefield
                .find(GroupId(*id))
                .map(|g| self.permanent_name(&g.state)),
            ChosenValue::Paid { .. } | ChosenValue::Characteristics { .. } => None,
        }
    }

    /// The name of the card the permanent noted (rule 707.14).
    pub(crate) fn noted_card_name(&self, state: &ObjectState) -> Option<String> {
        if state.face_down {
            return None;
        }
        let def = self.catalog.get(state.noted_card.as_ref()?)?;
        Some(def.name.clone())
    }

    /// The name and rules text of the "as this enters, choose" ability that asks.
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

    /// Answers "pay any amount of life" as a permanent enters (rule 607.2g).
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

    /// Validates a chosen creature subtype against the known creature subtypes (rule 205.3e).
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

    /// Answers the choice of a permanent that enters with an "as this enters, choose" ability.
    pub(crate) fn apply_choose_named(
        &mut self,
        choice: usize,
        name: Option<String>,
    ) -> Result<(), DecisionError> {
        let Some(DecisionRequest::ChooseNamed {
            options,
            words,
            choice_kind,
            ..
        }) = self.pending_request.clone()
        else {
            return Err(DecisionError::InvalidDecision(
                "Not choosing a value".to_string(),
            ));
        };
        let (value, recorded_name) = if let Some(text) = name {
            match choice_kind {
                Some(mtg_ir::NamedChoiceKind::CardName { filter }) => {
                    let matched = self
                        .catalog
                        .validate_card_name(&text, filter.as_ref())
                        .map_err(DecisionError::InvalidDecision)?;
                    (
                        ChosenValue::CardName {
                            name: matched.canonical_name.clone(),
                            interchangeable_key: matched.interchangeable_key,
                        },
                        Some(matched.canonical_name),
                    )
                }
                Some(mtg_ir::NamedChoiceKind::CreatureType) => {
                    let creature_type = self.validate_creature_type(&text)?;
                    (
                        ChosenValue::CreatureType {
                            creature_type: creature_type.clone(),
                        },
                        Some(creature_type),
                    )
                }
                Some(mtg_ir::NamedChoiceKind::Protector) | None => {
                    return Err(DecisionError::InvalidDecision(
                        "This choice must pick one of the listed options".to_string(),
                    ));
                }
            }
        } else {
            let Some(value) = options.get(choice).cloned() else {
                return Err(DecisionError::InvalidDecision(
                    "That is not one of the options".to_string(),
                ));
            };
            (value, None)
        };
        if let Some(battle) = self.pending_protector.take()
            && let ChosenValue::Player { seat } = value
        {
            self.apply_choose_protector(battle, seat, choice);
            return Ok(());
        }
        let chosen_word = match &value {
            ChosenValue::Word { index } => words.get(*index).cloned(),
            _ => None,
        };
        // "Change the text ... one word with another" asks for the old word, then the new one;
        // each answer is written into the effect, which then runs again (rule 612.2).
        if self.pending_enter_copy.is_none()
            && self.turn_up_choices.is_empty()
            && let Some(word) = chosen_word
            && let Some(mut res) = self.pending_resolution.take()
            && res.next > 0
        {
            let mut all: Vec<mtg_ir::Effect> = if res.effects.is_empty() {
                self.catalog
                    .get(&res.card_id)
                    .map(|def| def.face.spell_effects().into_iter().cloned().collect())
                    .unwrap_or_default()
            } else {
                res.effects.clone()
            };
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
            self.decision_log.push(Decision::ChooseNamed {
                choice,
                name: recorded_name,
            });
            self.pending_resolution = Some(res);
            self.continue_resolution();
            self.release_pins();
            if self.pending_request.is_none() {
                // The spell has resolved, so the active player gets priority.
                self.priority_player = Some(self.active_player);
                self.consecutive_passes = 0;
            }
            return Ok(());
        }
        // "Choose a color" in the middle of a spell or ability: the rest of it refers to the
        // chosen color (rule 607.1c).
        if self.pending_enter_copy.is_none()
            && self.turn_up_choices.is_empty()
            && let Some(mut res) = self.pending_resolution.take()
        {
            if let ChosenValue::Color { color } = value {
                let mut all: Vec<mtg_ir::Effect> = if res.effects.is_empty() {
                    self.catalog
                        .get(&res.card_id)
                        .map(|def| def.face.spell_effects().into_iter().cloned().collect())
                        .unwrap_or_default()
                } else {
                    res.effects.clone()
                };
                for effect in all.iter_mut().skip(res.next) {
                    bake_chosen_color(effect, color);
                }
                res.effects = all;
            }
            self.pending_request = None;
            self.decision_log.push(Decision::ChooseNamed {
                choice,
                name: recorded_name,
            });
            self.pending_resolution = Some(res);
            self.continue_resolution();
            self.release_pins();
            return Ok(());
        }
        // "As this is turned face up, choose ..." (rule 208.2b).
        if !self.turn_up_choices.is_empty() {
            self.decision_log.push(Decision::ChooseNamed {
                choice,
                name: recorded_name,
            });
            self.answer_turn_up_choice(value);
            return Ok(());
        }
        let pending = self
            .pending_enter_copy
            .take()
            .ok_or_else(|| DecisionError::InvalidDecision("No choice is pending".to_string()))?;
        let mut ev = pending.event;
        self.record_enter_choice(&mut ev, value);
        self.execute_final_event(ev);
        self.pending_request = None;
        self.after_enter_answer();
        self.decision_log.push(Decision::ChooseNamed {
            choice,
            name: recorded_name,
        });
        // The spell that made the permanent has resolved, so its controller gets priority.
        self.priority_player = Some(self.active_player);
        self.consecutive_passes = 0;
        Ok(())
    }
}

/// Replaces "of the chosen color" in an effect by the color that was chosen (rule 607.1c).
fn bake_chosen_color(effect: &mut mtg_ir::Effect, color: Color) {
    fn walk(value: &mut serde_json::Value, replacement: &serde_json::Value) {
        match value {
            serde_json::Value::String(name) if name == "chosenColor" => {
                *value = replacement.clone();
            }
            serde_json::Value::Object(map) => {
                for v in map.values_mut() {
                    walk(v, replacement);
                }
            }
            serde_json::Value::Array(items) => {
                for v in items {
                    walk(v, replacement);
                }
            }
            _ => {}
        }
    }
    let Ok(replacement) = serde_json::to_value(mtg_ir::Filter::Color(color)) else {
        return;
    };
    let Ok(mut json) = serde_json::to_value(&*effect) else {
        return;
    };
    walk(&mut json, &replacement);
    if let Ok(baked) = serde_json::from_value(json) {
        *effect = baked;
    }
}

impl Game {
    /// Whether the player may pay this much life: they need to have it, and no effect may forbid
    /// them to pay or lose life (rules 119.4, 119.8).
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
                let Some(top) = self.players[seat].library.runs.first().map(|g| g.id) else {
                    break;
                };
                self.apply_and_execute_event(crate::replacement::PendingEvent::ZoneChange {
                    object: top,
                    from: ZoneId::Library(seat),
                    to: ZoneId::Exile,
                    qty: Qty::ONE,
                });
            }
            return;
        }
        self.players[seat].life -= amount;
        self.game_events.push(crate::events::GameEvent {
            kind: crate::events::GameEventKind::LifeChange {
                player: seat,
                delta: -amount.to_i64().unwrap_or(i64::MAX),
            },
            qty: Qty::ONE,
        });
    }
}
