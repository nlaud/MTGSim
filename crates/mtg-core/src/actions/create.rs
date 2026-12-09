//! Create (rule 701.7), for tokens and token copies.

use crate::game::Game;
use crate::object::{ObjectKind, TargetChoice};
use crate::resolution::predefined_artifact_token;
use crate::resolution::{ResolutionContext, StepResult};
use mtg_ir::card_type::CardType;
use mtg_ir::effect::Effect;
use mtg_ir::obj_ref::Value;

impl Game {
    /// The ids of the groups on the battlefield now.
    fn battlefield_group_ids(&self) -> std::collections::HashSet<crate::object::GroupId> {
        self.battlefield.groups.iter().map(|g| g.id).collect()
    }

    /// Remembers that the tokens that are new on the battlefield were created with this
    /// source, so that "tokens created with this" finds them (rule 607.2c).
    fn mark_created_with(
        &mut self,
        before: &std::collections::HashSet<crate::object::GroupId>,
        source: crate::object::GroupId,
    ) {
        // Only a permanent can be "this" source; a spell on the stack is left out so that
        // batched copies of one spell keep creating one run of tokens.
        if !before.contains(&source) && !self.battlefield.groups.iter().any(|g| g.id == source) {
            return;
        }
        for group in &mut self.battlefield.groups {
            if !before.contains(&group.id) && matches!(group.state.kind, ObjectKind::Token(_)) {
                group.state.put_with = Some(source);
            }
        }
    }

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
            name,
            supertypes,
        } = eff
        else {
            return;
        };
        let cnt = &self.eval_context_value(count, context) * &context.batch_qty;
        let recipients = self.eval_context_player(player, controller, context);
        // A Treasure, Food or Clue is a noncreature artifact with its own ability
        // (rules 111.10a to 111.10c), whatever else the effect says about it.
        let predefined = predefined_artifact_token(subtypes);
        // A quoted ability that names the creating object means that object (rule 201.5a).
        let creator = self.granter_of_source(context.source_permanent());
        let granter = self.bind_granter(Some(creator), abilities).map(|g| g.group);
        for p in recipients {
            let mut token_def = crate::catalog::TokenDef {
                // A token is named for its subtypes (rule 111.4).
                name: if let Some(name) = name {
                    name.clone()
                } else if subtypes.is_empty() {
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
                enchant: None,
                supertypes: supertypes.clone(),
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
                back: None,
                room: None,
                interchangeable_key: None,
                granter,
            };
            if name.is_none() && subtypes == &["Incubator"] && card_types == &[CardType::Artifact] {
                make_incubator(&mut token_def);
            }
            let ev_start = self.game_events.len();
            let before = self.battlefield_group_ids();
            if self.token_cant_enter(&token_def, p) {
                continue;
            }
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
            self.mark_created_with(&before, context.source_permanent());
            // A token whose ability refers to the exiled card means what was exiled as it was
            // created (rule 607.1d).
            let refers = format!("{abilities:?}");
            if refers.contains("ReturnExiledWith") || refers.contains("LinkedExiled") {
                let made = step_res.objects.last().map(|item| item.group_id);
                if let Some(token) = made {
                    self.link_exiled_to_token(context, token, granter);
                }
            }
            self.last_created_token = self.game_events.iter().rev().find_map(|e| match e.kind {
                crate::events::GameEventKind::TokenCreated { object, .. } => Some(object),
                _ => None,
            });
        }
    }

    /// A token that is known only by its name takes its characteristics from the card of that
    /// name (rule 111.11).
    pub(crate) fn action_create_named_token(
        &mut self,
        eff: &Effect,
        controller: usize,
        context: &mut ResolutionContext,
        _step_res: &mut StepResult,
    ) {
        let Effect::CreateNamedToken { name, player } = eff else {
            return;
        };
        let Some(def) = self.catalog.get_by_name(name) else {
            return;
        };
        let face = def.face.clone();
        for p in self.eval_context_player(player, controller, context) {
            let token_def = crate::catalog::TokenDef {
                name: face.name.clone(),
                card_types: face.card_types.clone(),
                supertypes: face.supertypes.clone(),
                subtypes: face.subtypes.clone(),
                colors: face.colors(),
                power: face.power,
                toughness: face.toughness,
                keywords: face.keywords.clone(),
                enchant: face.enchant_filter.clone().map(Box::new),
                abilities: face.abilities.clone(),
                mana_cost: None,
                source: None,
                copy_art: None,
                back: None,
                room: None,
                interchangeable_key: None,
                granter: None,
            };
            if self.token_cant_enter(&token_def, p) {
                continue;
            }
            self.apply_and_execute_event(crate::replacement::PendingEvent::CreateTokens {
                seat: p,
                definition: token_def,
                qty: context.batch_qty.clone(),
            });
        }
    }

    pub(crate) fn action_create_token_copy(
        &mut self,
        eff: &Effect,
        controller: usize,
        context: &mut ResolutionContext,
        step_res: &mut StepResult,
    ) {
        let (count, exceptions, player) = match eff {
            Effect::CreateTokenCopy {
                count,
                exceptions,
                player,
                ..
            }
            | Effect::CreateTokenCopyOfLastTarget {
                count,
                exceptions,
                player,
            } => (count, exceptions, player),
            _ => return,
        };
        let cnt = self.eval_context_value(count, context);
        let total_cnt = &cnt * &context.batch_qty;
        let recipients = self.eval_context_player(player, controller, context);
        // "A copy of it" copies what the step before targeted, if it still exists as that
        // object (rule 111.12).
        let chosen = if matches!(eff, Effect::CreateTokenCopyOfLastTarget { .. }) {
            context
                .targets
                .get(context.target_cursor.saturating_sub(1))
                .copied()
        } else {
            context.current_targets.first().copied()
        };
        let target_gid = chosen.and_then(|t| match t {
            TargetChoice::Object(gid) => Some(gid),
            _ => None,
        });
        if let Some(tgid) = target_gid {
            if let Some(copiable) = self.copiable_values_of(tgid) {
                let copied_art = self.art_source_of_object(tgid);
                // Both halves of a Room are part of its copiable values (rule 709.5b).
                let room_card = self
                    .battlefield
                    .find(tgid)
                    .and_then(|g| match &g.state.kind {
                        ObjectKind::Card(id)
                            if self.catalog.get(id).is_some_and(|d| d.is_room()) =>
                        {
                            Some(id.clone())
                        }
                        ObjectKind::Token(t) => t.room.clone(),
                        _ => None,
                    });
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
                            let creator = self.granter_of_source(context.source_permanent());
                            if let Some(g) = self.bind_granter(Some(creator), ability) {
                                final_copiable.granter = Some(g.group.0);
                            }
                        }
                        mtg_ir::ContinuousModification::SetColors(colors) => {
                            final_copiable.colors = colors.clone();
                        }
                        mtg_ir::ContinuousModification::AddColor(c) => {
                            if !final_copiable.colors.contains(c) {
                                final_copiable.colors.push(*c);
                            }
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
                        enchant: final_copiable.enchant.clone(),
                        source: context.source_snapshot.as_ref().and_then(|snap| {
                            match &snap.state.kind {
                                ObjectKind::Card(card_id) => Some(card_id.clone()),
                                ObjectKind::Token(_) => None,
                                ObjectKind::Ability(ab) => ab.source_card_id.clone(),
                            }
                        }),
                        copy_art: copied_art.clone().map(Box::new),
                        back: None,
                        room: room_card.clone(),
                        interchangeable_key: final_copiable.interchangeable_key.clone(),
                        granter: final_copiable.granter.map(crate::object::GroupId),
                    };
                    let ev_start = self.game_events.len();
                    let before = self.battlefield_group_ids();
                    if self.token_cant_enter(&token_def, p) {
                        continue;
                    }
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
                    self.mark_created_with(&before, context.source_permanent());
                }
            }
        }
    }
}

/// Gives an Incubator token its two faces (rule 111.10i): the front has no power or toughness,
/// and the back is a 0/0 artifact creature.
fn make_incubator(token: &mut crate::catalog::TokenDef) {
    token.power = None;
    token.toughness = None;
    let mut back = token.clone();
    back.name = "Phyrexian Token".to_string();
    back.card_types = vec![CardType::Artifact, CardType::Creature];
    back.subtypes = vec!["Phyrexian".to_string()];
    back.power = Some(0);
    back.toughness = Some(0);
    back.abilities = Vec::new();
    token.back = Some(Box::new(back));
}
