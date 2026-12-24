use crate::ability_text::Asker;
use crate::decision::{Decision, DecisionError, DecisionRequest, SpecialActionKind};
use crate::facedown::FACE_DOWN_NAME_SENTENCE_START;
use crate::game::{DecisionOutcome, Game, PaidAction, PendingCast};
use crate::keyword_costs::{KeywordCostPayer, mana_part, queued_costs};
use crate::mana_by_hand::Payment;
use crate::object::GroupId;
use crate::qty::Qty;
use mtg_ir::cost::Cost;
use mtg_ir::keyword::KeywordId;
use mtg_ir::mana::ManaCost;

impl Game {
    pub(crate) fn morph_cost(&self, seat: usize, costs: &[Cost]) -> Vec<Cost> {
        let mana = self.keyword_mana(seat, KeywordId::Morph, mana_part(costs));
        let other = costs.iter().filter(|cost| !matches!(cost, Cost::Mana(_)));
        let mana = (mana != ManaCost::default()).then_some(Cost::Mana(mana));
        mana.into_iter().chain(other.cloned()).collect()
    }

    pub(crate) fn can_pay_special_costs(
        &self,
        seat: usize,
        permanent: GroupId,
        costs: &[Cost],
        least_x: u32,
    ) -> bool {
        let mana = mana_part(costs).apply_x(least_x);
        self.can_afford(seat, &mana) && self.can_pay_queued_costs(seat, permanent, costs, &mana)
    }

    pub(crate) fn pay_special_costs(
        &mut self,
        seat: usize,
        permanent: GroupId,
        special: SpecialActionKind,
        costs: &[Cost],
    ) -> Result<Payment, DecisionError> {
        let mana = mana_part(costs);
        if self.cost_prepaid || mana.x == 0 && queued_costs(costs).is_empty() {
            return self.pay_for_special(seat, &mana, permanent, special);
        }
        let mut checkpoint = self.clone();
        checkpoint.cast_checkpoint = None;
        checkpoint.decision_log = Vec::new();
        self.cast_checkpoint = Some(Box::new(checkpoint));
        let decision = Decision::Special {
            group_id: permanent,
            special,
        };
        self.pending_cast = Some(PendingCast {
            action: Some(Box::new(PaidAction {
                decision: decision.clone(),
                request: self.pending_request.clone(),
            })),
            targets_chosen: true,
            ..PendingCast::new(seat, permanent)
        });
        self.decision_log.push(decision);
        let outcome = self.advance_paid_action(seat)?;
        self.store_decision_outcome(outcome);
        Ok(Payment::ByHand)
    }

    pub(crate) fn advance_paid_action(
        &mut self,
        seat: usize,
    ) -> Result<DecisionOutcome, DecisionError> {
        let asked = self.pending_cast.as_ref().and_then(|pending| {
            let Decision::Special { group_id, special } = pending.action.as_ref()?.decision else {
                return None;
            };
            let (costs, source_name, least_x) = match special {
                SpecialActionKind::TurnFaceUp { cost } => (
                    self.turn_up_costs(group_id).into_iter().nth(cost)?.costs,
                    FACE_DOWN_NAME_SENTENCE_START.to_string(),
                    0,
                ),
                SpecialActionKind::Suspend { option } => {
                    let card = self.players[seat].hand.find(group_id)?;
                    (
                        self.suspend_options(card, seat)
                            .into_iter()
                            .nth(option)?
                            .cost,
                        self.public_object_name(&card.state),
                        super::suspend::LEAST_X,
                    )
                }
                SpecialActionKind::Plot { option } => {
                    let (card, _) = self.plottable_card(seat, group_id)?;
                    (
                        self.plot_costs(card, seat).into_iter().nth(option)?,
                        self.public_object_name(&card.state),
                        0,
                    )
                }
                _ => return None,
            };
            Some((
                group_id,
                costs,
                source_name,
                least_x,
                pending.x_value.clone(),
            ))
        });
        let Some((permanent, costs, source_name, least_x, x)) = asked else {
            return self.continue_payment();
        };
        let asker = Asker {
            source_name,
            ..Asker::default()
        };
        let mana = mana_part(&costs);
        if mana.x > 0 && x.is_none() {
            return Ok(DecisionOutcome::Ask(DecisionRequest::ChooseX {
                seat,
                spell_group_id: permanent,
                min: Qty::from(u64::from(least_x)),
                max: None,
                cancellable: true,
                source_name: asker.source_name,
                text: asker.text,
                pays_life: false,
                assists: None,
            }));
        }
        let x = x.and_then(|x| x.to_i64()).unwrap_or(0).max(0);
        let mana = mana.apply_x(u32::try_from(x).unwrap_or(u32::MAX));
        let question = self.settle_cast_keyword_cost(
            &queued_costs(&costs),
            &KeywordCostPayer {
                seat,
                source: Some(permanent),
                asking: permanent,
                spends_source: false,
                other_mana: mana.clone(),
                cancellable: true,
                asker: &asker,
            },
        )?;
        if let Some(request) = question {
            return Ok(DecisionOutcome::Ask(request));
        }
        let auto = mana != ManaCost::default() && self.can_auto_pay(seat, &mana, None);
        if auto {
            self.auto_pay_mana(seat, &mana, &[])?;
        }
        if let Some(pending) = self.pending_cast.as_mut() {
            pending.cost = if auto { ManaCost::default() } else { mana };
        }
        self.continue_payment()
    }
}
