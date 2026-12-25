use crate::game::Game;
use crate::object::TargetChoice;
use crate::qty::Qty;
use crate::resolution::{ResolutionContext, StepResult};
use mtg_ir::card_type::CardType;
use mtg_ir::effect::Effect;
use mtg_ir::filter::Filter;
use mtg_ir::target::TargetFilter;

fn equips_planeswalker(filter: &TargetFilter) -> bool {
    let asked = Filter::HasType(CardType::Planeswalker);
    match filter {
        TargetFilter::Permanent(Filter::And(parts)) => parts.contains(&asked),
        TargetFilter::Permanent(filter) => *filter == asked,
        _ => false,
    }
}

impl Game {
    pub(crate) fn action_attach(
        &mut self,
        eff: &Effect,
        controller: usize,
        context: &mut ResolutionContext,
        _step_res: &mut StepResult,
    ) {
        let Effect::Attach { target } = eff else {
            return;
        };
        if let Some(TargetChoice::Object(target_gid)) = context.current_targets.first().cloned() {
            if let Some(target_group) = self.battlefield.find(target_gid) {
                let chars = self.compute_characteristics(target_group);
                let source_gid = context
                    .source_snapshot
                    .as_ref()
                    .map(|s| s.old_group_id)
                    .unwrap_or(context.source);
                let fortification = self.battlefield.find(source_gid).is_some_and(|g| {
                    self.compute_characteristics(g)
                        .subtypes
                        .iter()
                        .any(|s| s.eq_ignore_ascii_case("Fortification"))
                });
                let is_creature = self.battlefield.find(source_gid).is_some_and(|g| {
                    self.compute_characteristics(g)
                        .card_types
                        .contains(&CardType::Creature)
                        && !self.can_be_reconfigured(g)
                });
                if is_creature || target_gid == source_gid {
                    return;
                }
                let wanted = if fortification {
                    CardType::Land
                } else if equips_planeswalker(&target.filter) {
                    CardType::Planeswalker
                } else {
                    CardType::Creature
                };
                if chars.card_types.contains(&wanted) && chars.controller == controller {
                    self.set_attachment(source_gid, &Qty::ONE, Some(target_gid));
                }
            }
        }
    }

    pub(crate) fn action_attach_created_token(
        &mut self,
        eff: &Effect,
        _controller: usize,
        context: &mut ResolutionContext,
        _step_res: &mut StepResult,
    ) {
        let Effect::AttachCreatedToken { .. } = eff else {
            return;
        };
        let (Some(token), Some(TargetChoice::Object(target_gid))) = (
            self.last_created_token.take(),
            context.current_targets.first().cloned(),
        ) else {
            return;
        };
        if self.battlefield.find(target_gid).is_some() {
            self.set_attachment(token, &Qty::ONE, Some(target_gid));
        }
    }

    pub(crate) fn attach_to_created_token(&mut self, context: &ResolutionContext) {
        let Some(token) = self.last_created_token.take() else {
            return;
        };
        let source = context.source_permanent();
        let source_is_a_creature = self.battlefield.find(source).is_some_and(|group| {
            self.with_characteristics(group, |c| c.card_types.contains(&CardType::Creature))
        });
        let token_is_a_creature = self.battlefield.find(token).is_some_and(|group| {
            self.with_characteristics(group, |c| c.card_types.contains(&CardType::Creature))
        });
        if token_is_a_creature && !source_is_a_creature {
            self.set_attachment(source, &Qty::ONE, Some(token));
        }
    }

    pub(crate) fn action_unattach(
        &mut self,
        eff: &Effect,
        _controller: usize,
        context: &mut ResolutionContext,
        _step_res: &mut StepResult,
    ) {
        let Effect::Unattach = eff else {
            return;
        };
        let source_gid = context
            .source_snapshot
            .as_ref()
            .map(|s| s.old_group_id)
            .unwrap_or(context.source);
        self.set_attachment(source_gid, &Qty::ONE, None);
    }
}
