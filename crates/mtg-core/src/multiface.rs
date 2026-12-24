use crate::catalog::CardDef;
use crate::decision::{DecisionError, FaceOption};
use crate::events::{GameEvent, GameEventKind};
use crate::game::Game;
use crate::object::{GroupId, ObjectKind, ObjectState};
use crate::qty::Qty;
use mtg_ir::CardFace;
use mtg_ir::card_type::CardType;
use mtg_ir::cost::Cost;
use mtg_ir::keyword::KeywordId;
use mtg_ir::layout::CardLayout;

pub fn combine_split_faces(left: &CardFace, right: &CardFace) -> CardFace {
    CardFace::combine_split(left, right)
}

pub fn can_transform(def: &CardDef, state: &ObjectState) -> bool {
    if matches!(state.kind, ObjectKind::Token(_)) {
        return false;
    }
    matches!(def.layout, CardLayout::Transform | CardLayout::ModalDfc) && def.faces.len() >= 2
}

pub fn is_transformed_permanent(
    catalog: &dyn crate::catalog::CardCatalog,
    state: &ObjectState,
) -> bool {
    if state.current_face != 1
        || state.face_down
        || state.melded.is_some()
        || !state.merged.is_empty()
    {
        return false;
    }
    match &state.kind {
        ObjectKind::Token(t) => t.back.is_some(),
        ObjectKind::Card(id) => catalog.peek(id).is_some_and(|d| can_transform(d, state)),
        _ => false,
    }
}

pub(crate) fn is_double_faced(game: &Game, state: &ObjectState) -> bool {
    match &state.kind {
        ObjectKind::Token(t) => t.back.is_some(),
        kind => game
            .with_card_def(kind, |def| can_transform(def, state))
            .unwrap_or(false),
    }
}

fn face_is_instant_or_sorcery(face: &CardFace) -> bool {
    face.card_types
        .iter()
        .any(|ct| matches!(ct, CardType::Instant | CardType::Sorcery))
}

pub(crate) fn destination_is_instant_or_sorcery(
    catalog: &dyn crate::catalog::CardCatalog,
    kind: &ObjectKind,
    current_face: usize,
) -> bool {
    let next = usize::from(current_face == 0);
    match kind {
        ObjectKind::Token(t) => {
            if next == 1 {
                t.back.as_ref().is_some_and(|b| {
                    b.card_types
                        .iter()
                        .any(|ct| matches!(ct, CardType::Instant | CardType::Sorcery))
                })
            } else {
                false
            }
        }
        ObjectKind::Card(id) => catalog
            .peek(id)
            .and_then(|d| d.faces.get(next))
            .is_some_and(face_is_instant_or_sorcery),
        _ => false,
    }
}

pub fn transform_permanent(game: &mut Game, group_id: GroupId) -> Result<(), DecisionError> {
    let group = game
        .battlefield
        .find(group_id)
        .ok_or(DecisionError::ObjectNotFound(group_id.0))?;
    if game.with_characteristics(group, |c| {
        crate::keywords::daybound::turns_with_the_day(&c.keywords)
    }) {
        return Ok(());
    }
    turn_over(game, group_id)
}

pub(crate) fn turn_over(game: &mut Game, group_id: GroupId) -> Result<(), DecisionError> {
    let group = game
        .battlefield
        .find(group_id)
        .ok_or(DecisionError::ObjectNotFound(group_id.0))?;
    if game.with_characteristics(group, |c| c.cant_transform) {
        return Ok(());
    }

    if !group.state.merged.is_empty() {
        return transform_merged(game, group_id);
    }

    let double_faced_token = matches!(&group.state.kind, ObjectKind::Token(t) if t.back.is_some());
    if !double_faced_token {
        let card_id = match &group.state.kind {
            ObjectKind::Card(id) => id.clone(),
            _ => return Ok(()),
        };

        let def = match game.catalog.peek(&card_id) {
            Some(d) => d,
            None => return Ok(()),
        };

        if !can_transform(def, &group.state) {
            return Ok(());
        }
        if group.state.face_down {
            return Ok(());
        }
    }
    if destination_is_instant_or_sorcery(
        game.catalog.as_ref(),
        &group.state.kind,
        group.state.current_face,
    ) {
        return Ok(());
    }

    let group = game
        .battlefield
        .find_mut(group_id)
        .ok_or(DecisionError::ObjectNotFound(group_id.0))?;
    group.state.current_face = if group.state.current_face == 0 { 1 } else { 0 };
    group.state.transform_count = group.state.transform_count.saturating_add(1);
    group.timestamps.await_new();
    let qty = group.qty.clone();
    game.bump_characteristics_generation();

    game.apply_as_transforms(group_id);
    game.game_events.push(GameEvent {
        kind: GameEventKind::Transforms { object: group_id },
        qty,
    });

    Ok(())
}

