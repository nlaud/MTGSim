//! Criterion benches: games per second, `Game::clone` and `Game::determinize`.
//!
//! Run with `cargo bench -p mtg-sim`. The tracked budget is checked by `mtg-sim bench-check`.

use criterion::{Criterion, Throughput, criterion_group, criterion_main};
use mtg_core::rng::Rng;
use mtg_sim::workload::{Workload, WorkloadBot};
use std::hint::black_box;

fn games_per_second(c: &mut Criterion) {
    let workload = Workload::new().expect("invented workload");
    let games = 20u64;
    let mut group = c.benchmark_group("games");
    group.sample_size(10);
    group.throughput(Throughput::Elements(games));
    for (name, bot) in [
        ("random_2_seats", WorkloadBot::Random),
        ("heuristic_2_seats", WorkloadBot::Heuristic),
    ] {
        group.bench_function(name, |b| {
            b.iter(|| black_box(workload.play(games, 1, bot, 1)));
        });
    }
    group.finish();
}

fn state_copies(c: &mut Criterion) {
    let workload = Workload::new().expect("invented workload");
    let game = workload.mid_game(7);
    c.bench_function("game_clone_mid_game", |b| {
        b.iter(|| black_box(game.clone()));
    });
    let mut rng = Rng::seed_from_u64(3);
    c.bench_function("game_determinize_mid_game", |b| {
        b.iter(|| black_box(game.determinize(0, &mut rng)));
    });
}

criterion_group!(benches, games_per_second, state_copies);
criterion_main!(benches);
