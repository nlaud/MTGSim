//! Card implementation support status definitions and checks.

use crate::db::CardDatabase;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(tag = "status", content = "reason", rename_all = "camelCase")]
#[ts(export)]
pub enum SupportStatus {
    Implemented,
    Partial(String),
    Unimplemented(String),
    /// The card stays out on purpose, for example because no supported format allows it.
    NotPlanned(String),
}

impl SupportStatus {
    /// The status of a card that no supported format allows.
    pub fn not_legal_anywhere() -> Self {
        SupportStatus::NotPlanned("Not legal in any supported format.".to_string())
    }

    /// Returns the reason of a status that is not `Implemented`.
    pub fn reason(&self) -> Option<&str> {
        match self {
            SupportStatus::Implemented => None,
            SupportStatus::Partial(r)
            | SupportStatus::Unimplemented(r)
            | SupportStatus::NotPlanned(r) => Some(r),
        }
    }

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
        return SupportStatus::Unimplemented("No card database is available.".to_string());
    };

    match db.get_or_parse_card_def(oracle_id) {
        Ok((_, status)) => status,
        Err(e) => SupportStatus::Unimplemented(format!("The card database failed: {e}")),
    }
}