fn transform_merged(game: &mut Game, group_id: GroupId) -> Result<(), DecisionError> {
    let can = |game: &Game, kind: &ObjectKind, state: &ObjectState, face: usize| {
        matches!(kind, ObjectKind::Card(id) if game.catalog.peek(id).is_some_and(|d| can_transform(d, state)))
            && !destination_is_instant_or_sorcery(game.catalog.as_ref(), kind, face)
    };
    let Some(group) = game.battlefield.find(group_id) else {
        return Ok(());
    };
    if group.state.face_down {
        return Ok(());
    }
    let state = group.state.clone();
    let top_turns = can(game, &state.kind, &state, state.current_face);
    let turning: Vec<usize> = (0..state.merged.len())
        .filter(|i| {
            can(
                game,
                &state.merged[*i].kind,
                &state,
                state.merged[*i].current_face,
            )
        })
        .collect();
    if !top_turns && turning.is_empty() {
        return Ok(());
    }
    game.modify_battlefield_state(group_id, &Qty::ONE, |s| {
        if top_turns {
            s.current_face = usize::from(s.current_face == 0);
        }
        for i in &turning {
            let part = &mut s.merged[*i];
            part.current_face = usize::from(part.current_face == 0);
        }
        s.transform_count = s.transform_count.saturating_add(1);
    });
    game.apply_as_transforms(group_id);
    game.game_events.push(GameEvent {
        kind: GameEventKind::Transforms { object: group_id },
        qty: Qty::ONE,
    });
    Ok(())
}

pub fn can_flip(def: &CardDef, state: &ObjectState) -> bool {
    if matches!(state.kind, ObjectKind::Token(_)) {
        return false;
    }
    def.layout == CardLayout::Flip && state.current_face == 0 && def.faces.len() >= 2
}

pub fn flip_permanent(game: &mut Game, group_id: GroupId) -> Result<(), DecisionError> {
    let group = game
        .battlefield
        .find_mut(group_id)
        .ok_or(DecisionError::ObjectNotFound(group_id.0))?;

    if !group.state.merged.is_empty() {
        let state = group.state.clone();
        let is_flip = |game: &Game, kind: &ObjectKind, face: usize| matches!(kind, ObjectKind::Card(id) if game.catalog.peek(id).is_some_and(|d| d.layout == CardLayout::Flip && face == 0 && d.faces.len() >= 2));
        let top = is_flip(game, &state.kind, state.current_face);
        let parts: Vec<usize> = (0..state.merged.len())
            .filter(|i| is_flip(game, &state.merged[*i].kind, state.merged[*i].current_face))
            .collect();
        if top || !parts.is_empty() {
            game.modify_battlefield_state(group_id, &Qty::ONE, |s| {
                if top {
                    s.current_face = 1;
                }
                for i in &parts {
                    s.merged[*i].current_face = 1;
                }
            });
        }
        return Ok(());
    }

    let card_id = match &group.state.kind {
        ObjectKind::Card(id) => id.clone(),
        _ => return Ok(()),
    };

    let def = match game.catalog.peek(&card_id) {
        Some(d) => d,
        None => return Ok(()),
    };

    if !can_flip(def, &group.state) {
        return Ok(());
    }

    group.state.current_face = 1;
    game.bump_characteristics_generation();

    Ok(())
}

