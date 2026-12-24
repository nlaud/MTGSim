use crate::ability_text::Asker;
use crate::decision::{Decision, DecisionError, DecisionRequest};
use crate::game::{DecisionOutcome, Game, PendingCast};
use crate::object::ObjectState;
use crate::optional_costs::PaidCost;
use crate::qty::Qty;
use crate::resolution::ResolutionContext;
use mtg_ir::Gift;
use mtg_ir::card_type::CardType;
use mtg_ir::cost::Cost;
use mtg_ir::effect::{Affected, CombatEntry, Effect, TurnChange};
use mtg_ir::filter::Filter;
use mtg_ir::keyword::{KeywordAbility, KeywordId};
use mtg_ir::keyword_action::KeywordAction;
use mtg_ir::mana::Color;
use mtg_ir::obj_ref::{ObjRef, PlayerRef, Value};
use mtg_ir::trigger::{Condition, EventPattern, TriggeredAbility};
use mtg_ir::zone::ZoneKind;

fn gift_in(cost: &[Cost]) -> Option<Gift> {
    cost.iter().find_map(|cost| match cost {
        Cost::PromiseGift(gift) => Some(*gift),
        _ => None,
    })
}

fn promised(paid: &[PaidCost]) -> Option<Gift> {
    paid.iter()
        .filter(|paid| paid.times > 0)
        .find_map(|paid| gift_in(&paid.cost))
}

pub(crate) fn given_first(spell: &ObjectState) -> Vec<Effect> {
    promised(&spell.optional_costs_paid)
        .map(|gift| vec![Effect::GiveGift(gift), Effect::NextCardText])
        .unwrap_or_default()
}

pub(super) fn trigger(keyword: &KeywordAbility) -> Option<TriggeredAbility> {
    let gift = gift_in(&keyword.cost)?;
    Some(TriggeredAbility {
        intervening_if: Some(Condition::WasCastFor(KeywordId::Gift)),
        ..super::event_trigger(
            EventPattern::ZoneChange {
                filter: Filter::SelfRef,
                from: None,
                to: Some(ZoneKind::Battlefield),
            },
            vec![Effect::GiveGift(gift)],
        )
    })
}

fn token(subtype: &str) -> Effect {
    let artifact = matches!(subtype, "Food" | "Treasure");
    let (size, colors) = match subtype {
        "Fish" => (1, vec![Color::Blue]),
        "Octopus" => (8, vec![Color::Blue]),
        _ => (0, Vec::new()),
    };
    Effect::CreateToken {
        count: Value::Fixed(Qty::ONE),
        power: size,
        toughness: size,
        colors,
        subtypes: vec![subtype.to_string()],
        card_types: if artifact {
            vec![CardType::Artifact]
        } else {
            Vec::new()
        },
        keywords: Vec::new(),
        abilities: Vec::new(),
        player: PlayerRef::Chosen,
        name: None,
        supertypes: Vec::new(),
    }
}

impl Game {
    fn opponents_to_gift(&self, seat: usize) -> Vec<usize> {
        (0..self.players.len())
            .filter(|other| *other != seat && !self.players[*other].lost)
            .collect()
    }

    pub(crate) fn only_opponent_to_gift(&self, seat: usize, paid: &[PaidCost]) -> Option<usize> {
        promised(paid)?;
        match self.opponents_to_gift(seat).as_slice() {
            [only] => Some(*only),
            _ => None,
        }
    }

    pub(crate) fn gift_request(
        &self,
        pending: &PendingCast,
        asker: Asker,
        cancellable: bool,
    ) -> Option<DecisionRequest> {
        if pending.gift_to.is_some() {
            return None;
        }
        let gift = promised(pending.optional.as_deref().unwrap_or_default())?;
        Some(DecisionRequest::ChoosePlayer {
            seat: pending.seat,
            options: self.opponents_to_gift(pending.seat),
            assists: false,
            gift: Some(gift),
            cancellable,
            source_name: asker.source_name,
            text: asker.text,
        })
    }

    pub(crate) fn promise_gift_to(
        &mut self,
        opponent: usize,
    ) -> Result<DecisionOutcome, DecisionError> {
        let offered = matches!(&self.pending_request,
            Some(DecisionRequest::ChoosePlayer { options, .. }) if options.contains(&opponent));
        let Some(pending) = self.pending_cast.as_mut().filter(|_| offered) else {
            return Err(DecisionError::InvalidDecision(
                "That player cannot be chosen".into(),
            ));
        };
        pending.gift_to = Some(opponent);
        let seat = pending.seat;
        let outcome = self.advance_cast(seat)?;
        self.decision_log
            .push(Decision::ChoosePlayer { choice: opponent });
        Ok(outcome)
    }

    pub(crate) fn give_gift(
        &mut self,
        gift: Gift,
        controller: usize,
        context: &mut ResolutionContext,
    ) {
        let created = Affected::Ref(ObjRef::Result(context.steps.len()));
        let effects = match gift {
            Gift::Card => vec![Effect::Draw {
                count: Value::Fixed(Qty::ONE),
                player: PlayerRef::Chosen,
            }],
            Gift::ExtraTurn => {
                for player in self.eval_context_player(&PlayerRef::Chosen, controller, context) {
                    self.apply_turn_change(player, TurnChange::ExtraTurn);
                }
                Vec::new()
            }
            Gift::TappedFish => vec![
                token("Fish"),
                Effect::EnterCombat {
                    object: created,
                    entry: CombatEntry::Tapped,
                },
            ],
            Gift::Food => vec![token("Food")],
            Gift::Treasure => vec![token("Treasure")],
            Gift::Octopus => vec![token("Octopus")],
        };
        for effect in &effects {
            self.execute_effect_step(effect, controller, context);
        }
        self.keyword_action_done(KeywordAction::GiveGift, controller, None);
    }
}
