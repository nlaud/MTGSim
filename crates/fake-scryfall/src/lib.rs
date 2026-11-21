//! Fake Scryfall server for testing card downloads, caching, and lookups.

use axum::Router;
use axum::body::{Body, Bytes};
use axum::extract::{Path as AxumPath, Query, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use flate2::Compression;
use flate2::write::GzEncoder;
use serde::{Deserialize, Serialize};
use std::io::Write;
use std::net::SocketAddr;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll};
use tokio::net::TcpListener;
use tokio::sync::oneshot;
mod table_ui_cards;

pub const DEFAULT_UPDATED_AT: &str = "2026-11-16T12:00:00Z";

#[derive(Clone)]
pub struct AppState {
    pub inner: Arc<Mutex<ServerState>>,
}

pub struct ServerState {
    pub base_url: String,
    pub updated_at: String,
    pub bulk_downloads_count: usize,
    pub image_downloads_count: usize,
    pub named_lookups_count: usize,
    /// Each bulk file request, with the byte it starts at.
    pub bulk_requests: Vec<(String, usize)>,
    /// A planned stall for the next requests of one bulk file.
    pub stall: Option<BulkStall>,
}

/// Makes the next `times` requests of `file` send `after_bytes` bytes and then stall.
#[derive(Debug, Clone)]
pub struct BulkStall {
    pub file: String,
    pub after_bytes: usize,
    pub times: u32,
}

#[derive(Debug, Deserialize)]
pub struct NamedQuery {
    pub exact: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct BumpRequest {
    pub updated_at: String,
}

pub fn create_png(width: u32, height: u32, r: u8, g: u8, b: u8) -> Vec<u8> {
    let mut buf = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut buf, width, height);
        encoder.set_color(png::ColorType::Rgb);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().expect("png header write failed");
        let mut row = Vec::with_capacity((width * 3) as usize);
        for _ in 0..width {
            row.extend_from_slice(&[r, g, b]);
        }
        let full_data = row.repeat(height as usize);
        writer
            .write_image_data(&full_data)
            .expect("png write failed");
    }
    buf
}

/// Builds a synthetic card image: a framed diagonal gradient whose hue comes from `seed`.
/// Each card id gets its own colors, so a test or a person can tell a loaded image
/// from an empty box and tell different cards apart.
pub fn create_card_png(width: u32, height: u32, seed: u32) -> Vec<u8> {
    let hue = (seed.wrapping_mul(2_654_435_761) >> 8) % 360;
    let (r0, g0, b0) = hsv_to_rgb(hue as f32, 0.55, 0.85);
    let (r1, g1, b1) = hsv_to_rgb(((hue + 40) % 360) as f32, 0.7, 0.35);
    let border = (width.min(height) / 24).max(2);
    let mut data = Vec::with_capacity((width * height * 3) as usize);
    for y in 0..height {
        for x in 0..width {
            let edge = x < border || y < border || x >= width - border || y >= height - border;
            let t = (x as f32 / width as f32 + y as f32 / height as f32) / 2.0;
            let stripe = ((x + y) / (border * 3)).is_multiple_of(2);
            let mix = |a: u8, b: u8| (a as f32 * (1.0 - t) + b as f32 * t) as u8;
            let (mut r, mut g, mut b) = (mix(r0, r1), mix(g0, g1), mix(b0, b1));
            if stripe {
                r = r.saturating_sub(14);
                g = g.saturating_sub(14);
                b = b.saturating_sub(14);
            }
            if edge {
                (r, g, b) = (0x10, 0x14, 0x18);
            }
            data.extend_from_slice(&[r, g, b]);
        }
    }
    let mut buf = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut buf, width, height);
        encoder.set_color(png::ColorType::Rgb);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().expect("png header write failed");
        writer.write_image_data(&data).expect("png write failed");
    }
    buf
}

fn hsv_to_rgb(h: f32, s: f32, v: f32) -> (u8, u8, u8) {
    let c = v * s;
    let x = c * (1.0 - ((h / 60.0) % 2.0 - 1.0).abs());
    let m = v - c;
    let (r, g, b) = match (h / 60.0) as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    (
        ((r + m) * 255.0) as u8,
        ((g + m) * 255.0) as u8,
        ((b + m) * 255.0) as u8,
    )
}

pub fn build_synthetic_cards(base_url: &str) -> Vec<serde_json::Value> {
    let mut cards = build_core_synthetic_cards(base_url);
    cards.extend(table_ui_cards::build_table_ui_cards(base_url));
    cards
}

