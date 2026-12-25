use crate::ability_text::Asker;
use crate::decision::{
    Decision, DecisionError, DecisionRequest, HandCardsPurpose, PermanentPickPurpose,
};
use crate::events::{GameEvent, GameEventKind};
use crate::game::{DecisionOutcome, Game};
use crate::object::GroupId;
use crate::qty::Qty;
use crate::replacement::PendingEvent;
use crate::resolution::{PendingResolutionChoice, PendingUnless, StepResultItem};
use crate::zone::ZoneId;
use mtg_ir::card_face::CardFace;
use mtg_ir::cost::{Cost, HandCardAction};
use mtg_ir::filter::Filter;
use mtg_ir::keyword_action::KeywordAction;
use mtg_ir::mana::ManaCost;
use mtg_ir::obj_ref::Value;

const FORAGE_CARDS: u32 = 3;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct KeywordCostAnswers {
    pub accepted: Option<bool>,
    pub by_food: Option<bool>,
    pub cards: Option<Vec<GroupId>>,
    pub permanent: Option<GroupId>,
    pub taps: Option<Vec<(GroupId, Qty)>>,
    pub sacrifices: Option<Vec<(GroupId, Qty)>>,
    pub discards: Option<Vec<GroupId>>,
    pub returns: Vec<GroupId>,
    pub hand_card: Option<Vec<GroupId>>,
    pub joins_attack: Option<crate::combat::AttackTarget>,
    pub asked: bool,
    pub accepting: bool,
    pub settled: usize,
    pub mana: ManaCost,
    pub paid: Option<ManaCost>,
    pub paid_action: Option<KeywordAction>,
}

pub(crate) struct KeywordCostPayer<'a> {
    pub seat: usize,
    pub source: Option<GroupId>,
    pub asking: GroupId,
    pub spends_source: bool,
    pub other_mana: ManaCost,
    pub cancellable: bool,
    pub asker: &'a Asker,
}

#[derive(Clone, Debug)]
pub struct PendingKeywordCost {
    pub seat: usize,
    pub cost: Cost,
    pub answers: KeywordCostAnswers,
    pub then: PendingUnless,
}

pub(crate) struct PaidKeywordCost {
    pub mana: ManaCost,
    pub action: Option<KeywordAction>,
    pub blighted: Option<StepResultItem>,
    pub championed: Option<GroupId>,
    pub joins_attack: Option<crate::combat::AttackTarget>,
}

enum KeywordCostPlace {
    Activation,
    Cast,
    Resolution,
}

pub(crate) fn keyword_cost(costs: &[Cost]) -> Option<&Cost> {
    costs.iter().find(|cost| {
        matches!(
            cost,
            Cost::CollectEvidence(_)
                | Cost::Forage
                | Cost::ExileOthersFromGraveyard(_)
                | Cost::Blight(_)
                | Cost::Waterbend(_)
                | Cost::ReturnToHand { .. }
                | Cost::Champion { .. }
                | Cost::Craft { .. }
                | Cost::HandCard { .. }
                | Cost::TapUntapped { .. }
                | Cost::Teamwork(_)
                | Cost::Optional { .. }
        )
    })
}

pub(crate) fn spell_cost(costs: &[Cost]) -> Option<&Cost> {
    keyword_cost(costs).or_else(|| {
        costs
            .iter()
            .find(|cost| matches!(cost, Cost::DiscardCard(_)))
    })
}

pub(crate) fn resolution_cost(costs: &[Cost]) -> Option<&Cost> {
    keyword_cost(costs).or_else(|| {
        costs
            .iter()
            .find(|cost| matches!(cost, Cost::Sacrifice { .. } | Cost::DiscardCard(_)))
    })
}

pub(crate) fn queued_costs(costs: &[Cost]) -> Vec<Cost> {
    costs
        .iter()
        .filter(|cost| {
            matches!(
                cost,
                Cost::Sacrifice { .. }
                    | Cost::DiscardCard(_)
                    | Cost::PayLife(_)
                    | Cost::PayPlayerCounters { .. }
            ) || keyword_cost(std::slice::from_ref(cost)).is_some()
        })
        .cloned()
        .collect()
}

pub(crate) fn mana_part(costs: &[Cost]) -> ManaCost {
    costs
        .iter()
        .fold(ManaCost::default(), |total, cost| match cost {
            Cost::Mana(mana) => total.add(mana),
            _ => total,
        })
}

fn spends_source(costs: &[Cost]) -> bool {
    costs
        .iter()
        .any(|c| matches!(c, Cost::Tap | Cost::SacrificeSelf))
}

pub(crate) fn one_of_each(permanents: &[GroupId]) -> Vec<(GroupId, Qty)> {
    let mut piles: Vec<(GroupId, Qty)> = Vec::new();
    for id in permanents {
        match piles.iter_mut().find(|(pile, _)| pile == id) {
            Some((_, qty)) => *qty += &Qty::ONE,
            None => piles.push((*id, Qty::ONE)),
        }
    }
    piles
}

pub(crate) fn fixed_count(count: &Value) -> usize {
    match count {
        Value::Fixed(count) => count.to_usize().unwrap_or(usize::MAX),
        _ => 1,
    }
}

