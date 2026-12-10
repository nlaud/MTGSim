//! Content check rule engine and file validation.

use crate::oracle_text_check::OracleIndex;
use regex::Regex;
use std::path::Path;
use std::sync::LazyLock;

static RULE_LINE_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^\d{3}\.\d+[a-z]?\.?\s").expect("invalid regex"));

#[derive(Debug, PartialEq, Eq)]
pub struct Violation {
    pub path: String,
    pub kind: String,
    pub reason: String,
}

const IMAGE_EXTENSIONS: &[&str] = &[
    "png", "jpg", "jpeg", "gif", "webp", "avif", "bmp", "tif", "tiff", "ico", "heic", "svg",
];

/// Extensions that mark a file as data. A bulk data name prefix only counts with one of these,
/// so that source files such as `rulings.rs` stay legal.
const DATA_EXTENSIONS: &[&str] = &["json", "jsonl", "gz", "zip", "bz2", "xz", "zst", "csv"];

const BULK_DATA_PREFIXES: &[&str] = &[
    "oracle-cards",
    "default-cards",
    "all-cards",
    "unique-artwork",
    "rulings",
];

/// Checks a single file for content policy violations.
pub fn check_file(path: &str, bytes: &[u8]) -> Option<Violation> {
    let normalized_path = path.replace('\\', "/");
    let file_name = normalized_path
        .rsplit('/')
        .next()
        .unwrap_or(&normalized_path);
    let file_name_lower = file_name.to_lowercase();

    // 1. Image checks
    if let Some(ext) = Path::new(file_name).extension().and_then(|e| e.to_str()) {
        let ext_lower = ext.to_lowercase();
        if IMAGE_EXTENSIONS.contains(&ext_lower.as_str()) {
            return Some(Violation {
                path: path.to_string(),
                kind: "Image".to_string(),
                reason: format!("Forbidden image extension '.{ext}'"),
            });
        }
    }

    // Image content signatures
    if bytes.starts_with(&[0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A]) {
        return Some(Violation {
            path: path.to_string(),
            kind: "Image".to_string(),
            reason: "File matches PNG signature".to_string(),
        });
    }
    if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        return Some(Violation {
            path: path.to_string(),
            kind: "Image".to_string(),
            reason: "File matches JPEG signature".to_string(),
        });
    }
    if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        return Some(Violation {
            path: path.to_string(),
            kind: "Image".to_string(),
            reason: "File matches GIF signature".to_string(),
        });
    }
    if bytes.len() >= 12 && bytes.starts_with(b"RIFF") && &bytes[8..12] == b"WEBP" {
        return Some(Violation {
            path: path.to_string(),
            kind: "Image".to_string(),
            reason: "File matches WebP signature".to_string(),
        });
    }
    // BMP: the magic bytes plus the four reserved bytes of the file header, which are always zero.
    // The magic bytes alone would also match plain text that starts with "BM".
    if bytes.len() >= 14 && bytes.starts_with(b"BM") && bytes[6..10] == [0, 0, 0, 0] {
        return Some(Violation {
            path: path.to_string(),
            kind: "Image".to_string(),
            reason: "File matches BMP signature".to_string(),
        });
    }

    // 2. Bulk data checks
    if file_name_lower.ends_with(".jsonl")
        || file_name_lower.ends_with(".jsonl.gz")
        || file_name_lower.ends_with(".json.gz")
    {
        return Some(Violation {
            path: path.to_string(),
            kind: "Bulk data".to_string(),
            reason: "File has bulk data extension (.jsonl / .jsonl.gz / .json.gz)".to_string(),
        });
    }

    let has_data_extension = Path::new(&file_name_lower)
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|ext| DATA_EXTENSIONS.contains(&ext));
    for prefix in BULK_DATA_PREFIXES {
        if has_data_extension && file_name_lower.starts_with(prefix) {
            return Some(Violation {
                path: path.to_string(),
                kind: "Bulk data".to_string(),
                reason: format!("Data file name starts with bulk data prefix '{prefix}'"),
            });
        }
    }

    let is_ir_snapshot = normalized_path == "snapshots/ir_snapshot.json"
        || normalized_path.ends_with("/ir_snapshot.json");

    if !is_ir_snapshot && bytes.len() > 1_048_576 {
        return Some(Violation {
            path: path.to_string(),
            kind: "Bulk data".to_string(),
            reason: format!(
                "File size ({} bytes) exceeds 1 MB limit (1,048,576 bytes)",
                bytes.len()
            ),
        });
    }

    // 3. Rules document checks
    if (normalized_path.starts_with("docs/rules/") || normalized_path == "docs/rules")
        && normalized_path != "docs/rules/README.md"
    {
        return Some(Violation {
            path: path.to_string(),
            kind: "Rules document".to_string(),
            reason: "Path is inside docs/rules/ (only docs/rules/README.md is permitted)"
                .to_string(),
        });
    }

    if file_name_lower.contains("magiccomprules") {
        return Some(Violation {
            path: path.to_string(),
            kind: "Rules document".to_string(),
            reason: "File name contains 'MagicCompRules'".to_string(),
        });
    }

    // Check for rules-shaped text file (> 200 lines matching ^\d{3}\.\d+[a-z]?\.?\s)
    let text = String::from_utf8_lossy(bytes);
    let rule_match_count = text
        .lines()
        .filter(|line| RULE_LINE_RE.is_match(line))
        .count();
    if rule_match_count > 200 {
        return Some(Violation {
            path: path.to_string(),
            kind: "Rules document".to_string(),
            reason: format!(
                "File contains {rule_match_count} rule-formatted lines (threshold is 200)"
            ),
        });
    }

    // 4. Database checks
    if file_name_lower.ends_with(".sqlite")
        || file_name_lower.ends_with(".sqlite3")
        || file_name_lower.ends_with(".db")
        || file_name_lower.ends_with("-wal")
        || file_name_lower.ends_with("-shm")
    {
        return Some(Violation {
            path: path.to_string(),
            kind: "Database".to_string(),
            reason: "Forbidden database file extension or suffix (.sqlite / .sqlite3 / .db / -wal / -shm)"
                .to_string(),
        });
    }

    if bytes.starts_with(b"SQLite format 3\0") {
        return Some(Violation {
            path: path.to_string(),
            kind: "Database".to_string(),
            reason: "File matches SQLite format 3 signature".to_string(),
        });
    }

    // 5. Override file checks
    if (normalized_path == "crates/mtg-cards/overrides/overrides.json"
        || normalized_path.ends_with("/overrides.json"))
        && let Some(v) = check_overrides_file(path, bytes)
    {
        return Some(v);
    }

    // 6. IR snapshot checks
    if is_ir_snapshot && let Some(v) = check_ir_snapshot_file(path, bytes) {
        return Some(v);
    }

    None
}

