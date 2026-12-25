use super::enter_asks::Asked;
use crate::decision::{Decision, DecisionError, DecisionRequest};
use crate::events::{GameEvent, GameEventKind};
use crate::game::{DecisionOutcome, Game};
use crate::object::{Devoured, GroupId};
use crate::qty::Qty;
use crate::replacement::EnterAsk;
use crate::zone::ZoneId;
use mtg_ir::ability::StaticAbility;
use mtg_ir::card_type::CardType;
use mtg_ir::continuous::ALL_CREATURE_TYPES;
use mtg_ir::filter::Filter;
use mtg_ir::keyword::KeywordQuality;
use mtg_ir::obj_ref::{CounterKind, Value};
use mtg_ir::replacement::ReplacementKind;

pub(super) fn enters_with(quality: Option<&KeywordQuality>, count: Value) -> StaticAbility {
    let filter = match quality {
        Some(KeywordQuality::Filter(filter)) => filter.clone(),
        _ => Filter::HasType(CardType::Creature),
    };
    super::as_enters(ReplacementKind::Devour { filter, count }, None)
}

pub(crate) fn can_count(filter: &Filter) -> bool {
    match filter {
        Filter::HasType(_) | Filter::HasSubtype(_) => true,
        Filter::And(parts) | Filter::Or(parts) => parts.iter().all(can_count),
        Filter::Not(inner) => can_count(inner),
        _ => false,
    }
}

fn fits(devoured: &Devoured, filter: &Filter) -> bool {
    match filter {
        Filter::HasType(card_type) => devoured.card_types.contains(card_type),
        Filter::HasSubtype(subtype) => devoured
            .subtypes
            .iter()
            .any(|own| own == ALL_CREATURE_TYPES || own.eq_ignore_ascii_case(subtype)),
        Filter::And(parts) => parts.iter().all(|part| fits(devoured, part)),
        Filter::Or(parts) => parts.iter().any(|part| fits(devoured, part)),
        Filter::Not(inner) => !fits(devoured, inner),
        _ => false,
    }
}

pub(crate) fn count(devoured: &[Devoured], filter: &Filter) -> Qty {
    devoured
        .iter()
        .filter(|pile| fits(pile, filter))
        .fold(Qty::ZERO, |sum, pile| &sum + &pile.qty)
}

impl Game {
    pub(crate) fn devoured_by(&self, source: Option<GroupId>, filter: &Filter) -> Qty {
        let Some(id) = source else {
            return Qty::ZERO;
        };
        self.battlefield
            .find(id)
            .map(|g| &g.state)
            .or_else(|| self.lki.get(id).map(|snapshot| &snapshot.state))
            .map_or(Qty::ZERO, |state| count(&state.devoured, filter))
    }

    pub(super) fn ask_devour(&mut self, object: GroupId, seat: usize, filter: &Filter) -> Asked {
        let mut options = self.sacrifice_options(seat, object, filter);
        options.retain(|(id, _)| !self.entering_together.contains(id));
        if options.is_empty() {
            return Asked::Nothing;
        }
        let asker = self.entering_asker(object);
        let most = options.iter().fold(Qty::ZERO, |sum, (_, qty)| &sum + qty);
        self.pending_request = Some(DecisionRequest::ChooseSacrifice {
            seat,
            filter: filter.clone(),
            count: most,
            up_to: true,
            materials_at_least: None,
            options: options.clone(),
            cancellable: false,
            source_name: asker.source_name,
            text: asker.text,
        });
        Asked::Candidates(options.into_iter().map(|(id, _)| id).collect())
    }

    pub(crate) fn finish_devour(
        &mut self,
        choices: Vec<(GroupId, Qty)>,
    ) -> Result<DecisionOutcome, DecisionError> {
        let (mut event, ask) = self.take_enter_ask()?;
        let EnterAsk::Devour { count: each, .. } = ask else {
            return Err(DecisionError::InvalidDecision(
                "No permanent devours as it enters".to_string(),
            ));
        };
        let eaten = self.sacrifice_before_it_enters(&choices);
        let total = eaten
            .iter()
            .fold(Qty::ZERO, |sum, devoured| &sum + &devoured.qty);
        self.decision_log
            .push(Decision::ChooseSacrifice { choices });
        if let crate::replacement::PendingEvent::EntersBattlefield { object, .. } = &event
            && total.is_positive()
        {
            if let Some(entering) = self.battlefield.find_mut(*object) {
                entering.state.devoured.extend(eaten);
            }
            let count = Value::Product(Box::new(each), Box::new(Value::Fixed(total)));
            self.add_enter_counters(&mut event, CounterKind::P1P1, count);
        }
        self.resume_enter(event);
        Ok(DecisionOutcome::Handled)
    }

    fn sacrifice_before_it_enters(&mut self, choices: &[(GroupId, Qty)]) -> Vec<Devoured> {
        let eaten = choices
            .iter()
            .filter_map(|(id, qty)| {
                let chars = self.compute_characteristics(self.battlefield.find(*id)?);
                Some(Devoured {
                    card_types: chars.card_types.clone(),
                    subtypes: chars.subtypes.clone(),
                    qty: qty.clone(),
                })
            })
            .collect();
        let earlier = self.game_events.len();
        for (id, qty) in choices {
            self.sacrifice_permanent(*id, qty);
        }
        let sacrificed = self.game_events.split_off(earlier);
        let entered = self
            .game_events
            .iter()
            .position(|event| self.is_entry_of_the_batch(event))
            .unwrap_or(earlier);
        self.game_events.splice(entered..entered, sacrificed);
        eaten
    }

    fn is_entry_of_the_batch(&self, event: &GameEvent) -> bool {
        match &event.kind {
            GameEventKind::TokenCreated { object, .. }
            | GameEventKind::ZoneChange {
                object,
                to: ZoneId::Battlefield,
                ..
            } => self.entering_together.contains(object),
            _ => false,
        }
    }
}