fn describe(cost: &Cost) -> String {
    match cost {
        Cost::CollectEvidence(amount) => format!("collect evidence {amount}"),
        Cost::Forage => "forage".to_string(),
        Cost::ExileOthersFromGraveyard(_) => "exile cards from your graveyard".to_string(),
        Cost::Blight(count) => format!("blight {count}"),
        Cost::Waterbend(mana) => format!("waterbend {mana}"),
        Cost::Sacrifice { .. } => "sacrifice permanents".to_string(),
        Cost::DiscardCard(_) => "discard cards".to_string(),
        Cost::ReturnToHand { .. } => "return a permanent".to_string(),
        Cost::Champion { .. } => "exile a permanent".to_string(),
        Cost::Craft { .. } => "exile the materials".to_string(),
        Cost::TapUntapped { .. } => "tap permanents".to_string(),
        Cost::Teamwork(power) => format!("tap creatures with total power {power}"),
        Cost::HandCard { action, .. } => match action {
            HandCardAction::Discard => "discard a card".to_string(),
            HandCardAction::Reveal => "reveal a card".to_string(),
            HandCardAction::Exile => "exile a card".to_string(),
        },
        _ => "pay the cost".to_string(),
    }
}

fn capitalized(text: &str) -> String {
    let mut chars = text.chars();
    chars
        .next()
        .map(|first| first.to_uppercase().chain(chars).collect())
        .unwrap_or_default()
}

impl Game {
    pub(crate) fn keyword_action_done(
        &mut self,
        action: KeywordAction,
        player: usize,
        object: Option<GroupId>,
    ) {
        self.game_events.push(GameEvent {
            kind: GameEventKind::KeywordAction {
                action,
                player,
                object,
            },
            qty: Qty::ONE,
        });
    }

    fn cost_cards(&self, payer: &KeywordCostPayer) -> Vec<(GroupId, usize)> {
        self.players[payer.seat]
            .graveyard
            .iter_top_to_bottom()
            .filter_map(|g| {
                let copies = g.qty.to_usize().unwrap_or(usize::MAX);
                let own = usize::from(payer.source == Some(g.id));
                (copies > own).then_some((g.id, copies - own))
            })
            .collect()
    }

    pub(crate) fn graveyard_card_mana_value(&self, id: GroupId) -> u32 {
        self.players
            .iter()
            .find_map(|p| p.graveyard.find(id))
            .and_then(|g| self.get_card_def(&g.state.kind))
            .and_then(|def| def.face.mana_cost.as_ref().map(ManaCost::mana_value))
            .unwrap_or(0)
    }

    fn food_options(&self, payer: &KeywordCostPayer) -> Vec<GroupId> {
        self.battlefield
            .groups
            .iter()
            .filter(|g| {
                self.effective_controller(g) == payer.seat
                    && !(payer.spends_source && payer.source == Some(g.id) && g.qty == Qty::ONE)
                    && self.with_characteristics(g, |c| {
                        c.subtypes.iter().any(|s| s.eq_ignore_ascii_case("Food"))
                    })
            })
            .map(|g| g.id)
            .collect()
    }

    pub(crate) fn can_pay_keyword_cost(&self, cost: &Cost, payer: &KeywordCostPayer) -> bool {
        match cost {
            Cost::CollectEvidence(amount) => {
                let total = self
                    .cost_cards(payer)
                    .into_iter()
                    .map(|(id, copies)| {
                        u64::from(self.graveyard_card_mana_value(id)) * copies as u64
                    })
                    .fold(0u64, u64::saturating_add);
                total >= u64::from(*amount)
            }
            Cost::ExileOthersFromGraveyard(count) => self.has_cost_cards(payer, *count),
            Cost::Forage => {
                self.has_cost_cards(payer, FORAGE_CARDS) || !self.food_options(payer).is_empty()
            }
            Cost::Blight(count) => !self.blight_options(payer.seat, *count).is_empty(),
            Cost::Waterbend(mana) => self.can_pay_waterbend(payer, mana),
            Cost::ReturnToHand { filter, count } => {
                self.can_pay_sacrifice(payer.seat, payer.asking, filter, count)
            }
            Cost::Craft { materials, min, .. } => {
                self.has_craft_materials(payer.seat, payer.asking, materials, *min)
            }
            Cost::Champion { filter } => !self
                .sacrifice_options(payer.seat, payer.asking, filter)
                .is_empty(),
            Cost::TapUntapped { filter, count } => {
                self.can_tap_for_cost(payer, filter, fixed_count(count))
            }
            Cost::Teamwork(power) => self.has_the_team(payer, *power),
            Cost::PayPlayerCounters { kind, count } => {
                self.can_pay_player_counters_cost(payer.seat, *kind, count)
            }
            Cost::HandCard { filter, .. } => !self.hand_cards_for_cost(payer, filter).is_empty(),
            Cost::Sacrifice { filter, count } => {
                self.can_pay_sacrifice(payer.seat, payer.asking, filter, count)
            }
            Cost::DiscardCard(count) => {
                self.discardable(payer).len() >= Self::discard_cost_count(count)
            }
            Cost::PayLife(Value::Fixed(life)) => &self.players[payer.seat].life >= life,
            Cost::Optional {
                cost,
                or_pay: Some(mana),
            } => {
                self.can_pay_keyword_cost(cost, payer)
                    || self.can_afford(payer.seat, &payer.other_mana.add(mana))
            }
            _ => true,
        }
    }

