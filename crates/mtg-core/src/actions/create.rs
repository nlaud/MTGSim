use crate::game::Game;
use crate::object::{ObjectKind, TargetChoice};
use crate::resolution::{ResolutionContext, StepResult};
use crate::resolution::{predefined_token_ability, predefined_token_type};
use mtg_ir::KeywordId;
use mtg_ir::ZoneKind;
use mtg_ir::card_type::CardType;
use mtg_ir::effect::Effect;
use mtg_ir::mentions::{Variant, mentions};
use mtg_ir::obj_ref::{ObjProperty, Value};

fn refers_to_linked_exile(abilities: &[mtg_ir::Ability]) -> bool {
    let linked = [
        Variant::of(&Effect::ReturnExiledWith {
            to: ZoneKind::Battlefield,
        }),
        Variant::of(&Value::LinkedExiled(ObjProperty::Power)),
    ];
    mentions(abilities, &linked)
}

#[derive(Clone, Default)]
pub(crate) struct CopiedFrom {
    room: Option<String>,
    art: Option<crate::copy::ArtSource>,
}

impl Game {
    fn copied_permanent(&self, copied: crate::object::GroupId) -> CopiedFrom {
        CopiedFrom {
            room: self
                .battlefield
                .find(copied)
                .and_then(|g| match &g.state.kind {
                    ObjectKind::Card(id) if self.catalog.peek(id).is_some_and(|d| d.is_room()) => {
                        Some(id.clone())
                    }
                    ObjectKind::Token(t) => t.room.clone(),
                    _ => None,
                }),
            art: self.art_source_of_object(copied),
        }
    }

    pub(crate) fn copied_card(&self, card: &crate::object::ObjectState) -> CopiedFrom {
        CopiedFrom {
            room: None,
            art: match &card.kind {
                ObjectKind::Card(oracle_id) => Some(crate::copy::ArtSource::Card {
                    oracle_id: oracle_id.clone(),
                    face: card.current_face,
                }),
                _ => None,
            },
        }
    }

    fn battlefield_group_ids(&self) -> std::collections::HashSet<crate::object::GroupId> {
        self.battlefield.groups.iter().map(|g| g.id).collect()
    }

    fn mark_created_with(
        &mut self,
        before: &std::collections::HashSet<crate::object::GroupId>,
        source: crate::object::GroupId,
    ) {
        let source_is_permanent =
            before.contains(&source) || self.battlefield.groups.iter().any(|g| g.id == source);
        if !source_is_permanent {
            return;
        }
        let source = self.hold_one(source);
        for group in &mut self.battlefield.groups {
            if group.id != source
                && !before.contains(&group.id)
                && matches!(group.state.kind, ObjectKind::Token(_))
            {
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
        let predefined = predefined_token_ability(subtypes);
        let creator = self.granter_of_source(context.source_permanent());
        let granter = self
            .pin_granter_if_needed(Some(creator), abilities)
            .map(|g| g.group);
        for p in recipients {
            let mut token_def = crate::catalog::TokenDef {
                name: if let Some(name) = name {
                    name.clone()
                } else if subtypes.is_empty() {
                    format!("{power}/{toughness}")
                } else {
                    subtypes.join(" ")
                },
                card_types: if predefined.is_some() {
                    vec![predefined_token_type(subtypes)]
                } else if card_types.is_empty() {
                    vec![CardType::Creature]
                } else {
                    card_types.clone()
                },
                enchant: None,
                supertypes: supertypes.clone(),
                subtypes: {
                    let mut subtypes = subtypes.clone();
                    if keywords.contains(&KeywordId::Changeling) {
                        crate::keywords::add_every_creature_type(&mut subtypes);
                    }
                    subtypes
                },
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
                is_emblem: false,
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
            if refers_to_linked_exile(abilities) {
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
                is_emblem: false,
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
        let chosen = if matches!(eff, Effect::CreateTokenCopyOfLastTarget { .. }) {
            context.targets.get(context.claimed_from(1)).copied()
        } else {
            context.current_targets.first().copied()
        };
        let target_gid = chosen.and_then(|t| match t {
            TargetChoice::Object(gid) => Some(gid),
            _ => None,
        });
        if let Some(tgid) = target_gid {
            if let Some(copiable) = self.copiable_values_of(tgid) {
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
                            if let Some(g) = self.pin_granter_if_needed(Some(creator), ability) {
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
                let from = self.copied_permanent(tgid);
                for p in recipients {
                    self.create_tokens_from_copiable(
                        p,
                        from.clone(),
                        final_copiable.clone(),
                        total_cnt.clone(),
                        context,
                        step_res,
                    );
                }
            }
        }
    }

    pub(crate) fn create_tokens_for(
        &mut self,
        seat: usize,
        definition: crate::catalog::TokenDef,
        qty: crate::qty::Qty,
    ) -> Vec<(crate::object::GroupId, crate::qty::Qty)> {
        if self.token_cant_enter(&definition, seat) {
            return Vec::new();
        }
        let start = self.game_events.len();
        self.apply_and_execute_event(crate::replacement::PendingEvent::CreateTokens {
            seat,
            definition,
            qty,
        });
        self.game_events[start..]
            .iter()
            .filter_map(|ev| match ev.kind {
                crate::events::GameEventKind::TokenCreated { object, .. } => {
                    Some((object, ev.qty.clone()))
                }
                _ => None,
            })
            .collect()
    }

    pub(crate) fn create_token_copy_of(
        &mut self,
        controller: usize,
        target: crate::object::GroupId,
        context: &ResolutionContext,
        step_res: &mut StepResult,
    ) {
        if let Some(copiable) = self.last_copiable_values_of(target) {
            let qty = context.batch_qty.clone();
            let from = self.copied_permanent(target);
            self.create_tokens_from_copiable(controller, from, copiable, qty, context, step_res);
        }
    }

    pub(crate) fn create_tokens_from_copiable(
        &mut self,
        seat: usize,
        copied: CopiedFrom,
        copiable: mtg_ir::CopiableValues,
        qty: crate::qty::Qty,
        context: &ResolutionContext,
        step_res: &mut StepResult,
    ) {
        let source = context
            .source_snapshot
            .as_ref()
            .and_then(|snap| match &snap.state.kind {
                ObjectKind::Card(card_id) => Some(card_id.clone()),
                ObjectKind::Token(_) => None,
                ObjectKind::Ability(ab) => ab.source_card_id.clone(),
            });
        let token_def = crate::catalog::TokenDef {
            name: copiable.name,
            card_types: copiable.card_types,
            supertypes: copiable.supertypes,
            subtypes: copiable.subtypes,
            colors: copiable.colors,
            power: copiable.power,
            toughness: copiable.toughness,
            keywords: copiable.keywords,
            abilities: copiable.abilities,
            mana_cost: copiable.mana_cost,
            enchant: copiable.enchant,
            source,
            copy_art: copied.art.map(Box::new),
            back: None,
            room: copied.room,
            interchangeable_key: copiable.interchangeable_key,
            granter: copiable.granter.map(crate::object::GroupId),
            is_emblem: false,
        };
        if self.token_cant_enter(&token_def, seat) {
            return;
        }
        let ev_start = self.game_events.len();
        let before = self.battlefield_group_ids();
        self.apply_and_execute_event(crate::replacement::PendingEvent::CreateTokens {
            seat,
            definition: token_def,
            qty,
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

pub(crate) fn make_incubator(token: &mut crate::catalog::TokenDef) {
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
