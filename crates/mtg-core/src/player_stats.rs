use crate::continuous::ComputedCharacteristics;
use crate::day_night::DayNight;
use crate::events::{GameEvent, GameEventKind};
use crate::game::Game;
use crate::object::{ObjectKind, ObjectState, TargetChoice};
use crate::qty::Qty;
use mtg_ir::filter::TargetController;
use mtg_ir::mana::{Color, ManaColor, ManaCost};
use mtg_ir::{Filter, PlayerRef, PlayerStat};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TurnTally {
    pub descended: Qty,
    pub dilemmas: u64,
    pub crimes: u64,
    pub exhaust_abilities: u64,
    pub nonland_left_or_warped: bool,
    pub freerunning: bool,
    pub spell_mana: u64,
    pub damage_taken: Qty,
    pub life_lost: Qty,
    pub types_that_damaged_a_player: std::collections::BTreeSet<String>,
}

pub fn stat_is_plain(stat: &PlayerStat) -> bool {
    match stat {
        PlayerStat::Devotion(_) | PlayerStat::PartySize => false,
        PlayerStat::DescendedThisTurn
        | PlayerStat::DilemmasFacedThisTurn
        | PlayerStat::CrimesCommittedThisTurn
        | PlayerStat::ExhaustAbilitiesActivatedThisTurn
        | PlayerStat::NonlandLeftOrWarpedThisTurn
        | PlayerStat::ManaSpentOnSpellsThisTurn
        | PlayerStat::DamageToOpponentsThisTurn
        | PlayerStat::Speed
        | PlayerStat::Monarch
        | PlayerStat::Initiative
        | PlayerStat::CitysBlessing
        | PlayerStat::EnduringStory
        | PlayerStat::ItIsDay
        | PlayerStat::ItIsNight
        | PlayerStat::LifeLostThisTurn
        | PlayerStat::RadCounters => true,
    }
}

pub fn layers_read_stat(stat: &PlayerStat) -> bool {
    matches!(stat, PlayerStat::Devotion(_)) || stat_is_plain(stat)
}

pub const PARTY_TYPES: [&str; 4] = ["Cleric", "Rogue", "Warrior", "Wizard"];

/// The creatures of one pile that could be in a party (rule 700.8).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PartyCandidate {
    pub group: crate::object::GroupId,
    /// The indexes in `PARTY_TYPES` of the party types these creatures have.
    pub party_types: Vec<usize>,
    pub count: usize,
}

pub(crate) fn devotion_among<'a>(
    permanents: impl IntoIterator<Item = (&'a Qty, &'a ComputedCharacteristics)>,
    seat: usize,
    colors: &[Color],
) -> Qty {
    let mut total = Qty::ZERO;
    for (qty, chars) in permanents {
        if chars.controller != seat {
            continue;
        }
        if let Some(cost) = &chars.mana_cost {
            total += &(qty * &Qty::from(i64::from(devotion_in_cost(cost, colors))));
        }
    }
    total
}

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

pub fn party_size(creatures: &[PartyCandidate]) -> usize {
    fn fill(slot: usize, creatures: &mut [PartyCandidate]) -> usize {
        if slot == PARTY_TYPES.len() {
            return 0;
        }
        let mut best = fill(slot + 1, creatures);
        for i in 0..creatures.len() {
            if creatures[i].count > 0 && creatures[i].party_types.contains(&slot) {
                creatures[i].count -= 1;
                best = best.max(1 + fill(slot + 1, creatures));
                creatures[i].count += 1;
            }
        }
        best
    }
    let mut pool: Vec<PartyCandidate> = creatures
        .iter()
        .filter(|c| !c.party_types.is_empty() && c.count > 0)
        .cloned()
        .collect();
    fill(0, &mut pool)
}

