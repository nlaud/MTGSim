use thiserror::Error;

/// Errors that can occur during replay encoding, decoding, or pack operations.
#[derive(Debug, Error)]
pub enum ReplayError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("JSON serialization error: {0}")]
    Json(#[from] serde_json::Error),

    #[error("invalid header: expected {expected}, found {found:?}")]
    InvalidHeader {
        expected: &'static str,
        found: Vec<u8>,
    },

    #[error("unsupported replay version: {0}")]
    UnsupportedVersion(u8),

    #[error("game {0} not found in pack")]
    GameNotFound(u64),

    #[error("invalid deck index {deck_index} (deck table has {table_size} decks)")]
    InvalidDeckIndex { deck_index: u32, table_size: usize },

    #[error("truncated pack file: {0}")]
    Truncated(String),

    #[error("decompression error: {0}")]
    Decompression(String),

    #[error("invalid replay data: {0}")]
    InvalidData(String),
}