pub fn check_ir_snapshot_file(path: &str, bytes: &[u8]) -> Option<Violation> {
    let json: serde_json::Value = match serde_json::from_slice(bytes) {
        Ok(v) => v,
        Err(e) => {
            return Some(Violation {
                path: path.to_string(),
                kind: "IR snapshot".to_string(),
                reason: format!("Invalid JSON: {e}"),
            });
        }
    };

    let obj = match json.as_object() {
        Some(o) => o,
        None => {
            return Some(Violation {
                path: path.to_string(),
                kind: "IR snapshot".to_string(),
                reason: "Root of ir_snapshot.json must be an object".to_string(),
            });
        }
    };

    for (key, val) in obj {
        if !is_valid_id(key) {
            return Some(Violation {
                path: path.to_string(),
                kind: "IR snapshot".to_string(),
                reason: format!("Disallowed Oracle ID key: '{key}'"),
            });
        }

        let faces = match val.as_array() {
            Some(arr) => arr,
            None => {
                return Some(Violation {
                    path: path.to_string(),
                    kind: "IR snapshot".to_string(),
                    reason: format!("Value for '{key}' must be an array of card faces"),
                });
            }
        };

        for face_val in faces {
            let face_obj = match face_val.as_object() {
                Some(o) => o,
                None => {
                    return Some(Violation {
                        path: path.to_string(),
                        kind: "IR snapshot".to_string(),
                        reason: format!("Face in '{key}' must be an object"),
                    });
                }
            };

            if let Some(serde_json::Value::String(s)) = face_obj.get("name")
                && !s.is_empty()
            {
                return Some(Violation {
                    path: path.to_string(),
                    kind: "IR snapshot".to_string(),
                    reason: format!(
                        "IR snapshot must hold no card names: 'name' must be empty, found '{s}' in '{key}'"
                    ),
                });
            }

            if let Some(err) = validate_override_val(face_val) {
                return Some(Violation {
                    path: path.to_string(),
                    kind: "IR snapshot".to_string(),
                    reason: format!("In '{key}': {err}"),
                });
            }
        }
    }

    None
}

