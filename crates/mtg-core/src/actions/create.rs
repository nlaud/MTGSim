//! Create (rule 701.7), for tokens and token copies.

use crate::game::Game;
use crate::object::{ObjectKind, TargetChoice};
use crate::resolution::predefined_artifact_token;
use crate::resolution::{ResolutionContext, StepResult};
use mtg_ir::card_type::CardType;
use mtg_ir::effect::Effect;
use mtg_ir::obj_ref::Value;

impl Game {
    pub(crate) fn action_create_token(
        &mut self,
        eff: &Effect,
        controller: usize,
        context: &mut ResolutionContext,
        step_res: &mut StepResult,
    ) {
        let Effect::CreateToken {
            count,
            power,
            toughness,
            colors,
            subtypes,
            card_types,
            keywords,
            abilities,
            player,
        } = eff
        else {
            return;
        };
        let cnt = &self.eval_context_value(count, context) * &context.batch_qty;
        let recipients = self.eval_context_player(player, controller, context);
        // A Treasure, Food or Clue is a noncreature artifact with its own ability
        // (rules 111.10a to 111.10c), whatever else the effect says about it.
        let predefined = predefined_artifact_token(subtypes);
        for p in recipients {
            let token_def = crate::catalog::TokenDef {
                // A token is named for its subtypes (rule 111.4).
                name: if subtypes.is_empty() {
                    format!("{power}/{toughness}")
                } else {
                    subtypes.join(" ")
                },
                card_types: if predefined.is_some() {
                    vec![CardType::Artifact]
                } else if card_types.is_empty() {
                    vec![CardType::Creature]
                } else {
                    card_types.clone()
                },
                supertypes: Vec::new(),
                subtypes: subtypes.clone(),
                colors: if predefined.is_some() {
                    Vec::new()
                } else {
                    colors.clone()
                },
                power: predefined.is_none().then_some(*power),
                toughness: predefined.is_none().then_some(*toughness),
                keywords: keywords.clone(),
                abilities: match &predefined {
                    Some(ability) => vec![ability.clone()],
                    None => abilities.clone(),
                },
                mana_cost: None,
                source: context
                    .source_snapshot
                    .as_ref()
                    .and_then(|snap| match &snap.state.kind {
                        ObjectKind::Card(card_id) => Some(card_id.clone()),
                        ObjectKind::Token(_) => None,
                        ObjectKind::Ability(ab) => ab.source_card_id.clone(),
                    }),
                copy_art: None,
            };
            let ev_start = self.game_events.len();
            self.apply_and_execute_event(crate::replacement::PendingEvent::CreateTokens {
                seat: p,
                definition: token_def,
                qty: cnt.clone(),
            });
            for ev in &self.game_events[ev_start..] {
                if let crate::events::GameEventKind::TokenCreated { object, .. } = ev.kind
                    && let Some(g) = self.battlefield.find(object)
                {
                    step_res.objects.push(crate::resolution::StepResultItem {
                        group_id: object,
                        qty: ev.qty.clone(),
                        snapshot: crate::zone::ObjectSnapshot {
                            old_group_id: object,
                            state: g.state.clone(),
                            zone: crate::zone::ZoneId::Battlefield,
                            types: None,
                        },
                    });
                }
            }
        }
    }

    pub(crate) fn action_create_token_copy(
        &mut self,
        eff: &Effect,
        controller: usize,
        context: &mut ResolutionContext,
        step_res: &mut StepResult,
    ) {
        let Effect::CreateTokenCopy {
            target: _,
            count,
            exceptions,
            player,
        } = eff
        else {
            return;
        };
        let cnt = self.eval_context_value(count, context);
        let total_cnt = &cnt * &context.batch_qty;
        let recipients = self.eval_context_player(player, controller, context);
        let target_gid = context.current_targets.first().and_then(|t| match t {
            TargetChoice::Object(gid) => Some(*gid),
            _ => None,
        });
        if let Some(tgid) = target_gid {
            if let Some(copiable) = self.copiable_values_of(tgid) {
                let copied_art = self.art_source_of_object(tgid);
                let mut final_copiable = copiable;
                for ex in exceptions {
                    match ex {
                        mtg_ir::ContinuousModification::AddKeyword(kw) => {
                            if !final_copiable.keywords.contains(kw) {
                                final_copiable.keywords.push(*kw);
                            }
                        }
                        mtg_ir::ContinuousModification::AddType(t) => {
                            if !final_copiable.card_types.contains(t) {
                                final_copiable.card_types.push(*t);
                            }
                        }
                        mtg_ir::ContinuousModification::SetType(t) => {
                            final_copiable.card_types = vec![*t];
                        }
                        mtg_ir::ContinuousModification::AddSubtype(st) => {
                            if !final_copiable.subtypes.contains(st) {
                                final_copiable.subtypes.push(st.clone());
                            }
                        }
                        mtg_ir::ContinuousModification::AddAbility(ability) => {
                            final_copiable.abilities.push((**ability).clone());
                        }
                        mtg_ir::ContinuousModification::SetPt { power, toughness } => {
                            if let Value::Fixed(p) = power {
                                final_copiable.power = p.to_i64().map(|v| v as i32);
                            }
                            if let Value::Fixed(t) = toughness {
                                final_copiable.toughness = t.to_i64().map(|v| v as i32);
                            }
                        }
                        _ => {}
                    }
                }
                for p in recipients {
                    let token_def = crate::catalog::TokenDef {
                        name: final_copiable.name.clone(),
                        card_types: final_copiable.card_types.clone(),
                        supertypes: final_copiable.supertypes.clone(),
                        subtypes: final_copiable.subtypes.clone(),
                        colors: final_copiable.colors.clone(),
                        power: final_copiable.power,
                        toughness: final_copiable.toughness,
                        keywords: final_copiable.keywords.clone(),
                        abilities: final_copiable.abilities.clone(),
                        mana_cost: final_copiable.mana_cost.clone(),
                        source: context.source_snapshot.as_ref().and_then(|snap| {
                            match &snap.state.kind {
                                ObjectKind::Card(card_id) => Some(card_id.clone()),
                                ObjectKind::Token(_) => None,
                                ObjectKind::Ability(ab) => ab.source_card_id.clone(),
                            }
                        }),
                        copy_art: copied_art.clone().map(Box::new),
                    };
                    let ev_start = self.game_events.len();
                    self.apply_and_execute_event(crate::replacement::PendingEvent::CreateTokens {
                        seat: p,
                        definition: token_def,
                        qty: total_cnt.clone(),
                    });
                    for ev in &self.game_events[ev_start..] {
                        if let crate::events::GameEventKind::TokenCreated { object, .. } = ev.kind
                            && let Some(g) = self.battlefield.find(object)
                        {
                            step_res.objects.push(crate::resolution::StepResultItem {
                                group_id: object,
                                qty: ev.qty.clone(),
                                snapshot: crate::zone::ObjectSnapshot {
                                    old_group_id: object,
                                    state: g.state.clone(),
                                    zone: crate::zone::ZoneId::Battlefield,
                                    types: None,
                                },
                            });
                        }
                    }
                }
            }
        }
    }
}
