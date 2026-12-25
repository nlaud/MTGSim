use crate::continuous::EffectId;
use crate::game::Game;
use crate::qty::Qty;
use crate::resolution::{ResolutionContext, StepResult};
use crate::triggers::DelayedTrigger;
use crate::zone::ZoneId;
use mtg_ir::CopiableValues;
use mtg_ir::continuous::{ContinuousModification, EffectDuration};
use mtg_ir::effect::{Effect, TokenOfSource};
use mtg_ir::keyword::KeywordId;
use mtg_ir::mana::Color;
use mtg_ir::trigger::{PlayerFilter, StepPattern, Trigger, TriggeredAbility};

const ETERNALIZED_SIZE: i32 = 4;

fn as_zombie(copy: &mut CopiableValues, color: Color) {
    copy.colors = vec![color];
    copy.mana_cost = None;
    if !copy.subtypes.iter().any(|subtype| subtype == "Zombie") {
        copy.subtypes.push("Zombie".to_string());
    }
}

fn sacrifice_at_the_end_step(encored: EffectId) -> TriggeredAbility {
    TriggeredAbility {
        trigger: Trigger::Phase {
            step: StepPattern::BeginningOfEndStep,
            whose: PlayerFilter::Any,
        },
        effects: vec![Effect::SacrificeEncored(encored.0)],
        optional: false,
        intervening_if: None,
        limit: None,
        functions_in: None,
    }
}

pub(super) fn sacrifices_the_tokens(trigger: &TriggeredAbility) -> bool {
    matches!(trigger.effects.as_slice(), [Effect::SacrificeEncored(_)])
}

impl Game {
    pub(crate) fn token_of_source(
        &mut self,
        kind: TokenOfSource,
        controller: usize,
        context: &ResolutionContext,
        step_res: &mut StepResult,
    ) {
        let Some(card) = context
            .source_snapshot
            .as_ref()
            .map(|snapshot| snapshot.state.clone())
        else {
            return;
        };
        let change = |copy: &mut mtg_ir::CopiableValues| match kind {
            TokenOfSource::Embalmed => as_zombie(copy, Color::White),
            TokenOfSource::Eternalized => {
                as_zombie(copy, Color::Black);
                copy.power = Some(ETERNALIZED_SIZE);
                copy.toughness = Some(ETERNALIZED_SIZE);
            }
            TokenOfSource::Encored => {}
        };
        let mut copy = self.copiable_values_of_card(&card);
        change(&mut copy);
        let mut from = self.copied_card(&card);
        if let Some(other) = &mut from.other_face {
            change(&mut other.values);
        }
        if kind != TokenOfSource::Encored {
            self.create_tokens_from_copiable(controller, from, copy, Qty::ONE, context, step_res);
            return;
        }
        for opponent in 0..self.players.len() {
            if opponent == controller || self.players[opponent].lost {
                continue;
            }
            let first = step_res.objects.len();
            self.create_tokens_from_copiable(
                controller,
                from.clone(),
                copy.clone(),
                Qty::ONE,
                context,
                step_res,
            );
            let tokens: Vec<_> = step_res.objects[first..]
                .iter()
                .map(|token| token.group_id)
                .collect();
            self.apply_effect_to_objects(
                &tokens,
                ContinuousModification::AttacksPlayerIfAble(opponent),
                EffectDuration::UntilEndOfTurn,
                context.source,
                controller,
            );
        }
        let tokens: Vec<_> = step_res
            .objects
            .iter()
            .map(|token| token.group_id)
            .collect();
        let Some(encored) = self.apply_effect_to_objects(
            &tokens,
            ContinuousModification::AddKeyword(KeywordId::Haste),
            EffectDuration::Indefinite,
            context.source,
            controller,
        ) else {
            return;
        };
        self.sacrifice_marked_at_the_end_step(encored, controller, context);
    }

    pub(crate) fn sacrifice_marked_at_the_end_step(
        &mut self,
        mark: EffectId,
        controller: usize,
        context: &ResolutionContext,
    ) {
        let id = self.gen_group_id().0;
        self.delayed_triggers.push(DelayedTrigger {
            object: self
                .snapshot_object(context.source_permanent(), ZoneId::Battlefield)
                .map(Box::new)
                .or_else(|| context.source_snapshot.clone().map(Box::new)),
            id,
            source: context.source_permanent(),
            controller,
            ability: sacrifice_at_the_end_step(mark),
            one_shot: true,
            until_end_of_turn: false,
            x_value: None,
            granter: None,
        });
    }

    pub(crate) fn sacrifice_encored(&mut self, encored: u64, controller: usize) {
        let tokens: Vec<_> = self
            .battlefield
            .groups
            .iter()
            .filter(|group| {
                group.state.applied_effects.contains(&EffectId(encored))
                    && self.effective_controller(group) == controller
            })
            .map(|group| (group.id, group.qty.clone()))
            .collect();
        for (token, qty) in tokens {
            self.sacrifice_permanent(token, &qty);
        }
    }
}
