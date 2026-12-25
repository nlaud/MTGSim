use crate::events::{GameEvent, GameEventKind};
use crate::game::{Game, LogEvent};
use crate::object::{Group, GroupId};
use crate::qty::Qty;
use crate::resolution::{ResolutionContext, StepResult, StepResultItem};
use crate::zone::{ObjectSnapshot, PilePin, ZoneId};
use mtg_ir::ability::Ability;
use mtg_ir::continuous::ContinuousModification;
use mtg_ir::effect::{Effect, ExileUntil};
use mtg_ir::keyword::KeywordId;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PhasedOut {
    pub group: Group,
    pub seat: usize,
    pub with: Option<GroupId>,
    pub until_leaves: Option<GroupId>,
}

impl Game {
    pub fn phased_out(&self, id: GroupId) -> Option<&PhasedOut> {
        self.phased_out.iter().find(|p| p.group.id == id)
    }

    pub(crate) fn permanents_even_phased_out(&mut self) -> impl Iterator<Item = &mut Group> {
        self.battlefield
            .groups
            .iter_mut()
            .chain(self.phased_out.iter_mut().map(|p| &mut p.group))
    }

    pub(crate) fn still_on_battlefield(&self, id: GroupId) -> bool {
        self.battlefield.find(id).is_some() || self.phased_out(id).is_some()
    }

    pub(crate) fn phase_for_untap_step(&mut self) {
        let active = self.active_player;
        let leaving: Vec<GroupId> = self
            .battlefield
            .groups
            .iter()
            .filter(|g| {
                self.effective_controller(g) == active
                    && self.with_characteristics(g, |c| c.keywords.contains(&KeywordId::Phasing))
            })
            .map(|g| g.id)
            .collect();
        let returning: Vec<GroupId> = if self.nothing_can_phase_in() {
            Vec::new()
        } else {
            self.phased_out
                .iter()
                .filter(|p| p.seat == active && p.with.is_none() && p.until_leaves.is_none())
                .map(|p| p.group.id)
                .collect()
        };
        for p in &mut self.phased_out {
            if p.seat == active {
                p.group.state.summoning_sick = false;
            }
        }
        self.phase_out(&leaving, None);
        self.phase_in(&returning);
        self.exile_permanents_of_players_who_left();
    }

    pub(crate) fn hand_over_phased_out(&mut self, skipped: &[usize], next: usize) {
        for p in &mut self.phased_out {
            if skipped.contains(&p.seat) {
                p.seat = next;
            }
        }
    }

    fn nothing_can_phase_in(&self) -> bool {
        self.battlefield.groups.iter().any(|g| {
            self.with_characteristics(g, |c| {
                c.iter_abilities().any(|ability| {
                    matches!(ability, Ability::Static(s)
                        if s.modifications.contains(&ContinuousModification::CantPhaseIn))
                })
            })
        })
    }

    pub(crate) fn phase_out(&mut self, direct: &[GroupId], until_leaves: Option<GroupId>) {
        let mut order: Vec<(GroupId, Option<GroupId>)> = Vec::new();
        for id in direct {
            if self.battlefield.find(*id).is_some() && !order.iter().any(|(o, _)| o == id) {
                order.push((*id, None));
            }
        }
        let mut next = 0;
        while let Some((host, _)) = order.get(next).copied() {
            next += 1;
            for g in &self.battlefield.groups {
                if g.state.attached_to != Some(host) {
                    continue;
                }
                match order.iter_mut().find(|(id, _)| *id == g.id) {
                    Some((_, with)) => *with = Some(host),
                    None => order.push((g.id, Some(host))),
                }
            }
        }
        if order.is_empty() {
            return;
        }
        let events: Vec<GameEvent> = order
            .iter()
            .filter_map(|(id, _)| self.battlefield.find(*id))
            .map(|g| GameEvent {
                kind: GameEventKind::PhasesOut { object: g.id },
                qty: g.qty.clone(),
            })
            .collect();
        self.collect_triggers_looking_back(&events);
        for (id, with) in order {
            let Some(group) = self.battlefield.find(id) else {
                continue;
            };
            let seat = self.effective_controller(group);
            self.log_phasing(id, "out");
            self.remove_group_from_combat(id);
            let Some(at) = self.battlefield.groups.iter().position(|g| g.id == id) else {
                continue;
            };
            let mut group = self.battlefield.groups.remove(at);
            group.state.paired = None;
            self.phased_out.push(PhasedOut {
                group,
                seat,
                with,
                until_leaves: until_leaves.filter(|_| with.is_none()),
            });
        }
        self.bump_characteristics_generation();
    }

