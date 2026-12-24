use crate::continuous::ComputedAbility;
use crate::events::{GameEvent, GameEventKind};
use crate::game::Game;
use crate::qty::Qty;
use mtg_ir::ability::Ability;
use mtg_ir::continuous::ContinuousModification;
use mtg_ir::keyword::KeywordId;
use mtg_ir::mana::ManaCost;

use crate::object::ObjectState;

const MOST_LIFE_CHANGES_KEPT: usize = 64;

impl Game {
    pub fn player_keywords(&self, seat: usize) -> Vec<KeywordId> {
        let mut keywords = Vec::new();
        for group in &self.battlefield.groups {
            let chars = self.compute_characteristics(group);
            if chars.controller != seat {
                continue;
            }
            for (ab_idx, ability) in chars.iter_abilities().enumerate() {
                let Ability::Static(sa) = ability else {
                    continue;
                };
                if let Some(cond) = &sa.condition
                    && !self.eval_condition(cond, seat)
                {
                    continue;
                }
                for m in &sa.modifications {
                    if let ContinuousModification::PlayerKeyword(kw) = m {
                        if !keywords.contains(kw) {
                            keywords.push(*kw);
                        }
                        self.record_static_rule_hit_by_group(group.id, ab_idx);
                    }
                }
            }
        }
        keywords
    }

    pub(crate) fn spends_mana_as_any_color(&self, seat: usize) -> bool {
        self.player_limited(seat, |m| match m {
            ContinuousModification::SpendManaAsAnyColor => {
                Some(mtg_ir::continuous::PlayerScope::You)
            }
            _ => None,
        })
    }

    pub(crate) fn payable_cost(&self, seat: usize, cost: &ManaCost) -> ManaCost {
        if !self.spends_mana_as_any_color(seat) {
            return cost.clone();
        }
        let mut out = cost.clone();
        out.generic += out.white + out.blue + out.black + out.red + out.green;
        out.white = 0;
        out.blue = 0;
        out.black = 0;
        out.red = 0;
        out.green = 0;
        out
    }

    pub(crate) fn player_cant_gain_life(&self, seat: usize) -> bool {
        self.player_limited_with_record(
            seat,
            |m| match m {
                ContinuousModification::CantGainLife(scope) => Some(*scope),
                _ => None,
            },
            true,
        )
    }

    pub(crate) fn player_cant_gain_life_raw(&self, seat: usize) -> bool {
        self.player_limited_with_record(
            seat,
            |m| match m {
                ContinuousModification::CantGainLife(scope) => Some(*scope),
                _ => None,
            },
            false,
        )
    }

    pub(crate) fn draws_allowed(&self, seat: usize) -> usize {
        if self.player_limited(seat, |m| match m {
            ContinuousModification::CantDraw(scope) => Some(*scope),
            _ => None,
        }) {
            return 0;
        }
        if self.player_limited(seat, |m| match m {
            ContinuousModification::CantDrawMoreThanOne(scope) => Some(*scope),
            _ => None,
        }) {
            return 1usize.saturating_sub(self.players[seat].cards_drawn_this_turn);
        }
        usize::MAX
    }

    pub(crate) fn draw_choice_blocked(
        &self,
        controller: usize,
        effects: &[mtg_ir::effect::Effect],
    ) -> bool {
        effects.iter().any(|e| {
            let mtg_ir::effect::Effect::Draw { count, player } = e else {
                return false;
            };
            if *player != mtg_ir::PlayerRef::You {
                return false;
            }
            let allowed = self.draws_allowed(controller);
            let mtg_ir::Value::Fixed(n) = count else {
                return allowed == 0;
            };
            allowed == 0 || (allowed != usize::MAX && *n > mtg_ir::Qty::ONE)
        })
    }

    pub(crate) fn player_cant_lose_life(&self, seat: usize) -> bool {
        self.player_limited_with_record(
            seat,
            |m| match m {
                ContinuousModification::CantLoseLife(scope) => Some(*scope),
                _ => None,
            },
            true,
        )
    }

    pub(crate) fn player_cant_lose_life_raw(&self, seat: usize) -> bool {
        self.player_limited_with_record(
            seat,
            |m| match m {
                ContinuousModification::CantLoseLife(scope) => Some(*scope),
                _ => None,
            },
            false,
        )
    }

    pub(crate) fn record_life_change(&mut self, player: usize, delta: Qty) {
        if delta < Qty::ZERO {
            self.tally_mut(player).life_lost += &-delta.clone();
        }
        if self.life_changes.len() == MOST_LIFE_CHANGES_KEPT {
            self.life_changes.remove(0);
        }
        self.life_changes
            .push(crate::events::LifeChangeEvent { player, delta });
    }

    /// Forgets the life changes that an earlier update showed. The server calls it before it
    /// applies the decision that starts the next update.
    pub fn clear_life_changes(&mut self) {
        self.life_changes.clear();
    }

