//! Numbers the game keeps about a player: devotion, party, descended, dilemmas, crimes and
//! mana spent to cast spells (rules 700.5, 700.8, 700.11, 700.13, 700.14, 700.17).

use crate::events::{GameEvent, GameEventKind};
use crate::game::Game;
use crate::object::{ObjectKind, ObjectState, TargetChoice};
use crate::qty::Qty;
use mtg_ir::filter::TargetController;
use mtg_ir::mana::{Color, ManaColor, ManaCost};
use mtg_ir::{CardType, Filter, PlayerRef, PlayerStat};

/// What a player did this turn that the stats count. It starts again at zero every turn.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TurnTally {
    /// Permanent cards put into the player's graveyard (rule 700.11).
    pub descended: Qty,
    /// Spells and abilities the player chose modes for (rule 700.17).
    pub dilemmas: u64,
    /// Crimes the player committed (rule 700.13).
    pub crimes: u64,
    /// Mana the player spent to cast spells (rule 700.14).
    pub spell_mana: u64,
}

/// The creature types of a party, one creature for each (rule 700.8).
pub const PARTY_TYPES: [&str; 4] = ["Cleric", "Rogue", "Warrior", "Wizard"];

/// How many mana symbols of the cost count for the colors (rule 700.5): a symbol of one of the
/// colors, or a hybrid symbol that is one of them, counts once.
pub fn devotion_in_cost(cost: &ManaCost, colors: &[Color]) -> u32 {
    let wants = |c: ManaColor| c.to_color().is_some_and(|c| colors.contains(&c));
    let mut total = 0;
    for (color, count) in [
        (ManaColor::White, cost.white),
        (ManaColor::Blue, cost.blue),
        (ManaColor::Black, cost.black),
        (ManaColor::Red, cost.red),
        (ManaColor::Green, cost.green),
    ] {
        if wants(color) {
            total += count;
        }
    }
    total
        + cost
            .hybrid
            .iter()
            .filter(|(a, b)| wants(*a) || wants(*b))
            .count() as u32
}

/// The most party slots that creatures can fill, a creature filling one slot of a type it has
/// (rule 700.8b). Each entry holds the party types of one creature and how many such creatures
/// there are.
pub fn party_size(creatures: &[(Vec<usize>, usize)]) -> usize {
    fn fill(slot: usize, creatures: &mut [(Vec<usize>, usize)]) -> usize {
        if slot == PARTY_TYPES.len() {
            return 0;
        }
        // Leave the slot empty, or fill it with one creature that can.
        let mut best = fill(slot + 1, creatures);
        for i in 0..creatures.len() {
            if creatures[i].1 > 0 && creatures[i].0.contains(&slot) {
                creatures[i].1 -= 1;
                best = best.max(1 + fill(slot + 1, creatures));
                creatures[i].1 += 1;
            }
        }
        best
    }
    let mut pool: Vec<(Vec<usize>, usize)> = creatures
        .iter()
        .filter(|(types, qty)| !types.is_empty() && *qty > 0)
        .cloned()
        .collect();
    fill(0, &mut pool)
}

impl Game {
    /// The seats a player reference names for a stat, seen from `controller`.
    pub(crate) fn stat_seats(&self, player: &PlayerRef, controller: usize) -> Vec<usize> {
        match player {
            PlayerRef::You => vec![controller],
            PlayerRef::Each(Filter::Controller(TargetController::Opponent)) => {
                (0..self.players.len())
                    .filter(|s| *s != controller)
                    .collect()
            }
            PlayerRef::Each(_) => (0..self.players.len()).collect(),
            PlayerRef::Target(_)
            | PlayerRef::Controller(_)
            | PlayerRef::Owner(_)
            | PlayerRef::TriggeringPlayer
            | PlayerRef::DefendingPlayer(_) => Vec::new(),
        }
    }

    /// The value of a player stat; when several players match, the greatest counts.
    pub(crate) fn eval_player_stat(
        &self,
        stat: &PlayerStat,
        player: &PlayerRef,
        controller: usize,
    ) -> Qty {
        self.stat_seats(player, controller)
            .into_iter()
            .map(|seat| self.player_stat(stat, seat))
            .max()
            .unwrap_or(Qty::ZERO)
    }

    /// The value of a player stat for one seat.
    pub(crate) fn player_stat(&self, stat: &PlayerStat, seat: usize) -> Qty {
        let tally = &self.players[seat].tally;
        match stat {
            PlayerStat::Devotion(colors) => self.devotion(seat, colors),
            PlayerStat::PartySize => Qty::from(self.party_size_of(seat)),
            PlayerStat::DescendedThisTurn => tally.descended.clone(),
            PlayerStat::DilemmasFacedThisTurn => Qty::from(tally.dilemmas as i64),
            PlayerStat::CrimesCommittedThisTurn => Qty::from(tally.crimes as i64),
            PlayerStat::ManaSpentOnSpellsThisTurn => Qty::from(tally.spell_mana as i64),
            PlayerStat::Monarch => Qty::from(i64::from(self.monarch == Some(seat))),
            PlayerStat::Initiative => Qty::from(i64::from(self.initiative == Some(seat))),
            PlayerStat::RadCounters => Qty::from(i64::from(self.rad_counters(seat))),
            PlayerStat::Speed => Qty::from(i64::from(self.players[seat].speed.unwrap_or(0))),
        }
    }