fn build_core_synthetic_cards(base_url: &str) -> Vec<serde_json::Value> {
    vec![
        // 1. Normal creature
        serde_json::json!({
            "id": "11111111-1111-1111-1111-111111111111",
            "oracle_id": "00000000-0000-0000-0000-000000000001",
            "name": "Synthetic Bear",
            "layout": "normal",
            "mana_cost": "{1}{G}",
            "cmc": 2.0,
            "type_line": "Creature - Synthetic Bear",
            "oracle_text": "When Synthetic Bear enters the battlefield, target player smiles.",
            "colors": ["G"],
            "color_identity": ["G"],
            "keywords": [],
            "legalities": {
                "standard": "legal",
                "pioneer": "legal",
                "modern": "legal",
                "legacy": "legal",
                "vintage": "legal",
                "pauper": "legal",
                "commander": "legal"
            },
            "games": ["paper"],
            "set": "syn",
            "collector_number": "1",
            "lang": "en",
            "released_at": "2026-01-01",
            "image_status": "highres_scan",
            "image_uris": {
                "grid": format!("{base_url}/images/11111111-1111-1111-1111-111111111111/0/grid.png?t=1700000000"),
                "display": format!("{base_url}/images/11111111-1111-1111-1111-111111111111/0/display.png?t=1700000000"),
                "normal": format!("{base_url}/images/11111111-1111-1111-1111-111111111111/0/normal.png?t=1700000000"),
                "large": format!("{base_url}/images/11111111-1111-1111-1111-111111111111/0/large.png?t=1700000000"),
                "art_crop": format!("{base_url}/images/11111111-1111-1111-1111-111111111111/0/art_crop.png?t=1700000000")
            },
            "power": "2",
            "toughness": "2",
            "artist": "Synthetic Artist 1"
        }),
        // 2. Basic land
        serde_json::json!({
            "id": "22222222-2222-2222-2222-222222222222",
            "oracle_id": "00000000-0000-0000-0000-000000000002",
            "name": "Synthetic Plains",
            "layout": "normal",
            "mana_cost": "",
            "cmc": 0.0,
            "type_line": "Basic Land - Synthetic Plains",
            "oracle_text": "({T}: Add {W}.)",
            "colors": [],
            "color_identity": ["W"],
            "keywords": [],
            "legalities": {
                "standard": "legal",
                "pioneer": "legal",
                "modern": "legal",
                "legacy": "legal",
                "vintage": "legal",
                "pauper": "legal",
                "commander": "legal"
            },
            "games": ["paper"],
            "set": "syn",
            "collector_number": "2",
            "lang": "en",
            "released_at": "2026-01-01",
            "image_status": "highres_scan",
            "image_uris": {
                "grid": format!("{base_url}/images/22222222-2222-2222-2222-222222222222/0/grid.png?t=1700000000"),
                "display": format!("{base_url}/images/22222222-2222-2222-2222-222222222222/0/display.png?t=1700000000"),
                "normal": format!("{base_url}/images/22222222-2222-2222-2222-222222222222/0/normal.png?t=1700000000"),
                "large": format!("{base_url}/images/22222222-2222-2222-2222-222222222222/0/large.png?t=1700000000"),
                "art_crop": format!("{base_url}/images/22222222-2222-2222-2222-222222222222/0/art_crop.png?t=1700000000")
            },
            "artist": "Synthetic Artist 2"
        }),
        // 3. Split card
        serde_json::json!({
            "id": "33333333-3333-3333-3333-333333333333",
            "oracle_id": "00000000-0000-0000-0000-000000000003",
            "name": "Synthetic Fire // Synthetic Ice",
            "layout": "split",
            "mana_cost": "{1}{R} // {1}{U}",
            "cmc": 4.0,
            "type_line": "Instant // Instant",
            "oracle_text": "Synthetic Fire deals 2 synthetic damage to any synthetic target.\n//\nTap target permanent.",
            "colors": ["R", "U"],
            "color_identity": ["R", "U"],
            "keywords": [],
            "legalities": {
                "standard": "legal",
                "pioneer": "legal",
                "modern": "legal",
                "legacy": "legal",
                "vintage": "legal",
                "pauper": "legal",
                "commander": "legal"
            },
            "games": ["paper"],
            "set": "syn",
            "collector_number": "3",
            "lang": "en",
            "released_at": "2026-01-01",
            "image_status": "highres_scan",
            "image_uris": {
                "grid": format!("{base_url}/images/33333333-3333-3333-3333-333333333333/0/grid.png?t=1700000000"),
                "display": format!("{base_url}/images/33333333-3333-3333-3333-333333333333/0/display.png?t=1700000000"),
                "normal": format!("{base_url}/images/33333333-3333-3333-3333-333333333333/0/normal.png?t=1700000000"),
                "large": format!("{base_url}/images/33333333-3333-3333-3333-333333333333/0/large.png?t=1700000000"),
                "art_crop": format!("{base_url}/images/33333333-3333-3333-3333-333333333333/0/art_crop.png?t=1700000000")
            },
            "card_faces": [
                {
                    "object": "card_face",
                    "name": "Synthetic Fire",
                    "mana_cost": "{1}{R}",
                    "type_line": "Instant",
                    "oracle_text": "Synthetic Fire deals 2 synthetic damage to any synthetic target."
                },
                {
                    "object": "card_face",
                    "name": "Synthetic Ice",
                    "mana_cost": "{1}{U}",
                    "type_line": "Instant",
                    "oracle_text": "Tap target permanent."
                }
            ],
            "artist": "Synthetic Artist 3"
        }),
        // 4. Two-sided transform card
        serde_json::json!({
            "id": "44444444-4444-4444-4444-444444444444",
            "oracle_id": "00000000-0000-0000-0000-000000000004",
            "name": "Synthetic Day // Synthetic Night",
            "layout": "transform",
            "cmc": 2.0,
            "type_line": "Creature - Human // Creature - Werewolf",
            "colors": ["W"],
            "color_identity": ["W"],
            "keywords": ["Transform"],
            "legalities": {
                "standard": "legal",
                "pioneer": "legal",
                "modern": "legal",
                "legacy": "legal",
                "vintage": "legal",
                "pauper": "legal",
                "commander": "legal"
            },
            "games": ["paper"],
            "set": "syn",
            "collector_number": "4",
            "lang": "en",
            "released_at": "2026-01-01",
            "card_faces": [
                {
                    "object": "card_face",
                    "name": "Synthetic Day",
                    "mana_cost": "{1}{W}",
                    "type_line": "Creature - Human",
                    "oracle_text": "At the beginning of upkeep, transform Synthetic Day.",
                    "power": "2",
                    "toughness": "2",
                    "image_uris": {
                        "grid": format!("{base_url}/images/44444444-4444-4444-4444-444444444444/0/grid.png?t=1700000000"),
                        "display": format!("{base_url}/images/44444444-4444-4444-4444-444444444444/0/display.png?t=1700000000"),
                        "normal": format!("{base_url}/images/44444444-4444-4444-4444-444444444444/0/normal.png?t=1700000000"),
                        "large": format!("{base_url}/images/44444444-4444-4444-4444-444444444444/0/large.png?t=1700000000"),
                "art_crop": format!("{base_url}/images/44444444-4444-4444-4444-444444444444/0/art_crop.png?t=1700000000")
                    }
                },
                {
                    "object": "card_face",
                    "name": "Synthetic Night",
                    "mana_cost": "",
                    "type_line": "Creature - Werewolf",
                    "oracle_text": "Synthetic Night has trample.",
                    "power": "4",
                    "toughness": "4",
                    "image_uris": {
                        "grid": format!("{base_url}/images/44444444-4444-4444-4444-444444444444/1/grid.png?t=1700000000"),
                        "display": format!("{base_url}/images/44444444-4444-4444-4444-444444444444/1/display.png?t=1700000000"),
                        "normal": format!("{base_url}/images/44444444-4444-4444-4444-444444444444/1/normal.png?t=1700000000"),
                        "large": format!("{base_url}/images/44444444-4444-4444-4444-444444444444/1/large.png?t=1700000000"),
                "art_crop": format!("{base_url}/images/44444444-4444-4444-4444-444444444444/1/art_crop.png?t=1700000000")
                    }
                }
            ],
            "artist": "Synthetic Artist 4"
        }),
        // 5. Adventure card
        serde_json::json!({
            "id": "55555555-5555-5555-5555-555555555555",
            "oracle_id": "00000000-0000-0000-0000-000000000005",
            "name": "Synthetic Knight // Synthetic Quest",
            "layout": "adventure",
            "mana_cost": "{2}{W}",
            "cmc": 3.0,
            "type_line": "Creature - Knight // Sorcery - Adventure",
            "oracle_text": "First strike.\n//\nSearch your library for a synthetic card.",
            "colors": ["W"],
            "color_identity": ["W"],
            "keywords": ["First strike"],
            "legalities": {
                "standard": "legal",
                "pioneer": "legal",
                "modern": "legal",
                "legacy": "legal",
                "vintage": "legal",
                "pauper": "legal",
                "commander": "legal"
            },
            "games": ["paper"],
            "set": "syn",
            "collector_number": "5",
            "lang": "en",
            "released_at": "2026-01-01",
            "image_status": "highres_scan",
            "image_uris": {
                "grid": format!("{base_url}/images/55555555-5555-5555-5555-555555555555/0/grid.png?t=1700000000"),
                "display": format!("{base_url}/images/55555555-5555-5555-5555-555555555555/0/display.png?t=1700000000"),
                "normal": format!("{base_url}/images/55555555-5555-5555-5555-555555555555/0/normal.png?t=1700000000"),
                "large": format!("{base_url}/images/55555555-5555-5555-5555-555555555555/0/large.png?t=1700000000"),
                "art_crop": format!("{base_url}/images/55555555-5555-5555-5555-555555555555/0/art_crop.png?t=1700000000")
            },
            "card_faces": [
                {
                    "object": "card_face",
                    "name": "Synthetic Knight",
                    "mana_cost": "{2}{W}",
                    "type_line": "Creature - Knight",
                    "oracle_text": "First strike.",
                    "power": "2",
                    "toughness": "2"
                },
                {
                    "object": "card_face",
                    "name": "Synthetic Quest",
                    "mana_cost": "{W}",
                    "type_line": "Sorcery - Adventure",
                    "oracle_text": "Search your library for a synthetic card."
                }
            ],
            "artist": "Synthetic Artist 5"
        }),
        // 6. Banned in Modern card
        serde_json::json!({
            "id": "66666666-6666-6666-6666-666666666666",
            "oracle_id": "00000000-0000-0000-0000-000000000006",
            "name": "Synthetic Banned Artifact",
            "layout": "normal",
            "mana_cost": "{0}",
            "cmc": 0.0,
            "type_line": "Artifact",
            "oracle_text": "{T}: Draw three synthetic cards.",
            "colors": [],
            "color_identity": [],
            "keywords": [],
            "legalities": {
                "standard": "not_legal",
                "pioneer": "not_legal",
                "modern": "banned",
                "legacy": "legal",
                "vintage": "legal",
                "pauper": "not_legal",
                "commander": "legal"
            },
            "games": ["paper"],
            "set": "syn",
            "collector_number": "6",
            "lang": "en",
            "released_at": "2026-01-01",
            "image_status": "highres_scan",
            "image_uris": {
                "grid": format!("{base_url}/images/66666666-6666-6666-6666-666666666666/0/grid.png?t=1700000000"),
                "display": format!("{base_url}/images/66666666-6666-6666-6666-666666666666/0/display.png?t=1700000000"),
                "normal": format!("{base_url}/images/66666666-6666-6666-6666-666666666666/0/normal.png?t=1700000000"),
                "large": format!("{base_url}/images/66666666-6666-6666-6666-666666666666/0/large.png?t=1700000000"),
                "art_crop": format!("{base_url}/images/66666666-6666-6666-6666-666666666666/0/art_crop.png?t=1700000000")
            },
            "artist": "Synthetic Artist 6"
        }),
        // 7. Restricted in Vintage card
        serde_json::json!({
            "id": "77777777-7777-7777-7777-777777777777",
            "oracle_id": "00000000-0000-0000-0000-000000000007",
            "name": "Synthetic Restricted Lotus",
            "layout": "normal",
            "mana_cost": "{0}",
            "cmc": 0.0,
            "type_line": "Artifact",
            "oracle_text": "{T}, Sacrifice Synthetic Restricted Lotus: Add three mana of any one synthetic color.",
            "colors": [],
            "color_identity": [],
            "keywords": [],
            "legalities": {
                "standard": "not_legal",
                "pioneer": "not_legal",
                "modern": "not_legal",
                "legacy": "banned",
                "vintage": "restricted",
                "pauper": "not_legal",
                "commander": "banned"
            },
            "games": ["paper"],
            "set": "syn",
            "collector_number": "7",
            "lang": "en",
            "released_at": "2026-01-01",
            "image_status": "highres_scan",
            "image_uris": {
                "grid": format!("{base_url}/images/77777777-7777-7777-7777-777777777777/0/grid.png?t=1700000000"),
                "display": format!("{base_url}/images/77777777-7777-7777-7777-777777777777/0/display.png?t=1700000000"),
                "normal": format!("{base_url}/images/77777777-7777-7777-7777-777777777777/0/normal.png?t=1700000000"),
                "large": format!("{base_url}/images/77777777-7777-7777-7777-777777777777/0/large.png?t=1700000000"),
                "art_crop": format!("{base_url}/images/77777777-7777-7777-7777-777777777777/0/art_crop.png?t=1700000000")
            },
            "artist": "Synthetic Artist 7"
        }),
        // 8. Not legal in Modern card
        serde_json::json!({
            "id": "88888888-8888-8888-8888-888888888888",
            "oracle_id": "00000000-0000-0000-0000-000000000008",
            "name": "Synthetic Vintage Sorcery",
            "layout": "normal",
            "mana_cost": "{1}{U}",
            "cmc": 2.0,
            "type_line": "Sorcery",
            "oracle_text": "Take an extra synthetic turn after this one.",
            "colors": ["U"],
            "color_identity": ["U"],
            "keywords": [],
            "legalities": {
                "standard": "not_legal",
                "pioneer": "not_legal",
                "modern": "not_legal",
                "legacy": "legal",
                "vintage": "legal",
                "pauper": "not_legal",
                "commander": "legal"
            },
            "games": ["paper"],
            "set": "syn",
            "collector_number": "8",
            "lang": "en",
            "released_at": "2026-01-01",
            "image_status": "highres_scan",
            "image_uris": {
                "grid": format!("{base_url}/images/88888888-8888-8888-8888-888888888888/0/grid.png?t=1700000000"),
                "display": format!("{base_url}/images/88888888-8888-8888-8888-888888888888/0/display.png?t=1700000000"),
                "normal": format!("{base_url}/images/88888888-8888-8888-8888-888888888888/0/normal.png?t=1700000000"),
                "large": format!("{base_url}/images/88888888-8888-8888-8888-888888888888/0/large.png?t=1700000000"),
                "art_crop": format!("{base_url}/images/88888888-8888-8888-8888-888888888888/0/art_crop.png?t=1700000000")
            },
            "artist": "Synthetic Artist 8"
        }),
        // 9. Card whose text says a deck can have any number of copies
        serde_json::json!({
            "id": "99999999-9999-9999-9999-999999999999",
            "oracle_id": "00000000-0000-0000-0000-000000000009",
            "name": "Synthetic Relentless Rat",
            "layout": "normal",
            "mana_cost": "{1}{B}{B}",
            "cmc": 3.0,
            "type_line": "Creature - Rat",
            "oracle_text": "A deck can have any number of cards named Synthetic Relentless Rat.",
            "colors": ["B"],
            "color_identity": ["B"],
            "keywords": [],
            "legalities": {
                "standard": "legal",
                "pioneer": "legal",
                "modern": "legal",
                "legacy": "legal",
                "vintage": "legal",
                "pauper": "legal",
                "commander": "legal"
            },
            "games": ["paper"],
            "set": "syn",
            "collector_number": "9",
            "lang": "en",
            "released_at": "2026-01-01",
            "image_status": "highres_scan",
            "image_uris": {
                "grid": format!("{base_url}/images/99999999-9999-9999-9999-999999999999/0/grid.png?t=1700000000"),
                "display": format!("{base_url}/images/99999999-9999-9999-9999-999999999999/0/display.png?t=1700000000"),
                "normal": format!("{base_url}/images/99999999-9999-9999-9999-999999999999/0/normal.png?t=1700000000"),
                "large": format!("{base_url}/images/99999999-9999-9999-9999-999999999999/0/large.png?t=1700000000"),
                "art_crop": format!("{base_url}/images/99999999-9999-9999-9999-999999999999/0/art_crop.png?t=1700000000")
            },
            "power": "2",
            "toughness": "2",
            "artist": "Synthetic Artist 9"
        }),
        // 10. Token with a name that also exists as a card (token version)
        serde_json::json!({
            "id": "aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa",
            "oracle_id": "00000000-0000-0000-0000-00000000000a",
            "name": "Synthetic Goblin",
            "layout": "token",
            "type_line": "Token Creature - Goblin",
            "oracle_text": "Haste",
            "colors": ["R"],
            "color_identity": ["R"],
            "keywords": ["Haste"],
            "legalities": {},
            "games": ["paper"],
            "set": "tsyn",
            "collector_number": "1",
            "lang": "en",
            "released_at": "2026-01-01",
            "image_status": "highres_scan",
            "image_uris": {
                "grid": format!("{base_url}/images/aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa/0/grid.png?t=1700000000"),
                "display": format!("{base_url}/images/aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa/0/display.png?t=1700000000"),
                "normal": format!("{base_url}/images/aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa/0/normal.png?t=1700000000"),
                "large": format!("{base_url}/images/aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa/0/large.png?t=1700000000"),
                "art_crop": format!("{base_url}/images/aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa/0/art_crop.png?t=1700000000")
            },
            "power": "1",
            "toughness": "1",
            "artist": "Synthetic Artist Token"
        }),
        // 10b. Real card version of Synthetic Goblin
        serde_json::json!({
            "id": "bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbbbbb",
            "oracle_id": "00000000-0000-0000-0000-00000000000b",
            "name": "Synthetic Goblin",
            "layout": "normal",
            "mana_cost": "{R}",
            "cmc": 1.0,
            "type_line": "Creature - Goblin",
            "oracle_text": "Haste",
            "colors": ["R"],
            "color_identity": ["R"],
            "keywords": ["Haste"],
            "legalities": {
                "standard": "legal",
                "pioneer": "legal",
                "modern": "legal",
                "legacy": "legal",
                "vintage": "legal",
                "pauper": "legal",
                "commander": "legal"
            },
            "games": ["paper"],
            "set": "syn",
            "collector_number": "10",
            "lang": "en",
            "released_at": "2026-01-01",
            "image_status": "highres_scan",
            "image_uris": {
                "grid": format!("{base_url}/images/bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbbbbb/0/grid.png?t=1700000000"),
                "display": format!("{base_url}/images/bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbbbbb/0/display.png?t=1700000000"),
                "normal": format!("{base_url}/images/bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbbbbb/0/normal.png?t=1700000000"),
                "large": format!("{base_url}/images/bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbbbbb/0/large.png?t=1700000000"),
                "art_crop": format!("{base_url}/images/bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbbbbb/0/art_crop.png?t=1700000000")
            },
            "power": "1",
            "toughness": "1",
            "artist": "Synthetic Artist 10"
        }),
        // 12a. Card A for ambiguous folding: Synthetic Café
        serde_json::json!({
            "id": "cccccccc-cccc-cccc-cccc-cccccccccccc",
            "oracle_id": "00000000-0000-0000-0000-00000000000c",
            "name": "Synthetic Café",
            "layout": "normal",
            "mana_cost": "",
            "cmc": 0.0,
            "type_line": "Land",
            "oracle_text": "{T}: Add {C}.",
            "colors": [],
            "color_identity": [],
            "keywords": [],
            "legalities": {
                "standard": "legal",
                "pioneer": "legal",
                "modern": "legal",
                "legacy": "legal",
                "vintage": "legal",
                "pauper": "legal",
                "commander": "legal"
            },
            "games": ["paper"],
            "set": "syn",
            "collector_number": "12",
            "lang": "en",
            "released_at": "2026-01-01",
            "image_status": "highres_scan",
            "image_uris": {
                "grid": format!("{base_url}/images/cccccccc-cccc-cccc-cccc-cccccccccccc/0/grid.png?t=1700000000"),
                "display": format!("{base_url}/images/cccccccc-cccc-cccc-cccc-cccccccccccc/0/display.png?t=1700000000"),
                "normal": format!("{base_url}/images/cccccccc-cccc-cccc-cccc-cccccccccccc/0/normal.png?t=1700000000"),
                "large": format!("{base_url}/images/cccccccc-cccc-cccc-cccc-cccccccccccc/0/large.png?t=1700000000"),
                "art_crop": format!("{base_url}/images/cccccccc-cccc-cccc-cccc-cccccccccccc/0/art_crop.png?t=1700000000")
            },
            "artist": "Synthetic Artist 12"
        }),
        // 12b. Card B for ambiguous folding: Synthetic Cafe
        serde_json::json!({
            "id": "dddddddd-dddd-dddd-dddd-dddddddddddd",
            "oracle_id": "00000000-0000-0000-0000-00000000000d",
            "name": "Synthetic Cafe",
            "layout": "normal",
            "mana_cost": "{1}",
            "cmc": 1.0,
            "type_line": "Artifact",
            "oracle_text": "{1}, {T}: Gain 1 life.",
            "colors": [],
            "color_identity": [],
            "keywords": [],
            "legalities": {
                "standard": "legal",
                "pioneer": "legal",
                "modern": "legal",
                "legacy": "legal",
                "vintage": "legal",
                "pauper": "legal",
                "commander": "legal"
            },
            "games": ["paper"],
            "set": "syn",
            "collector_number": "13",
            "lang": "en",
            "released_at": "2026-01-01",
            "image_status": "highres_scan",
            "image_uris": {
                "grid": format!("{base_url}/images/dddddddd-dddd-dddd-dddd-dddddddddddd/0/grid.png?t=1700000000"),
                "display": format!("{base_url}/images/dddddddd-dddd-dddd-dddd-dddddddddddd/0/display.png?t=1700000000"),
                "normal": format!("{base_url}/images/dddddddd-dddd-dddd-dddd-dddddddddddd/0/normal.png?t=1700000000"),
                "large": format!("{base_url}/images/dddddddd-dddd-dddd-dddd-dddddddddddd/0/large.png?t=1700000000"),
                "art_crop": format!("{base_url}/images/dddddddd-dddd-dddd-dddd-dddddddddddd/0/art_crop.png?t=1700000000")
            },
            "artist": "Synthetic Artist 13"
        }),
        // 13. Card with "up to seven" in rules text
        serde_json::json!({
            "id": "eeeeeeee-eeee-eeee-eeee-eeeeeeeeeeee",
            "oracle_id": "00000000-0000-0000-0000-00000000000e",
            "name": "Synthetic Seven Apostles",
            "layout": "normal",
            "mana_cost": "{B}",
            "cmc": 1.0,
            "type_line": "Creature - Cleric",
            "oracle_text": "A deck can have up to seven cards named Synthetic Seven Apostles.",
            "colors": ["B"],
            "color_identity": ["B"],
            "keywords": [],
            "legalities": {
                "standard": "legal",
                "pioneer": "legal",
                "modern": "legal",
                "legacy": "legal",
                "vintage": "legal",
                "pauper": "legal",
                "commander": "legal"
            },
            "games": ["paper"],
            "set": "syn",
            "collector_number": "14",
            "lang": "en",
            "released_at": "2026-01-01",
            "image_status": "highres_scan",
            "image_uris": {
                "grid": format!("{base_url}/images/eeeeeeee-eeee-eeee-eeee-eeeeeeeeeeee/0/grid.png?t=1700000000"),
                "display": format!("{base_url}/images/eeeeeeee-eeee-eeee-eeee-eeeeeeeeeeee/0/display.png?t=1700000000"),
                "normal": format!("{base_url}/images/eeeeeeee-eeee-eeee-eeee-eeeeeeeeeeee/0/normal.png?t=1700000000"),
                "large": format!("{base_url}/images/eeeeeeee-eeee-eeee-eeee-eeeeeeeeeeee/0/large.png?t=1700000000"),
                "art_crop": format!("{base_url}/images/eeeeeeee-eeee-eeee-eeee-eeeeeeeeeeee/0/art_crop.png?t=1700000000")
            },
            "power": "1",
            "toughness": "1",
            "artist": "Synthetic Artist 14"
        }),
        // 14. Reversible card with oracle_id only on faces
        serde_json::json!({
            "id": "ffffffff-ffff-ffff-ffff-ffffffffffff",
            "name": "Synthetic Reversible Face // Synthetic Reversible Invert",
            "layout": "reversible_card",
            "cmc": 1.0,
            "type_line": "Artifact // Artifact",
            "colors": [],
            "color_identity": [],
            "keywords": [],
            "legalities": {
                "standard": "legal",
                "pioneer": "legal",
                "modern": "legal",
                "legacy": "legal",
                "vintage": "legal",
                "pauper": "legal",
                "commander": "legal"
            },
            "games": ["paper"],
            "set": "syn",
            "collector_number": "15",
            "lang": "en",
            "released_at": "2026-01-01",
            "card_faces": [
                {
                    "object": "card_face",
                    "oracle_id": "00000000-0000-0000-0000-00000000000f",
                    "name": "Synthetic Reversible Face",
                    "mana_cost": "{1}",
                    "type_line": "Artifact",
                    "oracle_text": "{T}: Add {C}.",
                    "image_uris": {
                        "grid": format!("{base_url}/images/ffffffff-ffff-ffff-ffff-ffffffffffff/0/grid.png?t=1700000000"),
                        "display": format!("{base_url}/images/ffffffff-ffff-ffff-ffff-ffffffffffff/0/display.png?t=1700000000"),
                        "normal": format!("{base_url}/images/ffffffff-ffff-ffff-ffff-ffffffffffff/0/normal.png?t=1700000000"),
                        "large": format!("{base_url}/images/ffffffff-ffff-ffff-ffff-ffffffffffff/0/large.png?t=1700000000"),
                "art_crop": format!("{base_url}/images/ffffffff-ffff-ffff-ffff-ffffffffffff/0/art_crop.png?t=1700000000")
                    }
                },
                {
                    "object": "card_face",
                    "oracle_id": "00000000-0000-0000-0000-00000000000f",
                    "name": "Synthetic Reversible Invert",
                    "mana_cost": "{1}",
                    "type_line": "Artifact",
                    "oracle_text": "{T}: Gain 1 life.",
                    "image_uris": {
                        "grid": format!("{base_url}/images/ffffffff-ffff-ffff-ffff-ffffffffffff/1/grid.png?t=1700000000"),
                        "display": format!("{base_url}/images/ffffffff-ffff-ffff-ffff-ffffffffffff/1/display.png?t=1700000000"),
                        "normal": format!("{base_url}/images/ffffffff-ffff-ffff-ffff-ffffffffffff/1/normal.png?t=1700000000"),
                        "large": format!("{base_url}/images/ffffffff-ffff-ffff-ffff-ffffffffffff/1/large.png?t=1700000000"),
                "art_crop": format!("{base_url}/images/ffffffff-ffff-ffff-ffff-ffffffffffff/1/art_crop.png?t=1700000000")
                    }
                }
            ],
            "artist": "Synthetic Artist 15"
        }),
        // 16. Invented Burn: Synthetic Bolt
        serde_json::json!({
            "id": "16161616-1616-1616-1616-161616161616",
            "oracle_id": "00000000-0000-0000-0000-000000000016",
            "name": "Synthetic Bolt",
            "layout": "normal",
            "mana_cost": "{R}",
            "cmc": 1.0,
            "type_line": "Instant",
            "oracle_text": "~ deals 3 damage to any target.",
            "colors": ["R"],
            "color_identity": ["R"],
            "keywords": [],
            "legalities": {
                "standard": "legal",
                "pioneer": "legal",
                "modern": "legal",
                "legacy": "legal",
                "vintage": "legal",
                "pauper": "legal",
                "commander": "legal"
            },
            "games": ["paper"],
            "set": "syn",
            "collector_number": "16",
            "lang": "en",
            "released_at": "2026-01-01",
            "image_status": "highres_scan",
            "image_uris": {
                "grid": format!("{base_url}/images/16161616-1616-1616-1616-161616161616/0/grid.png?t=1700000000"),
                "display": format!("{base_url}/images/16161616-1616-1616-1616-161616161616/0/display.png?t=1700000000"),
                "normal": format!("{base_url}/images/16161616-1616-1616-1616-161616161616/0/normal.png?t=1700000000"),
                "large": format!("{base_url}/images/16161616-1616-1616-1616-161616161616/0/large.png?t=1700000000"),
                "art_crop": format!("{base_url}/images/16161616-1616-1616-1616-161616161616/0/art_crop.png?t=1700000000")
            },
            "artist": "Synthetic Artist 16"
        }),
        // 17. Basic land: Synthetic Mountain
        serde_json::json!({
            "id": "17171717-1717-1717-1717-171717171717",
            "oracle_id": "00000000-0000-0000-0000-000000000017",
            "name": "Synthetic Mountain",
            "layout": "normal",
            "mana_cost": "",
            "cmc": 0.0,
            "type_line": "Basic Land - Mountain",
            "oracle_text": "({T}: Add {R}.)",
            "colors": [],
            "color_identity": ["R"],
            "keywords": [],
            "legalities": {
                "standard": "legal",
                "pioneer": "legal",
                "modern": "legal",
                "legacy": "legal",
                "vintage": "legal",
                "pauper": "legal",
                "commander": "legal"
            },
            "games": ["paper"],
            "set": "syn",
            "collector_number": "17",
            "lang": "en",
            "released_at": "2026-01-01",
            "image_status": "highres_scan",
            "image_uris": {
                "grid": format!("{base_url}/images/17171717-1717-1717-1717-171717171717/0/grid.png?t=1700000000"),
                "display": format!("{base_url}/images/17171717-1717-1717-1717-171717171717/0/display.png?t=1700000000"),
                "normal": format!("{base_url}/images/17171717-1717-1717-1717-171717171717/0/normal.png?t=1700000000"),
                "large": format!("{base_url}/images/17171717-1717-1717-1717-171717171717/0/large.png?t=1700000000"),
                "art_crop": format!("{base_url}/images/17171717-1717-1717-1717-171717171717/0/art_crop.png?t=1700000000")
            },
            "artist": "Synthetic Artist 17"
        }),
        // 18. Basic land: Synthetic Forest
        serde_json::json!({
            "id": "18181818-1818-1818-1818-181818181818",
            "oracle_id": "00000000-0000-0000-0000-000000000018",
            "name": "Synthetic Forest",
            "layout": "normal",
            "mana_cost": "",
            "cmc": 0.0,
            "type_line": "Basic Land - Forest",
            "oracle_text": "({T}: Add {G}.)",
            "colors": [],
            "color_identity": ["G"],
            "keywords": [],
            "legalities": {
                "standard": "legal",
                "pioneer": "legal",
                "modern": "legal",
                "legacy": "legal",
                "vintage": "legal",
                "pauper": "legal",
                "commander": "legal"
            },
            "games": ["paper"],
            "set": "syn",
            "collector_number": "18",
            "lang": "en",
            "released_at": "2026-01-01",
            "image_status": "highres_scan",
            "image_uris": {
                "grid": format!("{base_url}/images/18181818-1818-1818-1818-181818181818/0/grid.png?t=1700000000"),
                "display": format!("{base_url}/images/18181818-1818-1818-1818-181818181818/0/display.png?t=1700000000"),
                "normal": format!("{base_url}/images/18181818-1818-1818-1818-181818181818/0/normal.png?t=1700000000"),
                "large": format!("{base_url}/images/18181818-1818-1818-1818-181818181818/0/large.png?t=1700000000"),
                "art_crop": format!("{base_url}/images/18181818-1818-1818-1818-181818181818/0/art_crop.png?t=1700000000")
            },
            "artist": "Synthetic Artist 18"
        }),
        // 19. Invented Exile spell: Synthetic Swords
        serde_json::json!({
            "id": "19191919-1919-1919-1919-191919191919",
            "oracle_id": "00000000-0000-0000-0000-000000000019",
            "name": "Synthetic Swords",
            "layout": "normal",
            "mana_cost": "{W}",
            "cmc": 1.0,
            "type_line": "Instant",
            "oracle_text": "Exile target creature. Its controller gains life equal to that creature's power.",
            "colors": ["W"],
            "color_identity": ["W"],
            "keywords": [],
            "legalities": {
                "standard": "legal",
                "pioneer": "legal",
                "modern": "legal",
                "legacy": "legal",
                "vintage": "legal",
                "pauper": "legal",
                "commander": "legal"
            },
            "games": ["paper"],
            "set": "syn",
            "collector_number": "19",
            "lang": "en",
            "released_at": "2026-01-01",
            "image_status": "highres_scan",
            "image_uris": {
                "grid": format!("{base_url}/images/19191919-1919-1919-1919-191919191919/0/grid.png?t=1700000000"),
                "display": format!("{base_url}/images/19191919-1919-1919-1919-191919191919/0/display.png?t=1700000000"),
                "normal": format!("{base_url}/images/19191919-1919-1919-1919-191919191919/0/normal.png?t=1700000000"),
                "large": format!("{base_url}/images/19191919-1919-1919-1919-191919191919/0/large.png?t=1700000000"),
                "art_crop": format!("{base_url}/images/19191919-1919-1919-1919-191919191919/0/art_crop.png?t=1700000000")
            },
            "artist": "Synthetic Artist 19"
        }),
        // 20. Invented Destroy/Token spell: Synthetic Beast
        serde_json::json!({
            "id": "20202020-2020-2020-2020-202020202020",
            "oracle_id": "00000000-0000-0000-0000-000000000020",
            "name": "Synthetic Beast",
            "layout": "normal",
            "mana_cost": "{2}{G}",
            "cmc": 3.0,
            "type_line": "Instant",
            "oracle_text": "Destroy target permanent. Its controller creates a 4/4 green Beast creature token.",
            "all_parts": [
                { "object": "related_card", "id": "25252525-2525-2525-2525-252525252525", "component": "token", "name": "Beast", "type_line": "Token Creature - Beast" }
            ],
            "colors": ["G"],
            "color_identity": ["G"],
            "keywords": [],
            "legalities": {
                "standard": "legal",
                "pioneer": "legal",
                "modern": "legal",
                "legacy": "legal",
                "vintage": "legal",
                "pauper": "legal",
                "commander": "legal"
            },
            "games": ["paper"],
            "set": "syn",
            "collector_number": "20",
            "lang": "en",
            "released_at": "2026-01-01",
            "image_status": "highres_scan",
            "image_uris": {
                "grid": format!("{base_url}/images/20202020-2020-2020-2020-202020202020/0/grid.png?t=1700000000"),
                "display": format!("{base_url}/images/20202020-2020-2020-2020-202020202020/0/display.png?t=1700000000"),
                "normal": format!("{base_url}/images/20202020-2020-2020-2020-202020202020/0/normal.png?t=1700000000"),
                "large": format!("{base_url}/images/20202020-2020-2020-2020-202020202020/0/large.png?t=1700000000"),
                "art_crop": format!("{base_url}/images/20202020-2020-2020-2020-202020202020/0/art_crop.png?t=1700000000")
            },
            "artist": "Synthetic Artist 20"
        }),
        // 21. Invented Mana Petal: Synthetic Petal
        serde_json::json!({
            "id": "21212121-2121-2121-2121-212121212121",
            "oracle_id": "00000000-0000-0000-0000-000000000021",
            "name": "Synthetic Petal",
            "layout": "normal",
            "mana_cost": "{0}",
            "cmc": 0.0,
            "type_line": "Artifact",
            "oracle_text": "{T}, Sacrifice Synthetic Petal: Add one mana of any color.",
            "colors": [],
            "color_identity": [],
            "keywords": [],
            "legalities": {
                "standard": "legal",
                "pioneer": "legal",
                "modern": "legal",
                "legacy": "legal",
                "vintage": "legal",
                "pauper": "legal",
                "commander": "legal"
            },
            "games": ["paper"],
            "set": "syn",
            "collector_number": "21",
            "lang": "en",
            "released_at": "2026-01-01",
            "image_status": "highres_scan",
            "image_uris": {
                "grid": format!("{base_url}/images/21212121-2121-2121-2121-212121212121/0/grid.png?t=1700000000"),
                "display": format!("{base_url}/images/21212121-2121-2121-2121-212121212121/0/display.png?t=1700000000"),
                "normal": format!("{base_url}/images/21212121-2121-2121-2121-212121212121/0/normal.png?t=1700000000"),
                "large": format!("{base_url}/images/21212121-2121-2121-2121-212121212121/0/large.png?t=1700000000"),
                "art_crop": format!("{base_url}/images/21212121-2121-2121-2121-212121212121/0/art_crop.png?t=1700000000")
            },
            "artist": "Synthetic Artist 21"
        }),
        // 22. Invented Creature: Synthetic Giant
        serde_json::json!({
            "id": "22222222-2222-2222-2222-222222222223",
            "oracle_id": "00000000-0000-0000-0000-000000000022",
            "name": "Synthetic Giant",
            "layout": "normal",
            "mana_cost": "{1}{R}",
            "cmc": 2.0,
            "type_line": "Creature - Giant",
            "oracle_text": "First strike",
            "power": "3",
            "toughness": "2",
            "colors": ["R"],
            "color_identity": ["R"],
            "keywords": ["First strike"],
            "legalities": {
                "standard": "legal",
                "pioneer": "legal",
                "modern": "legal",
                "legacy": "legal",
                "vintage": "legal",
                "pauper": "legal",
                "commander": "legal"
            },
            "games": ["paper"],
            "set": "syn",
            "collector_number": "22",
            "lang": "en",
            "released_at": "2026-01-01",
            "image_status": "highres_scan",
            "image_uris": {
                "grid": format!("{base_url}/images/22222222-2222-2222-2222-222222222223/0/grid.png?t=1700000000"),
                "display": format!("{base_url}/images/22222222-2222-2222-2222-222222222223/0/display.png?t=1700000000"),
                "normal": format!("{base_url}/images/22222222-2222-2222-2222-222222222223/0/normal.png?t=1700000000"),
                "large": format!("{base_url}/images/22222222-2222-2222-2222-222222222223/0/large.png?t=1700000000"),
                "art_crop": format!("{base_url}/images/22222222-2222-2222-2222-222222222223/0/art_crop.png?t=1700000000")
            },
            "artist": "Synthetic Artist 22"
        }),
        // 23. Invented Creature: Synthetic Trampler
        serde_json::json!({
            "id": "23232323-2323-2323-2323-232323232323",
            "oracle_id": "00000000-0000-0000-0000-000000000023",
            "name": "Synthetic Trampler",
            "layout": "normal",
            "mana_cost": "{1}{G}",
            "cmc": 2.0,
            "type_line": "Creature - Beast",
            "oracle_text": "Trample",
            "power": "4",
            "toughness": "3",
            "colors": ["G"],
            "color_identity": ["G"],
            "keywords": ["Trample"],
            "legalities": {
                "standard": "legal",
                "pioneer": "legal",
                "modern": "legal",
                "legacy": "legal",
                "vintage": "legal",
                "pauper": "legal",
                "commander": "legal"
            },
            "games": ["paper"],
            "set": "syn",
            "collector_number": "23",
            "lang": "en",
            "released_at": "2026-01-01",
            "image_status": "highres_scan",
            "image_uris": {
                "grid": format!("{base_url}/images/23232323-2323-2323-2323-232323232323/0/grid.png?t=1700000000"),
                "display": format!("{base_url}/images/23232323-2323-2323-2323-232323232323/0/display.png?t=1700000000"),
                "normal": format!("{base_url}/images/23232323-2323-2323-2323-232323232323/0/normal.png?t=1700000000"),
                "large": format!("{base_url}/images/23232323-2323-2323-2323-232323232323/0/large.png?t=1700000000"),
                "art_crop": format!("{base_url}/images/23232323-2323-2323-2323-232323232323/0/art_crop.png?t=1700000000")
            },
            "artist": "Synthetic Artist 23"
        }),
        // 24. Invented Counterspell: Synthetic Counter
        serde_json::json!({
            "id": "24242424-2424-2424-2424-242424242424",
            "oracle_id": "00000000-0000-0000-0000-000000000024",
            "name": "Synthetic Counter",
            "layout": "normal",
            "mana_cost": "{U}{U}",
            "cmc": 2.0,
            "type_line": "Instant",
            "oracle_text": "Counter target spell.",
            "colors": ["U"],
            "color_identity": ["U"],
            "keywords": [],
            "legalities": {
                "standard": "legal",
                "pioneer": "legal",
                "modern": "legal",
                "legacy": "legal",
                "vintage": "legal",
                "pauper": "legal",
                "commander": "legal"
            },
            "games": ["paper"],
            "set": "syn",
            "collector_number": "24",
            "lang": "en",
            "released_at": "2026-01-01",
            "image_status": "highres_scan",
            "image_uris": {
                "grid": format!("{base_url}/images/24242424-2424-2424-2424-242424242424/0/grid.png?t=1700000000"),
                "display": format!("{base_url}/images/24242424-2424-2424-2424-242424242424/0/display.png?t=1700000000"),
                "normal": format!("{base_url}/images/24242424-2424-2424-2424-242424242424/0/normal.png?t=1700000000"),
                "large": format!("{base_url}/images/24242424-2424-2424-2424-242424242424/0/large.png?t=1700000000"),
                "art_crop": format!("{base_url}/images/24242424-2424-2424-2424-242424242424/0/art_crop.png?t=1700000000")
            },
            "artist": "Synthetic Artist 24"
        }),
        // 25. Invented token card: the Beast that Synthetic Beast makes
        serde_json::json!({
            "id": "25252525-2525-2525-2525-252525252525",
            "oracle_id": "00000000-0000-0000-0000-000000000025",
            "name": "Beast",
            "layout": "token",
            "mana_cost": "",
            "cmc": 0.0,
            "type_line": "Token Creature - Beast",
            "oracle_text": "",
            "power": "4",
            "toughness": "4",
            "colors": ["G"],
            "color_identity": ["G"],
            "keywords": [],
            "legalities": {},
            "games": ["paper"],
            "set": "tsyn",
            "collector_number": "25",
            "lang": "en",
            "released_at": "2026-01-01",
            "image_status": "highres_scan",
            "image_uris": {
                "grid": format!("{base_url}/images/25252525-2525-2525-2525-252525252525/0/grid.png?t=1700000000"),
                "display": format!("{base_url}/images/25252525-2525-2525-2525-252525252525/0/display.png?t=1700000000"),
                "normal": format!("{base_url}/images/25252525-2525-2525-2525-252525252525/0/normal.png?t=1700000000"),
                "large": format!("{base_url}/images/25252525-2525-2525-2525-252525252525/0/large.png?t=1700000000"),
                "art_crop": format!("{base_url}/images/25252525-2525-2525-2525-252525252525/0/art_crop.png?t=1700000000")
            },
            "artist": "Synthetic Artist 25"
        }),
        // 26. Invented cantrip: Synthetic Insight
        serde_json::json!({
            "id": "26262626-2626-2626-2626-262626262626",
            "oracle_id": "00000000-0000-0000-0000-000000000026",
            "name": "Synthetic Insight",
            "layout": "normal",
            "mana_cost": "{1}",
            "cmc": 1.0,
            "type_line": "Instant",
            "oracle_text": "Draw a card.",
            "colors": [],
            "color_identity": [],
            "keywords": [],
            "legalities": {
                "standard": "legal",
                "pioneer": "legal",
                "modern": "legal",
                "legacy": "legal",
                "vintage": "legal",
                "pauper": "legal",
                "commander": "legal"
            },
            "games": ["paper"],
            "set": "syn",
            "collector_number": "26",
            "lang": "en",
            "released_at": "2026-01-01",
            "image_status": "highres_scan",
            "image_uris": {
                "grid": format!("{base_url}/images/26262626-2626-2626-2626-262626262626/0/grid.png?t=1700000000"),
                "display": format!("{base_url}/images/26262626-2626-2626-2626-262626262626/0/display.png?t=1700000000"),
                "normal": format!("{base_url}/images/26262626-2626-2626-2626-262626262626/0/normal.png?t=1700000000"),
                "large": format!("{base_url}/images/26262626-2626-2626-2626-262626262626/0/large.png?t=1700000000"),
                "art_crop": format!("{base_url}/images/26262626-2626-2626-2626-262626262626/0/art_crop.png?t=1700000000")
            },
            "artist": "Synthetic Artist 26"
        }),
        // 27. Invented planeswalker: Synthetic Sage
        serde_json::json!({
            "id": "27272727-2727-2727-2727-272727272727",
            "oracle_id": "00000000-0000-0000-0000-000000000027",
            "name": "Synthetic Sage",
            "layout": "normal",
            "mana_cost": "{0}",
            "cmc": 0.0,
            "type_line": "Legendary Planeswalker - Sage",
            "oracle_text": "+1: Draw a card.\n-2: Synthetic Sage deals 2 damage to any target.",
            "loyalty": "3",
            "colors": ["R", "U"],
            "color_identity": ["R", "U"],
            "keywords": [],
            "legalities": {
                "standard": "legal",
                "pioneer": "legal",
                "modern": "legal",
                "legacy": "legal",
                "vintage": "legal",
                "pauper": "legal",
                "commander": "legal"
            },
            "games": ["paper"],
            "set": "syn",
            "collector_number": "27",
            "lang": "en",
            "released_at": "2026-01-01",
            "image_status": "highres_scan",
            "image_uris": {
                "grid": format!("{base_url}/images/27272727-2727-2727-2727-272727272727/0/grid.png?t=1700000000"),
                "display": format!("{base_url}/images/27272727-2727-2727-2727-272727272727/0/display.png?t=1700000000"),
                "normal": format!("{base_url}/images/27272727-2727-2727-2727-272727272727/0/normal.png?t=1700000000"),
                "large": format!("{base_url}/images/27272727-2727-2727-2727-272727272727/0/large.png?t=1700000000"),
                "art_crop": format!("{base_url}/images/27272727-2727-2727-2727-272727272727/0/art_crop.png?t=1700000000")
            },
            "artist": "Synthetic Artist 27"
        }),
        // 28. Invented creature with timing restriction: Synthetic Chronomancer
        serde_json::json!({
            "id": "28282828-2828-2828-2828-282828282828",
            "oracle_id": "00000000-0000-0000-0000-000000000028",
            "name": "Synthetic Chronomancer",
            "layout": "normal",
            "mana_cost": "{0}",
            "cmc": 0.0,
            "type_line": "Creature - Human Wizard",
            "oracle_text": "Haste\n{T}: Draw a card. Activate only as a sorcery.",
            "power": "1",
            "toughness": "2",
            "colors": ["U"],
            "color_identity": ["U"],
            "keywords": ["Haste"],
            "legalities": {
                "standard": "legal",
                "pioneer": "legal",
                "modern": "legal",
                "legacy": "legal",
                "vintage": "legal",
                "pauper": "legal",
                "commander": "legal"
            },
            "games": ["paper"],
            "set": "syn",
            "collector_number": "28",
            "lang": "en",
            "released_at": "2026-01-01",
            "image_status": "highres_scan",
            "image_uris": {
                "grid": format!("{base_url}/images/28282828-2828-2828-2828-282828282828/0/grid.png?t=1700000000"),
                "display": format!("{base_url}/images/28282828-2828-2828-2828-282828282828/0/display.png?t=1700000000"),
                "normal": format!("{base_url}/images/28282828-2828-2828-2828-282828282828/0/normal.png?t=1700000000"),
                "large": format!("{base_url}/images/28282828-2828-2828-2828-282828282828/0/large.png?t=1700000000"),
                "art_crop": format!("{base_url}/images/28282828-2828-2828-2828-282828282828/0/art_crop.png?t=1700000000")
            },
            "artist": "Synthetic Artist 28"
        }),
        // 29. Invented ETB trigger: Synthetic Visionary
        serde_json::json!({
            "id": "29292929-2929-2929-2929-292929292929",
            "oracle_id": "00000000-0000-0000-0000-000000000029",
            "name": "Synthetic Visionary",
            "layout": "normal",
            "mana_cost": "{0}",
            "cmc": 0.0,
            "type_line": "Creature - Human Wizard",
            "oracle_text": "When Synthetic Visionary enters the battlefield, draw a card.",
            "power": "1",
            "toughness": "2",
            "colors": ["U"],
            "color_identity": ["U"],
            "keywords": [],
            "legalities": {
                "standard": "legal",
                "modern": "legal",
                "commander": "legal"
            },
            "image_status": "highres_scan",
            "image_uris": {
                "grid": format!("{base_url}/images/29292929-2929-2929-2929-292929292929/0/grid.png?t=1700000000"),
                "display": format!("{base_url}/images/29292929-2929-2929-2929-292929292929/0/display.png?t=1700000000"),
                "normal": format!("{base_url}/images/29292929-2929-2929-2929-292929292929/0/normal.png?t=1700000000"),
                "large": format!("{base_url}/images/29292929-2929-2929-2929-292929292929/0/large.png?t=1700000000"),
                "art_crop": format!("{base_url}/images/29292929-2929-2929-2929-292929292929/0/art_crop.png?t=1700000000")
            },
            "artist": "Synthetic Artist 29"
        }),
        // 30. Invented dies trigger: Synthetic Phoenix
        serde_json::json!({
            "id": "30303030-3030-3030-3030-303030303030",
            "oracle_id": "00000000-0000-0000-0000-000000000030",
            "name": "Synthetic Phoenix",
            "layout": "normal",
            "mana_cost": "{1}{R}",
            "cmc": 2.0,
            "type_line": "Creature - Phoenix",
            "oracle_text": "When Synthetic Phoenix dies, each opponent loses 2 life.",
            "power": "2",
            "toughness": "1",
            "colors": ["R"],
            "color_identity": ["R"],
            "keywords": [],
            "legalities": {
                "standard": "legal",
                "modern": "legal",
                "commander": "legal"
            },
            "image_status": "highres_scan",
            "image_uris": {
                "grid": format!("{base_url}/images/30303030-3030-3030-3030-303030303030/0/grid.png?t=1700000000"),
                "display": format!("{base_url}/images/30303030-3030-3030-3030-303030303030/0/display.png?t=1700000000"),
                "normal": format!("{base_url}/images/30303030-3030-3030-3030-303030303030/0/normal.png?t=1700000000"),
                "large": format!("{base_url}/images/30303030-3030-3030-3030-303030303030/0/large.png?t=1700000000"),
                "art_crop": format!("{base_url}/images/30303030-3030-3030-3030-303030303030/0/art_crop.png?t=1700000000")
            },
            "artist": "Synthetic Artist 30"
        }),
        // 31. Invented upkeep trigger: Synthetic Warden
        serde_json::json!({
            "id": "31313131-3131-3131-3131-313131313131",
            "oracle_id": "00000000-0000-0000-0000-000000000031",
            "name": "Synthetic Warden",
            "layout": "normal",
            "mana_cost": "{2}{W}",
            "cmc": 3.0,
            "type_line": "Creature - Human Soldier",
            "oracle_text": "At the beginning of your upkeep, if you control 3 or more creatures, you gain 1 life.",
            "power": "2",
            "toughness": "3",
            "colors": ["W"],
            "color_identity": ["W"],
            "keywords": [],
            "legalities": {
                "standard": "legal",
                "modern": "legal",
                "commander": "legal"
            },
            "image_status": "highres_scan",
            "image_uris": {
                "grid": format!("{base_url}/images/31313131-3131-3131-3131-313131313131/0/grid.png?t=1700000000"),
                "display": format!("{base_url}/images/31313131-3131-3131-3131-313131313131/0/display.png?t=1700000000"),
                "normal": format!("{base_url}/images/31313131-3131-3131-3131-313131313131/0/normal.png?t=1700000000"),
                "large": format!("{base_url}/images/31313131-3131-3131-3131-313131313131/0/large.png?t=1700000000"),
                "art_crop": format!("{base_url}/images/31313131-3131-3131-3131-313131313131/0/art_crop.png?t=1700000000")
            },
            "artist": "Synthetic Artist 31"
        }),
        // 32. Trigger ordering source 1: Synthetic Raider
        serde_json::json!({
            "id": "32323232-3232-3232-3232-323232323232",
            "oracle_id": "00000000-0000-0000-0000-000000000032",
            "name": "Synthetic Raider",
            "layout": "normal",
            "mana_cost": "{1}{R}",
            "cmc": 2.0,
            "type_line": "Creature - Human Warrior",
            "oracle_text": "When Synthetic Raider attacks, you gain 1 life.",
            "power": "2",
            "toughness": "2",
            "colors": ["R"],
            "color_identity": ["R"],
            "keywords": [],
            "legalities": {
                "standard": "legal",
                "modern": "legal",
                "commander": "legal"
            },
            "image_status": "highres_scan",
            "image_uris": {
                "grid": format!("{base_url}/images/32323232-3232-3232-3232-323232323232/0/grid.png?t=1700000000"),
                "display": format!("{base_url}/images/32323232-3232-3232-3232-323232323232/0/display.png?t=1700000000"),
                "normal": format!("{base_url}/images/32323232-3232-3232-3232-323232323232/0/normal.png?t=1700000000"),
                "large": format!("{base_url}/images/32323232-3232-3232-3232-323232323232/0/large.png?t=1700000000"),
                "art_crop": format!("{base_url}/images/32323232-3232-3232-3232-323232323232/0/art_crop.png?t=1700000000")
            },
            "artist": "Synthetic Artist 32"
        }),
        // 33. Trigger ordering source 2: Synthetic Vanguard
        serde_json::json!({
            "id": "33333333-3333-3333-3333-333333333333",
            "oracle_id": "00000000-0000-0000-0000-000000000033",
            "name": "Synthetic Vanguard",
            "layout": "normal",
            "mana_cost": "{2}{W}",
            "cmc": 3.0,
            "type_line": "Creature - Human Knight",
            "oracle_text": "When Synthetic Vanguard attacks, draw a card.",
            "power": "2",
            "toughness": "3",
            "colors": ["W"],
            "color_identity": ["W"],
            "keywords": [],
            "legalities": {
                "standard": "legal",
                "modern": "legal",
                "commander": "legal"
            },
            "image_status": "highres_scan",
            "image_uris": {
                "grid": format!("{base_url}/images/33333333-3333-3333-3333-333333333333/0/grid.png?t=1700000000"),
                "display": format!("{base_url}/images/33333333-3333-3333-3333-333333333333/0/display.png?t=1700000000"),
                "normal": format!("{base_url}/images/33333333-3333-3333-3333-333333333333/0/normal.png?t=1700000000"),
                "large": format!("{base_url}/images/33333333-3333-3333-3333-333333333333/0/large.png?t=1700000000"),
                "art_crop": format!("{base_url}/images/33333333-3333-3333-3333-333333333333/0/art_crop.png?t=1700000000")
            },
            "artist": "Synthetic Artist 33"
        }),
        // 34. Anthem source: Synthetic Anthem
        serde_json::json!({
            "id": "34343434-3434-3434-3434-343434343434",
            "oracle_id": "00000000-0000-0000-0000-000000000034",
            "name": "Synthetic Anthem",
            "layout": "normal",
            "mana_cost": "{1}{W}{W}",
            "cmc": 3.0,
            "type_line": "Enchantment",
            "oracle_text": "Creatures you control get +1/+1.",
            "colors": ["W"],
            "color_identity": ["W"],
            "keywords": [],
            "legalities": {
                "standard": "legal",
                "modern": "legal",
                "commander": "legal"
            },
            "image_status": "highres_scan",
            "image_uris": {
                "grid": format!("{base_url}/images/34343434-3434-3434-3434-343434343434/0/grid.png?t=1700000000"),
                "display": format!("{base_url}/images/34343434-3434-3434-3434-343434343434/0/display.png?t=1700000000"),
                "normal": format!("{base_url}/images/34343434-3434-3434-3434-343434343434/0/normal.png?t=1700000000"),
                "large": format!("{base_url}/images/34343434-3434-3434-3434-343434343434/0/large.png?t=1700000000"),
                "art_crop": format!("{base_url}/images/34343434-3434-3434-3434-343434343434/0/art_crop.png?t=1700000000")
            },
            "artist": "Synthetic Artist 34"
        }),
        // 35. Replacement effect source 1: Synthetic Void
        serde_json::json!({
            "id": "35353535-3535-3535-3535-353535353535",
            "oracle_id": "00000000-0000-0000-0000-000000000035",
            "name": "Synthetic Void",
            "layout": "normal",
            "mana_cost": "{1}{B}",
            "cmc": 2.0,
            "type_line": "Enchantment",
            "oracle_text": "If a creature would die, exile it instead.",
            "colors": ["B"],
            "color_identity": ["B"],
            "keywords": [],
            "legalities": {
                "standard": "legal",
                "modern": "legal",
                "commander": "legal"
            },
            "image_status": "highres_scan",
            "image_uris": {
                "grid": format!("{base_url}/images/35353535-3535-3535-3535-353535353535/0/grid.png?t=1700000000"),
                "display": format!("{base_url}/images/35353535-3535-3535-3535-353535353535/0/display.png?t=1700000000"),
                "normal": format!("{base_url}/images/35353535-3535-3535-3535-353535353535/0/normal.png?t=1700000000"),
                "large": format!("{base_url}/images/35353535-3535-3535-3535-353535353535/0/large.png?t=1700000000"),
                "art_crop": format!("{base_url}/images/35353535-3535-3535-3535-353535353535/0/art_crop.png?t=1700000000")
            },
            "artist": "Synthetic Artist 35"
        }),
        // 36. Replacement effect source 2: Synthetic Purifier
        serde_json::json!({
            "id": "36363636-3636-3636-3636-363636363636",
            "oracle_id": "00000000-0000-0000-0000-000000000036",
            "name": "Synthetic Purifier",
            "layout": "normal",
            "mana_cost": "{1}{W}",
            "cmc": 2.0,
            "type_line": "Enchantment",
            "oracle_text": "If a card would be put into a graveyard from anywhere, exile it instead.",
            "colors": ["W"],
            "color_identity": ["W"],
            "keywords": [],
            "legalities": {
                "standard": "legal",
                "modern": "legal",
                "commander": "legal"
            },
            "image_status": "highres_scan",
            "image_uris": {
                "grid": format!("{base_url}/images/36363636-3636-3636-3636-363636363636/0/grid.png?t=1700000000"),
                "display": format!("{base_url}/images/36363636-3636-3636-3636-363636363636/0/display.png?t=1700000000"),
                "normal": format!("{base_url}/images/36363636-3636-3636-3636-363636363636/0/normal.png?t=1700000000"),
                "large": format!("{base_url}/images/36363636-3636-3636-3636-363636363636/0/large.png?t=1700000000"),
                "art_crop": format!("{base_url}/images/36363636-3636-3636-3636-363636363636/0/art_crop.png?t=1700000000")
            },
            "artist": "Synthetic Artist 36"
        }),
        // 37. Transforming card with a transform ability
        multiface_card(
            base_url,
            "37373737-3737-3737-3737-373737373737",
            "00000000-0000-0000-0000-000000000037",
            "Synthetic Dawn // Synthetic Dusk",
            "transform",
            &[
                serde_json::json!({
                    "name": "Synthetic Dawn",
                    "mana_cost": "{0}",
                    "type_line": "Creature - Human",
                    "oracle_text": "{0}: Transform ~.",
                    "power": "2",
                    "toughness": "2",
                }),
                serde_json::json!({
                    "name": "Synthetic Dusk",
                    "mana_cost": "",
                    "type_line": "Creature - Werewolf",
                    "oracle_text": "",
                    "power": "4",
                    "toughness": "4",
                }),
            ],
            true,
        ),
        // 38. Modal double-faced card: a sorcery, or a land
        multiface_card(
            base_url,
            "38383838-3838-3838-3838-383838383838",
            "00000000-0000-0000-0000-000000000038",
            "Synthetic Burst // Synthetic Haven",
            "modal_dfc",
            &[
                serde_json::json!({
                    "name": "Synthetic Burst",
                    "mana_cost": "{0}",
                    "type_line": "Sorcery",
                    "oracle_text": "~ deals 2 damage to any target.",
                }),
                serde_json::json!({
                    "name": "Synthetic Haven",
                    "mana_cost": "",
                    "type_line": "Land",
                    "oracle_text": "",
                }),
            ],
            true,
        ),
        // 39. Split card with two instant halves
        multiface_card(
            base_url,
            "39393939-3939-3939-3939-393939393939",
            "00000000-0000-0000-0000-000000000039",
            "Synthetic Spark // Synthetic Mend",
            "split",
            &[
                serde_json::json!({
                    "name": "Synthetic Spark",
                    "mana_cost": "{0}",
                    "type_line": "Instant",
                    "oracle_text": "~ deals 2 damage to any target.",
                }),
                serde_json::json!({
                    "name": "Synthetic Mend",
                    "mana_cost": "{0}",
                    "type_line": "Instant",
                    "oracle_text": "You gain 3 life.",
                }),
            ],
            false,
        ),
        // 40. Adventure card: a creature with an instant Adventure
        multiface_card(
            base_url,
            "40404040-4040-4040-4040-404040404040",
            "00000000-0000-0000-0000-000000000040",
            "Synthetic Paladin // Synthetic Oath",
            "adventure",
            &[
                serde_json::json!({
                    "name": "Synthetic Paladin",
                    "mana_cost": "{0}",
                    "type_line": "Creature - Human Knight",
                    "oracle_text": "",
                    "power": "2",
                    "toughness": "2",
                }),
                serde_json::json!({
                    "name": "Synthetic Oath",
                    "mana_cost": "{0}",
                    "type_line": "Instant - Adventure",
                    "oracle_text": "You gain 2 life.",
                }),
            ],
            false,
        ),
    ]
}

