#![allow(clippy::collapsible_if, clippy::large_enum_variant)]

pub mod compact;
pub mod error;
pub mod pack;
pub mod single;

pub use compact::{CompactDecision, CompactReplayFile, compress_decisions, expand_decisions};
pub use error::ReplayError;
pub use pack::{PackHeader, PackIndexEntry, PackReader, PackWriter, ReplayMeta};
pub use single::{MTGR_HEADER_MAGIC, MTGR_VERSION_1, decode_replay, encode_replay};
