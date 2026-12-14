use crate::catalog::CardDef;
use crate::decision::{DecisionError, FaceOption};
use crate::events::{GameEvent, GameEventKind};
use crate::game::Game;
use crate::object::{GroupId, ObjectKind, ObjectState};
use crate::qty::Qty;
use mtg_ir::CardFace;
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

pub fn transform_permanent(game: &mut Game, group_id: GroupId) -> Result<(), DecisionError> {
    let group = game
        .battlefield
        .find_mut(group_id)
        .ok_or(DecisionError::ObjectNotFound(group_id.0))?;

    if !group.state.merged.is_empty() {
        return transform_merged(game, group_id);
    }

    let double_faced_token = matches!(&group.state.kind, ObjectKind::Token(t) if t.back.is_some());
    if !double_faced_token {
        let card_id = match &group.state.kind {
            ObjectKind::Card(id) => id.clone(),
            _ => return Ok(()),
        };

        let def = match game.catalog.get(&card_id) {
            Some(d) => d,
            None => return Ok(()),
        };

        if !can_transform(&def, &group.state) {
            return Ok(());
        }
        if group.state.face_down {
            return Ok(());
        }
    }

    let group = game
        .battlefield
        .find_mut(group_id)
        .ok_or(DecisionError::ObjectNotFound(group_id.0))?;
    group.state.current_face = if group.state.current_face == 0 { 1 } else { 0 };
    group.state.timestamp = crate::object::Stamp(0);
    game.bump_characteristics_generation();

    game.game_events.push(GameEvent {
        kind: GameEventKind::Transforms { object: group_id },
        qty: Qty::ONE,
    });

    Ok(())
}

fn transform_merged(game: &mut Game, group_id: GroupId) -> Result<(), DecisionError> {
    let can = |game: &Game, kind: &ObjectKind, state: &ObjectState| matches!(kind, ObjectKind::Card(id) if game.catalog.get(id).is_some_and(|d| can_transform(&d, state)));
    let Some(group) = game.battlefield.find(group_id) else {
        return Ok(());
    };
    if group.state.face_down {
        return Ok(());
    }
    let state = group.state.clone();
    let top_turns = can(game, &state.kind, &state);
    let turning: Vec<usize> = (0..state.merged.len())
        .filter(|i| can(game, &state.merged[*i].kind, &state))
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
    });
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
        let is_flip = |game: &Game, kind: &ObjectKind, face: usize| matches!(kind, ObjectKind::Card(id) if game.catalog.get(id).is_some_and(|d| d.layout == CardLayout::Flip && face == 0 && d.faces.len() >= 2));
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

    let def = match game.catalog.get(&card_id) {
        Some(d) => d,
        None => return Ok(()),
    };

    if !can_flip(&def, &group.state) {
        return Ok(());
    }

    group.state.current_face = 1;
    game.bump_characteristics_generation();

    Ok(())
}

pub fn available_face_options(
    def: &CardDef,
    _seat: usize,
    _is_flashback: bool,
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
            is_kicked: false,
            is_alternative: false,
            is_face_down: false,
            is_mutate: false,
            is_arrangement: false,
            is_timestamp_order: false,
            is_sticker_keeper: false,
            cost_now: None,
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
                    is_kicked: false,
                    is_alternative: false,
                    is_face_down: false,
                    is_mutate: false,
                    is_arrangement: false,
                    is_timestamp_order: false,
                    is_sticker_keeper: false,
                    cost_now: None,
                },
                FaceOption {
                    face_index: 1,
                    name: def.faces[1].name.clone(),
                    mana_cost: def.faces[1].mana_cost.clone(),
                    is_land: def.faces[1].is_land(),
                    is_fused: false,
                    is_prototyped: false,
                    is_kicked: false,
                    is_alternative: false,
                    is_face_down: false,
                    is_mutate: false,
                    is_arrangement: false,
                    is_timestamp_order: false,
                    is_sticker_keeper: false,
                    cost_now: None,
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
                    is_kicked: false,
                    is_alternative: false,
                    is_face_down: false,
                    is_mutate: false,
                    is_arrangement: false,
                    is_timestamp_order: false,
                    is_sticker_keeper: false,
                    cost_now: None,
                });
            }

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
                is_kicked: false,
                is_alternative: false,
                is_face_down: false,
                is_mutate: false,
                is_arrangement: false,
                is_timestamp_order: false,
                is_sticker_keeper: false,
                cost_now: None,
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
                is_kicked: false,
                is_alternative: false,
                is_face_down: false,
                is_mutate: false,
                is_arrangement: false,
                is_timestamp_order: false,
                is_sticker_keeper: false,
                cost_now: None,
            },
            FaceOption {
                face_index: 1,
                name: def.faces[1].name.clone(),
                mana_cost: def.faces[1].mana_cost.clone(),
                is_land: def.faces[1].is_land(),
                is_fused: false,
                is_prototyped: false,
                is_kicked: false,
                is_alternative: false,
                is_face_down: false,
                is_mutate: false,
                is_arrangement: false,
                is_timestamp_order: false,
                is_sticker_keeper: false,
                cost_now: None,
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
                is_kicked: false,
                is_alternative: false,
                is_face_down: false,
                is_mutate: false,
                is_arrangement: false,
                is_timestamp_order: false,
                is_sticker_keeper: false,
                cost_now: None,
            },
            FaceOption {
                face_index: 1,
                name: format!("{} (Prototype)", def.faces[0].name),
                mana_cost: def.faces[1].mana_cost.clone(),
                is_land: def.faces[1].is_land(),
                is_fused: false,
                is_prototyped: true,
                is_kicked: false,
                is_alternative: false,
                is_face_down: false,
                is_mutate: false,
                is_arrangement: false,
                is_timestamp_order: false,
                is_sticker_keeper: false,
                cost_now: None,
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
                is_kicked: false,
                is_alternative: false,
                is_face_down: false,
                is_mutate: false,
                is_arrangement: false,
                is_timestamp_order: false,
                is_sticker_keeper: false,
                cost_now: None,
            }];

            for cost in &face.additional_costs {
                if let Cost::Kicker(kc) = cost {
                    let kicked_cost = match &face.mana_cost {
                        Some(base) => Some(base.add(kc)),
                        None => Some(kc.clone()),
                    };
                    opts.push(FaceOption {
                        face_index: 0,
                        name: format!("{} (Kicked)", face.name),
                        mana_cost: kicked_cost,
                        is_land: face.is_land(),
                        is_fused: false,
                        is_prototyped: false,
                        is_kicked: true,
                        is_alternative: false,
                        is_face_down: false,
                        is_mutate: false,
                        is_arrangement: false,
                        is_timestamp_order: false,
                        is_sticker_keeper: false,
                        cost_now: None,
                    });
                }
            }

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
                    is_kicked: false,
                    is_alternative: true,
                    is_face_down: true,
                    is_mutate: false,
                    is_arrangement: false,
                    is_timestamp_order: false,
                    is_sticker_keeper: false,
                    cost_now: None,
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
                        is_kicked: false,
                        is_alternative: true,
                        is_face_down: false,
                        is_mutate: true,
                        is_arrangement: false,
                        is_timestamp_order: false,
                        is_sticker_keeper: false,
                        cost_now: None,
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
                        is_kicked: false,
                        is_alternative: true,
                        is_face_down: false,
                        is_mutate: false,
                        is_arrangement: false,
                        is_timestamp_order: false,
                        is_sticker_keeper: false,
                        cost_now: None,
                    });
                }
            }

            opts
        }
    }
}
