use crate::game::Game;
use crate::object::{Group, GroupId, ObjectKind, ObjectState};
use crate::qty::Qty;
use crate::zone::ZoneId;
use mtg_ir::ability::Ability;
use mtg_ir::trigger::{TriggerZones, TriggeredAbility};
use mtg_ir::zone::ZoneKind;

pub(crate) struct IndexedTriggeredAbility {
    pub face_ability_index: usize,
    pub ability: TriggeredAbility,
}

pub(crate) struct OffBattlefieldSource {
    pub gid: GroupId,
    pub zone: ZoneId,
    pub controller: usize,
    pub card_id: Option<String>,
    pub state: ObjectState,
    pub qty: Qty,
    pub abilities: Vec<IndexedTriggeredAbility>,
}

pub(crate) fn triggered_functions_in_zone(ta: &TriggeredAbility, zone: ZoneKind) -> bool {
    match &ta.functions_in {
        Some(TriggerZones::Only(z)) => *z == zone,
        Some(TriggerZones::Except(excluded)) => !excluded.contains(&zone),
        None => false,
    }
}

impl Game {
    pub(crate) fn zone_of(&self, id: GroupId) -> Option<ZoneId> {
        if self.battlefield.find(id).is_some() {
            return Some(ZoneId::Battlefield);
        }
        if self.stack.find(id).is_some() {
            return Some(ZoneId::Stack);
        }
        for p in &self.players {
            if p.hand.find(id).is_some() {
                return Some(ZoneId::Hand(p.seat));
            }
            if p.graveyard.find(id).is_some() {
                return Some(ZoneId::Graveyard(p.seat));
            }
            if p.library.find(id).is_some() {
                return Some(ZoneId::Library(p.seat));
            }
        }
        if self.exile.find(id).is_some() {
            return Some(ZoneId::Exile);
        }
        if self.command.find(id).is_some() {
            return Some(ZoneId::Command);
        }
        None
    }

    pub(crate) fn off_battlefield_trigger_sources(&self) -> Vec<OffBattlefieldSource> {
        let mut sources = Vec::new();
        let add_card =
            |run: &Group, zone: ZoneId, controller: usize| -> Option<OffBattlefieldSource> {
                let state = &run.state;
                let ObjectKind::Card(card_id) = &state.kind else {
                    return None;
                };
                let def = self.catalog.peek(card_id)?;
                let face_abilities = &def.active_face(state).abilities;
                if face_abilities.is_empty() {
                    return None;
                }
                let abilities: Vec<IndexedTriggeredAbility> = face_abilities
                    .iter()
                    .enumerate()
                    .filter_map(|(face_ability_index, ab)| match ab {
                        Ability::Triggered(ta) if triggered_functions_in_zone(ta, zone.kind()) => {
                            Some(IndexedTriggeredAbility {
                                face_ability_index,
                                ability: ta.clone(),
                            })
                        }
                        _ => None,
                    })
                    .collect();
                (!abilities.is_empty()).then(|| OffBattlefieldSource {
                    gid: run.id,
                    zone,
                    controller,
                    card_id: Some(card_id.clone()),
                    state: state.clone(),
                    qty: run.qty.clone(),
                    abilities,
                })
            };
        for run in self.stack.iter_top_to_bottom() {
            sources.extend(add_card(run, ZoneId::Stack, run.state.controller.0));
        }
        for p in &self.players {
            for run in p.graveyard.iter_top_to_bottom() {
                sources.extend(add_card(run, ZoneId::Graveyard(p.seat), p.seat));
            }
            for run in &p.hand.groups {
                if !run.state.face_down {
                    sources.extend(add_card(run, ZoneId::Hand(p.seat), p.seat));
                }
            }
            for run in p.library.iter_top_to_bottom() {
                sources.extend(add_card(run, ZoneId::Library(p.seat), p.seat));
            }
        }
        for run in &self.exile.groups {
            if !run.state.face_down {
                sources.extend(add_card(run, ZoneId::Exile, run.state.owner.0));
            }
        }
        for run in &self.command.groups {
            match &run.state.kind {
                ObjectKind::Card(_) => {
                    sources.extend(add_card(run, ZoneId::Command, run.state.owner.0));
                }
                ObjectKind::Token(def) if def.is_emblem => {
                    let abilities: Vec<IndexedTriggeredAbility> = def
                        .abilities
                        .iter()
                        .enumerate()
                        .filter_map(|(face_ability_index, ab)| match ab {
                            Ability::Triggered(ta) => Some(IndexedTriggeredAbility {
                                face_ability_index,
                                ability: ta.clone(),
                            }),
                            _ => None,
                        })
                        .collect();
                    if !abilities.is_empty() {
                        sources.push(OffBattlefieldSource {
                            gid: run.id,
                            zone: ZoneId::Command,
                            controller: run.state.controller.0,
                            card_id: None,
                            state: run.state.clone(),
                            qty: run.qty.clone(),
                            abilities,
                        });
                    }
                }
                _ => {}
            }
        }
        sources
    }
}
