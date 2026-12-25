use crate::combat::{AttackTarget, CombatMove};
use crate::decision::DecisionError;
use crate::events::{GameEvent, GameEventKind};
use crate::game::Game;
use crate::keywords::keyword_abilities;
use crate::object::GroupId;
use crate::qty::Qty;
use crate::resolution::ResolutionContext;
use crate::zone::PilePin;
use mtg_ir::effect::Affected;
use mtg_ir::filter::Filter;
use mtg_ir::keyword::{KeywordId, KeywordQuality};
use serde::{Deserialize, Serialize};

const MOST_SPLIT_COPIES: usize = 32;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct BandRule {
    pub starters: Vec<GroupId>,
    pub others: Vec<GroupId>,
    pub most_others: Option<u32>,
}

impl BandRule {
    pub fn largest_band(
        &self,
        attacks: &[(GroupId, Qty, AttackTarget)],
        target: AttackTarget,
    ) -> Option<Vec<usize>> {
        let most_others = self.most_others.map_or(usize::MAX, |most| {
            usize::try_from(most).unwrap_or(usize::MAX)
        });
        let on = |ids: &[GroupId], most: usize| -> Vec<usize> {
            attacks
                .iter()
                .enumerate()
                .filter(|(_, (id, qty, attacked))| {
                    *attacked == target && *qty == Qty::ONE && ids.contains(id)
                })
                .map(|(i, _)| i)
                .take(most)
                .collect()
        };
        let mut band = on(&self.starters, usize::MAX);
        if band.is_empty() {
            return None;
        }
        band.extend(on(&self.others, most_others));
        (band.len() > 1).then_some(band)
    }

    fn allows(&self, members: &[(GroupId, Qty)]) -> bool {
        let others = members
            .iter()
            .filter(|(id, _)| !self.starters.contains(id))
            .collect::<Vec<_>>();
        let count = others.iter().fold(Qty::ZERO, |sum, (_, qty)| &sum + qty);
        others.len() < members.len()
            && others.iter().all(|(id, _)| self.others.contains(id))
            && self
                .most_others
                .is_none_or(|most| count <= Qty::from(i64::from(most)))
    }
}

impl Game {
    fn bands_with_other(&self, id: GroupId) -> Vec<Filter> {
        self.battlefield.find(id).map_or_else(Vec::new, |group| {
            self.with_characteristics(group, |c| {
                keyword_abilities(&c.abilities, KeywordId::BandsWithOther)
                    .filter_map(|ability| match &ability.quality {
                        Some(KeywordQuality::Filter(filter)) => Some(filter.clone()),
                        _ => None,
                    })
                    .collect()
            })
        })
    }

    fn has_banding(&self, id: GroupId) -> bool {
        self.battlefield
            .find(id)
            .is_some_and(|g| self.has_keyword(&g.state, KeywordId::Banding))
    }

    fn is_quality(&self, id: GroupId, quality: &Filter) -> bool {
        self.battlefield
            .find(id)
            .is_some_and(|g| self.matches_filter_static(g, quality, self.effective_controller(g)))
    }

    pub(crate) fn band_rules(&self, attackers: &[GroupId]) -> Vec<BandRule> {
        let split = |others: Vec<GroupId>, starters: Vec<GroupId>, most_others| BandRule {
            starters,
            others,
            most_others,
        };
        let mut rules = Vec::new();
        let (starters, others): (Vec<GroupId>, Vec<GroupId>) =
            attackers.iter().partition(|id| self.has_banding(**id));
        rules.push(split(others, starters, Some(1)));
        let mut qualities: Vec<Filter> = Vec::new();
        for id in attackers {
            for quality in self.bands_with_other(*id) {
                if !qualities.contains(&quality) {
                    qualities.push(quality);
                }
            }
        }
        for quality in qualities {
            let (starters, others) = attackers
                .iter()
                .filter(|id| self.is_quality(**id, &quality))
                .partition(|id| self.bands_with_other(**id).contains(&quality));
            rules.push(split(others, starters, None));
        }
        let creatures = |ids: &[GroupId]| {
            ids.iter()
                .filter_map(|id| self.battlefield.find(*id))
                .fold(Qty::ZERO, |sum, g| &sum + &g.qty)
        };
        rules.retain(|rule| {
            !rule.starters.is_empty()
                && &creatures(&rule.starters) + &creatures(&rule.others) > Qty::ONE
        });
        rules
    }

