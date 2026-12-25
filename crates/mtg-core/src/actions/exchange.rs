use crate::continuous::{ContinuousEffectRecord, EffectFilter};
use crate::game::Game;
use crate::object::GroupId;
use crate::qty::Qty;
use crate::replacement::PendingEvent;
use crate::resolution::{ResolutionContext, StepResult};
use crate::zone::ZoneId;
use mtg_ir::continuous::{ContinuousModification, EffectDuration};
use mtg_ir::effect::Effect;
use mtg_ir::obj_ref::Value;
use mtg_ir::zone::ZoneKind;

impl Game {
    pub(crate) fn action_exchange_control(
        &mut self,
        eff: &Effect,
        controller: usize,
        context: &mut ResolutionContext,
        _step_res: &mut StepResult,
    ) {
        let Effect::ExchangeControl { first, second } = eff else {
            return;
        };
        let (Some(a), Some(b)) = self.affected_pair(first, second, controller, context) else {
            return;
        };
        let controllers = (
            self.battlefield
                .find(a)
                .map(|g| self.effective_controller(g)),
            self.battlefield
                .find(b)
                .map(|g| self.effective_controller(g)),
        );
        let (Some(ctrl_a), Some(ctrl_b)) = controllers else {
            return;
        };
        if a == b || ctrl_a == ctrl_b {
            return;
        }
        let source = context.source_permanent();
        for (object, new_controller) in [(a, ctrl_b), (b, ctrl_a)] {
            let pinned = self
                .split_and_pin_one(ZoneId::Battlefield, object)
                .unwrap_or(object);
            let id = self.gen_effect_id();
            let timestamp = self.gen_timestamp();
            if let Some(g) = self.battlefield.find_mut(pinned) {
                g.state.applied_effects.push(id);
            }
            self.continuous_effects.push(ContinuousEffectRecord {
                id,
                timestamp,
                source,
                controller,
                duration: EffectDuration::Indefinite,
                modification: ContinuousModification::ChangeController(new_controller),
                filter: EffectFilter::AppliedObjects,
                condition: None,
            });
        }
        self.bump_characteristics_generation();
    }

    pub(crate) fn action_exchange_life_totals(
        &mut self,
        eff: &Effect,
        controller: usize,
        context: &mut ResolutionContext,
        _step_res: &mut StepResult,
    ) {
        let Effect::ExchangeLifeTotals { first, second } = eff else {
            return;
        };
        let first = self.eval_context_player(first, controller, context);
        let second = self.eval_context_player(second, controller, context);
        let (Some(&p1), Some(&p2)) = (first.first(), second.first()) else {
            return;
        };
        if p1 == p2 || self.players[p1].lost || self.players[p2].lost {
            return;
        }
        let life1 = self.players[p1].life.clone();
        let life2 = self.players[p2].life.clone();
        if !self.can_change_life(p1, &life1, &life2) || !self.can_change_life(p2, &life2, &life1) {
            return;
        }
        self.change_life_to(p1, &life1, &life2);
        self.change_life_to(p2, &life2, &life1);
    }

    fn can_change_life(&self, seat: usize, from: &Qty, to: &Qty) -> bool {
        !(to > from && self.player_cant_gain_life(seat)
            || to < from && self.player_cant_lose_life(seat))
    }

    fn change_life_to(&mut self, seat: usize, from: &Qty, to: &Qty) {
        if to > from {
            self.apply_and_execute_event(PendingEvent::LifeGain {
                player: seat,
                amount: to - from,
            });
        } else if to < from {
            self.lose_life(seat, &(from - to), Qty::ONE);
        }
    }

    pub(crate) fn action_exchange_zones(
        &mut self,
        eff: &Effect,
        controller: usize,
        context: &mut ResolutionContext,
        _step_res: &mut StepResult,
    ) {
        let Effect::ExchangeZones {
            player,
            first,
            second,
        } = eff
        else {
            return;
        };
        for seat in self.eval_context_player(player, controller, context) {
            let (Some(zone_a), Some(zone_b)) =
                (player_zone(*first, seat), player_zone(*second, seat))
            else {
                continue;
            };
            let moves: Vec<_> = [(zone_a, zone_b), (zone_b, zone_a)]
                .into_iter()
                .flat_map(|(from, to)| {
                    self.zone_group_ids(from)
                        .into_iter()
                        .map(move |object| (object, from, to))
                })
                .collect();
            for (object, from, to) in moves {
                let qty = self.zone_group_qty(from, object);
                self.apply_and_execute_event(PendingEvent::ZoneChange {
                    under: None,
                    object,
                    from,
                    to,
                    qty,
                });
            }
        }
    }

    fn zone_group_ids(&self, zone: ZoneId) -> Vec<GroupId> {
        match zone {
            ZoneId::Hand(s) => self.players[s].hand.groups.iter().map(|g| g.id).collect(),
            ZoneId::Graveyard(s) => self.players[s]
                .graveyard
                .iter_top_to_bottom()
                .map(|g| g.id)
                .collect(),
            ZoneId::Library(s) => self.players[s]
                .library
                .iter_top_to_bottom()
                .map(|g| g.id)
                .collect(),
            _ => Vec::new(),
        }
    }

    fn zone_group_qty(&self, zone: ZoneId, id: GroupId) -> Qty {
        let group = match zone {
            ZoneId::Hand(s) => self.players[s].hand.find(id),
            ZoneId::Graveyard(s) => self.players[s].graveyard.find(id),
            ZoneId::Library(s) => self.players[s].library.find(id),
            _ => None,
        };
        group.map_or(Qty::ONE, |g| g.qty.clone())
    }

    pub(crate) fn action_exchange_life_with_toughness(
        &mut self,
        eff: &Effect,
        controller: usize,
        context: &mut ResolutionContext,
        _step_res: &mut StepResult,
    ) {
        let Effect::ExchangeLifeWithToughness { player, target } = eff else {
            return;
        };
        let Some(&seat) = self
            .eval_context_player(player, controller, context)
            .first()
        else {
            return;
        };
        let Some((gid, qty, _)) = self
            .get_affected_groups(target, controller, context)
            .into_iter()
            .next()
        else {
            return;
        };
        let Some(toughness) = self
            .battlefield
            .find(gid)
            .and_then(|g| self.with_characteristics(g, |c| c.toughness))
        else {
            return;
        };
        let life = self.players[seat].life.clone();
        let new_life = Qty::from(i64::from(toughness));
        if self.players[seat].lost || !self.can_change_life(seat, &life, &new_life) {
            return;
        }
        self.change_life_to(seat, &life, &new_life);
        let id = self.gen_effect_id();
        self.modify_battlefield_state(gid, &qty, |state| state.applied_effects.push(id));
        let timestamp = self.gen_timestamp();
        self.continuous_effects.push(ContinuousEffectRecord {
            id,
            timestamp,
            source: context.source_permanent(),
            controller,
            duration: EffectDuration::Indefinite,
            modification: ContinuousModification::SetToughness(Value::Fixed(life)),
            filter: EffectFilter::AppliedObjects,
            condition: None,
        });
        self.bump_characteristics_generation();
    }
}

fn player_zone(zone: ZoneKind, seat: usize) -> Option<ZoneId> {
    match zone {
        ZoneKind::Hand => Some(ZoneId::Hand(seat)),
        ZoneKind::Graveyard => Some(ZoneId::Graveyard(seat)),
        ZoneKind::Library => Some(ZoneId::Library(seat)),
        _ => None,
    }
}