    fn discardable(&self, payer: &KeywordCostPayer) -> Vec<GroupId> {
        let mut cards = self.hand_cards(payer.seat);
        if let Some(own) = cards
            .iter()
            .position(|id| payer.source == Some(*id) && !self.is_being_cast(*id))
        {
            cards.remove(own);
        }
        cards
    }

    fn hand_cards_for_cost(&self, payer: &KeywordCostPayer, filter: &Filter) -> Vec<GroupId> {
        self.discardable(payer)
            .into_iter()
            .filter(|id| {
                self.players[payer.seat]
                    .hand
                    .find(*id)
                    .is_some_and(|card| self.matches_filter_static(card, filter, payer.seat))
            })
            .collect()
    }

    fn hand_card_question(
        &self,
        payer: &KeywordCostPayer,
        answers: &mut KeywordCostAnswers,
        filter: &Filter,
        action: HandCardAction,
    ) -> Option<DecisionRequest> {
        let mut options = self.hand_cards_for_cost(payer, filter);
        options.dedup();
        if let [only] = options.as_slice() {
            answers.hand_card = Some(vec![*only]);
            return None;
        }
        Some(DecisionRequest::ChooseHandCards {
            seat: payer.seat,
            object: payer.asking,
            options,
            min: 1,
            max: Some(1),
            purpose: match action {
                HandCardAction::Discard => HandCardsPurpose::Discard,
                HandCardAction::Reveal => HandCardsPurpose::Reveal,
                HandCardAction::Exile => HandCardsPurpose::Exile,
            },
            cancellable: payer.cancellable,
            source_name: payer.asker.source_name.clone(),
            text: payer.asker.text.clone(),
        })
    }

    fn next_return_question(
        &self,
        payer: &KeywordCostPayer,
        answers: &mut KeywordCostAnswers,
        filter: &Filter,
        count: &Value,
    ) -> Option<DecisionRequest> {
        answers.returns.extend(answers.permanent.take());
        let picked = one_of_each(&answers.returns);
        let left = |id: &GroupId, qty: &Qty| match picked.iter().find(|(pile, _)| pile == id) {
            Some((_, taken)) => qty - taken,
            None => qty.clone(),
        };
        let options: Vec<(GroupId, usize)> = self
            .sacrifice_options(payer.seat, payer.asking, filter)
            .iter()
            .filter_map(|(id, qty)| {
                let copies = left(id, qty).to_usize().unwrap_or(usize::MAX);
                (copies > 0).then_some((*id, copies))
            })
            .collect();
        let wanted = fixed_count(count).saturating_sub(answers.returns.len());
        let available = options
            .iter()
            .fold(0usize, |sum, (_, copies)| sum.saturating_add(*copies));
        if options.len() <= 1 || available <= wanted {
            let forced = options
                .iter()
                .flat_map(|(id, copies)| std::iter::repeat_n(*id, (*copies).min(wanted)));
            answers.returns.extend(forced);
            return None;
        }
        (wanted > 0).then(|| {
            payer.permanent_request(
                PermanentPickPurpose::ReturnToHand {
                    count: u32::try_from(wanted).unwrap_or(u32::MAX),
                },
                options.into_iter().map(|(id, _)| id).collect(),
            )
        })
    }

    pub(crate) fn return_permanent_for_cost(
        &mut self,
        permanent: GroupId,
    ) -> Option<crate::combat::AttackTarget> {
        let state = self.battlefield.find(permanent)?.state.clone();
        let (owner, attacked) = (state.owner.0, state.attacking);
        self.record_battlefield_lki(permanent, state);
        self.apply_and_execute_event(PendingEvent::ZoneChange {
            under: None,
            object: permanent,
            from: ZoneId::Battlefield,
            to: ZoneId::Hand(owner),
            qty: Qty::ONE,
        });
        attacked
    }

    fn has_cost_cards(&self, payer: &KeywordCostPayer, count: u32) -> bool {
        self.cost_cards(payer)
            .iter()
            .fold(0usize, |total, (_, copies)| total.saturating_add(*copies))
            >= count as usize
    }

