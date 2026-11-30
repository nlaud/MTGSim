//! Fingerprints the parser, the IR and the support status code, so that a change to any of them
//! rebuilds cached parses and their support reasons.

use std::fs;
use std::path::{Path, PathBuf};

fn main() {
    let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").expect("manifest dir"));
    let crates = manifest.parent().expect("crates directory");
    let mut files = Vec::new();
    for dir in ["mtg-text/src", "mtg-ir/src", "mtg-core/src"] {
        let dir = crates.join(dir);
        println!("cargo:rerun-if-changed={}", dir.display());
        collect_rust_files(&dir, &mut files);
    }
    // The cache also stores the support status and its reason, which these files write.
    for file in ["mtg-cards/src/db.rs", "mtg-cards/src/support.rs"] {
        let file = crates.join(file);
        println!("cargo:rerun-if-changed={}", file.display());
        files.push(file);
    }
    files.sort();

    // FNV-1a over each file's path relative to the crates directory and its contents.
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for file in &files {
        let relative = file.strip_prefix(crates).unwrap_or(file);
        let bytes = fs::read(file).expect("read parser source");
        for byte in relative
            .to_string_lossy()
            .replace('\\', "/")
            .bytes()
            .chain(bytes)
        {
            hash ^= u64::from(byte);
            hash = hash.wrapping_mul(0x0100_0000_01b3);
        }
    }
    // SQLite stores integers as signed 64-bit values.
    let fingerprint = (hash >> 1) as i64;
    println!("cargo:rustc-env=MTG_PARSER_FINGERPRINT={fingerprint}");
}

fn collect_rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            println!("cargo:rerun-if-changed={}", path.display());
            collect_rust_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            println!("cargo:rerun-if-changed={}", path.display());
            out.push(path);
        }
    }
}
