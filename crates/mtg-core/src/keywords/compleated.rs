use crate::decision::{Decision, DecisionError};
use crate::game::{DecisionOutcome, Game, PendingCast};
use crate::mana_payment::PHYREXIAN_LIFE;
use crate::object::ObjectState;
use crate::qty::Qty;
use mtg_ir::keyword::KeywordId;
use mtg_ir::mana::{ManaColor, ManaCost};

const LOYALTY_FOR_EACH_SYMBOL: u32 = 2;

pub(crate) fn loyalty_entered_with(
    keywords: &[KeywordId],
    state: &ObjectState,
    printed: i32,
) -> Qty {
    let missing = if keywords.contains(&KeywordId::Compleated) {
        state.phyrexian_paid_with_life * LOYALTY_FOR_EACH_SYMBOL
    } else {
        0
    };
    Qty::from((i64::from(printed) - i64::from(missing)).max(0))
}

impl Game {
    pub(crate) fn note_symbols_paid_with_life(&mut self, life: u32) {
        if life > 0
            && let Some(pending) = &mut self.pending_cast
        {
            pending.phyrexian_paid_with_life += life / PHYREXIAN_LIFE;
        }
    }

    fn after_paying_with_life(&self, pending: &PendingCast, color: ManaColor) -> Option<Game> {
        let rest = without_symbol(&pending.cost, color)?;
        let life = Qty::from(i64::from(PHYREXIAN_LIFE));
        if self.players[pending.seat].life < life {
            return None;
        }
        let mut after = self.clone();
        after.note_symbols_paid_with_life(PHYREXIAN_LIFE);
        after.pay_life(pending.seat, &life);
        if !after.can_afford_pending(pending, &rest) {
            return None;
        }
        if let Some(pending) = after.pending_cast.as_mut() {
            pending.cost = rest;
        }
        Some(after)
    }

    pub(crate) fn symbols_payable_with_life(&self, pending: &PendingCast) -> Vec<ManaColor> {
        let mut colors: Vec<ManaColor> = Vec::new();
        for color in &pending.cost.phyrexian {
            if !colors.contains(color) {
                colors.push(*color);
            }
        }
        colors.retain(|color| self.after_paying_with_life(pending, *color).is_some());
        colors
    }

    pub(crate) fn apply_pay_symbol_with_life(
        &mut self,
        color: ManaColor,
    ) -> Result<DecisionOutcome, DecisionError> {
        let after = self
            .pending_cast
            .as_ref()
            .and_then(|pending| self.after_paying_with_life(pending, color))
            .ok_or_else(|| {
                DecisionError::InvalidDecision("That symbol cannot be paid with life".to_string())
            })?;
        *self = after;
        let outcome = self.continue_payment()?;
        self.decision_log
            .push(Decision::PaySymbolWithLife { color });
        Ok(outcome)
    }
}

fn without_symbol(cost: &ManaCost, color: ManaColor) -> Option<ManaCost> {
    let place = cost.phyrexian.iter().position(|kind| *kind == color)?;
    let mut rest = cost.clone();
    rest.phyrexian.remove(place);
    Some(rest)
}