/// Builds a two-faced synthetic card. Cards with `face_images` have an image per face, like
/// transforming cards; the others have one image on the card, like split and Adventure cards.
fn multiface_card(
    base_url: &str,
    id: &str,
    oracle_id: &str,
    name: &str,
    layout: &str,
    faces: &[serde_json::Value],
    face_images: bool,
) -> serde_json::Value {
    let images = |face: usize| {
        serde_json::json!({
            "grid": format!("{base_url}/images/{id}/{face}/grid.png?t=1700000000"),
            "display": format!("{base_url}/images/{id}/{face}/display.png?t=1700000000"),
            "normal": format!("{base_url}/images/{id}/{face}/normal.png?t=1700000000"),
            "large": format!("{base_url}/images/{id}/{face}/large.png?t=1700000000"),
            "art_crop": format!("{base_url}/images/{id}/{face}/art_crop.png?t=1700000000"),
        })
    };
    let card_faces: Vec<serde_json::Value> = faces
        .iter()
        .enumerate()
        .map(|(index, face)| {
            let mut face = face.clone();
            face["object"] = serde_json::json!("card_face");
            if face_images {
                face["image_uris"] = images(index);
            }
            face
        })
        .collect();
    let type_line = faces
        .iter()
        .map(|f| f["type_line"].as_str().unwrap_or_default())
        .collect::<Vec<_>>()
        .join(" // ");
    let mut card = serde_json::json!({
        "id": id,
        "oracle_id": oracle_id,
        "name": name,
        "layout": layout,
        "cmc": 0.0,
        "type_line": type_line,
        "colors": [],
        "color_identity": [],
        "keywords": [],
        "legalities": {
            "standard": "legal",
            "modern": "legal",
            "commander": "legal"
        },
        "games": ["paper"],
        "set": "syn",
        "collector_number": &id[..2],
        "lang": "en",
        "released_at": "2026-01-01",
        "image_status": "highres_scan",
        "card_faces": card_faces,
        "artist": "Synthetic Artist Faces"
    });
    if !face_images {
        card["image_uris"] = images(0);
    }
    card
}