pub fn available_face_options(
    def: &CardDef,
    _seat: usize,
    from_graveyard: bool,
    on_an_adventure: bool,
) -> Vec<FaceOption> {
    if on_an_adventure {
        let face = def.faces.first().unwrap_or(&def.face);
        return vec![FaceOption {
            face_index: 0,
            name: face.name.clone(),
            mana_cost: face.mana_cost.clone(),
            is_land: face.is_land(),
            is_fused: false,
            is_prototyped: false,
            keyword_cast: None,
            is_alternative: false,
            is_face_down: false,
            is_mutate: false,
            is_arrangement: false,
            is_timestamp_order: false,
            is_sticker_keeper: false,
            cost_now: None,
            unaffordable: false,
        }];
    }

    match def.layout {
        CardLayout::Split if def.faces.len() >= 2 => {
            let mut opts = vec![
                FaceOption {
                    face_index: 0,
                    name: def.faces[0].name.clone(),
                    mana_cost: def.faces[0].mana_cost.clone(),
                    is_land: def.faces[0].is_land(),
                    is_fused: false,
                    is_prototyped: false,
                    keyword_cast: None,
                    is_alternative: false,
                    is_face_down: false,
                    is_mutate: false,
                    is_arrangement: false,
                    is_timestamp_order: false,
                    is_sticker_keeper: false,
                    cost_now: None,
                    unaffordable: false,
                },
                FaceOption {
                    face_index: 1,
                    name: def.faces[1].name.clone(),
                    mana_cost: def.faces[1].mana_cost.clone(),
                    is_land: def.faces[1].is_land(),
                    is_fused: false,
                    is_prototyped: false,
                    keyword_cast: None,
                    is_alternative: false,
                    is_face_down: false,
                    is_mutate: false,
                    is_arrangement: false,
                    is_timestamp_order: false,
                    is_sticker_keeper: false,
                    cost_now: None,
                    unaffordable: false,
                },
            ];

            let has_fuse = def.faces[0].keywords.contains(&KeywordId::Fuse)
                || def.faces[1].keywords.contains(&KeywordId::Fuse)
                || def.face.keywords.contains(&KeywordId::Fuse);

            if has_fuse {
                let combined_cost = match (&def.faces[0].mana_cost, &def.faces[1].mana_cost) {
                    (Some(l), Some(r)) => Some(l.add(r)),
                    (Some(l), None) => Some(l.clone()),
                    (None, Some(r)) => Some(r.clone()),
                    (None, None) => None,
                };
                opts.push(FaceOption {
                    face_index: 0,
                    name: format!("{} // {} (Fuse)", def.faces[0].name, def.faces[1].name),
                    mana_cost: combined_cost,
                    is_land: false,
                    is_fused: true,
                    is_prototyped: false,
                    keyword_cast: None,
                    is_alternative: false,
                    is_face_down: false,
                    is_mutate: false,
                    is_arrangement: false,
                    is_timestamp_order: false,
                    is_sticker_keeper: false,
                    cost_now: None,
                    unaffordable: false,
                });
            }

            opts.retain(|opt| {
                from_graveyard
                    || !crate::keywords::aftermath::has_aftermath(&def.faces[opt.face_index])
            });
            opts
        }
        CardLayout::ModalDfc if def.faces.len() >= 2 => def
            .faces
            .iter()
            .enumerate()
            .map(|(idx, f)| FaceOption {
                face_index: idx,
                name: f.name.clone(),
                mana_cost: f.mana_cost.clone(),
                is_land: f.is_land(),
                is_fused: false,
                is_prototyped: false,
                keyword_cast: None,
                is_alternative: false,
                is_face_down: false,
                is_mutate: false,
                is_arrangement: false,
                is_timestamp_order: false,
                is_sticker_keeper: false,
                cost_now: None,
                unaffordable: false,
            })
            .collect(),
        CardLayout::Adventure if def.faces.len() >= 2 => vec![
            FaceOption {
                face_index: 0,
                name: def.faces[0].name.clone(),
                mana_cost: def.faces[0].mana_cost.clone(),
                is_land: def.faces[0].is_land(),
                is_fused: false,
                is_prototyped: false,
                keyword_cast: None,
                is_alternative: false,
                is_face_down: false,
                is_mutate: false,
                is_arrangement: false,
                is_timestamp_order: false,
                is_sticker_keeper: false,
                cost_now: None,
                unaffordable: false,
            },
            FaceOption {
                face_index: 1,
                name: def.faces[1].name.clone(),
                mana_cost: def.faces[1].mana_cost.clone(),
                is_land: def.faces[1].is_land(),
                is_fused: false,
                is_prototyped: false,
                keyword_cast: None,
                is_alternative: false,
                is_face_down: false,
                is_mutate: false,
                is_arrangement: false,
                is_timestamp_order: false,
                is_sticker_keeper: false,
                cost_now: None,
                unaffordable: false,
            },
        ],
        CardLayout::Prototype if def.faces.len() >= 2 => vec![
            FaceOption {
                face_index: 0,
                name: def.faces[0].name.clone(),
                mana_cost: def.faces[0].mana_cost.clone(),
                is_land: def.faces[0].is_land(),
                is_fused: false,
                is_prototyped: false,
                keyword_cast: None,
                is_alternative: false,
                is_face_down: false,
                is_mutate: false,
                is_arrangement: false,
                is_timestamp_order: false,
                is_sticker_keeper: false,
                cost_now: None,
                unaffordable: false,
            },
            FaceOption {
                face_index: 1,
                name: format!("{} (Prototype)", def.faces[0].name),
                mana_cost: def.faces[1].mana_cost.clone(),
                is_land: def.faces[1].is_land(),
                is_fused: false,
                is_prototyped: true,
                keyword_cast: None,
                is_alternative: false,
                is_face_down: false,
                is_mutate: false,
                is_arrangement: false,
                is_timestamp_order: false,
                is_sticker_keeper: false,
                cost_now: None,
                unaffordable: false,
            },
        ],
        _ => {
            let face = def.faces.first().unwrap_or(&def.face);
            let mut opts = vec![FaceOption {
                face_index: 0,
                name: face.name.clone(),
                mana_cost: face.mana_cost.clone(),
                is_land: face.is_land(),
                is_fused: false,
                is_prototyped: false,
                keyword_cast: None,
                is_alternative: false,
                is_face_down: false,
                is_mutate: false,
                is_arrangement: false,
                is_timestamp_order: false,
                is_sticker_keeper: false,
                cost_now: None,
                unaffordable: false,
            }];

            if face
                .alternative_costs
                .iter()
                .any(|c| matches!(c, Cost::Morph(_) | Cost::Megamorph(_) | Cost::Disguise(_)))
            {
                opts.push(FaceOption {
                    face_index: 0,
                    name: format!("{} (Face down)", face.name),
                    mana_cost: Some(crate::facedown::face_down_cast_cost()),
                    is_land: false,
                    is_fused: false,
                    is_prototyped: false,
                    keyword_cast: None,
                    is_alternative: true,
                    is_face_down: true,
                    is_mutate: false,
                    is_arrangement: false,
                    is_timestamp_order: false,
                    is_sticker_keeper: false,
                    cost_now: None,
                    unaffordable: false,
                });
            }

            for cost in &face.alternative_costs {
                if let Cost::Mutate(mc) = cost {
                    opts.push(FaceOption {
                        face_index: 0,
                        name: format!("{} (Mutate)", face.name),
                        mana_cost: Some(mc.clone()),
                        is_land: false,
                        is_fused: false,
                        is_prototyped: false,
                        keyword_cast: None,
                        is_alternative: true,
                        is_face_down: false,
                        is_mutate: true,
                        is_arrangement: false,
                        is_timestamp_order: false,
                        is_sticker_keeper: false,
                        cost_now: None,
                        unaffordable: false,
                    });
                }
            }

            for cost in &face.alternative_costs {
                if let Cost::Mana(mc) = cost {
                    opts.push(FaceOption {
                        face_index: 0,
                        name: format!("{} (Alternative)", face.name),
                        mana_cost: Some(mc.clone()),
                        is_land: face.is_land(),
                        is_fused: false,
                        is_prototyped: false,
                        keyword_cast: None,
                        is_alternative: true,
                        is_face_down: false,
                        is_mutate: false,
                        is_arrangement: false,
                        is_timestamp_order: false,
                        is_sticker_keeper: false,
                        cost_now: None,
                        unaffordable: false,
                    });
                }
            }

            opts
        }
    }
}