impl Game {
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
            | PlayerRef::DefendingPlayer(_)
            | PlayerRef::Chosen
            | PlayerRef::Enchanted => Vec::new(),
        }
    }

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

    pub(crate) fn player_stat(&self, stat: &PlayerStat, seat: usize) -> Qty {
        let tally = &self.players[seat].tally;
        match stat {
            PlayerStat::Devotion(colors) => self.devotion(seat, colors),
            PlayerStat::PartySize => Qty::from(self.party_size_of(seat)),
            PlayerStat::DescendedThisTurn => tally.descended.clone(),
            PlayerStat::DilemmasFacedThisTurn => Qty::from(tally.dilemmas as i64),
            PlayerStat::CrimesCommittedThisTurn => Qty::from(tally.crimes as i64),
            PlayerStat::ExhaustAbilitiesActivatedThisTurn => {
                Qty::from(tally.exhaust_abilities as i64)
            }
            PlayerStat::NonlandLeftOrWarpedThisTurn => Qty::from(i64::from(
                self.players
                    .iter()
                    .any(|player| player.tally.nonland_left_or_warped),
            )),
            PlayerStat::ManaSpentOnSpellsThisTurn => Qty::from(tally.spell_mana as i64),
            PlayerStat::DamageToOpponentsThisTurn => (0..self.players.len())
                .filter(|other| *other != seat)
                .fold(Qty::ZERO, |sum, other| {
                    &sum + &self.players[other].tally.damage_taken
                }),
            PlayerStat::Monarch => Qty::from(i64::from(self.monarch == Some(seat))),
            PlayerStat::Initiative => Qty::from(i64::from(self.initiative == Some(seat))),
            PlayerStat::CitysBlessing => Qty::from(i64::from(self.players[seat].citys_blessing)),
            PlayerStat::EnduringStory => Qty::from(i64::from(self.players[seat].enduring_story)),
            PlayerStat::ItIsDay => Qty::from(i64::from(self.day_night == Some(DayNight::Day))),
            PlayerStat::ItIsNight => Qty::from(i64::from(self.day_night == Some(DayNight::Night))),
            PlayerStat::LifeLostThisTurn => tally.life_lost.clone(),
            PlayerStat::RadCounters => Qty::from(i64::from(self.rad_counters(seat))),
            PlayerStat::Speed => Qty::from(i64::from(self.players[seat].speed.unwrap_or(0))),
        }
    }

    pub fn plain_player_stat(&self, stat: &PlayerStat, seat: usize) -> Option<i64> {
        if !stat_is_plain(stat) {
            return None;
        }
        self.player_stat(stat, seat).to_i64()
    }

    pub(crate) fn devotion(&self, seat: usize, colors: &[Color]) -> Qty {
        let permanents: Vec<_> = self
            .battlefield
            .groups
            .iter()
            .map(|group| (&group.qty, self.compute_characteristics(group)))
            .collect();
        devotion_among(
            permanents.iter().map(|(qty, chars)| (*qty, chars.as_ref())),
            seat,
            colors,
        )
    }

    pub(crate) fn party_size_of(&self, seat: usize) -> usize {
        party_size(&self.party_candidates(seat))
    }

    pub(crate) fn note_left_battlefield(&mut self, permanent: crate::object::GroupId) {
        let Some(group) = self.battlefield.find(permanent) else {
            return;
        };
        let controller = self.effective_controller(group);
        if self.players[controller].tally.nonland_left_or_warped {
            return;
        }
        let land = self.with_characteristics(group, |c| {
            c.card_types.contains(&mtg_ir::card_type::CardType::Land)
        });
        if !land {
            self.tally_mut(controller).nonland_left_or_warped = true;
        }
    }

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
            self.tally_mut(owner).descended += qty;
        }
    }

    pub(crate) fn tally_mut(&mut self, seat: usize) -> &mut TurnTally {
        self.bump_characteristics_generation();
        &mut self.players[seat].tally
    }

    pub(crate) fn targets_commit_crime(&self, actor: usize, targets: &[TargetChoice]) -> bool {
        targets.iter().any(|t| match t {
            TargetChoice::Skipped => false,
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

    pub(crate) fn note_crime_if_committed(&mut self, actor: usize, targets: &[TargetChoice]) {
        if self.targets_commit_crime(actor, targets) {
            self.tally_mut(actor).crimes += 1;
            self.game_events.push(GameEvent {
                kind: GameEventKind::CommitsCrime { player: actor },
                qty: Qty::ONE,
            });
        }
    }

    pub(crate) fn note_spell_mana_spent(&mut self, seat: usize, spent: u64) {
        if spent == 0 {
            return;
        }
        if let Some(pending) = self.pending_cast.as_mut() {
            pending.mana_spent += spent;
        }
        let before = self.players[seat].tally.spell_mana;
        let after = before + spent;
        self.tally_mut(seat).spell_mana = after;
        self.game_events.push(GameEvent {
            kind: GameEventKind::Expends {
                player: seat,
                before,
                after,
            },
            qty: Qty::ONE,
        });
    }

    pub(crate) fn note_damage_taken(&mut self, seat: usize, amount: &Qty) {
        self.tally_mut(seat).damage_taken += amount;
    }

    pub(crate) fn note_dilemma(&mut self, seat: usize) {
        self.tally_mut(seat).dilemmas += 1;
        self.game_events.push(GameEvent {
            kind: GameEventKind::FacesDilemma { player: seat },
            qty: Qty::ONE,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pile(party_types: Vec<usize>, count: usize) -> PartyCandidate {
        PartyCandidate {
            group: crate::object::GroupId(0),
            party_types,
            count,
        }
    }

    #[test]
    fn a_creature_with_two_types_fills_only_one_slot() {
        assert_eq!(party_size(&[pile(vec![0, 1], 1)]), 1);
    }

    #[test]
    fn creatures_are_counted_so_that_the_party_is_as_large_as_possible() {
        assert_eq!(party_size(&[pile(vec![0, 1], 1), pile(vec![1], 1)]), 2);
        assert_eq!(party_size(&[pile(vec![2], 4)]), 1);
        assert_eq!(party_size(&[pile(vec![2, 3], 2)]), 2);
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