// 11. Secret single card (only through single card route)
pub fn build_secret_single(base_url: &str) -> serde_json::Value {
    serde_json::json!({
        "id": "10101010-1010-1010-1010-101010101010",
        "oracle_id": "00000000-0000-0000-0000-000000000010",
        "name": "Synthetic Secret Single",
        "layout": "normal",
        "mana_cost": "{U}",
        "cmc": 1.0,
        "type_line": "Instant",
        "oracle_text": "Counter target synthetic spell.",
        "colors": ["U"],
        "color_identity": ["U"],
        "keywords": [],
        "legalities": {
            "standard": "legal",
            "pioneer": "legal",
            "modern": "legal",
            "legacy": "legal",
            "vintage": "legal",
            "pauper": "legal",
            "commander": "legal"
        },
        "games": ["paper"],
        "set": "sng",
        "collector_number": "1",
        "lang": "en",
        "released_at": "2026-01-01",
        "image_status": "highres_scan",
        "image_uris": {
            "grid": format!("{base_url}/images/10101010-1010-1010-1010-101010101010/0/grid.png?t=1700000000"),
            "display": format!("{base_url}/images/10101010-1010-1010-1010-101010101010/0/display.png?t=1700000000"),
            "normal": format!("{base_url}/images/10101010-1010-1010-1010-101010101010/0/normal.png?t=1700000000"),
            "large": format!("{base_url}/images/10101010-1010-1010-1010-101010101010/0/large.png?t=1700000000"),
                "art_crop": format!("{base_url}/images/10101010-1010-1010-1010-101010101010/0/art_crop.png?t=1700000000")
        },
        "artist": "Synthetic Artist Single"
    })
}

