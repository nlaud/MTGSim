use mtg_core::player_stats::{layers_read_stat, stat_is_plain};
use mtg_core::{FormatConfig, Game, Qty, SimpleCatalog};
use mtg_ir::PlayerStat;
use mtg_ir::mana::Color;
use std::sync::Arc;

fn every_stat() -> Vec<PlayerStat> {
    let stats = vec![
        PlayerStat::Devotion(vec![Color::Red]),
        PlayerStat::PartySize,
        PlayerStat::DescendedThisTurn,
        PlayerStat::DilemmasFacedThisTurn,
        PlayerStat::CrimesCommittedThisTurn,
        PlayerStat::ManaSpentOnSpellsThisTurn,
        PlayerStat::DamageToOpponentsThisTurn,
        PlayerStat::Speed,
        PlayerStat::Monarch,
        PlayerStat::Initiative,
        PlayerStat::RadCounters,
        PlayerStat::CitysBlessing,
        PlayerStat::EnduringStory,
        PlayerStat::ItIsDay,
        PlayerStat::ItIsNight,
        PlayerStat::LifeLostThisTurn,
    ];
    for stat in &stats {
        match stat {
            PlayerStat::Devotion(_)
            | PlayerStat::PartySize
            | PlayerStat::DescendedThisTurn
            | PlayerStat::DilemmasFacedThisTurn
            | PlayerStat::CrimesCommittedThisTurn
            | PlayerStat::ExhaustAbilitiesActivatedThisTurn
            | PlayerStat::NonlandLeftOrWarpedThisTurn
            | PlayerStat::ManaSpentOnSpellsThisTurn
            | PlayerStat::DamageToOpponentsThisTurn
            | PlayerStat::Speed
            | PlayerStat::Monarch
            | PlayerStat::Initiative
            | PlayerStat::RadCounters
            | PlayerStat::CitysBlessing
            | PlayerStat::EnduringStory
            | PlayerStat::ItIsDay
            | PlayerStat::ItIsNight
            | PlayerStat::LifeLostThisTurn => {}
        }
    }
    stats
}

fn game() -> Game {
    Game::new(
        FormatConfig {
            player_count: 2,
            starting_life: Qty::from(20),
            starting_hand_size: 0,
            ..FormatConfig::default()
        },
        mtg_core::SeatDeck::from_mains(vec![vec![], vec![]]),
        42,
        Arc::new(SimpleCatalog::new()),
    )
    .expect("game new")
}

#[test]
fn the_layer_system_reads_every_stat_the_game_records_except_the_party_size() {
    let game = game();
    let facts = game.player_facts();
    let mut unread = Vec::new();
    for stat in every_stat() {
        let looked_up = (facts.stats)(&stat, 0).is_some();
        assert_eq!(looked_up, stat_is_plain(&stat), "{stat:?}");
        if !layers_read_stat(&stat) {
            unread.push(stat);
        }
    }
    assert_eq!(
        unread,
        vec![PlayerStat::PartySize],
        "a stat that the layer system cannot read must be added to this list on purpose, and \
         the ir-lint then reports every static ability that compares it"
    );
}
