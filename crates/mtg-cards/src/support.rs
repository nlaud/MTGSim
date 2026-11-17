//! Card implementation support status definitions and checks.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(tag = "status", content = "reason", rename_all = "lowercase")]
#[ts(export)]
pub enum SupportStatus {
    Implemented,
    Partial(String),
    Unimplemented(String),
}

/// Evaluates implementation support for a card.
/// In Phase 1, every card returns Unimplemented with the placeholder reason.
pub fn evaluate_support_status(_oracle_id: &str) -> SupportStatus {
    SupportStatus::Unimplemented("The rules engine does not exist yet.".to_string())
}