pub fn build_rulings() -> Vec<serde_json::Value> {
    vec![
        serde_json::json!({
            "object": "ruling",
            "oracle_id": "00000000-0000-0000-0000-000000000001",
            "source": "wotc",
            "published_at": "2026-01-01",
            "comment": "Smiling is a free action that does not use the stack."
        }),
        serde_json::json!({
            "object": "ruling",
            "oracle_id": "00000000-0000-0000-0000-000000000009",
            "source": "wotc",
            "published_at": "2026-01-01",
            "comment": "The last sentence of this card overrides normal copy limit rules."
        }),
    ]
}

pub fn build_gzipped_jsonl(items: &[serde_json::Value]) -> Vec<u8> {
    let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
    for item in items {
        let json_line = serde_json::to_string(item).expect("serialize item to json");
        encoder
            .write_all(json_line.as_bytes())
            .expect("write json bytes");
        encoder.write_all(b"\n").expect("write newline");
    }
    encoder.finish().expect("finish gzip")
}

pub fn router(state: AppState) -> Router {
    Router::new()
        .route("/bulk-data", get(handle_bulk_data))
        .route("/bulk/{file}", get(handle_bulk_file))
        .route("/cards/named", get(handle_card_named))
        .route("/cards/{set}/{number}", get(handle_card_set_number))
        .route("/images/{id}/{face}/{size}", get(handle_card_image))
        .route("/admin/bump-updated-at", post(handle_bump_updated_at))
        .with_state(state)
}

