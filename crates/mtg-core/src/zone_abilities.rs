//! Abilities that work from a zone other than the battlefield (rule 113.6).
//!
//! An ability works on the battlefield, or on the stack for an instant or a sorcery, unless a
//! rule says otherwise. This module finds the objects outside the battlefield whose triggered
//! abilities work where the object is now.

use crate::game::Game;
use crate::object::{Group, GroupId, ObjectKind, ObjectState};
use crate::qty::Qty;
use crate::zone::ZoneId;
use mtg_ir::ability::Ability;
use mtg_ir::effect::Effect;
use mtg_ir::trigger::{Condition, EventPattern, Trigger, TriggeredAbility};
use mtg_ir::zone::ZoneKind;

/// An object outside the battlefield with abilities that work in its zone.
pub(crate) struct OffBattlefieldSource {
    pub gid: GroupId,
    pub zone: ZoneId,
    pub controller: usize,
    pub card_id: Option<String>,
    pub state: ObjectState,
    /// How many identical objects there are.
    pub qty: Qty,
    /// The triggered abilities that work in the zone, each with its index among all abilities.
    pub abilities: Vec<(usize, TriggeredAbility)>,
}

/// The zone a triggered ability works in when it is not the battlefield (rules 113.6b, 113.6k
/// and 113.6m).
pub(crate) fn triggered_functions_in(ta: &TriggeredAbility) -> Option<ZoneKind> {
    // A trigger condition that can only happen on the stack, such as casting the spell itself.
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
    // An ability that states the zone it works in.
    if let Some(Condition::SourceInZone(zone)) = &ta.intervening_if {
        return Some(*zone);
    }
    // An effect that moves the card out of a zone works only there.
    ta.effects.iter().find_map(|e| match e {
        Effect::ReturnSource { from, .. } => Some(*from),
        _ => None,
    })
}

/// Whether `ta` works from `zone` outside the battlefield (rules 113.6b, 113.6c, 113.6k, 113.6m).
pub(crate) fn triggered_functions_in_zone(ta: &TriggeredAbility, zone: ZoneKind) -> bool {
    if let Some(Condition::SourceNotInZones(excluded)) = &ta.intervening_if {
        return !excluded.contains(&zone);
    }
    triggered_functions_in(ta) == Some(zone)
}

impl Game {
    /// The zone an object is in now, if it is anywhere.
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

    /// Objects outside the battlefield that have a triggered ability working in their zone.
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

            // Cards in the command zone with abilities that say they work there (rule 113.6c).
            for run in &self.command.groups {
                if !matches!(run.state.kind, ObjectKind::Token(_)) {
                    add(run, ZoneId::Command, run.state.owner.0);
                }
            }
        }

        // The abilities of an emblem work in the command zone (rule 113.6p).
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
