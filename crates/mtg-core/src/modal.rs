use crate::decision::{Decision, DecisionError, DecisionRequest};
use crate::game::{Game, PendingCast};
use crate::keywords::Source;
use crate::object::GroupId;
use crate::triggers::PendingTrigger;
use mtg_ir::card_face::CardFace;
use mtg_ir::effect::Effect;
use mtg_ir::mana::ManaCost;
use mtg_ir::mode::{ModeChooser, ModeSelection, Modes};
use mtg_ir::trigger::Condition;

#[allow(clippy::too_many_arguments)]
pub fn mode_choice_error(
    mode_count: usize,
    min_modes: usize,
    max_modes: usize,
    legal_modes: &[usize],
    allow_repeat: bool,
    pawprint_budget: Option<u32>,
    mode_pawprints: &[u32],
    chosen: &[usize],
) -> Option<String> {
    if chosen.len() < min_modes || chosen.len() > max_modes {
        return Some(format!(
            "Invalid number of modes: got {}, expected between {min_modes} and {max_modes}",
            chosen.len()
        ));
    }
    for (i, m) in chosen.iter().enumerate() {
        if *m >= mode_count {
            return Some(format!("Mode {m} does not exist"));
        }
        if !allow_repeat && chosen[..i].contains(m) {
            return Some(format!("Mode {m} is chosen twice"));
        }
        if !legal_modes.contains(m) {
            return Some(format!("Mode {m} has no legal target"));
        }
    }
    if let Some(budget) = pawprint_budget {
        let total: u32 = chosen
            .iter()
            .map(|m| mode_pawprints.get(*m).copied().unwrap_or(0))
            .sum();
        if total > budget {
            return Some(format!(
                "The modes add up to {total} pawprints, the most is {budget}"
            ));
        }
    }
    None
}

impl DecisionRequest {
    pub fn allows_modes(&self, chosen: &[usize]) -> bool {
        match self {
            DecisionRequest::ChooseModes {
                min_modes,
                max_modes,
                modes,
                legal_modes,
                allow_repeat,
                pawprint_budget,
                mode_pawprints,
                ..
            } => mode_choice_error(
                modes.len(),
                *min_modes,
                *max_modes,
                legal_modes,
                *allow_repeat,
                *pawprint_budget,
                mode_pawprints,
                chosen,
            )
            .is_none(),
            _ => false,
        }
    }
}

impl Game {
    pub(crate) fn mode_request(
        &self,
        seat: usize,
        spell_group_id: GroupId,
        modes: &Modes,
        instead: bool,
        cancellable: bool,
        source: Option<Source>,
    ) -> DecisionRequest {
        let (min_modes, max_modes) = modes.min_max_for(instead);
        let pawprint_budget = match modes.selection_for(instead) {
            ModeSelection::Pawprints(n) => Some(n),
            _ => None,
        };
        let mode_pawprints = if modes.modes.iter().any(|m| m.pawprints > 0) {
            modes.modes.iter().map(|m| m.pawprints).collect()
        } else {
            Vec::new()
        };
        let mode_costs = if modes.modes.iter().any(|m| !m.costs.is_empty()) {
            modes
                .modes
                .iter()
                .map(|m| {
                    m.costs
                        .iter()
                        .filter_map(|c| match c {
                            mtg_ir::cost::Cost::Mana(mc) => Some(mc.to_string()),
                            _ => None,
                        })
                        .collect::<String>()
                })
                .collect()
        } else {
            Vec::new()
        };
        DecisionRequest::ChooseModes {
            seat,
            spell_group_id,
            min_modes,
            max_modes,
            modes: modes.modes.iter().map(|m| m.description.clone()).collect(),
            legal_modes: self.legal_mode_indices(seat, modes, source),
            cancellable,
            allow_repeat: modes.allow_repeat,
            pawprint_budget,
            mode_pawprints,
            mode_costs,
            escalate: Vec::new(),
        }
    }

    pub(crate) fn chooses_other_modes(&self, modes: &Modes, pending: &PendingCast) -> bool {
        modes
            .instead
            .as_ref()
            .is_some_and(|other| match &other.condition {
                Condition::WasKicked { times, .. } => pending.times_kicked() >= *times,
                Condition::WasCastFor(keyword) => pending.was_cast_for(*keyword),
                condition => self.evaluate_condition_from(
                    condition,
                    pending.seat,
                    Some(pending.spell_group_id),
                    &crate::events::TriggerContext::default(),
                ),
            })
    }

