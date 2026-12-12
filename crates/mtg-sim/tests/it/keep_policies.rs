use crate::common;

use common::{TestContext, balanced_deck, catalog_for, setup_test_environment};
use mtg_core::FormatConfig;
use mtg_replay::{PackHeader, PackReader};
use mtg_sim::bot::{Bot, RandomBot};
use mtg_sim::keep::{KeepPolicy, Keeper, PackSink, meta_from_record};
use mtg_sim::runner::{
    BatchSpec, BotFactory, Entrant, EntrantSchedule, GameCaps, GameRecord, run_batch,
};
use std::sync::Arc;

fn make_decks(ctx: &TestContext) -> Vec<Vec<String>> {
    let balanced = balanced_deck(ctx);
    std::fs::write(
        ctx.data_dir.join("decks").join("synthetic-green.txt"),
        "Deck\n20 Synthetic Forest\n20 Synthetic Trampler\n",
    )
    .expect("write green deck");
    let green = mtg_sim::decks::load_deck("synthetic-green", &ctx.data_dir, &ctx.db)
        .expect("load green")
        .cards;
    let third = balanced.clone();
    vec![balanced, green, third]
}

fn run(ctx: &TestContext, players: usize, games: u64) -> (BatchSpec, Vec<GameRecord>) {
    let decks = make_decks(ctx);
    let catalog = catalog_for(ctx, &["synthetic-balanced", "synthetic-green"]);
    let bot: BotFactory = Arc::new(|| Box::new(RandomBot::new()) as Box<dyn Bot>);
    let entrants: Vec<Entrant> = (0..players)
        .map(|i| Entrant::new(i, bot.clone(), "random"))
        .collect();
    let spec = BatchSpec {
        games,
        run_seed: 99,
        threads: Some(4),
        config: FormatConfig {
            player_count: players,
            ..FormatConfig::default()
        },
        caps: GameCaps {
            max_turns: 12,
            max_decisions: 3000,
            ..GameCaps::default()
        },
        catalog,
        deck_table: decks[..players].to_vec(),
        commander_table: Vec::new(),
        companion_table: Vec::new(),
        entrants: EntrantSchedule::Fixed(entrants),
    };
    let mut records = Vec::new();
    run_batch(spec.clone(), |r| records.push(r));
    records.sort_by_key(|r| r.game);
    (spec, records)
}

fn write_pack(
    dir: &std::path::Path,
    spec: &BatchSpec,
    records: &[GameRecord],
    keeper: &Keeper,
) -> (PackReader, Vec<u64>) {
    let path = dir.join("replays.mtgpack");
    let header = PackHeader::new(
        mtg_core::ENGINE_VERSION.to_string(),
        spec.config.clone(),
        spec.deck_table.clone(),
        vec!["random".to_string()],
    );
    let sink = PackSink::spawn(&path, header).expect("spawn sink");
    // Offer in reverse to prove the writer reorders by game number.
    let mut expected = Vec::new();
    for r in records.iter().rev() {
        let keep = keeper.keeps(r);
        if keep {
            expected.push(r.game);
        }
        sink.offer(r, keep);
    }
    expected.sort_unstable();
    let written = sink.finish().expect("finish");
    assert_eq!(written as usize, expected.len());
    (PackReader::open(&path).expect("open pack"), expected)
}

fn check_pack(reader: &PackReader, records: &[GameRecord], expected: &[u64]) {
    let games: Vec<u64> = reader.index().iter().map(|m| m.game).collect();
    assert_eq!(games, expected);
    for meta in reader.index() {
        let record = &records[meta.game as usize];
        assert_eq!(*meta, meta_from_record(record));
        let replay = reader.game(meta.game).expect("decode");
        assert_eq!(replay.decisions, record.decision_list);
        assert_eq!(replay.seed, record.seed);
        assert_eq!(replay.config.player_count, record.seats.len());
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn keep_policies_keep_exactly_the_right_games() {
    for players in [2usize, 3] {
        let ctx = setup_test_environment().await;
        let (spec, records) = run(&ctx, players, 40);
        assert_eq!(records.len(), 40);
        let slugs = vec![
            "synthetic-balanced".to_string(),
            "synthetic-green".to_string(),
            "synthetic-balanced".to_string(),
        ];
        let tmp = tempfile::tempdir().unwrap();
        let policies = [
            "all",
            "none",
            "sample:7",
            "filter:turns>=5",
            "filter:winner=synthetic-green",
            "filter:mulligans>=1,turns<=12",
            "filter:capped",
            "filter:errors",
            "filter:seats=3",
        ];
        for text in policies {
            let policy: KeepPolicy = text.parse().unwrap();
            let keeper = Keeper::new(policy.clone(), spec.run_seed, spec.games, slugs.clone());
            let (reader, expected) = write_pack(tmp.path(), &spec, &records, &keeper);
            check_pack(&reader, &records, &expected);
            match policy {
                KeepPolicy::All => assert_eq!(expected.len(), 40),
                KeepPolicy::None => assert!(expected.is_empty()),
                KeepPolicy::Sample(n) => {
                    assert_eq!(expected.len() as u64, n);
                    let again = Keeper::new(policy, spec.run_seed, spec.games, slugs.clone());
                    let same: Vec<u64> = records
                        .iter()
                        .filter(|r| again.keeps(r))
                        .map(|r| r.game)
                        .collect();
                    assert_eq!(same, expected);
                }
                _ => {}
            }
        }
        // The filter terms select exactly what a direct check selects.
        let long: Keeper = Keeper::new("filter:turns>=5".parse().unwrap(), 1, 40, slugs.clone());
        let direct: Vec<u64> = records
            .iter()
            .filter(|r| r.turns >= 5)
            .map(|r| r.game)
            .collect();
        let via: Vec<u64> = records
            .iter()
            .filter(|r| long.keeps(r))
            .map(|r| r.game)
            .collect();
        assert_eq!(direct, via);
        let seats = Keeper::new("filter:seats=3".parse().unwrap(), 1, 40, slugs.clone());
        assert_eq!(
            records.iter().filter(|r| seats.keeps(r)).count(),
            if players == 3 { 40 } else { 0 }
        );
    }
}