    fn next_keyword_cost_question(
        &self,
        cost: &Cost,
        payer: &KeywordCostPayer,
        answers: &mut KeywordCostAnswers,
    ) -> Result<Option<DecisionRequest>, DecisionError> {
        let cost = match cost {
            Cost::Optional { cost, or_pay } => {
                if answers.accepted.is_none() {
                    if !self.can_pay_keyword_cost(cost, payer) {
                        answers.accepted = Some(false);
                    } else if !payer.cancellable
                        && or_pay.as_ref().is_some_and(|mana| {
                            !self.can_afford(payer.seat, &payer.other_mana.add(mana))
                        })
                    {
                        answers.accepted = Some(true);
                    } else {
                        answers.accepting = true;
                        let name = describe(cost);
                        let decline = or_pay
                            .as_ref()
                            .map_or_else(|| format!("Don't {name}"), |mana| format!("Pay {mana}"));
                        return Ok(Some(payer.option_request(
                            "Additional cost",
                            vec![capitalized(&name), decline],
                        )));
                    }
                }
                if answers.accepted == Some(false) {
                    return Ok(None);
                }
                cost.as_ref()
            }
            cost => cost,
        };
        if !self.can_pay_keyword_cost(cost, payer) {
            return Err(DecisionError::InvalidDecision(format!(
                "Cannot {}",
                describe(cost)
            )));
        }
        Ok(match cost {
            Cost::CollectEvidence(amount) if answers.cards.is_none() => {
                Some(self.graveyard_request(payer, *amount, None))
            }
            Cost::Forage => self.next_forage_question(payer, answers),
            Cost::ExileOthersFromGraveyard(count) if answers.cards.is_none() => {
                Some(self.graveyard_request(payer, 0, Some(*count)))
            }
            Cost::Blight(count) if answers.permanent.is_none() => {
                let options = self.blight_options(payer.seat, *count);
                if let [only] = options.as_slice() {
                    answers.permanent = Some(*only);
                    None
                } else {
                    Some(
                        payer.permanent_request(
                            PermanentPickPurpose::Blight { count: *count },
                            options,
                        ),
                    )
                }
            }
            Cost::Craft {
                materials,
                min,
                max,
            } => self.next_craft_question(payer, answers, materials, *min, *max),
            Cost::Champion { filter } if answers.permanent.is_none() => {
                let options: Vec<GroupId> = self
                    .sacrifice_options(payer.seat, payer.asking, filter)
                    .into_iter()
                    .map(|(id, _)| id)
                    .collect();
                if let [only] = options.as_slice() {
                    answers.permanent = Some(*only);
                    None
                } else {
                    Some(payer.permanent_request(PermanentPickPurpose::Champion, options))
                }
            }
            Cost::Waterbend(mana) if answers.taps.is_none() => {
                let options = self
                    .waterbend_options(payer.seat, payer.source.filter(|_| payer.spends_source));
                if mana.generic == 0 || options.is_empty() {
                    answers.taps = Some(Vec::new());
                    None
                } else {
                    Some(DecisionRequest::ChooseWaterbend {
                        seat: payer.seat,
                        cost: mana.clone(),
                        options,
                        cancellable: payer.cancellable,
                        source_name: payer.asker.source_name.clone(),
                        text: payer.asker.text.clone(),
                    })
                }
            }
            Cost::Sacrifice { filter, count } if answers.sacrifices.is_none() => {
                let options = self.sacrifice_options(payer.seat, payer.asking, filter);
                let count = match count {
                    Value::Fixed(count) => count.clone(),
                    _ => Qty::ONE,
                };
                let available = options.iter().fold(Qty::ZERO, |sum, (_, qty)| sum + qty);
                if available == count {
                    answers.sacrifices = Some(options);
                    None
                } else {
                    Some(DecisionRequest::ChooseSacrifice {
                        seat: payer.seat,
                        filter: filter.clone(),
                        count,
                        up_to: false,
                        materials_at_least: None,
                        options,
                        cancellable: payer.cancellable,
                        source_name: payer.asker.source_name.clone(),
                        text: payer.asker.text.clone(),
                    })
                }
            }
            Cost::ReturnToHand { filter, count } => {
                self.next_return_question(payer, answers, filter, count)
            }
            Cost::TapUntapped { filter, count } => {
                self.next_tap_question(payer, answers, filter, count)
            }
            Cost::Teamwork(power) if answers.taps.is_none() => Some(DecisionRequest::ChooseCrew {
                seat: payer.seat,
                vehicle: payer.asking,
                keyword: mtg_ir::KeywordId::Teamwork,
                power: *power,
                options: self.team_to_tap(payer),
                cancellable: payer.cancellable,
            }),
            Cost::HandCard { filter, action } if answers.hand_card.is_none() => {
                self.hand_card_question(payer, answers, filter, *action)
            }
            Cost::DiscardCard(count)
                if answers.discards.is_none() && answers.hand_card.is_none() =>
            {
                let count = Self::discard_cost_count(count);
                let mut cards = self.discardable(payer);
                if cards.len() == count {
                    answers.discards = Some(cards);
                    None
                } else {
                    cards.dedup();
                    Some(if payer.cancellable {
                        DecisionRequest::ChooseHandCards {
                            seat: payer.seat,
                            object: payer.asking,
                            options: cards,
                            min: count as u32,
                            max: Some(count as u32),
                            purpose: HandCardsPurpose::Discard,
                            cancellable: true,
                            source_name: payer.asker.source_name.clone(),
                            text: payer.asker.text.clone(),
                        }
                    } else {
                        DecisionRequest::DiscardToHandSize {
                            seat: payer.seat,
                            count,
                            cards,
                        }
                    })
                }
            }
            _ => None,
        })
    }

    fn next_forage_question(
        &self,
        payer: &KeywordCostPayer,
        answers: &mut KeywordCostAnswers,
    ) -> Option<DecisionRequest> {
        let foods = self.food_options(payer);
        if answers.by_food.is_none() {
            if self.has_cost_cards(payer, FORAGE_CARDS) && !foods.is_empty() {
                return Some(payer.option_request(
                    "Forage",
                    vec![
                        "Exile three cards from your graveyard".to_string(),
                        "Sacrifice a Food".to_string(),
                    ],
                ));
            }
            answers.by_food = Some(!foods.is_empty());
        }
        if answers.by_food == Some(false) {
            return answers
                .cards
                .is_none()
                .then(|| self.graveyard_request(payer, 0, Some(FORAGE_CARDS)));
        }
        if answers.permanent.is_some() {
            return None;
        }
        if let [only] = foods.as_slice() {
            answers.permanent = Some(*only);
            return None;
        }
        Some(payer.permanent_request(PermanentPickPurpose::ForageFood, foods))
    }

