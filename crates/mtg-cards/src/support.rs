use crate::db::CardDatabase;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(tag = "status", content = "reason", rename_all = "camelCase")]
#[ts(export)]
pub enum SupportStatus {
    Implemented,
    Partial(String),
    Unimplemented(String),
    NotPlanned(String),
}

impl SupportStatus {
    pub fn not_legal_anywhere() -> Self {
        SupportStatus::NotPlanned("Not legal in any supported format.".to_string())
    }

    pub fn reason(&self) -> Option<&str> {
        match self {
            SupportStatus::Implemented => None,
            SupportStatus::Partial(r)
            | SupportStatus::Unimplemented(r)
            | SupportStatus::NotPlanned(r) => Some(r),
        }
    }

    pub fn overridden() -> Self {
        SupportStatus::Partial("Card uses an override".to_string())
    }

    pub fn uses_override(&self) -> bool {
        *self == Self::overridden()
    }
}

pub fn evaluate_support_status(oracle_id: &str, db: Option<&CardDatabase>) -> SupportStatus {
    let Some(db) = db else {
        return SupportStatus::Unimplemented("No card database is available.".to_string());
    };

    match db.get_or_parse_card_def(oracle_id) {
        Ok((_, status)) => status,
        Err(e) => SupportStatus::Unimplemented(format!("The card database failed: {e}")),
    }
}