    pub(crate) fn phase_in(&mut self, direct: &[GroupId]) {
        let mut order = direct.to_vec();
        let mut next = 0;
        while let Some(host) = order.get(next).copied() {
            next += 1;
            order.extend(
                self.phased_out
                    .iter()
                    .filter(|p| p.with == Some(host))
                    .map(|p| p.group.id),
            );
        }
        let mut arrived = Vec::new();
        for id in order {
            let Some(at) = self.phased_out.iter().position(|p| p.group.id == id) else {
                continue;
            };
            let phased = self.phased_out.remove(at);
            let qty = phased.group.qty.clone();
            self.battlefield.insert_group(phased.group, PilePin::Pinned);
            arrived.push((id, qty));
        }
        if arrived.is_empty() {
            return;
        }
        for (id, _) in &arrived {
            self.drop_lost_host(*id);
        }
        self.bump_characteristics_generation();
        for (object, qty) in arrived {
            self.log_phasing(object, "in");
            self.game_events.push(GameEvent {
                kind: GameEventKind::PhasesIn { object },
                qty,
            });
        }
    }

    fn drop_lost_host(&mut self, id: GroupId) {
        let Some(state) = self.battlefield.find(id).map(|g| &g.state) else {
            return;
        };
        let host_gone = state
            .attached_to
            .is_some_and(|host| self.battlefield.find(host).is_none());
        let player_gone = state
            .attached_to_player
            .is_some_and(|seat| self.players[seat].lost);
        if host_gone {
            self.be_a_creature_again(id);
        }
        if let Some(group) = self.battlefield.find_mut(id) {
            if host_gone {
                group.state.attached_to = None;
                group.state.bestowed = false;
            }
            if player_gone {
                group.state.attached_to_player = None;
            }
        }
    }

    pub(crate) fn release_held_phases(&mut self) {
        let released: Vec<GroupId> = self
            .phased_out
            .iter()
            .filter(|p| {
                p.until_leaves
                    .is_some_and(|holder| !self.still_on_battlefield(holder))
            })
            .map(|p| p.group.id)
            .collect();
        if !released.is_empty() && !self.nothing_can_phase_in() {
            self.phase_in(&released);
        }
    }

    pub(crate) fn action_phase_out(
        &mut self,
        eff: &Effect,
        controller: usize,
        context: &mut ResolutionContext,
        step_res: &mut StepResult,
    ) {
        let Effect::PhaseOut { target, until } = eff else {
            return;
        };
        let holder = match until {
            Some(ExileUntil::SourceLeaves) => {
                let source = context.source_permanent();
                if self.battlefield.find(source).is_none() {
                    return;
                }
                Some(
                    self.split_and_pin_one(ZoneId::Battlefield, source)
                        .unwrap_or(source),
                )
            }
            None => None,
        };
        let mut leaving = Vec::new();
        for (id, qty, state) in self.get_affected_groups(target, controller, context) {
            let whole = self.battlefield.find(id).is_some_and(|g| g.qty == qty);
            let id = if whole {
                id
            } else {
                let split = self.gen_group_id();
                let Some((group, slot)) = self.battlefield.split_off_in_place(id, &qty, split)
                else {
                    continue;
                };
                self.lki.copy_snapshot_to_split(id, group.id);
                self.battlefield
                    .insert_group_at(slot, group, PilePin::Pinned)
            };
            step_res.objects.push(StepResultItem {
                group_id: id,
                qty,
                snapshot: ObjectSnapshot {
                    old_group_id: id,
                    state,
                    zone: ZoneId::Battlefield,
                    types: self.types_in_play(id),
                },
            });
            leaving.push(id);
        }
        self.bump_characteristics_generation();
        self.phase_out(&leaving, holder);
    }

    fn log_phasing(&mut self, id: GroupId, direction: &str) {
        let Some(group) = self.battlefield.find(id) else {
            return;
        };
        let qty = group.qty.clone();
        let pile = self.pile_text(&self.group_name(id), &qty);
        let verb = if qty == Qty::ONE { "phases" } else { "phase" };
        self.log_events
            .push(LogEvent::Note(format!("{pile} {verb} {direction}")));
    }
}