    fn graveyard_request(
        &self,
        payer: &KeywordCostPayer,
        min_mana_value: u32,
        exactly: Option<u32>,
    ) -> DecisionRequest {
        DecisionRequest::ChooseGraveyardCards {
            seat: payer.seat,
            object: payer.source.unwrap_or(GroupId(0)),
            options: self
                .cost_cards(payer)
                .into_iter()
                .map(|(id, _)| id)
                .collect(),
            max: exactly,
            min_mana_value,
            min_cards: exactly.unwrap_or(0),
            cost: true,
            purpose: crate::decision::GraveyardCardsPurpose::Exile,
            cancellable: payer.cancellable,
            source_name: payer.asker.source_name.clone(),
            text: payer.asker.text.clone(),
        }
    }

    pub(crate) fn pay_keyword_cost(
        &mut self,
        cost: &Cost,
        seat: usize,
        answers: &KeywordCostAnswers,
    ) -> Result<PaidKeywordCost, DecisionError> {
        let mut paid = PaidKeywordCost {
            mana: ManaCost::default(),
            action: None,
            blighted: None,
            championed: None,
            joins_attack: None,
        };
        let cost = match cost {
            Cost::Optional { or_pay, .. } if answers.accepted != Some(true) => {
                paid.mana = or_pay.clone().unwrap_or_default();
                return Ok(paid);
            }
            Cost::Optional { cost, .. } => cost.as_ref(),
            cost => cost,
        };
        let missing =
            || DecisionError::InvalidDecision(format!("No choice was made to {}", describe(cost)));
        match cost {
            Cost::CollectEvidence(_) => {
                let cards = answers.cards.as_ref().ok_or_else(missing)?;
                self.exile_cost_cards(ZoneId::Graveyard(seat), cards);
                paid.action = Some(KeywordAction::CollectEvidence);
                self.keyword_action_done(KeywordAction::CollectEvidence, seat, None);
            }
            Cost::Forage => {
                if answers.by_food == Some(true) {
                    let food = answers.permanent.ok_or_else(missing)?;
                    self.sacrifice_permanent(food, &Qty::ONE);
                } else {
                    let cards = answers.cards.as_ref().ok_or_else(missing)?;
                    self.exile_cost_cards(ZoneId::Graveyard(seat), cards);
                }
                paid.action = Some(KeywordAction::Forage);
                self.keyword_action_done(KeywordAction::Forage, seat, None);
            }
            Cost::ExileOthersFromGraveyard(_) => {
                let cards = answers.cards.as_ref().ok_or_else(missing)?;
                self.exile_cost_cards(ZoneId::Graveyard(seat), cards);
            }
            Cost::Blight(count) => {
                let creature = answers.permanent.ok_or_else(missing)?;
                paid.action = Some(KeywordAction::Blight);
                paid.blighted = self.blight_creature(creature, seat, *count);
            }
            Cost::Waterbend(mana) => {
                let taps = answers.taps.as_ref().ok_or_else(missing)?;
                paid.mana = self.tap_for_waterbend(mana, taps);
                paid.action = Some(KeywordAction::Waterbend);
                self.keyword_action_done(KeywordAction::Waterbend, seat, None);
            }
            Cost::Sacrifice { .. } => {
                for (id, qty) in answers.sacrifices.as_ref().ok_or_else(missing)? {
                    self.sacrifice_permanent(*id, qty);
                }
            }
            Cost::DiscardCard(_) => {
                let chosen = answers.discards.as_ref().or(answers.hand_card.as_ref());
                self.discard_hand_cards(seat, chosen.ok_or_else(missing)?);
            }
            Cost::ReturnToHand { .. } => {
                for permanent in &answers.returns {
                    let attacked = self.return_permanent_for_cost(*permanent);
                    paid.joins_attack = paid.joins_attack.or(attacked);
                }
            }
            Cost::Champion { .. } => {
                let permanent = answers.permanent.ok_or_else(missing)?;
                self.exile_for_champion(permanent);
                paid.championed = Some(permanent);
            }
            Cost::TapUntapped { .. } => {
                for permanent in &answers.returns {
                    self.tap_one(*permanent);
                }
            }
            Cost::Teamwork(_) => self.tap_team(answers.taps.as_ref().ok_or_else(missing)?),
            Cost::HandCard { action, .. } => {
                let cards = answers.hand_card.as_ref().ok_or_else(missing)?;
                match action {
                    HandCardAction::Reveal => {
                        self.reveal_hand_cards(seat, cards);
                    }
                    HandCardAction::Discard => {
                        self.discard_hand_cards(seat, cards);
                    }
                    HandCardAction::Exile => {
                        self.exile_cost_cards(ZoneId::Hand(seat), cards);
                    }
                }
            }
            Cost::PayPlayerCounters { kind, count } => {
                self.pay_player_counters_cost(seat, *kind, count)?;
            }
            Cost::PayLife(Value::Fixed(life)) => self.pay_life(seat, life),
            _ => {}
        }
        Ok(paid)
    }

    fn exile_cost_cards(&mut self, from: ZoneId, cards: &[GroupId]) {
        for card in cards {
            self.apply_and_execute_event(PendingEvent::ZoneChange {
                under: None,
                object: *card,
                from,
                to: ZoneId::Exile,
                qty: Qty::ONE,
            });
        }
    }

