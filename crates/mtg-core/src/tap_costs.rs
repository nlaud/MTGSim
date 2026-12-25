use crate::decision::{DecisionRequest, PermanentPickPurpose};
use crate::game::Game;
use crate::keyword_costs::{KeywordCostAnswers, KeywordCostPayer, fixed_count, one_of_each};
use crate::object::GroupId;
use crate::qty::Qty;
use mtg_ir::cost::Cost;
use mtg_ir::filter::Filter;
use mtg_ir::obj_ref::Value;

fn total(one: &Value, other: &Value) -> Option<Value> {
    match (one, other) {
        (Value::Fixed(one), Value::Fixed(other)) => Some(Value::Fixed(one + other)),
        _ => None,
    }
}

fn together(one: &Cost, other: &Cost) -> Option<Cost> {
    match (one, other) {
        (Cost::PayLife(one), Cost::PayLife(other)) => total(one, other).map(Cost::PayLife),
        (Cost::DiscardCard(one), Cost::DiscardCard(other)) => {
            total(one, other).map(Cost::DiscardCard)
        }
        (
            Cost::PayPlayerCounters { kind, count },
            Cost::PayPlayerCounters {
                kind: same,
                count: other,
            },
        ) if kind == same => {
            total(count, other).map(|count| Cost::PayPlayerCounters { kind: *kind, count })
        }
        (
            Cost::Sacrifice { filter, count },
            Cost::Sacrifice {
                filter: same,
                count: other,
            },
        ) if filter == same => total(count, other).map(|count| Cost::Sacrifice {
            filter: filter.clone(),
            count,
        }),
        (
            Cost::TapUntapped { filter, count },
            Cost::TapUntapped {
                filter: same,
                count: other,
            },
        ) if filter == same => total(count, other).map(|count| Cost::TapUntapped {
            filter: filter.clone(),
            count,
        }),
        _ => None,
    }
}

pub(crate) fn costs_paid_together(costs: Vec<Cost>) -> Vec<Cost> {
    let mut merged: Vec<Cost> = Vec::new();
    for cost in costs {
        let sum = merged
            .iter()
            .enumerate()
            .find_map(|(at, earlier)| Some((at, together(earlier, &cost)?)));
        match sum {
            Some((at, sum)) => merged[at] = sum,
            None => merged.push(cost),
        }
    }
    merged
}

impl Game {
    fn untapped_for_cost(
        &self,
        payer: &KeywordCostPayer,
        filter: &Filter,
        picked: &[GroupId],
    ) -> Vec<(GroupId, usize)> {
        let picked = one_of_each(picked);
        self.sacrifice_options(payer.seat, payer.asking, filter)
            .into_iter()
            .filter_map(|(id, qty)| {
                let group = self.battlefield.find(id)?;
                let own = usize::from(payer.spends_source && payer.source == Some(id));
                let taken = picked
                    .iter()
                    .find(|(pile, _)| *pile == id)
                    .map_or(0, |(_, taken)| taken.to_usize().unwrap_or(usize::MAX));
                let still_untapped = group.qty.to_usize().unwrap_or(usize::MAX) - own;
                let left = qty
                    .to_usize()
                    .unwrap_or(usize::MAX)
                    .min(still_untapped)
                    .saturating_sub(taken);
                (!group.state.tapped && left > 0).then_some((id, left))
            })
            .collect()
    }

    fn mana_left_without(&self, payer: &KeywordCostPayer, tapped: &[GroupId]) -> bool {
        if payer.other_mana.is_empty() {
            return true;
        }
        let mut after = self.clone();
        for permanent in tapped {
            after.tap_one(*permanent);
        }
        after.can_afford(payer.seat, &payer.other_mana)
    }

    fn tap_choices(
        &self,
        payer: &KeywordCostPayer,
        filter: &Filter,
        picked: &[GroupId],
    ) -> Vec<(GroupId, usize)> {
        self.untapped_for_cost(payer, filter, picked)
            .into_iter()
            .filter(|(id, _)| {
                let with: Vec<GroupId> = picked.iter().copied().chain([*id]).collect();
                self.mana_left_without(payer, &with)
            })
            .collect()
    }

    pub(crate) fn can_tap_for_cost(
        &self,
        payer: &KeywordCostPayer,
        filter: &Filter,
        count: usize,
    ) -> bool {
        let available = self
            .untapped_for_cost(payer, filter, &[])
            .iter()
            .fold(0usize, |sum, (_, copies)| sum.saturating_add(*copies));
        if available < count {
            return false;
        }
        if payer.other_mana.is_empty() {
            return true;
        }
        let mut picked = Vec::new();
        while picked.len() < count {
            match self.tap_choices(payer, filter, &picked).first() {
                Some((next, _)) => picked.push(*next),
                None => return false,
            }
        }
        true
    }

    pub(crate) fn next_tap_question(
        &self,
        payer: &KeywordCostPayer,
        answers: &mut KeywordCostAnswers,
        filter: &Filter,
        count: &Value,
    ) -> Option<DecisionRequest> {
        answers.returns.extend(answers.permanent.take());
        let wanted = fixed_count(count).saturating_sub(answers.returns.len());
        if wanted == 0 {
            return None;
        }
        let options = self.tap_choices(payer, filter, &answers.returns);
        let available = options
            .iter()
            .fold(0usize, |sum, (_, copies)| sum.saturating_add(*copies));
        if options.len() <= 1 || available <= wanted {
            answers.returns.extend(
                options
                    .iter()
                    .flat_map(|(id, copies)| std::iter::repeat_n(*id, *copies))
                    .take(wanted),
            );
            return None;
        }
        Some(payer.permanent_request(
            PermanentPickPurpose::Tap {
                count: u32::try_from(wanted).unwrap_or(u32::MAX),
            },
            options.into_iter().map(|(id, _)| id).collect(),
        ))
    }

    pub(crate) fn tap_one(&mut self, permanent: GroupId) {
        if let Some(tapped) =
            self.modify_battlefield_state(permanent, &Qty::ONE, |state| state.tapped = true)
        {
            self.emit_becomes_tapped(tapped, Qty::ONE);
        }
    }

    pub(crate) fn tap_for_cost(
        &mut self,
        permanents: Vec<GroupId>,
        source: GroupId,
        source_now: GroupId,
    ) {
        for permanent in permanents {
            let left_pile = permanent == source
                && self
                    .battlefield
                    .find(source)
                    .is_none_or(|group| group.state.tapped);
            self.tap_one(if left_pile { source_now } else { permanent });
        }
    }

    /// The costs of an activation were chosen before its targets. When the pile `pile` lost
    /// `target` and is now too small for the permanents named from it, the target pays for one.
    pub(crate) fn pay_with_target_that_left(&mut self, pile: GroupId, target: GroupId) {
        let left = self
            .battlefield
            .find(pile)
            .map_or(Qty::ZERO, |group| group.qty.clone());
        if let Some(sacrifices) = &mut self.activation_sacrifice
            && let Some((_, named)) = sacrifices.iter_mut().find(|(id, _)| *id == pile)
            && *named > left
        {
            *named -= &Qty::ONE;
            sacrifices.push((target, Qty::ONE));
            sacrifices.retain(|(_, qty)| qty.is_positive());
        }
        let returns = &mut self.activation_keyword_cost.returns;
        let named = returns.iter().filter(|id| **id == pile).count();
        if Qty::from(named as u64) > left
            && let Some(last) = returns.iter().rposition(|id| *id == pile)
        {
            returns[last] = target;
        }
    }
}
