use crate::game::Game;
use crate::object::{Group, GroupId, ObjectKind, ObjectState};
use crate::qty::Qty;
use crate::zone::ZoneId;
use mtg_ir::ability::Ability;
use mtg_ir::effect::Effect;
use mtg_ir::trigger::{Condition, EventPattern, Trigger, TriggeredAbility};
use mtg_ir::zone::ZoneKind;

pub(crate) struct OffBattlefieldSource {
    pub gid: GroupId,
    pub zone: ZoneId,
    pub controller: usize,
    pub card_id: Option<String>,
    pub state: ObjectState,
    pub qty: Qty,
    pub abilities: Vec<(usize, TriggeredAbility)>,
}

pub(crate) fn triggered_functions_in(ta: &TriggeredAbility) -> Option<ZoneKind> {
    if let Trigger::Event {
        event:
            EventPattern::SpellCast {
                filter: mtg_ir::filter::Filter::SelfRef,
                ..
            },
        ..
    } = &ta.trigger
    {
        return Some(ZoneKind::Stack);
    }
    if let Some(Condition::SourceInZone(zone)) = &ta.intervening_if {
        return Some(*zone);
    }
    ta.effects.iter().find_map(|e| match e {
        Effect::ReturnSource { from, .. } => Some(*from),
        _ => None,
    })
}

pub(crate) fn triggered_functions_in_zone(ta: &TriggeredAbility, zone: ZoneKind) -> bool {
    if let Some(Condition::SourceNotInZones(excluded)) = &ta.intervening_if {
        return !excluded.contains(&zone);
    }
    triggered_functions_in(ta) == Some(zone)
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
        {
            let mut add = |run: &Group, zone: ZoneId, controller: usize| {
                let state = &run.state;
                let ObjectKind::Card(card_id) = &state.kind else {
                    return;
                };
                let Some(def) = self.catalog.peek(card_id) else {
                    return;
                };
                let face_abilities = &def.active_face(state).abilities;
                if face_abilities.is_empty() {
                    return;
                }
                let abilities: Vec<(usize, TriggeredAbility)> = face_abilities
                    .iter()
                    .enumerate()
                    .filter_map(|(index, ab)| match ab {
                        Ability::Triggered(ta) if triggered_functions_in_zone(ta, zone.kind()) => {
                            Some((index, ta.clone()))
                        }
                        _ => None,
                    })
                    .collect();
                if !abilities.is_empty() {
                    sources.push(OffBattlefieldSource {
                        gid: run.id,
                        zone,
                        controller,
                        card_id: Some(card_id.clone()),
                        state: state.clone(),
                        qty: run.qty.clone(),
                        abilities,
                    });
                }
            };
            for run in &self.stack.runs {
                add(run, ZoneId::Stack, run.state.controller.0);
            }
            for p in &self.players {
                for run in &p.graveyard.runs {
                    add(run, ZoneId::Graveyard(p.seat), p.seat);
                }
                for run in &p.hand.groups {
                    if !run.state.face_down {
                        add(run, ZoneId::Hand(p.seat), p.seat);
                    }
                }
                for run in &p.library.runs {
                    add(run, ZoneId::Library(p.seat), p.seat);
                }
            }
            for run in &self.exile.groups {
                if !run.state.face_down {
                    add(run, ZoneId::Exile, run.state.owner.0);
                }
            }

            for run in &self.command.groups {
                if !matches!(run.state.kind, ObjectKind::Token(_)) {
                    add(run, ZoneId::Command, run.state.owner.0);
                }
            }
        }

        for run in &self.command.groups {
            if let ObjectKind::Token(def) = &run.state.kind {
                let abilities: Vec<(usize, TriggeredAbility)> = def
                    .abilities
                    .iter()
                    .enumerate()
                    .filter_map(|(index, ab)| match ab {
                        Ability::Triggered(ta) => Some((index, ta.clone())),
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
        }
        sources
    }
}