    pub(crate) fn begin_activation_keyword_cost(
        &mut self,
        seat: usize,
        source: GroupId,
        costs: &[Cost],
        activation: Decision,
        asker: &Asker,
    ) -> Result<Option<DecisionRequest>, DecisionError> {
        let Some(cost) = keyword_cost(costs) else {
            return Ok(None);
        };
        let payer = KeywordCostPayer {
            seat,
            source: Some(source),
            asking: source,
            spends_source: spends_source(costs),
            other_mana: mana_part(costs),
            cancellable: true,
            asker,
        };
        let mut answers = self.activation_keyword_cost.clone();
        let question = self.next_keyword_cost_question(cost, &payer, &mut answers)?;
        self.activation_keyword_cost = answers;
        if question.is_some() {
            let prior = self
                .pending_request
                .clone()
                .ok_or_else(|| DecisionError::InvalidDecision("No pending request".to_string()))?;
            self.pending_activation = Some((activation, prior));
        }
        Ok(question)
    }

    pub(crate) fn pay_activation_keyword_cost(
        &mut self,
        seat: usize,
        cost: &Cost,
    ) -> Result<ManaCost, DecisionError> {
        let answers = std::mem::take(&mut self.activation_keyword_cost);
        self.pay_keyword_cost(cost, seat, &answers)
            .map(|paid| paid.mana)
    }

    /// A source that is tapped or sacrificed for the same cost can be blighted too, so its
    /// controller blights while it is still on the battlefield (rule 601.2h).
    pub(crate) fn pay_blight_before_the_source_acts(
        &mut self,
        seat: usize,
        costs: &[Cost],
    ) -> Result<ManaCost, DecisionError> {
        costs
            .iter()
            .filter(|cost| matches!(cost, Cost::Blight(_)))
            .try_fold(ManaCost::default(), |total, cost| {
                Ok(total.add(&self.pay_activation_keyword_cost(seat, cost)?))
            })
    }

    pub(crate) fn settle_cast_keyword_cost(
        &mut self,
        costs: &[Cost],
        payer: &KeywordCostPayer,
    ) -> Result<Option<DecisionRequest>, DecisionError> {
        let Some(mut answers) = self.pending_cast.as_ref().map(|p| p.keyword_cost.clone()) else {
            return Ok(None);
        };
        if answers.paid.is_some() {
            return Ok(None);
        }
        let mut question = None;
        while let Some(cost) = costs.get(answers.settled) {
            question = self.next_keyword_cost_question(cost, payer, &mut answers)?;
            answers.asked = question.is_some();
            if question.is_some() {
                break;
            }
            self.float_mana_of_sacrificed(
                payer.seat,
                &payer.other_mana,
                &one_of_each(&answers.returns),
            );
            let paid = self.pay_keyword_cost(cost, payer.seat, &answers)?;
            answers = KeywordCostAnswers {
                settled: answers.settled + 1,
                mana: answers.mana.add(&paid.mana),
                paid_action: answers.paid_action.or(paid.action),
                joins_attack: answers.joins_attack.or(paid.joins_attack),
                ..KeywordCostAnswers::default()
            };
        }
        if question.is_none() {
            answers.paid = Some(answers.mana.clone());
        }
        if let Some(pending) = self.pending_cast.as_mut() {
            pending.keyword_cost = answers;
        }
        Ok(question)
    }

    pub(crate) fn settle_resolution_keyword_cost(
        &mut self,
        mut res: crate::game::PendingResolution,
        mut pending: PendingKeywordCost,
    ) -> Result<(), DecisionError> {
        let asker = self.stack_group_asker(res.context.source);
        let payer = KeywordCostPayer {
            seat: pending.seat,
            source: None,
            asking: res.context.source_permanent(),
            spends_source: false,
            other_mana: ManaCost::default(),
            cancellable: false,
            asker: &asker,
        };
        let question =
            self.next_keyword_cost_question(&pending.cost, &payer, &mut pending.answers)?;
        if question.is_some() {
            self.pending_request = question;
            res.context.pending = Some(PendingResolutionChoice::KeywordCost(Box::new(pending)));
            self.pending_resolution = Some(res);
            return Ok(());
        }
        let before = self.clone();
        let paid = self.pay_keyword_cost(&pending.cost, pending.seat, &pending.answers)?;
        if let Err(err) = self.auto_pay_mana(pending.seat, &paid.mana, &[]) {
            *self = before;
            return Err(err);
        }
        if let Some(blighted) = paid.blighted
            && let Some(step) = res.context.steps.last_mut()
        {
            step.action = paid.action;
            step.objects.push(blighted);
        }
        if let Some(permanent) = paid.championed {
            self.note_championed(permanent, &res.context);
        }
        self.finish_unless(res, pending.then, true);
        Ok(())
    }

    pub(crate) fn can_pay_spell_keyword_cost(
        &self,
        seat: usize,
        spell: GroupId,
        face: &CardFace,
        mana: &ManaCost,
    ) -> bool {
        spell_cost(&face.additional_costs).is_none_or(|cost| {
            self.can_pay_keyword_cost(
                cost,
                &KeywordCostPayer {
                    seat,
                    source: Some(spell),
                    asking: spell,
                    spends_source: false,
                    other_mana: mana.clone(),
                    cancellable: true,
                    asker: &Asker::default(),
                },
            )
        })
    }

