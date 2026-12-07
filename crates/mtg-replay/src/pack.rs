use crate::compact::{CompactDecision, compress_decisions, expand_decisions};
use crate::error::ReplayError;
use flate2::Compression;
use flate2::read::DeflateDecoder;
use flate2::write::DeflateEncoder;
use mtg_core::{Decision, FormatConfig, ReplayFile};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs::File;
use std::io::{BufReader, BufWriter, Cursor, Read, Seek, SeekFrom, Write};
use std::path::Path;
use std::sync::Mutex;

pub const MTGPACK_HEADER_MAGIC: &[u8; 7] = b"MTGPACK";
pub const MTGPACK_VERSION_1: u8 = 1;
pub const MTGPACK_INDEX_MAGIC: &[u8; 8] = b"MTGPKIDX";

/// Summary metadata for a single game in a pack file.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReplayMeta {
    pub game: u64,
    pub seed: u64,
    pub decks: Vec<u32>,
    pub bots: Vec<String>,
    pub placements: Vec<u8>,
    pub starting_player: u8,
    pub turns: u32,
    pub decisions: u32,
    pub mulligans: Vec<u32>,
    pub capped: bool,
    pub engine_error: bool,
}

/// The header of an .mtgpack container.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PackHeader {
    pub engine_version: String,
    pub format_config: FormatConfig,
    pub deck_table: Vec<Vec<String>>,
    pub bot_names: Vec<String>,
    /// The name of every deck of `deck_table`, such as its slug. Packs written before the names
    /// existed have none, and a viewer then numbers the decks.
    #[serde(default)]
    pub deck_names: Vec<String>,
    /// The commanders of every deck of `deck_table`, in the same order (rule 903.6). Empty for
    /// packs without commanders, and then no deck has one.
    #[serde(default)]
    pub commander_table: Vec<Vec<String>>,
    /// The companion of every deck of `deck_table`, in the same order (rule 702.139a). Empty for
    /// packs without companions.
    #[serde(default)]
    pub companion_table: Vec<Option<String>>,
    /// The dungeon cards outside the game for every deck of `deck_table` (rule 309.2a). Empty
    /// for packs without outside-the-game dungeon cards.
    #[serde(default)]
    pub outside_table: Vec<Vec<String>>,
}

impl PackHeader {
    pub fn new(
        engine_version: String,
        format_config: FormatConfig,
        deck_table: Vec<Vec<String>>,
        bot_names: Vec<String>,
    ) -> Self {
        Self {
            engine_version,
            format_config,
            deck_table,
            bot_names,
            deck_names: Vec::new(),
            commander_table: Vec::new(),
            companion_table: Vec::new(),
            outside_table: Vec::new(),
        }
    }

    /// Gives the decks of the deck table their commanders and companions, in the order of the
    /// table.
    pub fn with_commanders(
        mut self,
        commander_table: Vec<Vec<String>>,
        companion_table: Vec<Option<String>>,
    ) -> Self {
        self.commander_table = commander_table;
        self.companion_table = companion_table;
        self
    }

    /// Names the decks of the deck table, in the order of the table.
    pub fn with_deck_names(mut self, deck_names: Vec<String>) -> Self {
        self.deck_names = deck_names;
        self
    }
}

/// Index entry linking a game's metadata to its byte offset in the pack.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PackIndexEntry {
    pub offset: u64,
    pub length: u32,
    pub meta: ReplayMeta,
}

pub trait WriteSeek: Write + Seek + Send {}
impl<T: Write + Seek + Send> WriteSeek for T {}

pub trait ReadSeek: Read + Seek + Send {}
impl<T: Read + Seek + Send> ReadSeek for T {}

/// Writer for creating .mtgpack container files.
pub struct PackWriter {
    writer: Box<dyn WriteSeek>,
    current_offset: u64,
    index_entries: Vec<PackIndexEntry>,
}

impl PackWriter {
    /// Creates a new PackWriter writing to a file at the specified path.
    pub fn create(path: impl AsRef<Path>, header: PackHeader) -> Result<Self, ReplayError> {
        let file = File::create(path)?;
        let writer = BufWriter::new(file);
        Self::from_writer(writer, header)
    }

