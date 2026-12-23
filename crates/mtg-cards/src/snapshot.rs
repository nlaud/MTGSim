use crate::db::CardDatabase;
use crate::names::is_ignored_layout;
use crate::support::SupportStatus;
use rusqlite::Connection;
use std::collections::BTreeMap;

const NAME_KEYS: [&str; 8] = [
    "name",
    "named",
    "description",
    "partner",
    "into",
    "text",
    "option_a",
    "option_b",
];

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

pub fn strip_card_face_text(face: &mut mtg_ir::CardFace) {
    face.ability_texts.clear();
    let mut value = serde_json::to_value(&*face).expect("a card face serializes");
    strip_names(&mut value);
    *face = serde_json::from_value(value).expect("a card face survives the round trip");
}

pub fn implemented_card_defs(
    conn: &Connection,
    db: &CardDatabase,
) -> Result<Vec<(String, mtg_core::CardDef)>, rusqlite::Error> {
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

    let mut defs = Vec::new();
    for oid in candidate_cards {
        if let Ok((card_def, status)) = db.get_or_parse_card_def(&oid)
            && matches!(status, SupportStatus::Implemented)
        {
            defs.push((oid, card_def));
        }
    }
    Ok(defs)
}

pub fn compute_ir_snapshot(
    conn: &Connection,
    db: &CardDatabase,
) -> Result<BTreeMap<String, Vec<mtg_ir::CardFace>>, rusqlite::Error> {
    let mut snapshot = BTreeMap::new();
    for (oid, card_def) in implemented_card_defs(conn, db)? {
        let mut faces = card_def.faces;
        for f in &mut faces {
            strip_card_face_text(f);
        }
        snapshot.insert(oid, faces);
    }
    Ok(snapshot)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_name_in_a_filter_is_cleared() {
        let mut filter = serde_json::json!({ "filter": { "named": "Testwarden" } });
        strip_names(&mut filter);
        assert_eq!(filter, serde_json::json!({ "filter": { "named": "" } }));
    }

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