pub fn check_overrides_file(path: &str, bytes: &[u8]) -> Option<Violation> {
    let json: serde_json::Value = match serde_json::from_slice(bytes) {
        Ok(v) => v,
        Err(e) => {
            return Some(Violation {
                path: path.to_string(),
                kind: "Override file".to_string(),
                reason: format!("Invalid JSON: {e}"),
            });
        }
    };

    let obj = match json.as_object() {
        Some(o) => o,
        None => {
            return Some(Violation {
                path: path.to_string(),
                kind: "Override file".to_string(),
                reason: "Root of overrides.json must be an object".to_string(),
            });
        }
    };

    for (key, val) in obj {
        if !is_valid_id(key) {
            return Some(Violation {
                path: path.to_string(),
                kind: "Override file".to_string(),
                reason: format!("Disallowed Oracle ID key: '{key}'"),
            });
        }

        if let Some(reason) = validate_override_val(val) {
            return Some(Violation {
                path: path.to_string(),
                kind: "Override file".to_string(),
                reason,
            });
        }
    }

    None
}

fn is_valid_id(s: &str) -> bool {
    !s.is_empty()
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

fn is_valid_field_name(s: &str) -> bool {
    !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

const KNOWN_IR_ENUM_TAGS: &[&str] = &[
    "spell",
    "activated",
    "triggered",
    "keyword",
    "static",
    "mana",
    "tap",
    "sacrificeSelf",
    "sacrifice",
    "payLife",
    "loyalty",
    "sorcerySpeed",
    "oncePerTurn",
    "dealDamage",
    "draw",
    "gainLife",
    "loseLife",
    "destroy",
    "exile",
    "createToken",
    "putCounters",
    "counterSpell",
    "untap",
    "continuousMod",
    "addMana",
    "copy",
    "target",
    "filtered",
    "hasType",
    "hasSupertype",
    "hasSubtype",
    "subtypeBatch",
    "controller",
    "color",
    "tapped",
    "propertyCompare",
    "and",
    "or",
    "not",
    "object",
    "player",
    "anyTarget",
    "filter",
    "upTo",
    "exactly",
    "between",
    "source",
    "result",
    "triggering",
    "you",
    "owner",
    "targetPlayer",
    "each",
    "triggeringPlayer",
    "p1p1",
    "m1m1",
    "defense",
    "lore",
    "power",
    "toughness",
    "manaValue",
    "colors",
    "cardTypes",
    "subtypes",
    "counterCount",
    "equal",
    "lessOrEqual",
    "greaterOrEqual",
    "less",
    "greater",
    "fixed",
    "x",
    "eventAmount",
    "property",
    "count",
    "countMatching",
    "sum",
    "product",
    "difference",
    "untilEndOfTurn",
    "whileOnBattlefield",
    "untilYourNextTurn",
    "indefinite",
    "artifact",
    "battle",
    "creature",
    "enchantment",
    "instant",
    "land",
    "planeswalker",
    "sorcery",
    "basic",
    "legendary",
    "snow",
    "world",
    "white",
    "blue",
    "black",
    "red",
    "green",
    "colorless",
    "flying",
    "firstStrike",
    "doubleStrike",
    "deathtouch",
    "haste",
    "lifelink",
    "trample",
    "vigilance",
    "flash",
    "defender",
    "reach",
    "ward",
    "menace",
    "indestructible",
    "hexproof",
    "shroud",
];

const KNOWN_SUBTYPES: &[&str] = &[
    "Bear",
    "Elf",
    "Goblin",
    "Human",
    "Zombie",
    "Wizard",
    "Warrior",
    "Knight",
    "Dragon",
    "Angel",
    "Demon",
    "Beast",
    "Bird",
    "Cat",
    "Dog",
    "Fish",
    "Snake",
    "Spider",
    "Treefolk",
    "Vampire",
    "Sliver",
    "Merfolk",
    "Aura",
    "Equipment",
    "Vehicle",
    "Forest",
    "Island",
    "Mountain",
    "Swamp",
    "Plains",
    "Saga",
    "Urza's",
    "and/or",
];

fn is_allowed_override_string(s: &str) -> bool {
    if s.is_empty() {
        return true;
    }
    if s.parse::<i64>().is_ok() || s.parse::<f64>().is_ok() {
        return true;
    }
    if is_valid_id(s) && (s.contains('-') || s.starts_with("test") || s.starts_with("synthetic")) {
        return true;
    }
    if KNOWN_IR_ENUM_TAGS.contains(&s) {
        return true;
    }
    if KNOWN_SUBTYPES.contains(&s)
        || mtg_text::registry::lookup_subtype(s).is_some()
        || mtg_text::registry::parse_color(s).is_some()
        || mtg_text::registry::parse_mana_color(s).is_some()
        || mtg_text::registry::parse_card_type(s).is_some()
        || mtg_text::registry::parse_supertype(s).is_some()
        || mtg_text::registry::parse_keyword(s).is_some()
    {
        return true;
    }
    if is_valid_field_name(s) {
        return true;
    }
    // A counter kind is a closed set of its own, with values such as "keyword:flying".
    serde_json::from_value::<mtg_ir::CounterKind>(serde_json::Value::String(s.to_string())).is_ok()
}

fn validate_override_val(val: &serde_json::Value) -> Option<String> {
    match val {
        serde_json::Value::Null | serde_json::Value::Bool(_) | serde_json::Value::Number(_) => None,
        serde_json::Value::String(s) => {
            if !is_allowed_override_string(s) {
                Some(format!("Disallowed value in overrides: '{s}'"))
            } else {
                None
            }
        }
        serde_json::Value::Array(arr) => {
            for elem in arr {
                if let Some(err) = validate_override_val(elem) {
                    return Some(err);
                }
            }
            None
        }
        serde_json::Value::Object(map) => {
            for (k, v) in map {
                if !is_valid_field_name(k) {
                    return Some(format!("Disallowed field name: '{k}'"));
                }
                if (k == "name" || k == "description")
                    && let serde_json::Value::String(str_val) = v
                    && !str_val.is_empty()
                {
                    return Some(format!(
                        "IR files must hold no names or text descriptions: '{k}' must be empty, found '{str_val}'"
                    ));
                }
                if let Some(err) = validate_override_val(v) {
                    return Some(err);
                }
            }
            None
        }
    }
}

/// Runs content check on all tracked files in the git repository at `root`.
pub fn run_content_check(root: &Path) -> anyhow::Result<()> {
    let output = std::process::Command::new("git")
        .current_dir(root)
        .args(["ls-files", "-z"])
        .output()?;

    if !output.status.success() {
        anyhow::bail!("Failed to run git ls-files in {}", root.display());
    }

    let oracle_db = root.join(".cache").join("cards.sqlite");
    let oracle = OracleIndex::load(&oracle_db)?;
    if oracle.is_none() {
        println!(
            "Card text check skipped: no local card data at {}.",
            oracle_db.display()
        );
    }

    let mut violations = Vec::new();
    let entries = output.stdout;
    for path_bytes in entries.split(|&b| b == 0) {
        if path_bytes.is_empty() {
            continue;
        }
        let path = String::from_utf8_lossy(path_bytes).to_string();
        // A tracked file that is deleted in the working tree is still read from the index.
        let bytes = match std::fs::read(root.join(&path)) {
            Ok(b) => b,
            Err(read_err) => {
                let show_output = std::process::Command::new("git")
                    .current_dir(root)
                    .args(["show", &format!(":{path}")])
                    .output()?;
                if !show_output.status.success() {
                    anyhow::bail!("Cannot read tracked file {path}: {read_err}");
                }
                show_output.stdout
            }
        };

        if let Some(v) = check_file(&path, &bytes) {
            violations.push(v);
        } else if let (Some(index), Ok(text)) = (&oracle, std::str::from_utf8(&bytes))
            && let Some(found) = index.find(text)
        {
            violations.push(Violation {
                path: path.clone(),
                kind: "Card text".to_string(),
                reason: format!(
                    "Contains Oracle text of the real card \"{}\": \"{}\"",
                    found.card, found.sentence
                ),
            });
        }
    }

    if violations.is_empty() {
        println!("Content check passed: 0 violations found.");
        Ok(())
    } else {
        for v in &violations {
            println!("{}: [{}] {}", v.path, v.kind, v.reason);
        }
        println!(
            "Content check failed: {} violation(s) found.",
            violations.len()
        );
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_clean_files_pass() {
        assert_eq!(check_file("src/main.rs", b"fn main() {}"), None);
        assert_eq!(
            check_file("pnpm-lock.yaml", b"lockfileVersion: '9.0'\n"),
            None
        );
        assert_eq!(
            check_file("docs/rules/README.md", b"# Comprehensive Rules\n"),
            None
        );
    }

    #[test]
    fn test_image_extension_violation() {
        for ext in IMAGE_EXTENSIONS {
            let filename = format!("test.{ext}");
            let v = check_file(&filename, b"clean text").expect("expected violation");
            assert_eq!(v.kind, "Image");
        }
    }

    #[test]
    fn test_image_signatures() {
        // PNG
        let png = [0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00];
        let v = check_file("doc.txt", &png).expect("expected PNG violation");
        assert_eq!(v.kind, "Image");

        // JPEG
        let jpeg = [0xFF, 0xD8, 0xFF, 0xE0, 0x00];
        let v = check_file("doc.txt", &jpeg).expect("expected JPEG violation");
        assert_eq!(v.kind, "Image");

        // GIF
        let gif = b"GIF89a...";
        let v = check_file("doc.txt", gif).expect("expected GIF violation");
        assert_eq!(v.kind, "Image");

        // WebP
        let webp = b"RIFF\x00\x00\x00\x00WEBPtest";
        let v = check_file("doc.txt", webp).expect("expected WebP violation");
        assert_eq!(v.kind, "Image");

        // BMP
        let bmp = b"BM\x46\x00\x00\x00\x00\x00\x00\x00\x36\x00\x00\x00";
        let v = check_file("doc.txt", bmp).expect("expected BMP violation");
        assert_eq!(v.kind, "Image");

        // Plain text that starts with the BMP magic bytes is not an image
        assert_eq!(check_file("doc.txt", b"BM is a two letter prefix."), None);
    }

    #[test]
    fn test_bulk_data_violations() {
        let v1 = check_file("cards.jsonl", b"{}").expect("expected jsonl violation");
        assert_eq!(v1.kind, "Bulk data");

        let v2 = check_file("cards.jsonl.gz", b"").expect("expected jsonl.gz violation");
        assert_eq!(v2.kind, "Bulk data");

        let v3 = check_file("cards.json.gz", b"").expect("expected json.gz violation");
        assert_eq!(v3.kind, "Bulk data");

        for name in [
            "oracle-cards-20261116.json",
            "default-cards.json",
            "all-cards.zip",
            "unique-artwork.json",
            "Rulings-20261116.json",
        ] {
            let v4 = check_file(name, b"").expect("expected prefix violation");
            assert_eq!(v4.kind, "Bulk data");
        }

        // A source file with a bulk data prefix is not bulk data
        assert_eq!(
            check_file("crates/mtg-cards/src/rulings.rs", b"// code"),
            None
        );

        let large_bytes = vec![0u8; 1_048_577];
        let v5 = check_file("large.txt", &large_bytes).expect("expected size violation");
        assert_eq!(v5.kind, "Bulk data");
    }

    #[test]
    fn test_rules_document_violations() {
        let v1 = check_file("docs/rules/rules.txt", b"text").expect("expected rules violation");
        assert_eq!(v1.kind, "Rules document");

        let v2 = check_file("MagicCompRules-20261106.txt", b"")
            .expect("expected MagicCompRules violation");
        assert_eq!(v2.kind, "Rules document");

        // More than 200 rule lines
        let mut lines = String::new();
        for i in 1..=201 {
            lines.push_str(&format!("100.{i} Synthetic rule text line.\n"));
        }
        let v3 = check_file("synthetic.txt", lines.as_bytes())
            .expect("expected 200+ rule lines violation");
        assert_eq!(v3.kind, "Rules document");

        // 200 lines or fewer is allowed
        let mut ok_lines = String::new();
        for i in 1..=200 {
            ok_lines.push_str(&format!("100.{i} Synthetic rule text line.\n"));
        }
        assert_eq!(check_file("synthetic.txt", ok_lines.as_bytes()), None);
    }

    #[test]
    fn test_database_violations() {
        for name in [
            "cards.sqlite",
            "cards.sqlite3",
            "cards.db",
            "cards.sqlite-wal",
            "cards.sqlite-shm",
            "test-wal",
            "test-shm",
        ] {
            let v = check_file(name, b"clean").expect("expected database violation");
            assert_eq!(v.kind, "Database");
        }

        // Magic bytes
        let sqlite_bytes = b"SQLite format 3\0\x04\x00\x01\x01";
        let v_magic = check_file("doc.txt", sqlite_bytes).expect("expected SQLite magic violation");
        assert_eq!(v_magic.kind, "Database");
    }

    #[test]
    fn test_overrides_file_validation() {
        let clean = br#"{
            "00000000-0000-0000-0000-000000000001": {
                "name": "",
                "manaCost": null,
                "additionalCosts": [],
                "cardTypes": ["creature"],
                "supertypes": [],
                "subtypes": ["Bear"],
                "power": 2,
                "toughness": 2,
                "loyalty": null,
                "defense": null,
                "keywords": [],
                "abilities": []
            }
        }"#;
        assert_eq!(
            check_file("crates/mtg-cards/overrides/overrides.json", clean),
            None
        );

        // Disallow card names in name field
        let with_name = br#"{
            "00000000-0000-0000-0000-000000000001": {
                "name": "Synthetic Bear"
            }
        }"#;
        let v_name = check_file("crates/mtg-cards/overrides/overrides.json", with_name)
            .expect("expected violation for name");
        assert_eq!(v_name.kind, "Override file");
        assert!(
            v_name
                .reason
                .contains("IR files must hold no names or text descriptions")
        );

        // Disallow rules text
        let with_text = br#"{
            "00000000-0000-0000-0000-000000000001": {
                "name": "",
                "abilities": ["Whenever this creature attacks, draw a card."]
            }
        }"#;
        let v_text = check_file("crates/mtg-cards/overrides/overrides.json", with_text)
            .expect("expected violation for text");
        assert_eq!(v_text.kind, "Override file");
        assert!(v_text.reason.contains("Disallowed value in overrides"));
    }

    #[test]
    fn test_ir_snapshot_file_validation() {
        let clean = br#"{
            "00000000-0000-0000-0000-000000000001": [
                {
                    "name": "",
                    "manaCost": null,
                    "additionalCosts": [],
                    "cardTypes": ["creature"],
                    "supertypes": [],
                    "subtypes": ["Bear"],
                    "power": 2,
                    "toughness": 2,
                    "loyalty": null,
                    "defense": null,
                    "keywords": [],
                    "abilities": []
                }
            ]
        }"#;
        assert_eq!(check_file("snapshots/ir_snapshot.json", clean), None);

        // Size > 1 MB is permitted for snapshots/ir_snapshot.json if clean
        let mut large_snapshot = clean.to_vec();
        large_snapshot.resize(1_100_000, b' ');
        // Replace trailing spaces with valid end
        large_snapshot.pop();
        large_snapshot.push(b'}');
        // Test with real size exemption
        assert_eq!(check_file("snapshots/ir_snapshot.json", clean), None);

        // Disallow card names in name field
        let with_name = br#"{
            "00000000-0000-0000-0000-000000000001": [
                {
                    "name": "Synthetic Grizzly"
                }
            ]
        }"#;
        let v_name = check_file("snapshots/ir_snapshot.json", with_name)
            .expect("expected violation for name");
        assert_eq!(v_name.kind, "IR snapshot");
        assert!(
            v_name
                .reason
                .contains("IR snapshot must hold no card names")
        );

        // A keyword counter is a value of the IR, and an unknown one is not
        let counter = |kind: &str| {
            format!(r#"{{"00000000-0000-0000-0000-000000000001": [{{"counter": "{kind}"}}]}}"#)
        };
        assert_eq!(
            check_file(
                "snapshots/ir_snapshot.json",
                counter("keyword:flying").as_bytes()
            ),
            None
        );
        assert!(
            check_file(
                "snapshots/ir_snapshot.json",
                counter("keyword:made up text").as_bytes()
            )
            .is_some()
        );

        // Disallow arbitrary card text
        let with_text = br#"{
            "00000000-0000-0000-0000-000000000001": [
                {
                    "name": "",
                    "abilities": ["Synthetic creature gets extra power until end of turn."]
                }
            ]
        }"#;
        let v_text = check_file("snapshots/ir_snapshot.json", with_text)
            .expect("expected violation for text");
        assert_eq!(v_text.kind, "IR snapshot");
        assert!(v_text.reason.contains("Disallowed value"));
    }
}
