use crate::continuous::{ContinuousEffectRecord, EffectFilter};
use crate::game::Game;
use crate::keywords::replicate::copies_when_paid;
use crate::object::{Group, GroupId, ObjectKind, ObjectState};
use crate::qty::Qty;
use crate::zone::ZoneId;
use mtg_ir::Condition;
use mtg_ir::KeywordId;
use mtg_ir::ability::Ability;
use mtg_ir::trigger::{TriggerZones, TriggeredAbility};
use mtg_ir::zone::ZoneKind;

pub(crate) struct IndexedTriggeredAbility {
    pub face_ability_index: usize,
    pub paid_for: Option<KeywordId>,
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

pub(crate) fn functions_on_battlefield(ta: &TriggeredAbility) -> bool {
    ta.functions_in.is_none() || triggered_functions_in_zone(ta, ZoneKind::Battlefield)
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
        let add_card = |run: &Group,
                        zone: ZoneId,
                        controller: usize|
         -> Option<OffBattlefieldSource> {
            let state = &run.state;
            let ObjectKind::Card(card_id) = &state.kind else {
                return None;
            };
            let def = self.catalog.peek(card_id)?;
            let gained;
            let face_abilities = if state.applied_effects.is_empty() {
                &def.active_face(state).abilities
            } else {
                gained = self.compute_characteristics(run).clone_abilities();
                &gained
            };
            if face_abilities.is_empty() {
                return None;
            }
            let abilities: Vec<IndexedTriggeredAbility> = face_abilities
                .iter()
                .enumerate()
                .flat_map(|(face_ability_index, ab)| {
                    crate::keywords::triggered_abilities(ab)
                        .filter(|ta| triggered_functions_in_zone(ta, zone.kind()))
                        .map(move |ta| IndexedTriggeredAbility {
                            face_ability_index,
                            paid_for: match ab {
                                Ability::KeywordWith(keyword) if copies_when_paid(keyword.kind) => {
                                    Some(keyword.kind)
                                }
                                _ => None,
                            },
                            ability: ta.into_owned(),
                        })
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
                                paid_for: None,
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

/// None when the ability does not work in `zone`, else the rest of its condition.
pub(crate) fn static_condition_in_zone(
    cond: Option<&Condition>,
    zone: ZoneKind,
) -> Option<Option<Condition>> {
    match cond? {
        Condition::SourceInZone(z) => (*z == zone).then_some(None),
        Condition::All(parts) if parts.contains(&Condition::SourceInZone(zone)) => {
            let rest: Vec<Condition> = parts
                .iter()
                .filter(|c| **c != Condition::SourceInZone(zone))
                .cloned()
                .collect();
            Some(Some(Condition::All(rest)))
        }
        _ => None,
    }
}

impl Game {
    fn zone_static_cards(&self) -> Vec<(&Group, ZoneKind, usize)> {
        let has_one = |group: &Group, zone: ZoneKind| {
            let ObjectKind::Card(card_id) = &group.state.kind else {
                return false;
            };
            self.catalog.peek(card_id).is_some_and(|def| {
                def.active_face(&group.state).abilities.iter().any(|ab| {
                    matches!(ab, Ability::Static(sa)
                        if static_condition_in_zone(sa.condition.as_ref(), zone).is_some())
                })
            })
        };
        let mut cards = Vec::new();
        for p in &self.players {
            for run in p.graveyard.iter_top_to_bottom() {
                if has_one(run, ZoneKind::Graveyard) {
                    cards.push((run, ZoneKind::Graveyard, p.seat));
                }
            }
            for group in &p.hand.groups {
                if !group.state.face_down && has_one(group, ZoneKind::Hand) {
                    cards.push((group, ZoneKind::Hand, p.seat));
                }
            }
        }
        cards
    }

    pub(crate) fn zone_static_sources(&self) -> Vec<GroupId> {
        self.zone_static_cards()
            .into_iter()
            .map(|(group, _, _)| group.id)
            .collect()
    }

    pub(crate) fn zone_static_records(&self) -> Vec<ContinuousEffectRecord> {
        let mut records = Vec::new();
        for (group, zone, controller) in self.zone_static_cards() {
            let ObjectKind::Card(card_id) = &group.state.kind else {
                continue;
            };
            let Some(def) = self.catalog.peek(card_id) else {
                continue;
            };
            for ability in &def.active_face(&group.state).abilities {
                let Ability::Static(sa) = ability else {
                    continue;
                };
                let Some(condition) = static_condition_in_zone(sa.condition.as_ref(), zone) else {
                    continue;
                };
                for modification in &sa.modifications {
                    records.push(ContinuousEffectRecord {
                        id: crate::layers::ZONE_STATIC_EFFECT,
                        timestamp: group.timestamps.object.0,
                        source: group.id,
                        controller,
                        duration: mtg_ir::continuous::EffectDuration::WhileSourceOnBattlefield,
                        modification: modification.clone(),
                        filter: EffectFilter::Matching(sa.filter.clone()),
                        condition: condition.clone(),
                    });
                }
            }
        }
        records
    }
}
