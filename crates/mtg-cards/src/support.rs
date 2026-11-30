//! Card implementation support status definitions and checks.

use crate::db::CardDatabase;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(tag = "status", content = "reason", rename_all = "lowercase")]
#[ts(export)]
pub enum SupportStatus {
    Implemented,
    Partial(String),
    Unimplemented(String),
}

impl SupportStatus {
    /// Returns true if this status indicates the card uses an IR override.
    pub fn uses_override(&self) -> bool {
        match self {
            SupportStatus::Partial(reason) => reason.to_lowercase().contains("override"),
            _ => false,
        }
    }
}

/// Evaluates implementation support for a card.
pub fn evaluate_support_status(oracle_id: &str, db: Option<&CardDatabase>) -> SupportStatus {
    let Some(db) = db else {
        return SupportStatus::Unimplemented(
            "Not built yet: no card database available".to_string(),
        );
    };

    match db.get_or_parse_card_def(oracle_id) {
        Ok((_, status)) => status,
        Err(e) => SupportStatus::Unimplemented(format!("Not built yet: database error: {e}")),
    }
}