    pub(crate) fn can_pay_ability_keyword_cost(
        &self,
        seat: usize,
        source: GroupId,
        cost: &Cost,
        costs: &[Cost],
    ) -> bool {
        self.can_pay_keyword_cost(
            cost,
            &KeywordCostPayer {
                seat,
                source: Some(source),
                asking: source,
                spends_source: spends_source(costs),
                other_mana: mana_part(costs),
                cancellable: true,
                asker: &Asker::default(),
            },
        )
    }

    pub(crate) fn can_pay_resolution_keyword_cost(
        &self,
        seat: usize,
        cost: &Cost,
        other_mana: ManaCost,
        asking: GroupId,
    ) -> bool {
        self.can_pay_keyword_cost(
            cost,
            &KeywordCostPayer {
                seat,
                source: None,
                asking,
                spends_source: false,
                other_mana,
                cancellable: false,
                asker: &Asker::default(),
            },
        )
    }

    fn keyword_cost_place(&self) -> Option<KeywordCostPlace> {
        if self.pending_activation.is_some() {
            return Some(KeywordCostPlace::Activation);
        }
        if let Some(pending) = self.pending_cast.as_ref() {
            return pending.keyword_cost.asked.then_some(KeywordCostPlace::Cast);
        }
        self.pending_resolution
            .as_ref()
            .is_some_and(|res| {
                matches!(
                    res.context.pending,
                    Some(PendingResolutionChoice::KeywordCost(_))
                )
            })
            .then_some(KeywordCostPlace::Resolution)
    }

    pub(crate) fn answers_keyword_cost(&self, decision: &Decision) -> bool {
        matches!(
            (&self.pending_request, decision),
            (
                Some(DecisionRequest::ChooseEffectOption { .. }),
                Decision::ChooseEffectOption { .. }
            ) | (
                Some(DecisionRequest::ChooseGraveyardCards { .. }),
                Decision::ChooseGraveyardCards { .. }
            ) | (
                Some(DecisionRequest::ChoosePermanent { .. }),
                Decision::ChoosePermanent { .. }
            ) | (
                Some(DecisionRequest::ChooseWaterbend { .. }),
                Decision::ChooseWaterbend { .. }
            ) | (
                Some(DecisionRequest::ChooseCrew {
                    keyword: mtg_ir::KeywordId::Teamwork,
                    ..
                }),
                Decision::ChooseCrew { .. }
            ) | (
                Some(DecisionRequest::ChooseHandCards {
                    purpose: HandCardsPurpose::Discard
                        | HandCardsPurpose::Reveal
                        | HandCardsPurpose::Exile,
                    ..
                }),
                Decision::ChooseHandCards { .. }
            ) | (
                Some(DecisionRequest::ChooseSacrifice {
                    materials_at_least: Some(_),
                    ..
                }),
                Decision::ChooseSacrifice { .. }
            )
        ) && self.keyword_cost_place().is_some()
            || matches!(
                (&self.pending_request, decision),
                (
                    Some(DecisionRequest::ChooseSacrifice { .. }),
                    Decision::ChooseSacrifice { .. }
                ) | (
                    Some(DecisionRequest::DiscardToHandSize { .. }),
                    Decision::Discard { .. }
                )
            ) && matches!(
                self.keyword_cost_place(),
                Some(KeywordCostPlace::Resolution | KeywordCostPlace::Cast)
            )
    }

    pub(crate) fn apply_keyword_cost_answer(
        &mut self,
        decision: Decision,
    ) -> Result<DecisionOutcome, DecisionError> {
        self.check_keyword_cost_answer(&decision)?;
        match self.keyword_cost_place() {
            Some(KeywordCostPlace::Activation) => {
                self.activation_keyword_cost.take_answer(&decision);
                self.resume_activation(decision)
            }
            Some(KeywordCostPlace::Cast) => {
                let Some(pending) = self.pending_cast.as_mut() else {
                    return Err(DecisionError::InvalidDecision("No pending cast".into()));
                };
                pending.keyword_cost.take_answer(&decision);
                let seat = pending.seat;
                let outcome = self.advance_cast(seat)?;
                self.decision_log.push(decision);
                Ok(outcome)
            }
            Some(KeywordCostPlace::Resolution) => {
                let asked = self.pending_request.take();
                let Some(mut res) = self.pending_resolution.take() else {
                    return Err(DecisionError::InvalidDecision(
                        "No pending resolution".into(),
                    ));
                };
                let unanswered = res.clone();
                let Some(PendingResolutionChoice::KeywordCost(mut pending)) =
                    res.context.pending.take()
                else {
                    return Err(DecisionError::InvalidDecision("No pending cost".into()));
                };
                pending.answers.take_answer(&decision);
                self.decision_log.push(decision);
                if let Err(err) = self.settle_resolution_keyword_cost(res, *pending) {
                    self.decision_log.pop();
                    self.pending_request = asked;
                    self.pending_resolution = Some(unanswered);
                    return Err(err);
                }
                Ok(DecisionOutcome::Handled)
            }
            None => Err(DecisionError::InvalidDecision(
                "No cost is waiting for a choice".into(),
            )),
        }
    }

