//! Abilities that a player has (rule 113.1b), such as "You have hexproof".

use crate::events::{GameEvent, GameEventKind};
use crate::game::Game;
use crate::qty::Qty;
use mtg_ir::ability::Ability;
use mtg_ir::continuous::ContinuousModification;
use mtg_ir::keyword::KeywordId;
use mtg_ir::mana::ManaCost;

use crate::object::ObjectState;

impl Game {
    /// The keyword abilities that static abilities of permanents give to a player. The player
    /// has no abilities unless an effect gives them (rule 113.1b).
    pub fn player_keywords(&self, seat: usize) -> Vec<KeywordId> {
        let mut keywords = Vec::new();
        for group in &self.battlefield.groups {
            let chars = self.compute_characteristics(group);
            if chars.controller != seat {
                continue;
            }
            for ability in &chars.abilities {
                let Ability::Static(sa) = ability else {
                    continue;
                };
                if let Some(cond) = &sa.condition
                    && !self.eval_condition(cond, seat)
                {
                    continue;
                }
                for m in &sa.modifications {
                    if let ContinuousModification::PlayerKeyword(kw) = m
                        && !keywords.contains(kw)
                    {
                        keywords.push(*kw);
                    }
                }
            }
        }
        keywords
    }

    /// Whether a static ability lets `seat` spend mana as though it were mana of any color
    /// (rule 118.14).
    pub(crate) fn spends_mana_as_any_color(&self, seat: usize) -> bool {
        self.player_limited(seat, |m| match m {
            ContinuousModification::SpendManaAsAnyColor => {
                Some(mtg_ir::continuous::PlayerScope::You)
            }
            _ => None,
        })
    }

    /// The cost `seat` has to pay with mana: when mana may be spent as though it were of any
    /// color, every colored symbol is paid like generic mana (rule 118.14).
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

    /// Whether a static ability of a permanent stops `seat` from gaining life (rule 119.7).
    pub(crate) fn player_cant_gain_life(&self, seat: usize) -> bool {
        self.player_limited(seat, |m| match m {
            ContinuousModification::CantGainLife(scope) => Some(*scope),
            _ => None,
        })
    }

    /// How many more cards `seat` may draw this turn: none when an ability says the player
    /// can't draw cards, one fewer than the second card with a one-a-turn limit (rule 121.2b).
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

    /// Whether the choice to draw cards that `effects` offers `controller` cannot be taken: the
    /// player can't draw at all, or an effect limits the draw to one card and the choice is
    /// for more (rules 121.2b, 121.3).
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

    /// Whether a static ability of a permanent stops `seat` from losing life (rule 119.8).
    pub(crate) fn player_cant_lose_life(&self, seat: usize) -> bool {
        self.player_limited(seat, |m| match m {
            ContinuousModification::CantLoseLife(scope) => Some(*scope),
            _ => None,
        })
    }

    /// The player loses life, unless an ability says they can't (rule 119.8). `times` counts the
    /// identical effects that did it at once.
    pub(crate) fn lose_life(&mut self, seat: usize, amount: &Qty, times: Qty) {
        if self.player_cant_lose_life(seat) {
            return;
        }
        self.players[seat].life -= amount;
        self.game_events.push(GameEvent {
            kind: GameEventKind::LifeChange {
                player: seat,
                delta: -amount.to_i64().unwrap_or(0),
            },
            qty: times,
        });
    }

    /// Whether a static ability of a permanent limits `seat` in the way `limit` looks for.
    pub(crate) fn player_limited(
        &self,
        seat: usize,
        limit: impl Fn(&ContinuousModification) -> Option<mtg_ir::continuous::PlayerScope>,
    ) -> bool {
        use mtg_ir::continuous::PlayerScope;
        self.battlefield.groups.iter().any(|group| {
            self.with_characteristics(group, |chars| {
                chars.abilities.iter().any(|ability| {
                    let Ability::Static(sa) = ability else {
                        return false;
                    };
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
                            .is_none_or(|c| self.eval_condition(c, chars.controller))
                })
            })
        })
    }

    /// Whether a spell or ability of `source_seat` may not choose this player as a target.
    pub(crate) fn player_untargetable_by(&self, player: usize, source_seat: usize) -> bool {
        crate::keywords::is_untargetable_by(&self.player_keywords(player), player != source_seat)
    }

    /// Whether an ability of the spell or of a permanent says the spell can't be countered
    /// (rule 113.6g). The spell's own ability works on the stack.
    pub(crate) fn stack_object_cant_be_countered(&self, state: &ObjectState) -> bool {
        self.stack_object_says(state, |m| {
            matches!(m, ContinuousModification::CantBeCountered)
        })
    }

    /// Whether an ability of the spell or of a permanent says the spell can't be copied
    /// (rule 113.6g).
    pub(crate) fn stack_object_cant_be_copied(&self, state: &ObjectState) -> bool {
        self.stack_object_says(state, |m| matches!(m, ContinuousModification::CantBeCopied))
    }

    fn stack_object_says(
        &self,
        state: &ObjectState,
        wanted: impl Fn(&ContinuousModification) -> bool,
    ) -> bool {
        let says = |abilities: &[Ability], own: bool, viewer: usize| {
            abilities.iter().any(|a| match a {
                Ability::Static(sa) => {
                    sa.modifications.iter().any(&wanted)
                        && (own
                            || (sa.filter != mtg_ir::filter::Filter::SelfRef
                                && self.state_matches_filter(state, &sa.filter, viewer)))
                }
                _ => false,
            })
        };
        if let Some(def) = self.get_card_def(&state.kind)
            && says(&def.active_face(state).abilities, true, state.controller.0)
        {
            return true;
        }
        self.battlefield.groups.iter().any(|g| {
            let chars = self.compute_characteristics(g);
            says(&chars.abilities, false, chars.controller)
        })
    }
}