    pub(crate) fn check_bands(
        &self,
        rules: &[BandRule],
        attacks: &[(GroupId, Qty, AttackTarget)],
        bands: &[Vec<usize>],
    ) -> Result<(), DecisionError> {
        let refuse = |why: &str| Err(DecisionError::InvalidDecision(why.to_string()));
        let mut used = vec![false; attacks.len()];
        for band in bands {
            let mut members: Vec<(GroupId, Qty)> = Vec::new();
            let mut target = None;
            for index in band {
                let Some((id, qty, attacked)) = attacks.get(*index) else {
                    return refuse("A band can only have attacking creatures");
                };
                if std::mem::replace(&mut used[*index], true) {
                    return refuse("A creature can be in only one band");
                }
                if *target.get_or_insert(*attacked) != *attacked {
                    return refuse("The creatures in a band must attack the same defender");
                }
                members.push((*id, qty.clone()));
            }
            let size = members.iter().fold(Qty::ZERO, |sum, (_, qty)| &sum + qty);
            if size <= Qty::ONE {
                return refuse("A band needs two or more creatures");
            }
            if !rules.iter().any(|rule| rule.allows(&members)) {
                return refuse("Those creatures cannot attack as a band");
            }
        }
        Ok(())
    }

    pub(crate) fn is_banded(&self, attacker: GroupId) -> bool {
        self.band_of(attacker).is_some()
    }

    fn band_of(&self, attacker: GroupId) -> Option<u32> {
        self.battlefield.find(attacker)?.state.band
    }

    pub(crate) fn band_members(&self, band: u32) -> Vec<GroupId> {
        self.attacks
            .iter()
            .map(|a| a.attacker_group)
            .filter(|id| self.band_of(*id) == Some(band))
            .collect()
    }

    fn split_in_singles(&mut self, id: GroupId) -> Vec<GroupId> {
        let copies = self
            .battlefield
            .find(id)
            .and_then(|g| g.qty.to_usize())
            .filter(|copies| *copies <= MOST_SPLIT_COPIES)
            .unwrap_or(1);
        let mut singles = vec![id];
        for _ in 1..copies {
            let single = self.split_from_pile(id, &Qty::ONE);
            singles.push(single);
        }
        if let Some(group) = self.battlefield.groups.iter_mut().find(|g| g.id == id) {
            group.pinned = true;
        }
        self.bump_characteristics_generation();
        singles
    }

    pub(crate) fn block_whole_bands(
        &mut self,
        new_blockers: &[GroupId],
        declared: bool,
        was_blocked: bool,
    ) {
        let mut bands: Vec<u32> = Vec::new();
        for block in &self.blocks {
            if let Some(band) = self.band_of(block.attacker_group)
                && new_blockers.contains(&block.blocker_group)
                && !bands.contains(&band)
            {
                bands.push(band);
            }
        }
        for band in bands {
            self.block_whole_band(band, new_blockers, declared, was_blocked);
        }
    }

