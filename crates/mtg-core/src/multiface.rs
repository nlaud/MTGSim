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

/// Combines two split card faces into one combined set of characteristics (Rule 709.4).
pub fn combine_split_faces(left: &CardFace, right: &CardFace) -> CardFace {
    CardFace::combine_split(left, right)
}

/// Checks if a permanent can legally transform (Rule 712.14).
///
/// Only transforming double-faced cards and meld cards can transform; tokens and
/// single-faced cards ignore transform instructions.
pub fn can_transform(def: &CardDef, state: &ObjectState) -> bool {
    if matches!(state.kind, ObjectKind::Token(_)) {
        return false;
    }
    matches!(def.layout, CardLayout::Transform | CardLayout::ModalDfc) && def.faces.len() >= 2
}

/// Transforms a permanent on the battlefield (Rule 712).
pub fn transform_permanent(game: &mut Game, group_id: GroupId) -> Result<(), DecisionError> {
    let group = game
        .battlefield
        .find_mut(group_id)
        .ok_or(DecisionError::ObjectNotFound(group_id.0))?;

    // A merged permanent is not double-faced, but transforming it turns each double-faced
    // component that can transform over (rule 731.2i).
    if !group.state.merged.is_empty() {
        return transform_merged(game, group_id);
    }

    // A double-faced token turns over like a card (rule 707.10g).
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
        // A face-down permanent cannot transform (rule 712.12a).
        if group.state.face_down {
            return Ok(());
        }
    }

    let group = game
        .battlefield
        .find_mut(group_id)
        .ok_or(DecisionError::ObjectNotFound(group_id.0))?;
    group.state.current_face = if group.state.current_face == 0 { 1 } else { 0 };
    // A permanent that transforms gets a new timestamp (rule 613.7g).
    group.state.timestamp = crate::object::Stamp(0);
    game.bump_characteristics_generation();

    game.game_events.push(GameEvent {
        kind: GameEventKind::Transforms { object: group_id },
        qty: Qty::ONE,
    });

    Ok(())
}

/// Transforms each double-faced component of a merged permanent (rule 731.2i).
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

/// Checks if a permanent can legally flip (Rule 710.2).
///
/// Flipping a permanent is a one-way process. Once a permanent is flipped, it cannot be flipped back,
/// and it cannot flip again.
pub fn can_flip(def: &CardDef, state: &ObjectState) -> bool {
    if matches!(state.kind, ObjectKind::Token(_)) {
        return false;
    }
    def.layout == CardLayout::Flip && state.current_face == 0 && def.faces.len() >= 2
}

/// Flips a permanent on the battlefield (Rule 710).
pub fn flip_permanent(game: &mut Game, group_id: GroupId) -> Result<(), DecisionError> {
    let group = game
        .battlefield
        .find_mut(group_id)
        .ok_or(DecisionError::ObjectNotFound(group_id.0))?;

    // A flipped merged permanent uses the flipped characteristics of each flip card in it
    // (rule 731.2h).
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

/// Returns the face or casting options available for a card definition.
pub fn available_face_options(
    def: &CardDef,
    _seat: usize,
    _is_flashback: bool,
    on_an_adventure: bool,
) -> Vec<FaceOption> {
    if on_an_adventure {
        // Rule 715.3d: While on an adventure, only the creature face can be cast from exile.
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

            // Rule 702.102: Split cards with fuse can be cast fused (both halves)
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
        // Rule 712.12: A player may cast or play either face of a modal double-faced card.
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

            // A morph, megamorph or disguise card may be cast face down for {3} (rule 708.4).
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

            // A creature card with mutate may be cast for its mutate cost (rule 702.140a).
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
