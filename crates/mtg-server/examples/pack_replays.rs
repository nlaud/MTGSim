//! Test fixture tool: packs JSON replay files into a `.mtgpack`, to try the replay viewer.
//!
//! `cargo run -p mtg-server --example pack_replays -- out.mtgpack [--repeat N] a.json b.json`
//!
//! Every file is written `N` times (default 1) as separate games. The game results are invented
//! for the list: the winner rotates with the game number and the turn count grows with it.
//! All files must have the same format config.

use mtg_core::ReplayFile;
use mtg_replay::{PackHeader, PackWriter, ReplayMeta};
use std::path::PathBuf;

fn main() {
    let mut out: Option<PathBuf> = None;
    let mut repeat = 1u64;
    let mut files: Vec<ReplayFile> = Vec::new();
    let mut stems: Vec<String> = Vec::new();
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        if arg == "--repeat" {
            repeat = args
                .next()
                .and_then(|v| v.parse().ok())
                .expect("--repeat takes a number");
        } else if out.is_none() {
            out = Some(PathBuf::from(arg));
        } else {
            let text = std::fs::read_to_string(&arg).expect("read replay file");
            files.push(serde_json::from_str(&text).expect("parse replay file"));
            let stem = PathBuf::from(&arg)
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_else(|| "replay".to_string());
            stems.push(stem);
        }
    }
    let out = out.expect("usage: pack_replays OUT.mtgpack [--repeat N] FILE.json...");
    let first = files.first().expect("at least one replay file");

    // A deck is named after the first file and seat that played it.
    let mut deck_table: Vec<Vec<String>> = Vec::new();
    let mut deck_names: Vec<String> = Vec::new();
    let mut indexed: Vec<Vec<u32>> = Vec::new();
    for (file, stem) in files.iter().zip(&stems) {
        let mut seats = Vec::new();
        for (seat, deck) in file.decks.iter().enumerate() {
            let at = deck_table
                .iter()
                .position(|d| d == deck)
                .unwrap_or_else(|| {
                    deck_table.push(deck.clone());
                    deck_names.push(format!("{stem}-{}", seat + 1));
                    deck_table.len() - 1
                });
            seats.push(at as u32);
        }
        indexed.push(seats);
    }

    let header = PackHeader::new(
        first.engine_version.clone(),
        first.config.clone(),
        deck_table,
        vec!["heuristic".to_string()],
    )
    .with_deck_names(deck_names);
    let mut writer = PackWriter::create(&out, header).expect("create pack");
    let mut game = 0u64;
    for _ in 0..repeat {
        for (file, decks) in files.iter().zip(&indexed) {
            let seats = file.decks.len();
            let winner = (game as usize) % seats;
            let meta = ReplayMeta {
                game,
                seed: file.seed,
                decks: decks.clone(),
                bots: vec!["heuristic".to_string(); seats],
                placements: (0..seats)
                    .map(|s| if s == winner { 1 } else { 2 })
                    .collect(),
                starting_player: 0,
                turns: 3 + (game % 17) as u32,
                decisions: file.decisions.len() as u32,
                mulligans: vec![0; seats],
                capped: game % 11 == 10,
                engine_error: false,
            };
            writer
                .write_game(&meta, &file.decisions)
                .expect("write game");
            game += 1;
        }
    }
    writer.finish().expect("finish pack");
}