    /// Creates a new PackWriter writing to any stream implementing Write + Seek + Send.
    pub fn from_writer<W: WriteSeek + 'static>(
        mut writer: W,
        header: PackHeader,
    ) -> Result<Self, ReplayError> {
        writer.write_all(MTGPACK_HEADER_MAGIC)?;
        writer.write_all(&[MTGPACK_VERSION_1])?;

        let header_json = serde_json::to_vec(&header)?;
        let header_len = header_json.len() as u32;
        writer.write_all(&header_len.to_le_bytes())?;
        writer.write_all(&header_json)?;

        let current_offset = 7 + 1 + 4 + header_len as u64;

        Ok(Self {
            writer: Box::new(writer),
            current_offset,
            index_entries: Vec::new(),
        })
    }

    /// Writes a single game record to the pack.
    pub fn write_game(
        &mut self,
        meta: &ReplayMeta,
        decisions: &[Decision],
    ) -> Result<(), ReplayError> {
        let compact = compress_decisions(decisions);
        let compact_json = serde_json::to_vec(&compact)?;

        let mut encoder = DeflateEncoder::new(Vec::new(), Compression::default());
        encoder.write_all(&compact_json)?;
        let deflated_decisions = encoder.finish()?;

        let meta_json = serde_json::to_vec(meta)?;
        let meta_len = meta_json.len() as u32;
        let payload_len = deflated_decisions.len() as u32;
        let record_len = 4 + meta_len + payload_len;

        let record_offset = self.current_offset;

        self.writer.write_all(&record_len.to_le_bytes())?;
        self.writer.write_all(&meta_len.to_le_bytes())?;
        self.writer.write_all(&meta_json)?;
        self.writer.write_all(&deflated_decisions)?;

        let total_record_bytes = 4 + record_len as u64;
        self.current_offset += total_record_bytes;

        self.index_entries.push(PackIndexEntry {
            offset: record_offset,
            length: record_len + 4,
            meta: meta.clone(),
        });

        Ok(())
    }

    /// Finishes writing the pack by appending the index and footer.
    pub fn finish(mut self) -> Result<(), ReplayError> {
        let index_offset = self.current_offset;
        let index_json = serde_json::to_vec(&self.index_entries)?;

        let mut encoder = DeflateEncoder::new(Vec::new(), Compression::default());
        encoder.write_all(&index_json)?;
        let deflated_index = encoder.finish()?;

        let index_len = deflated_index.len() as u64;

        self.writer.write_all(&deflated_index)?;
        self.writer.write_all(&index_offset.to_le_bytes())?;
        self.writer.write_all(&index_len.to_le_bytes())?;
        self.writer.write_all(MTGPACK_INDEX_MAGIC)?;
        self.writer.flush()?;

        Ok(())
    }
}

/// Reader for opening and querying .mtgpack container files.
pub struct PackReader {
    source: Mutex<Box<dyn ReadSeek>>,
    header: PackHeader,
    metas: Vec<ReplayMeta>,
    entries: Vec<PackIndexEntry>,
    game_id_to_idx: HashMap<u64, usize>,
    is_truncated: bool,
    truncation_reason: Option<String>,
}

impl PackReader {
    /// Opens an .mtgpack file from disk.
    pub fn open(path: impl AsRef<Path>) -> Result<Self, ReplayError> {
        let file = File::open(path)?;
        let reader = BufReader::new(file);
        Self::from_reader(reader)
    }

