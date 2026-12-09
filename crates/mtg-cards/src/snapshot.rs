//! Snapshot computation and verification for Oracle text to IR.

use crate::db::CardDatabase;
use crate::names::is_ignored_layout;
use crate::support::SupportStatus;
use rusqlite::Connection;
use std::collections::BTreeMap;

/// The fields that hold a card name or a text. A meld card names its partner and the result,
/// and a dungeon room holds the words of its ability.
const NAME_KEYS: [&str; 5] = ["name", "description", "partner", "into", "text"];

/// Empties every name and description in the tree, at any depth.
fn strip_names(value: &mut serde_json::Value) {
    match value {
        serde_json::Value::Object(map) => {
            for (key, child) in map {
                match child {
                    serde_json::Value::String(text) if NAME_KEYS.contains(&key.as_str()) => {
                        text.clear();
                    }
                    _ => strip_names(child),
                }
            }
        }
        serde_json::Value::Array(items) => items.iter_mut().for_each(strip_names),
        _ => {}
    }
}

/// Strips all card names and text descriptions from a card face IR node.
///
/// It works on the serialized form, so a new field with a name is covered without a change here.
pub fn strip_card_face_text(face: &mut mtg_ir::CardFace) {
    face.ability_texts.clear();
    let mut value = serde_json::to_value(&*face).expect("a card face serializes");
    strip_names(&mut value);
    *face = serde_json::from_value(value).expect("a card face survives the round trip");
}

/// Computes the IR snapshot for every engine-supported card in the database.
///
/// Cards with ignored layouts or unsupported by the engine are excluded.
/// Every name and description is cleared so that no copyrighted card names or Oracle text
/// are stored in the snapshot.
pub fn compute_ir_snapshot(
    conn: &Connection,
    db: &CardDatabase,
) -> Result<BTreeMap<String, Vec<mtg_ir::CardFace>>, rusqlite::Error> {
    // Register type lines from distinct cards so subtype lookup succeeds
    let mut type_stmt = conn.prepare("SELECT DISTINCT type_line FROM cards")?;
    for tl in type_stmt
        .query_map([], |r| r.get::<_, String>(0))?
        .flatten()
    {
        mtg_text::registry::register_type_line(&tl);
    }

    let mut stmt = conn.prepare(
        "SELECT oracle_id, layout FROM cards WHERE type_line NOT IN ('Card // Card', 'Card', 'Stickers') ORDER BY oracle_id ASC",
    )?;
    let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;

    let mut candidate_cards = Vec::new();
    for r in rows {
        let (oid, layout) = r?;
        if !is_ignored_layout(&layout) {
            candidate_cards.push(oid);
        }
    }

    let mut snapshot = BTreeMap::new();
    for oid in candidate_cards {
        if let Ok((card_def, status)) = db.get_or_parse_card_def(&oid)
            && matches!(status, SupportStatus::Implemented)
        {
            let mut faces = card_def.faces;
            for f in &mut faces {
                strip_card_face_text(f);
            }
            snapshot.insert(oid, faces);
        }
    }

    Ok(snapshot)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_cleared_at_any_depth() {
        let mut faces = mtg_text::parse_card_faces(
            "Test Name Giver",
            Some("{1}"),
            "Sorcery",
            Some("Create Testwarden, a legendary 2/2 green Wolf creature token."),
            None,
            None,
            None,
            None,
        )
        .expect("parse the invented card");
        let face = &mut faces[0];
        let before = serde_json::to_string(face).expect("serialize");
        assert!(before.to_lowercase().contains("testwarden"), "{before}");

        strip_card_face_text(face);

        let after = serde_json::to_string(face).expect("serialize");
        assert!(!after.to_lowercase().contains("testwarden"), "{after}");
        assert!(!after.contains("Test Name Giver"), "{after}");
    }
}