    pub(crate) fn chosen_mode_costs(
        modes: &Modes,
        chosen: &[usize],
    ) -> Option<mtg_ir::mana::ManaCost> {
        let mut total: Option<mtg_ir::mana::ManaCost> = None;
        for idx in chosen {
            let Some(mode) = modes.modes.get(*idx) else {
                continue;
            };
            for cost in &mode.costs {
                if let mtg_ir::cost::Cost::Mana(mc) = cost {
                    total = Some(match total {
                        Some(t) => t.add(mc),
                        None => mc.clone(),
                    });
                }
            }
        }
        total
    }

    pub(crate) fn with_payable_modes(
        &self,
        mut request: DecisionRequest,
        pending: &PendingCast,
        modes: &Modes,
    ) -> DecisionRequest {
        if let DecisionRequest::ChooseModes { legal_modes, .. } = &mut request {
            legal_modes.retain(|mode| {
                let form = PendingCast {
                    chosen_modes: vec![*mode],
                    ..pending.clone()
                };
                Self::chosen_mode_costs(modes, &[*mode]).is_none()
                    || self
                        .pending_spell_cost(&form, 0)
                        .is_some_and(|cost| self.can_afford_pending(&form, &cost))
            });
        }
        request
    }

    pub(crate) fn least_mode_costs(
        &self,
        seat: usize,
        card: GroupId,
        face: &CardFace,
    ) -> Vec<ManaCost> {
        let priced = face
            .modal_modes()
            .filter(|modes| modes.modes.iter().any(|mode| !mode.costs.is_empty()));
        let Some(modes) = priced else {
            return vec![ManaCost::default()];
        };
        self.legal_mode_indices(seat, modes, Some(Source::spell(card, face)))
            .into_iter()
            .map(|mode| Self::chosen_mode_costs(modes, &[mode]).unwrap_or_default())
            .collect()
    }

    fn mode_chooser_seat(&self, controller: usize, chooser: ModeChooser) -> usize {
        if chooser == ModeChooser::Controller {
            return controller;
        }
        let count = self.players.len();
        (1..count)
            .map(|d| (controller + d) % count)
            .find(|s| !self.players[*s].lost)
            .unwrap_or(controller)
    }

    pub(crate) fn begin_modal_trigger(&mut self, pt: PendingTrigger) -> Option<DecisionRequest> {
        let Some(modes) = pt.ability.effects.iter().find_map(|e| match e {
            Effect::Modal(m) => Some(m.clone()),
            _ => None,
        }) else {
            return self.process_pending_triggers_apnap();
        };
        let source = Some(Source::ability_of(pt.source_group_id));
        let legal = self.legal_mode_indices(pt.controller, &modes, source);
        if legal.is_empty() {
            return self.process_pending_triggers_apnap();
        }
        let chooser = self.mode_chooser_seat(pt.controller, modes.chooser);
        let instead = modes.instead.as_ref().is_some_and(|other| {
            self.evaluate_condition_from(
                &other.condition,
                pt.controller,
                Some(pt.source_group_id),
                &pt.trigger_context,
            )
        });
        let mut req =
            self.mode_request(chooser, pt.source_group_id, &modes, instead, false, source);
        if let DecisionRequest::ChooseModes { legal_modes, .. } = &mut req {
            *legal_modes = legal;
        }
        self.pending_modal_trigger = Some(pt);
        self.pending_request = Some(req.clone());
        Some(req)
    }

    pub(crate) fn finish_modal_trigger(&mut self, chosen: Vec<usize>) -> Result<(), DecisionError> {
        let Some(mut pt) = self.pending_modal_trigger.take() else {
            return Err(DecisionError::InvalidDecision(
                "No modal trigger is waiting for modes".to_string(),
            ));
        };
        let modes = pt.ability.effects.iter().find_map(|e| match e {
            Effect::Modal(m) => Some(m.clone()),
            _ => None,
        });
        self.decision_log.push(Decision::ChooseModes {
            modes: chosen.clone(),
        });
        self.pending_request = None;
        if let Some(modes) = modes
            && !chosen.is_empty()
        {
            self.note_dilemma(pt.controller);
            let mut effects = Vec::new();
            for idx in &chosen {
                if let Some(mode) = modes.modes.get(*idx) {
                    effects.extend(mode.effects.iter().cloned());
                }
            }
            pt.ability.effects = effects;
            pt.ordered = true;
            self.pending_triggers.push(pt);
        }
        self.pending_request = self.process_pending_triggers_apnap();
        Ok(())
    }
}
