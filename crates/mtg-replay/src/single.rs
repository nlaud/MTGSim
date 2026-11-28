use crate::compact::CompactReplayFile;
use crate::error::ReplayError;
use flate2::Compression;
use flate2::read::DeflateDecoder;
use flate2::write::DeflateEncoder;
use mtg_core::ReplayFile;
use std::io::{Read, Write};

pub const MTGR_HEADER_MAGIC: &[u8; 4] = b"MTGR";
pub const MTGR_VERSION_1: u8 = 1;

/// Encodes a ReplayFile into the compressed .mtgr binary format.
pub fn encode_replay(file: &ReplayFile) -> Vec<u8> {
    let compact = CompactReplayFile::from_replay_file(file);
    let json_bytes = serde_json::to_vec(&compact).expect("serialization to JSON");
    let mut encoder = DeflateEncoder::new(Vec::new(), Compression::default());
    encoder.write_all(&json_bytes).expect("deflate encoding");
    let deflated = encoder.finish().expect("deflate finish");

    let mut output = Vec::with_capacity(5 + deflated.len());
    output.extend_from_slice(MTGR_HEADER_MAGIC);
    output.push(MTGR_VERSION_1);
    output.extend_from_slice(&deflated);
    output
}

/// Decodes a ReplayFile from the compressed .mtgr binary format.
pub fn decode_replay(bytes: &[u8]) -> Result<ReplayFile, ReplayError> {
    if bytes.len() < 5 {
        return Err(ReplayError::InvalidHeader {
            expected: "MTGR",
            found: bytes.to_vec(),
        });
    }
    if &bytes[0..4] != MTGR_HEADER_MAGIC {
        return Err(ReplayError::InvalidHeader {
            expected: "MTGR",
            found: bytes[0..4.min(bytes.len())].to_vec(),
        });
    }
    let version = bytes[4];
    if version != MTGR_VERSION_1 {
        return Err(ReplayError::UnsupportedVersion(version));
    }
    let mut decoder = DeflateDecoder::new(&bytes[5..]);
    let mut json_bytes = Vec::new();
    decoder
        .read_to_end(&mut json_bytes)
        .map_err(|e| ReplayError::Decompression(format!("failed to decompress replay: {e}")))?;
    let compact: CompactReplayFile = serde_json::from_slice(&json_bytes)?;
    Ok(compact.to_replay_file())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_decode_invalid_header() {
        let err = decode_replay(b"BAD!").unwrap_err();
        assert!(matches!(err, ReplayError::InvalidHeader { .. }));
    }

    #[test]
    fn test_decode_unsupported_version() {
        let bytes = b"MTGR\x02deflated".to_vec();
        let err = decode_replay(&bytes).unwrap_err();
        assert!(matches!(err, ReplayError::UnsupportedVersion(2)));
    }
}