    pub(crate) fn lose_life(&mut self, seat: usize, amount: &Qty, event_qty: Qty) {
        if amount.is_zero() || self.player_cant_lose_life(seat) {
            return;
        }
        self.players[seat].life -= amount;
        self.record_life_change(seat, -amount);
        self.game_events.push(GameEvent {
            kind: GameEventKind::LifeChange {
                player: seat,
                delta: -amount.to_i64().unwrap_or(0),
            },
            qty: event_qty,
        });
    }

    pub(crate) fn player_limited(
        &self,
        seat: usize,
        limit: impl Fn(&ContinuousModification) -> Option<mtg_ir::continuous::PlayerScope>,
    ) -> bool {
        self.player_limited_with_record(seat, limit, true)
    }

    fn player_limited_with_record(
        &self,
        seat: usize,
        limit: impl Fn(&ContinuousModification) -> Option<mtg_ir::continuous::PlayerScope>,
        record: bool,
    ) -> bool {
        use mtg_ir::continuous::PlayerScope;
        let mut hit = None;
        let found = self.battlefield.groups.iter().any(|group| {
            self.with_characteristics(group, |chars| {
                chars.iter_abilities().enumerate().any(|(ab_idx, ability)| {
                    let Ability::Static(sa) = ability else {
                        return false;
                    };
                    let matched =
                        sa.modifications
                            .iter()
                            .filter_map(&limit)
                            .any(|scope| match scope {
                                PlayerScope::Everyone => true,
                                PlayerScope::You => chars.controller == seat,
                                PlayerScope::Opponents => chars.controller != seat,
                            })
                            && sa
                                .condition
                                .as_ref()
                                .is_none_or(|c| self.eval_condition(c, chars.controller));
                    if matched && record {
                        hit = Some((group.id, ab_idx));
                    }
                    matched
                })
            })
        });
        if let Some((gid, ab_idx)) = hit {
            self.record_static_rule_hit_by_group(gid, ab_idx);
        }
        found
    }

    pub fn shown_player_keywords(&self) -> Vec<Vec<mtg_ir::keyword::KeywordAbility>> {
        (0..self.players.len())
            .map(|seat| {
                let plain = self
                    .player_keywords(seat)
                    .into_iter()
                    .map(|kind| mtg_ir::keyword::KeywordAbility::with_cost(kind, Vec::new()));
                let with = self
                    .player_keyword_abilities(seat)
                    .into_iter()
                    .filter_map(|entry| match entry.ability {
                        Ability::KeywordWith(keyword) => Some(keyword),
                        _ => None,
                    });
                plain.chain(with).collect()
            })
            .collect()
    }

    pub fn player_keyword_abilities(&self, seat: usize) -> Vec<ComputedAbility> {
        let mut abilities = Vec::new();
        for group in &self.battlefield.groups {
            self.with_characteristics(group, |chars| {
                if chars.controller != seat {
                    return;
                }
                for ability in chars.iter_abilities() {
                    let Ability::Static(sa) = ability else {
                        continue;
                    };
                    let granted: Vec<_> = sa
                        .modifications
                        .iter()
                        .filter_map(|m| match m {
                            ContinuousModification::PlayerKeywordWith(ka) => Some(ka),
                            _ => None,
                        })
                        .collect();
                    if granted.is_empty()
                        || sa
                            .condition
                            .as_ref()
                            .is_some_and(|cond| !self.eval_condition(cond, seat))
                    {
                        continue;
                    }
                    abilities.extend(granted.into_iter().map(|ka| {
                        ComputedAbility::new(Ability::KeywordWith(ka.clone()), Some(group.id))
                    }));
                }
            });
        }
        abilities
    }

    pub(crate) fn stack_object_cant_be_countered(&self, state: &ObjectState) -> bool {
        self.stack_object_says(state, |m| {
            matches!(m, ContinuousModification::CantBeCountered)
        })
    }

    pub(crate) fn stack_object_cant_be_copied(&self, state: &ObjectState) -> bool {
        self.stack_object_says(state, |m| matches!(m, ContinuousModification::CantBeCopied))
    }

    fn stack_object_says(
        &self,
        state: &ObjectState,
        wanted: impl Fn(&ContinuousModification) -> bool,
    ) -> bool {
        let own = self.get_card_def(&state.kind).is_some_and(|def| {
            def.active_face(state)
                .abilities
                .iter()
                .any(|a| matches!(a, Ability::Static(sa) if sa.modifications.iter().any(&wanted)))
        });
        own || self.battlefield.groups.iter().any(|g| {
            let chars = self.compute_characteristics(g);
            chars.iter_abilities().any(|a| {
                matches!(a, Ability::Static(sa) if sa.modifications.iter().any(&wanted)
                    && sa.filter != mtg_ir::filter::Filter::SelfRef
                    && self.state_matches_filter(state, &sa.filter, Some(g.id), chars.controller))
            })
        })
    }
}