    fn block_whole_band(
        &mut self,
        band: u32,
        new_blockers: &[GroupId],
        declared: bool,
        was_blocked: bool,
    ) {
        let members: Vec<GroupId> = self
            .band_members(band)
            .into_iter()
            .flat_map(|id| self.split_in_singles(id))
            .collect();
        let mut blockers: Vec<GroupId> = Vec::new();
        for block in &self.blocks {
            if members.contains(&block.attacker_group) && !blockers.contains(&block.blocker_group) {
                blockers.push(block.blocker_group);
            }
        }
        let (new, old): (Vec<GroupId>, Vec<GroupId>) = blockers
            .into_iter()
            .partition(|id| new_blockers.contains(id));
        let new: Vec<GroupId> = new
            .into_iter()
            .flat_map(|id| self.split_in_singles(id))
            .collect();
        let qty_of = |game: &Self, id: GroupId| {
            game.battlefield
                .find(id)
                .map_or(Qty::ZERO, |g| g.qty.clone())
        };
        let total = old
            .iter()
            .chain(&new)
            .fold(Qty::ZERO, |sum, id| &sum + &qty_of(self, *id));
        let blockers = total
            .to_usize()
            .and_then(|n| u32::try_from(n).ok())
            .unwrap_or(u32::MAX);
        for blocker in &new {
            let qty = qty_of(self, *blocker);
            for (i, attacker) in members.iter().enumerate() {
                if !self
                    .blocks
                    .iter()
                    .any(|b| b.blocker_group == *blocker && b.attacker_group == *attacker)
                {
                    self.add_block(*blocker, qty.clone(), *attacker);
                }
                if declared {
                    self.game_events.push(GameEvent {
                        kind: GameEventKind::Blocks {
                            blocker: *blocker,
                            attacker: *attacker,
                            first: i == 0,
                        },
                        qty: qty.clone(),
                    });
                }
                self.game_events.push(GameEvent {
                    kind: GameEventKind::BecomesBlocked {
                        attacker: *attacker,
                        blocker: Some(*blocker),
                        blockers,
                    },
                    qty: &qty * &qty_of(self, *attacker),
                });
            }
        }
        if !was_blocked {
            self.note_blocked(&members, blockers);
        }
    }

    fn note_blocked(&mut self, attackers: &[GroupId], blockers: u32) {
        for attacker in attackers {
            self.blocked_attackers.insert(*attacker);
            self.set_unblocked(*attacker, false);
            let qty = self
                .battlefield
                .find(*attacker)
                .map_or(Qty::ZERO, |g| g.qty.clone());
            self.game_events.push(GameEvent {
                kind: GameEventKind::BecomesBlocked {
                    attacker: *attacker,
                    blocker: None,
                    blockers,
                },
                qty,
            });
        }
    }

    pub(crate) fn action_become_blocked(
        &mut self,
        target: &Affected,
        controller: usize,
        context: &mut ResolutionContext,
    ) {
        for (id, qty, _) in self.get_affected_groups(target, controller, context) {
            let attacking = self.attacks.iter().any(|a| a.attacker_group == id);
            if !attacking || self.blocked_attackers.contains(&id) {
                continue;
            }
            let blocked = match self.band_of(id) {
                Some(band) => self.band_members(band),
                None => vec![self.split_from_pile(id, &qty)],
            };
            self.note_blocked(&blocked, 0);
        }
        self.bump_characteristics_generation();
    }

    pub(crate) fn split_from_pile(&mut self, id: GroupId, qty: &Qty) -> GroupId {
        if self.battlefield.find(id).is_none_or(|g| g.qty <= *qty) {
            return id;
        }
        let new_id = self.gen_group_id();
        let Some((part, place)) = self.battlefield.split_off_in_place(id, qty, new_id) else {
            return id;
        };
        let part = self
            .battlefield
            .insert_group_at(place, part, PilePin::Pinned);
        self.move_combat_members(id, CombatMove::To(part), qty);
        part
    }

    pub(crate) fn opposing_player_divides(&self, others: &[(GroupId, Qty)]) -> bool {
        others.iter().any(|(id, copies)| {
            self.has_banding(*id)
                || self.bands_with_other(*id).iter().any(|quality| {
                    self.is_quality(*id, quality)
                        && (*copies > Qty::ONE
                            || others
                                .iter()
                                .any(|(other, _)| other != id && self.is_quality(*other, quality)))
                })
        })
    }
}
