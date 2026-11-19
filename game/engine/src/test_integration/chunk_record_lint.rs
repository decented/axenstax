//! Tier 3 S3 C4 — a chunk file is one record (T §11.2, "Chunk records").
//!
//! `chunk_files_use_the_record_codec`: a source lint, built the way `pace_lint` is. It reads every
//! `.rs` file under `src/`, production code only (`#[cfg(test)]` items skipped, `//` comments
//! stripped, the files those items declare left out; so is `test_integration/`), and fails on the
//! wire codec's names (`wire_bytes`, `from_wire_bytes`, `feed_wire_bytes`) in any file but
//! [`WIRE_SITES`]: the chunk push, the pushed-chunk intake, the column hash and `sim_digest`, each with
//! a one-line reason. No disk site is on the list, so a new disk site that wrote a chunk with the
//! wire codec would write it without its free bits and fail here. An entry whose file no longer uses
//! the names fails too, so the list cannot go stale.

use super::pace_lint::{rust_files, src_dir, test_files};
use super::tick_determinism_lint::production_lines;

/// The wire sites: the only production files that may name the wire codec, and why.
const WIRE_SITES: &[(&str, &str)] = &[
    ("chunk.rs", "defines the wire codec: the block array and the placed mask, with no free bits"),
    ("chunk_record.rs", "the record codec is the wire bytes plus the free section"),
    ("chunk_push.rs", "the chunk push packet carries the wire bytes (LZ4); free bits never go on the wire"),
    ("chunk_intake.rs", "a pushed chunk is decoded from the wire bytes on the joiner"),
    ("chunk_verdict.rs", "the column hash (`column_hash`) is over the wire byte stream, which the note carries"),
    ("sim_digest.rs", "the digest hashes the wire bytes plus its own `free_cells` line (T §11.2, decisions: it does not take the record)"),
];

/// A wire site that is test-only code today (`lib.rs` declares `sim_digest` under `#[cfg(test)]`), so the walk
/// never reads it as production: it stays on the list so that it remains a wire site if it ever ships, and is
/// the one entry allowed to match nothing.
const TEST_ONLY_TODAY: &[&str] = &["sim_digest.rs"];

const NAMES: [&str; 3] = ["wire_bytes", "from_wire_bytes", "feed_wire_bytes"];

/// Does this line of code name a wire codec function as a whole identifier?
fn names_the_wire_codec(code: &str) -> bool {
    let ident = |c: char| c.is_ascii_alphanumeric() || c == '_';
    NAMES.iter().any(|name| {
        code.match_indices(name).any(|(at, _)| {
            let before = code[..at].chars().next_back();
            let after = code[at + name.len()..].chars().next();
            !before.is_some_and(ident) && !after.is_some_and(ident)
        })
    })
}

#[test]
fn the_record_lint_reads_a_line_as_the_spec_says() {
    for hit in [
        "let bytes = chunk.wire_bytes();",
        "Chunk::from_wire_bytes(&data)",
        "c.feed_wire_bytes(|b| sink(b));",
        "map(Chunk::wire_bytes)",
    ] {
        assert!(names_the_wire_codec(hit), "{hit}");
    }
    for miss in [
        "fn mint_source_wire_bytes_are_pinned() {",
        "let packet_bytes = 3;",
        "chunk_record::encode(chunk, free)",
        "x.unwire_bytes()",
        "x.wire_bytes_total()",
    ] {
        assert!(!names_the_wire_codec(miss), "{miss}");
    }
}

#[test]
fn chunk_files_use_the_record_codec() {
    let src = src_dir();
    let mut files = Vec::new();
    rust_files(&src, &mut files);
    assert!(files.len() > 200, "the walk found the source tree ({} files)", files.len());
    let tests = test_files(&files);
    let mut hits = vec![0usize; WIRE_SITES.len()];
    let mut bad = Vec::new();
    for file in &files {
        let rel = file.strip_prefix(&src).unwrap().to_string_lossy().replace('\\', "/");
        let text = std::fs::read_to_string(file).expect("read");
        if rel.starts_with("test_integration/") || tests.contains(file) || text.trim_start().starts_with("#![cfg(test)]") {
            continue;
        }
        for (n, code) in production_lines(&text) {
            if !names_the_wire_codec(&code) {
                continue;
            }
            match WIRE_SITES.iter().position(|(f, _)| *f == rel) {
                Some(i) => hits[i] += 1,
                None => bad.push(format!("{rel}:{n}: names the wire codec and is not a wire site: {}", code.trim())),
            }
        }
    }
    assert!(
        bad.is_empty(),
        "a chunk file is written and read through chunk_record (T §11.2); the wire codec belongs to the wire sites:\n{}",
        bad.join("\n")
    );
    for (i, (file, why)) in WIRE_SITES.iter().enumerate() {
        assert!(hits[i] > 0 || TEST_ONLY_TODAY.contains(file), "allow-list entry is stale ({file}: {why}): the file names no wire codec function");
    }
}