async fn handle_bulk_data(State(state): State<AppState>) -> impl IntoResponse {
    let (base_url, updated_at) = {
        let guard = state.inner.lock().expect("lock state");
        (guard.base_url.clone(), guard.updated_at.clone())
    };

    let body = serde_json::json!({
        "object": "list",
        "has_more": false,
        "data": [
            {
                "object": "bulk_data",
                "id": "bulk-oracle-id",
                "type": "oracle_cards",
                "updated_at": updated_at,
                "name": "Oracle Cards",
                "description": "One object per Oracle ID.",
                "uri": format!("{base_url}/bulk-data/bulk-oracle-id"),
                "jsonl_download_uri": format!("{base_url}/bulk/oracle_cards.jsonl.gz"),
                "compressed_size": 1024
            },
            {
                "object": "bulk_data",
                "id": "bulk-default-id",
                "type": "default_cards",
                "updated_at": updated_at,
                "name": "Default Cards",
                "description": "Every card on Scryfall.",
                "uri": format!("{base_url}/bulk-data/bulk-default-id"),
                "jsonl_download_uri": format!("{base_url}/bulk/default_cards.jsonl.gz"),
                "compressed_size": 2048
            },
            {
                "object": "bulk_data",
                "id": "bulk-rulings-id",
                "type": "rulings",
                "updated_at": updated_at,
                "name": "Rulings",
                "description": "Official rulings.",
                "uri": format!("{base_url}/bulk-data/bulk-rulings-id"),
                "jsonl_download_uri": format!("{base_url}/bulk/rulings.jsonl.gz"),
                "compressed_size": 512
            }
        ]
    });

    (
        [(header::CONTENT_TYPE, "application/json")],
        body.to_string(),
    )
}