    /// A player's devotion to the colors: the mana symbols among the mana costs of the
    /// permanents they control (rule 700.5). A copy effect changes the mana cost; no other
    /// effect does (rule 700.5a).
    pub(crate) fn devotion(&self, seat: usize, colors: &[Color]) -> Qty {
        let mut total = Qty::ZERO;
        for group in &self.battlefield.groups {
            let chars = self.compute_characteristics(group);
            if chars.controller != seat {
                continue;
            }
            let Some(cost) = &chars.mana_cost else {
                continue;
            };
            let symbols = devotion_in_cost(cost, colors);
            if symbols > 0 {
                total += &(&group.qty * &Qty::from(i64::from(symbols)));
            }
        }
        total
    }

    /// The number of creatures in a player's party (rule 700.8a).
    pub(crate) fn party_size_of(&self, seat: usize) -> usize {
        let mut creatures: Vec<(Vec<usize>, usize)> = Vec::new();
        for group in &self.battlefield.groups {
            let chars = self.compute_characteristics(group);
            if chars.controller != seat || !chars.card_types.contains(&CardType::Creature) {
                continue;
            }
            let types: Vec<usize> = PARTY_TYPES
                .iter()
                .enumerate()
                .filter(|(_, t)| {
                    chars.subtypes.iter().any(|s| {
                        s.eq_ignore_ascii_case(t) || s == mtg_ir::continuous::ALL_CREATURE_TYPES
                    })
                })
                .map(|(i, _)| i)
                .collect();
            // A group of more than four creatures fills no more than the four slots.
            let qty = group
                .qty
                .to_usize()
                .map_or(PARTY_TYPES.len(), |n| n.min(PARTY_TYPES.len()));
            creatures.push((types, qty));
        }
        party_size(&creatures)
    }

    /// Notes a card that was put into a player's graveyard: a permanent card means the player
    /// descended (rule 700.11). A token is not a card, and a copy of a spell is not either.
    pub(crate) fn note_graveyard_entry(&mut self, owner: usize, state: &ObjectState, qty: &Qty) {
        if state.is_copy {
            return;
        }
        let ObjectKind::Card(_) = &state.kind else {
            return;
        };
        let is_permanent_card = self
            .get_card_def(&state.kind)
            .is_some_and(|def| def.active_face(state).is_permanent());
        if is_permanent_card {
            self.players[owner].tally.descended += qty;
        }
    }

    /// True if any target in `targets` is an opponent, a permanent/spell/ability an opponent
    /// controls, or a card in an opponent's graveyard (rule 700.13).
    pub(crate) fn targets_commit_crime(&self, actor: usize, targets: &[TargetChoice]) -> bool {
        targets.iter().any(|t| match t {
            TargetChoice::Player(p) => p.0 != actor,
            TargetChoice::Object(gid) => {
                if let Some(g) = self.battlefield.find(*gid) {
                    self.effective_controller(g) != actor
                } else if let Some(g) = self.stack.find(*gid) {
                    g.state.controller.0 != actor
                } else {
                    (0..self.players.len())
                        .any(|s| s != actor && self.players[s].graveyard.find(*gid).is_some())
                }
            }
        })
    }

    /// Records a crime if a spell or ability placed on the stack targets an opponent or their
    /// permanent, spell, ability, or graveyard card (rule 700.13).
    pub(crate) fn note_crime_if_committed(&mut self, actor: usize, targets: &[TargetChoice]) {
        if self.targets_commit_crime(actor, targets) {
            self.players[actor].tally.crimes += 1;
            self.game_events.push(GameEvent {
                kind: GameEventKind::CommitsCrime { player: actor },
                qty: Qty::ONE,
            });
        }
    }

    /// Records mana spent to cast a spell and emits an expend event when the total crosses
    /// thresholds (rule 700.14).
    pub(crate) fn note_spell_mana_spent(&mut self, seat: usize, spent: u64) {
        if spent == 0 {
            return;
        }
        let before = self.players[seat].tally.spell_mana;
        let after = before + spent;
        self.players[seat].tally.spell_mana = after;
        self.game_events.push(GameEvent {
            kind: GameEventKind::Expends {
                player: seat,
                before,
                after,
            },
            qty: Qty::ONE,
        });
    }

    /// Records that a player chose one or more modes for a spell or ability (rule 700.17).
    pub(crate) fn note_dilemma(&mut self, seat: usize) {
        self.players[seat].tally.dilemmas += 1;
        self.game_events.push(GameEvent {
            kind: GameEventKind::FacesDilemma { player: seat },
            qty: Qty::ONE,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_creature_with_two_types_fills_only_one_slot() {
        assert_eq!(party_size(&[(vec![0, 1], 1)]), 1);
    }

    #[test]
    fn creatures_are_counted_so_that_the_party_is_as_large_as_possible() {
        assert_eq!(party_size(&[(vec![0, 1], 1), (vec![1], 1)]), 2);
        assert_eq!(party_size(&[(vec![2], 4)]), 1);
        assert_eq!(party_size(&[(vec![2, 3], 2)]), 2);
    }

    #[test]
    fn devotion_counts_hybrid_symbols_of_either_color() {
        let mut cost = ManaCost {
            red: 2,
            ..ManaCost::default()
        };
        cost.hybrid.push((ManaColor::Red, ManaColor::White));
        cost.hybrid.push((ManaColor::Blue, ManaColor::White));
        assert_eq!(devotion_in_cost(&cost, &[Color::Red]), 3);
        assert_eq!(devotion_in_cost(&cost, &[Color::Red, Color::White]), 4);
        assert_eq!(devotion_in_cost(&cost, &[Color::Green]), 0);
    }
}
