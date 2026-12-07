//! Dividing an amount among the targets of a spell as it is cast (rule 601.2d).

use crate::decision::{Decision, DecisionError, DecisionRequest};
use crate::game::Game;
use crate::resolution::ResolutionContext;
use mtg_ir::Effect;
use mtg_ir::card_face::CardFace;

impl Game {
    /// The question that divides the amount of the spell being cast among its chosen targets,
    /// when the spell has such an amount and the player has not divided it yet. Each target
    /// receives at least 1 of it.
    pub(crate) fn division_request(
        &self,
        seat: usize,
        face: &CardFace,
        source_name: String,
        text: String,
    ) -> Option<DecisionRequest> {
        let pending = self.pending_cast.as_ref()?;
        if !pending.division.is_empty() || pending.activation.is_some() {
            return None;
        }
        let amount = face
            .spell_effects()
            .iter()
            .find_map(|effect| match effect {
                Effect::DealDamageDivided { amount, .. } => Some(amount),
                _ => None,
            })?;
        let mut context = ResolutionContext::new(pending.spell_group_id, Vec::new());
        context.x_value = pending.x_value.clone();
        let total = self
            .eval_context_value(amount, &context)
            .to_i64()
            .unwrap_or(0)
            .max(0) as u32;
        Some(DecisionRequest::ChooseDivision {
            seat,
            spell_group_id: pending.spell_group_id,
            total,
            targets: pending.chosen_targets.clone(),
            cancellable: true,
            source_name,
            text,
        })
    }

    pub(crate) fn apply_choose_division(&mut self, parts: Vec<u32>) -> Result<(), DecisionError> {
        let Some(DecisionRequest::ChooseDivision {
            seat,
            total,
            targets,
            ..
        }) = self.pending_request.as_ref()
        else {
            return Err(DecisionError::InvalidDecision(
                "Not dividing an amount".to_string(),
            ));
        };
        let (seat, total, count) = (*seat, *total, targets.len());
        if parts.len() != count {
            return Err(DecisionError::InvalidDecision(
                "One part is needed for each target".to_string(),
            ));
        }
        if parts.contains(&0) {
            return Err(DecisionError::InvalidDecision(
                "Each target must receive at least 1".to_string(),
            ));
        }
        if parts.iter().sum::<u32>() != total {
            return Err(DecisionError::InvalidDecision(
                "The parts must add up to the divided amount".to_string(),
            ));
        }
        if let Some(pending) = self.pending_cast.as_mut() {
            pending.division = parts.clone();
        }
        self.decision_log.push(Decision::ChooseDivision { parts });
        self.advance_cast(seat)
    }
}

/// A legal division of `total` among `count` targets, as even as it can be, or `None` when
/// there is not enough to give each target 1 (rule 601.2d).
pub fn even_division(total: u32, count: usize) -> Option<Vec<u32>> {
    let count_u32 = u32::try_from(count).ok()?;
    if count_u32 == 0 || total < count_u32 {
        return None;
    }
    let (base, extra) = (total / count_u32, (total % count_u32) as usize);
    Some((0..count).map(|i| base + u32::from(i < extra)).collect())
}