    /// Opens an .mtgpack container from an in-memory byte slice.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, ReplayError> {
        let cursor = Cursor::new(bytes.to_vec());
        Self::from_reader(cursor)
    }

    /// Opens an .mtgpack container from any stream implementing Read + Seek + Send.
    pub fn from_reader<R: ReadSeek + 'static>(mut reader: R) -> Result<Self, ReplayError> {
        let total_len = reader.seek(SeekFrom::End(0))?;
        if total_len < 12 {
            return Err(ReplayError::InvalidHeader {
                expected: "MTGPACK",
                found: Vec::new(),
            });
        }

        reader.seek(SeekFrom::Start(0))?;

        let mut magic_buf = [0u8; 7];
        reader.read_exact(&mut magic_buf)?;
        if &magic_buf != MTGPACK_HEADER_MAGIC {
            return Err(ReplayError::InvalidHeader {
                expected: "MTGPACK",
                found: magic_buf.to_vec(),
            });
        }

        let mut version_buf = [0u8; 1];
        reader.read_exact(&mut version_buf)?;
        if version_buf[0] != MTGPACK_VERSION_1 {
            return Err(ReplayError::UnsupportedVersion(version_buf[0]));
        }

        let mut header_len_buf = [0u8; 4];
        reader.read_exact(&mut header_len_buf)?;
        let header_len = u32::from_le_bytes(header_len_buf) as u64;

        if 12 + header_len > total_len {
            return Err(ReplayError::Truncated(
                "pack header truncated before full read".into(),
            ));
        }

        let mut header_bytes = vec![0u8; header_len as usize];
        reader.read_exact(&mut header_bytes)?;
        let header: PackHeader = serde_json::from_slice(&header_bytes)?;

        let records_start_offset = 12 + header_len;

        // Try reading index from the end
        let mut loaded_from_footer = false;
        let mut entries = Vec::new();
        let mut is_truncated = false;
        let mut truncation_reason = None;

        if total_len >= records_start_offset + 24 {
            reader.seek(SeekFrom::Start(total_len - 24))?;
            let mut footer_buf = [0u8; 24];
            reader.read_exact(&mut footer_buf)?;

            let index_offset = u64::from_le_bytes(footer_buf[0..8].try_into().unwrap());
            let index_len = u64::from_le_bytes(footer_buf[8..16].try_into().unwrap());
            let footer_magic = &footer_buf[16..24];

            if footer_magic == MTGPACK_INDEX_MAGIC
                && index_offset >= records_start_offset
                && index_offset + index_len + 24 == total_len
            {
                reader.seek(SeekFrom::Start(index_offset))?;
                let mut deflated_index = vec![0u8; index_len as usize];
                if reader.read_exact(&mut deflated_index).is_ok() {
                    let mut decoder = DeflateDecoder::new(&deflated_index[..]);
                    let mut index_json = Vec::new();
                    if decoder.read_to_end(&mut index_json).is_ok()
                        && let Ok(parsed_entries) =
                            serde_json::from_slice::<Vec<PackIndexEntry>>(&index_json)
                    {
                        entries = parsed_entries;
                        loaded_from_footer = true;
                    }
                }
            }
        }

        // If index footer is missing or corrupted, scan records to rebuild index
        if !loaded_from_footer {
            is_truncated = true;
            let mut scan_offset = records_start_offset;
            let mut scan_entries = Vec::new();
            let mut scan_reason = Some("index footer missing, rebuilt from records".to_string());

            while scan_offset < total_len {
                if scan_offset + 4 > total_len {
                    scan_reason = Some(format!(
                        "truncated record length at offset {scan_offset} ({} bytes remain)",
                        total_len - scan_offset
                    ));
                    break;
                }

                reader.seek(SeekFrom::Start(scan_offset))?;
                let mut len_buf = [0u8; 4];
                reader.read_exact(&mut len_buf)?;
                let record_len = u32::from_le_bytes(len_buf) as u64;

                if record_len < 4 {
                    scan_reason = Some(format!(
                        "invalid record length {record_len} at offset {scan_offset}"
                    ));
                    break;
                }

                if scan_offset + 4 + record_len > total_len {
                    scan_reason = Some(format!(
                        "record at offset {scan_offset} is truncated: needs {record_len} bytes, only {} bytes remain",
                        total_len - (scan_offset + 4)
                    ));
                    break;
                }

                let mut meta_len_buf = [0u8; 4];
                reader.read_exact(&mut meta_len_buf)?;
                let meta_len = u32::from_le_bytes(meta_len_buf) as u64;

                if meta_len + 4 > record_len {
                    scan_reason = Some(format!(
                        "corrupted metadata length {meta_len} at offset {scan_offset}"
                    ));
                    break;
                }

                let mut meta_bytes = vec![0u8; meta_len as usize];
                reader.read_exact(&mut meta_bytes)?;
                let meta: ReplayMeta = match serde_json::from_slice(&meta_bytes) {
                    Ok(m) => m,
                    Err(e) => {
                        scan_reason =
                            Some(format!("corrupted metadata at offset {scan_offset}: {e}"));
                        break;
                    }
                };

                scan_entries.push(PackIndexEntry {
                    offset: scan_offset,
                    length: (record_len + 4) as u32,
                    meta,
                });

                scan_offset += 4 + record_len;
            }

            entries = scan_entries;
            truncation_reason = scan_reason;
        }

        let mut metas = Vec::with_capacity(entries.len());
        let mut game_id_to_idx = HashMap::with_capacity(entries.len());
        for (idx, entry) in entries.iter().enumerate() {
            metas.push(entry.meta.clone());
            game_id_to_idx.insert(entry.meta.game, idx);
        }

        Ok(Self {
            source: Mutex::new(Box::new(reader)),
            header,
            metas,
            entries,
            game_id_to_idx,
            is_truncated,
            truncation_reason,
        })
    }

    /// Returns the pack run header.
    pub fn header(&self) -> &PackHeader {
        &self.header
    }

    /// Returns the list of ReplayMeta entries without decoding game records.
    pub fn index(&self) -> &[ReplayMeta] {
        &self.metas
    }

    /// Returns the total number of whole game records in the pack.
    pub fn record_count(&self) -> usize {
        self.metas.len()
    }

    /// Returns true if the pack was truncated or cut short by a crash.
    pub fn is_truncated(&self) -> bool {
        self.is_truncated
    }

    /// Returns a description of the truncation reason, if any.
    pub fn truncation_reason(&self) -> Option<&str> {
        self.truncation_reason.as_deref()
    }

    /// Retrieves and decodes a game by its game ID (or 0-based positional index).
    pub fn game(&self, n: u64) -> Result<ReplayFile, ReplayError> {
        if let Some(&idx) = self.game_id_to_idx.get(&n) {
            return self.decode_record_at_entry_index(idx);
        }
        if (n as usize) < self.entries.len() {
            return self.decode_record_at_entry_index(n as usize);
        }
        Err(ReplayError::GameNotFound(n))
    }

    /// Retrieves and decodes a game specifically by its game ID.
    pub fn game_by_id(&self, game_id: u64) -> Result<ReplayFile, ReplayError> {
        let &idx = self
            .game_id_to_idx
            .get(&game_id)
            .ok_or(ReplayError::GameNotFound(game_id))?;
        self.decode_record_at_entry_index(idx)
    }

    /// Retrieves and decodes a game by its 0-based position in the pack.
    pub fn game_by_index(&self, index: usize) -> Result<ReplayFile, ReplayError> {
        if index >= self.entries.len() {
            return Err(ReplayError::GameNotFound(index as u64));
        }
        self.decode_record_at_entry_index(index)
    }

    fn decode_record_at_entry_index(&self, index: usize) -> Result<ReplayFile, ReplayError> {
        let entry = &self.entries[index];
        let meta = &entry.meta;

        let mut source = self.source.lock().unwrap();
        source.seek(SeekFrom::Start(entry.offset))?;

        let mut len_buf = [0u8; 4];
        source.read_exact(&mut len_buf)?;
        let record_len = u32::from_le_bytes(len_buf) as usize;

        let mut meta_len_buf = [0u8; 4];
        source.read_exact(&mut meta_len_buf)?;
        let meta_len = u32::from_le_bytes(meta_len_buf) as usize;

        // Skip metadata bytes
        source.seek(SeekFrom::Start(entry.offset + 8 + meta_len as u64))?;

        let payload_len = record_len
            .checked_sub(4 + meta_len)
            .ok_or_else(|| ReplayError::InvalidData("record length underflow".into()))?;

        let mut payload_bytes = vec![0u8; payload_len];
        source.read_exact(&mut payload_bytes)?;

        let mut decoder = DeflateDecoder::new(&payload_bytes[..]);
        let mut json_bytes = Vec::new();
        decoder
            .read_to_end(&mut json_bytes)
            .map_err(|e| ReplayError::Decompression(format!("record decompression failed: {e}")))?;

        let compact: Vec<CompactDecision> = serde_json::from_slice(&json_bytes)?;
        let decisions = expand_decisions(&compact);

        let mut decks = Vec::with_capacity(meta.decks.len());
        for &deck_idx in &meta.decks {
            let deck = self.header.deck_table.get(deck_idx as usize).ok_or(
                ReplayError::InvalidDeckIndex {
                    deck_index: deck_idx,
                    table_size: self.header.deck_table.len(),
                },
            )?;
            decks.push(deck.clone());
        }
        let commanders = if self.header.commander_table.is_empty() {
            Vec::new()
        } else {
            meta.decks
                .iter()
                .map(|&i| {
                    self.header
                        .commander_table
                        .get(i as usize)
                        .cloned()
                        .unwrap_or_default()
                })
                .collect()
        };
        let companions = if self.header.companion_table.is_empty() {
            Vec::new()
        } else {
            meta.decks
                .iter()
                .map(|&i| {
                    self.header
                        .companion_table
                        .get(i as usize)
                        .cloned()
                        .flatten()
                })
                .collect()
        };

        let outside = if self.header.outside_table.is_empty() {
            Vec::new()
        } else {
            meta.decks
                .iter()
                .map(|&i| {
                    self.header
                        .outside_table
                        .get(i as usize)
                        .cloned()
                        .unwrap_or_default()
                })
                .collect()
        };

        let mut config = self.header.format_config.clone();
        if !meta.decks.is_empty() {
            config.player_count = meta.decks.len();
        }

        Ok(ReplayFile {
            format_version: 1,
            engine_version: self.header.engine_version.clone(),
            config,
            decks,
            commanders,
            companions,
            outside,
            seed: meta.seed,
            decisions,
        })
    }
}