    fn check_keyword_cost_answer(&self, decision: &Decision) -> Result<(), DecisionError> {
        let wrong = |why: &str| Err(DecisionError::InvalidDecision(why.to_string()));
        match (&self.pending_request, decision) {
            (
                Some(DecisionRequest::ChooseEffectOption { options, .. }),
                Decision::ChooseEffectOption { choice },
            ) if *choice >= options.len() => wrong("Effect option index out of range"),
            (
                Some(DecisionRequest::ChoosePermanent { options, .. }),
                Decision::ChoosePermanent { choice },
            ) if !options.contains(choice) => wrong("That permanent cannot be chosen"),
            (
                Some(DecisionRequest::ChooseGraveyardCards {
                    seat,
                    object,
                    options,
                    max,
                    min_mana_value,
                    min_cards,
                    ..
                }),
                Decision::ChooseGraveyardCards { choices },
            ) => {
                for id in choices {
                    let copies = self.players[*seat]
                        .graveyard
                        .find(*id)
                        .and_then(|g| g.qty.to_usize())
                        .unwrap_or(0)
                        .saturating_sub(usize::from(id == object));
                    if !options.contains(id) || choices.iter().filter(|c| *c == id).count() > copies
                    {
                        return wrong("That graveyard card cannot be chosen");
                    }
                }
                if choices.len() < *min_cards as usize
                    || max.is_some_and(|max| choices.len() > max as usize)
                {
                    return wrong("The number of cards is wrong");
                }
                let total: u32 = choices
                    .iter()
                    .map(|id| self.graveyard_card_mana_value(*id))
                    .sum();
                if total < *min_mana_value {
                    return wrong("The total mana value is too low");
                }
                Ok(())
            }
            (
                Some(DecisionRequest::ChooseSacrifice {
                    count,
                    options,
                    materials_at_least: Some(at_least),
                    ..
                }),
                Decision::ChooseSacrifice { choices },
            ) => {
                let chosen = choices.iter().fold(Qty::ZERO, |sum, (_, qty)| &sum + qty);
                if chosen > *count || chosen < Qty::from(u64::from(*at_least)) {
                    return wrong("The number of materials is wrong");
                }
                super::casting::check_sacrifice(choices, options, &chosen)
            }
            (
                Some(DecisionRequest::ChooseSacrifice { count, options, .. }),
                Decision::ChooseSacrifice { choices },
            ) => super::casting::check_sacrifice(choices, options, count),
            (
                Some(DecisionRequest::DiscardToHandSize { seat, count, cards }),
                Decision::Discard { card_ids },
            ) => self.validate_hand_picks(*seat, card_ids, cards, *count),
            (
                Some(DecisionRequest::ChooseWaterbend { cost, options, .. }),
                Decision::ChooseWaterbend { choices },
            ) => {
                let mut total = Qty::ZERO;
                for (place, (id, qty)) in choices.iter().enumerate() {
                    let available = options.iter().find(|(option, _)| option == id);
                    if available.is_none_or(|(_, most)| qty > most)
                        || !qty.is_positive()
                        || choices[..place].iter().any(|(earlier, _)| earlier == id)
                    {
                        return wrong("That permanent cannot be tapped for this");
                    }
                    total += qty;
                }
                if total > Qty::from(u64::from(cost.generic)) {
                    return wrong("Too many permanents tapped");
                }
                Ok(())
            }
            (
                Some(DecisionRequest::ChooseCrew { power, options, .. }),
                Decision::ChooseCrew { choices },
            ) => crate::keywords::crew::check_crew(choices, options, *power),
            (_, Decision::ChooseHandCards { choices }) => self.check_hand_cards(choices),
            _ => Ok(()),
        }
    }
}

impl KeywordCostAnswers {
    fn take_answer(&mut self, decision: &Decision) {
        match decision {
            Decision::ChooseEffectOption { choice } if self.accepting => {
                self.accepted = Some(*choice == 0);
                self.accepting = false;
            }
            Decision::ChooseEffectOption { choice } => self.by_food = Some(*choice == 1),
            Decision::ChooseGraveyardCards { choices } => self.cards = Some(choices.clone()),
            Decision::ChoosePermanent { choice } => self.permanent = Some(*choice),
            Decision::ChooseWaterbend { choices } | Decision::ChooseCrew { choices } => {
                self.taps = Some(choices.clone());
            }
            Decision::ChooseSacrifice { choices } => self.sacrifices = Some(choices.clone()),
            Decision::ChooseHandCards { choices } => self.hand_card = Some(choices.clone()),
            Decision::Discard { card_ids } => self.discards = Some(card_ids.clone()),
            _ => {}
        }
    }
}

impl KeywordCostPayer<'_> {
    fn option_request(&self, title: &str, options: Vec<String>) -> DecisionRequest {
        DecisionRequest::ChooseEffectOption {
            seat: self.seat,
            title: title.to_string(),
            options,
            cancellable: self.cancellable,
            source_name: self.asker.source_name.clone(),
            text: self.asker.text.clone(),
        }
    }

    pub(crate) fn permanent_request(
        &self,
        purpose: PermanentPickPurpose,
        options: Vec<GroupId>,
    ) -> DecisionRequest {
        DecisionRequest::ChoosePermanent {
            seat: self.seat,
            purpose,
            options,
            cancellable: self.cancellable,
            source_name: self.asker.source_name.clone(),
            text: self.asker.text.clone(),
        }
    }
}
