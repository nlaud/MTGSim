use crate::ability_text::Asker;
use crate::decision::{Decision, DecisionError, DecisionRequest};
use crate::game::{DecisionOutcome, Game, LogEvent, PendingCast};
use crate::mana_by_hand::SpellToPay;
use crate::object::GroupId;
use crate::qty::Qty;
use mtg_ir::keyword::KeywordId;
use mtg_ir::mana::ManaCost;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Assist {
    Alone,
    Asking { helper: usize },
    Helped { generic: u32 },
}

fn only_generic(generic: u32) -> ManaCost {
    ManaCost {
        generic,
        ..ManaCost::default()
    }
}

fn less_generic(cost: &ManaCost, paid: u32) -> ManaCost {
    ManaCost {
        generic: cost.generic.saturating_sub(paid),
        ..cost.clone()
    }
}

pub(crate) fn less_the_assist(pending: &PendingCast, cost: ManaCost) -> ManaCost {
    match pending.assist {
        Some(Assist::Helped { generic }) => less_generic(&cost, generic),
        _ => cost,
    }
}

impl Game {
    fn assist_was_refused(&self, card: GroupId) -> bool {
        self.refused_assists
            .contains(&(self.turn_number, self.step, card))
    }

    fn most_to_assist(&self, helper: usize, cost: &ManaCost) -> u32 {
        (1..=cost.generic)
            .rev()
            .find(|generic| self.can_auto_pay(helper, &only_generic(*generic), None))
            .unwrap_or(0)
    }

    fn helpers(&self, seat: usize, cost: &ManaCost) -> Vec<(usize, u32)> {
        (0..self.players.len())
            .filter(|helper| *helper != seat && !self.players[*helper].lost)
            .map(|helper| (helper, self.most_to_assist(helper, cost)))
            .filter(|(_, most)| *most > 0)
            .collect()
    }

    pub(crate) fn costs_with_assist(
        &self,
        seat: usize,
        cost: &ManaCost,
        spell: Option<SpellToPay>,
    ) -> Vec<ManaCost> {
        let Some(spell) = spell else {
            return Vec::new();
        };
        let settled = self.pending_cast.as_ref().is_some_and(|pending| {
            pending.spell_group_id == spell.card && pending.assist.is_some()
        });
        if cost.generic == 0
            || settled
            || self.assist_was_refused(spell.card)
            || !self.spell_being_cast_has(seat, spell.state, KeywordId::Assist)
        {
            return Vec::new();
        }
        self.helpers(seat, cost)
            .into_iter()
            .map(|(_, most)| less_generic(cost, most))
            .collect()
    }

    pub(crate) fn assist_request(
        &mut self,
        seat: usize,
        asker: Asker,
        cancellable: bool,
    ) -> Option<DecisionRequest> {
        let pending = self
            .pending_cast
            .clone()
            .filter(|pending| pending.assist.is_none())?;
        let spell = self.pending_cast_spell_state(&pending)?;
        if !self.spell_being_cast_has(seat, &spell, KeywordId::Assist) {
            return None;
        }
        let helpers = self.helpers(seat, &pending.cost);
        if helpers.is_empty() {
            return None;
        }
        let affords = |cost: &ManaCost| {
            let mut alone = self.clone();
            if let Some(cast) = alone.pending_cast.as_mut() {
                cast.assist = Some(Assist::Alone);
            }
            alone.can_afford_pending(&pending, cost)
        };
        let alone = affords(&pending.cost).then_some(seat);
        let options: Vec<usize> = alone
            .into_iter()
            .chain(
                helpers
                    .into_iter()
                    .filter(|(_, most)| affords(&less_generic(&pending.cost, *most)))
                    .map(|(helper, _)| helper),
            )
            .collect();
        Some(DecisionRequest::ChoosePlayer {
            seat,
            options,
            assists: true,
            gift: None,
            cancellable,
            source_name: asker.source_name,
            text: asker.text,
        })
    }

    pub(crate) fn choose_assistant(
        &mut self,
        helper: usize,
    ) -> Result<DecisionOutcome, DecisionError> {
        let Some(DecisionRequest::ChoosePlayer {
            seat,
            options,
            source_name,
            text,
            ..
        }) = self.pending_request.clone()
        else {
            return Err(DecisionError::InvalidDecision(
                "No player choice is pending".into(),
            ));
        };
        if !options.contains(&helper) {
            return Err(DecisionError::InvalidDecision(
                "That player cannot be chosen".into(),
            ));
        }
        let Some(pending) = self.pending_cast.as_mut() else {
            return Err(DecisionError::InvalidDecision("No pending cast".into()));
        };
        let cost = pending.cost.clone();
        let spell_group_id = pending.spell_group_id;
        self.decision_log
            .push(Decision::ChoosePlayer { choice: helper });
        if helper == seat {
            pending.assist = Some(Assist::Alone);
            return self.advance_cast(seat);
        }
        pending.assist = Some(Assist::Asking { helper });
        Ok(DecisionOutcome::Ask(DecisionRequest::ChooseX {
            seat: helper,
            spell_group_id,
            min: Qty::ZERO,
            max: Some(Qty::from(u64::from(self.most_to_assist(helper, &cost)))),
            cancellable: false,
            source_name,
            text,
            pays_life: false,
            assists: Some(seat),
        }))
    }

    pub(crate) fn pay_assist(&mut self, amount: &Qty) -> Result<DecisionOutcome, DecisionError> {
        let generic = amount
            .to_i64()
            .and_then(|amount| u32::try_from(amount).ok())
            .unwrap_or(0);
        let Some((seat, helper)) =
            self.pending_cast
                .as_ref()
                .and_then(|pending| match pending.assist {
                    Some(Assist::Asking { helper }) => Some((pending.seat, helper)),
                    _ => None,
                })
        else {
            return Err(DecisionError::InvalidDecision("No assist is asked".into()));
        };
        if generic > 0 {
            self.auto_pay_mana(helper, &only_generic(generic), &[])?;
            self.note_spell_mana_spent(helper, u64::from(generic));
        }
        if let Some(pending) = self.pending_cast.as_mut() {
            pending.assist = Some(Assist::Helped { generic });
            pending.cost = less_generic(&pending.cost, generic);
        }
        let payable = self
            .pending_cast
            .clone()
            .is_some_and(|pending| self.can_afford_pending(&pending, &pending.cost));
        if payable {
            return self.advance_cast(seat);
        }
        self.refuse_assist(helper, seat)
    }

    fn refuse_assist(
        &mut self,
        helper: usize,
        seat: usize,
    ) -> Result<DecisionOutcome, DecisionError> {
        let card = self
            .pending_cast
            .as_ref()
            .map(|pending| pending.spell_group_id);
        self.restore_cast_checkpoint()?;
        let now = (self.turn_number, self.step);
        self.refused_assists
            .retain(|(turn, step, _)| (*turn, *step) == now);
        self.refused_assists
            .extend(card.map(|card| (now.0, now.1, card)));
        self.log_events.push(LogEvent::Note(format!(
            "Seat {} does not pay enough, so seat {} cannot cast the spell",
            helper + 1,
            seat + 1
        )));
        Ok(DecisionOutcome::Handled)
    }
}
