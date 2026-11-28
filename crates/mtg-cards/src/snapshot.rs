//! Snapshot computation and verification for Oracle text to IR.

use crate::db::CardDatabase;
use crate::names::is_ignored_layout;
use crate::support::SupportStatus;
use rusqlite::Connection;
use std::collections::BTreeMap;

fn strip_effect_text(eff: &mut mtg_ir::Effect) {
    if let mtg_ir::Effect::Modal(modes) = eff {
        for m in &mut modes.modes {
            m.description.clear();
            for sub_eff in &mut m.effects {
                strip_effect_text(sub_eff);
            }
        }
    }
}

/// Strips all card names and text descriptions from a card face IR node.
pub fn strip_card_face_text(face: &mut mtg_ir::CardFace) {
    face.name.clear();
    face.ability_texts.clear();
    for ability in &mut face.abilities {
        match ability {
            mtg_ir::Ability::Spell(effects) => {
                for eff in effects {
                    strip_effect_text(eff);
                }
            }
            mtg_ir::Ability::Activated { effects, .. } => {
                for eff in effects {
                    strip_effect_text(eff);
                }
            }
            mtg_ir::Ability::Triggered(trig) => {
                for eff in &mut trig.effects {
                    strip_effect_text(eff);
                }
            }
            _ => {}
        }
    }
}

/// Computes the IR snapshot for every engine-supported card in the database.
///
/// Cards with ignored layouts or unsupported by the engine are excluded.
/// Card names on each face and mode descriptions are cleared so that no
/// copyrighted card names or Oracle text are stored in the snapshot.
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
