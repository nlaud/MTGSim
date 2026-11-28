//! Replay serialization and storage for MTGSim.
//!
//! This crate implements two replay formats:
//!
//! - `.mtgr`: a compressed single-game replay file.
//!   The format begins with a 4-byte header `MTGR`, followed by a 1-byte format
//!   version (`1`), and a DEFLATE stream containing a compact JSON representation
//!   of [`mtg_core::ReplayFile`].
//!   In this compact representation, consecutive [`mtg_core::Decision::PassPriority`] decisions
//!   are run-length encoded as a count.
//!
//! - `.mtgpack`: a container for multiple games from a simulation run.
//!   The format begins with a 7-byte header `MTGPACK`, a 1-byte version (`1`),
//!   and a run header containing the engine version, format configuration,
//!   deck table (each unique deck stored once), and bot names.
//!   Each game record is written as a length-prefixed block containing metadata
//!   and deflated decisions.
//!   An index of [`ReplayMeta`] entries with record offsets is appended at the end
//!   of the file on completion, enabling readers to list games without decoding records.
//!   If a run is cut short by a crash before completion, the reader rebuilds
//!   the index by scanning whole records up to the truncation point.

#![allow(clippy::collapsible_if, clippy::large_enum_variant)]

pub mod compact;
pub mod error;
pub mod pack;
pub mod single;

pub use compact::{CompactDecision, CompactReplayFile, compress_decisions, expand_decisions};
pub use error::ReplayError;
pub use pack::{PackHeader, PackIndexEntry, PackReader, PackWriter, ReplayMeta};
pub use single::{MTGR_HEADER_MAGIC, MTGR_VERSION_1, decode_replay, encode_replay};