async fn handle_bulk_file(
    State(state): State<AppState>,
    AxumPath(file): AxumPath<String>,
    headers: HeaderMap,
) -> Response {
    // "Range: bytes=N-" asks for the file from byte N, the way a resumed download does.
    let range_start = headers
        .get(header::RANGE)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("bytes="))
        .and_then(|v| v.strip_suffix('-'))
        .and_then(|v| v.parse::<usize>().ok());

    let (base_url, stall_after) = {
        let mut guard = state.inner.lock().expect("lock state");
        guard.bulk_downloads_count += 1;
        guard
            .bulk_requests
            .push((file.clone(), range_start.unwrap_or(0)));
        let stall_after = match guard.stall.as_mut() {
            Some(stall) if stall.file == file && stall.times > 0 => {
                stall.times -= 1;
                Some(stall.after_bytes)
            }
            _ => None,
        };
        (guard.base_url.clone(), stall_after)
    };

    let all_cards = build_synthetic_cards(&base_url);
    let bytes = match file.as_str() {
        "oracle_cards.jsonl.gz" => {
            // Distinct cards by oracle_id. Like the real file, it includes token cards.
            let mut seen = std::collections::HashSet::new();
            let mut list = Vec::new();
            for c in all_cards {
                let oid = c.get("oracle_id").and_then(|v| v.as_str()).unwrap_or("");
                if seen.insert(oid.to_string()) {
                    list.push(c);
                }
            }
            build_gzipped_jsonl(&list)
        }
        "default_cards.jsonl.gz" => build_gzipped_jsonl(&all_cards),
        "rulings.jsonl.gz" => build_gzipped_jsonl(&build_rulings()),
        _ => return StatusCode::NOT_FOUND.into_response(),
    };

    let total = bytes.len();
    let start = range_start.unwrap_or(0).min(total);
    let rest = Bytes::from(bytes).slice(start..);
    let mut response_headers = vec![
        (header::CONTENT_TYPE, "application/gzip".to_string()),
        (header::ACCEPT_RANGES, "bytes".to_string()),
        (header::CONTENT_LENGTH, rest.len().to_string()),
    ];
    let status = if range_start.is_some() {
        response_headers.push((
            header::CONTENT_RANGE,
            format!("bytes {start}-{}/{total}", total.saturating_sub(1)),
        ));
        StatusCode::PARTIAL_CONTENT
    } else {
        StatusCode::OK
    };

    let body = match stall_after {
        // Send the first bytes, then keep the connection open with no more data.
        Some(after) => Body::from_stream(StallingBody {
            head: Some(rest.slice(..after.min(rest.len()))),
        }),
        None => Body::from(rest),
    };

    let mut response = Response::new(body);
    *response.status_mut() = status;
    for (name, value) in response_headers {
        if let Ok(value) = value.parse() {
            response.headers_mut().insert(name, value);
        }
    }
    response
}

/// A response body that sends its head and then never sends anything again, like a connection
/// that stalls.
struct StallingBody {
    head: Option<Bytes>,
}

impl futures_core::Stream for StallingBody {
    type Item = Result<Bytes, std::convert::Infallible>;

    fn poll_next(mut self: Pin<&mut Self>, _cx: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        match self.head.take() {
            Some(head) => Poll::Ready(Some(Ok(head))),
            // Never ready, and no wake-up: the client sees a silent connection.
            None => Poll::Pending,
        }
    }
}

async fn handle_card_named(
    State(state): State<AppState>,
    Query(query): Query<NamedQuery>,
) -> Response {
    let base_url = {
        let mut guard = state.inner.lock().expect("lock state");
        guard.named_lookups_count += 1;
        guard.base_url.clone()
    };

    let exact = match query.exact {
        Some(name) => name,
        None => {
            return (
                StatusCode::BAD_REQUEST,
                [(header::CONTENT_TYPE, "application/json")],
                serde_json::json!({"object":"error","code":"bad_request","status":400,"details":"Missing exact parameter."}).to_string(),
            ).into_response();
        }
    };

    let mut all_cards = build_synthetic_cards(&base_url);
    all_cards.push(build_secret_single(&base_url));

    for card in all_cards {
        let name = card.get("name").and_then(|v| v.as_str()).unwrap_or("");
        if name.eq_ignore_ascii_case(&exact) {
            return (
                StatusCode::OK,
                [(header::CONTENT_TYPE, "application/json")],
                card.to_string(),
            )
                .into_response();
        }
    }

    (
        StatusCode::NOT_FOUND,
        [(header::CONTENT_TYPE, "application/json")],
        serde_json::json!({
            "object": "error",
            "code": "not_found",
            "status": 404,
            "details": format!("No cards found matching exact name '{exact}'.")
        })
        .to_string(),
    )
        .into_response()
}

async fn handle_card_set_number(
    State(state): State<AppState>,
    AxumPath((set, number)): AxumPath<(String, String)>,
) -> Response {
    let base_url = {
        let guard = state.inner.lock().expect("lock state");
        guard.base_url.clone()
    };

    let mut all_cards = build_synthetic_cards(&base_url);
    all_cards.push(build_secret_single(&base_url));

    for card in all_cards {
        let c_set = card.get("set").and_then(|v| v.as_str()).unwrap_or("");
        let c_num = card
            .get("collector_number")
            .and_then(|v| v.as_str())
            .unwrap_or("");
        if c_set.eq_ignore_ascii_case(&set) && c_num.eq_ignore_ascii_case(&number) {
            return (
                StatusCode::OK,
                [(header::CONTENT_TYPE, "application/json")],
                card.to_string(),
            )
                .into_response();
        }
    }

    (
        StatusCode::NOT_FOUND,
        [(header::CONTENT_TYPE, "application/json")],
        serde_json::json!({
            "object": "error",
            "code": "not_found",
            "status": 404,
            "details": format!("Card not found: {set}/{number}")
        })
        .to_string(),
    )
        .into_response()
}

async fn handle_card_image(
    State(state): State<AppState>,
    AxumPath((id, face, size_str)): AxumPath<(String, String, String)>,
) -> Response {
    {
        let mut guard = state.inner.lock().expect("lock state");
        guard.image_downloads_count += 1;
    }

    let (w, h) = if size_str.starts_with("art") {
        (626, 457)
    } else if size_str.starts_with("display") || size_str.starts_with("large") {
        (672, 936)
    } else {
        (488, 680)
    };

    let seed = id.bytes().chain(face.bytes()).fold(17u32, |acc, b| {
        acc.wrapping_mul(31).wrapping_add(u32::from(b))
    });
    let png_bytes = create_card_png(w, h, seed);
    (
        StatusCode::OK,
        [
            (header::CONTENT_TYPE, "image/png"),
            (header::CACHE_CONTROL, "public, max-age=31536000, immutable"),
        ],
        png_bytes,
    )
        .into_response()
}

async fn handle_bump_updated_at(
    State(state): State<AppState>,
    axum::Json(payload): axum::Json<BumpRequest>,
) -> StatusCode {
    let mut guard = state.inner.lock().expect("lock state");
    guard.updated_at = payload.updated_at;
    StatusCode::OK
}

pub struct FakeScryfallServer {
    addr: SocketAddr,
    shutdown: Option<oneshot::Sender<()>>,
    pub state: Arc<Mutex<ServerState>>,
}

impl FakeScryfallServer {
    pub async fn start(port: u16) -> Result<Self, Box<dyn std::error::Error + Send + Sync>> {
        let listener = TcpListener::bind(format!("127.0.0.1:{port}")).await?;
        let addr = listener.local_addr()?;
        let base_url = format!("http://127.0.0.1:{}", addr.port());

        let state = Arc::new(Mutex::new(ServerState {
            base_url,
            updated_at: DEFAULT_UPDATED_AT.to_string(),
            bulk_downloads_count: 0,
            image_downloads_count: 0,
            named_lookups_count: 0,
            bulk_requests: Vec::new(),
            stall: None,
        }));

        let app_state = AppState {
            inner: Arc::clone(&state),
        };
        let app = router(app_state);

        let (tx, rx) = oneshot::channel();
        tokio::spawn(async move {
            axum::serve(listener, app)
                .with_graceful_shutdown(async {
                    let _ = rx.await;
                })
                .await
                .ok();
        });

        Ok(Self {
            addr,
            shutdown: Some(tx),
            state,
        })
    }

    pub fn base_url(&self) -> String {
        format!("http://127.0.0.1:{}", self.addr.port())
    }

    pub fn addr(&self) -> SocketAddr {
        self.addr
    }

    /// Makes the next `times` requests of the bulk file `file` stall after `after_bytes` bytes.
    pub fn stall_bulk_file(&self, file: &str, after_bytes: usize, times: u32) {
        let mut guard = self.state.lock().expect("lock state");
        guard.stall = Some(BulkStall {
            file: file.to_string(),
            after_bytes,
            times,
        });
    }

    /// Each bulk file request so far, with the byte it started at.
    pub fn bulk_requests(&self) -> Vec<(String, usize)> {
        self.state.lock().expect("lock state").bulk_requests.clone()
    }

    pub fn set_updated_at(&self, new_ts: &str) {
        let mut guard = self.state.lock().expect("lock state");
        guard.updated_at = new_ts.to_string();
    }

    pub fn stop(&mut self) {
        if let Some(tx) = self.shutdown.take() {
            let _ = tx.send(());
        }
    }
}

impl Drop for FakeScryfallServer {
    fn drop(&mut self) {
        self.stop();
    }
}
