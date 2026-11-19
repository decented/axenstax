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
//!
//! [D] (S3, review of C4, 2026-11-19): each wire site also pins the exact number of references it
//! makes, so a new helper in an allowed file (a `chunk.rs` function that returns the wire bytes, for a
//! saver to call) fails the count and is added to the list on purpose. And a production call
//! `chunk_record::encode(<anything>, None)` fails: a disk site gives the encoder the chunk's free mask
//! (`World::chunk_record_bytes` obtains it), never none. The reader test
//! `the_record_lint_reads_a_line_as_the_spec_says` holds a fixture for each dodge.

use super::pace_lint::{rust_files, src_dir, test_files};
use super::tick_determinism_lint::production_lines;

/// The wire sites: the only production files that may name the wire codec, how many references each
/// makes (whole identifiers, in production code), and why.
const WIRE_SITES: &[(&str, usize, &str)] = &[
    ("chunk.rs", 3, "defines the wire codec: the block array and the placed mask, with no free bits"),
    ("chunk_record.rs", 3, "the record codec is the wire bytes plus the free section"),
    ("chunk_push.rs", 2, "the chunk push packet carries the wire bytes (LZ4); free bits never go on the wire"),
    ("chunk_intake.rs", 1, "a pushed chunk is decoded from the wire bytes on the joiner"),
    ("chunk_verdict.rs", 1, "the column hash (`column_hash`) is over the wire byte stream, which the note carries"),
    ("sim_digest.rs", 2, "the digest hashes the wire bytes plus its own `free_cells` line (T §11.2, decisions: it does not take the record)"),
];

/// A wire site that is test-only code today (`lib.rs` declares `sim_digest` under `#[cfg(test)]`), so the walk
/// never reads it as production: it stays on the list so that it remains a wire site if it ever ships, and is
/// the one entry allowed to match nothing.
const TEST_ONLY_TODAY: &[&str] = &["sim_digest.rs"];

const NAMES: [&str; 3] = ["wire_bytes", "from_wire_bytes", "feed_wire_bytes"];

fn is_ident(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

/// How many times does this code name a wire codec function as a whole identifier?
fn wire_name_refs(code: &str) -> usize {
    NAMES
        .iter()
        .map(|name| {
            code.match_indices(name)
                .filter(|&(at, _)| {
                    let before = code[..at].chars().next_back();
                    let after = code[at + name.len()..].chars().next();
                    !before.is_some_and(is_ident) && !after.is_some_and(is_ident)
                })
                .count()
        })
        .sum()
}

/// Does this line of code name a wire codec function as a whole identifier?
fn names_the_wire_codec(code: &str) -> bool {
    wire_name_refs(code) > 0
}

/// The top-level arguments of the call whose `(` opens `rest` (empty trailing argument dropped).
fn call_args(rest: &str) -> Vec<String> {
    let mut args = vec![String::new()];
    let mut depth = 0i32;
    for c in rest.chars() {
        match c {
            '(' | '[' | '{' => {
                depth += 1;
                if depth == 1 {
                    continue;
                }
            }
            ')' | ']' | '}' => {
                depth -= 1;
                if depth == 0 {
                    break;
                }
            }
            ',' if depth == 1 => {
                args.push(String::new());
                continue;
            }
            _ => {}
        }
        args.last_mut().expect("one argument").push(c);
    }
    if args.last().is_some_and(|a| a.trim().is_empty()) {
        args.pop();
    }
    args.into_iter().map(|a| a.trim().to_string()).collect()
}

/// Every place `text` (production code) encodes a chunk record with no free mask, or in a way this
/// lint cannot read: `chunk_record::encode(.., None)`, `chunk_record::encode` used as a value or
/// imported bare (so it could be called as `encode(.., None)` elsewhere).
fn maskless_encodes(text: &str) -> Vec<String> {
    const PATH: &str = "chunk_record::encode";
    let mut found = Vec::new();
    for (at, _) in text.match_indices(PATH) {
        let after = &text[at + PATH.len()..];
        if after.chars().next().is_some_and(is_ident) {
            continue;
        }
        let rest = after.trim_start();
        if !rest.starts_with('(') {
            found.push(format!("`{PATH}` is used as a value or imported bare; call it as `{PATH}(chunk, mask)`"));
            continue;
        }
        let args = call_args(rest);
        if args.len() == 2 && (args[1] == "None" || args[1].starts_with("None::<")) {
            found.push(format!("`{PATH}({}, None)` writes a chunk record with no free mask", args[0]));
        }
    }
    for (at, _) in text.match_indices("chunk_record::{") {
        let group = text[at..].split('}').next().unwrap_or("");
        if group.split(|c: char| !is_ident(c)).any(|w| w == "encode") {
            found.push("`encode` is imported bare from `chunk_record`; call it as `chunk_record::encode(chunk, mask)`".to_string());
        }
    }
    found
}

/// The lint over `files` (path under `src/`, text), each already known to be production code, against
/// `sites`: every problem as a message.
fn lint_sources(files: &[(String, String)], sites: &[(&str, usize, &str)]) -> Vec<String> {
    let mut problems = Vec::new();
    let mut seen = vec![false; sites.len()];
    for (rel, text) in files {
        let code = production_lines(text);
        let refs: usize = code.iter().map(|(_, c)| wire_name_refs(c)).sum();
        match sites.iter().position(|(f, _, _)| f == rel) {
            Some(i) => {
                seen[i] = true;
                if refs != sites[i].1 {
                    problems.push(format!(
                        "{rel}: names the wire codec {refs} times and the list pins {} ({}); a new reference here is a new way to write a chunk without its free bits: change the pin only if it cannot reach a chunk file",
                        sites[i].1, sites[i].2
                    ));
                }
            }
            None => {
                for (n, c) in &code {
                    if names_the_wire_codec(c) {
                        problems.push(format!("{rel}:{n}: names the wire codec and is not a wire site: {}", c.trim()));
                    }
                }
            }
        }
        let joined: String = code.iter().map(|(_, c)| format!("{c}\n")).collect();
        for m in maskless_encodes(&joined) {
            problems.push(format!("{rel}: {m}"));
        }
    }
    for (i, (file, count, why)) in sites.iter().enumerate() {
        if !seen[i] && !TEST_ONLY_TODAY.contains(file) {
            problems.push(format!("allow-list entry is stale ({file}: {why}): the file is not read"));
        } else if seen[i] && *count == 0 {
            problems.push(format!("allow-list entry is stale ({file}: {why}): it pins no reference"));
        }
    }
    problems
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

/// [D] (S3, review of C4, 2026-11-19): a fixture for each dodge the review found. The list is a
/// small one of its own, so the fixtures do not depend on the real tree.
#[test]
fn the_record_lint_fails_each_dodge_and_passes_the_clean_tree() {
    const SITES: &[(&str, usize, &str)] = &[("chunk.rs", 1, "defines the codec")];
    let file = |rel: &str, text: &str| (rel.to_string(), text.to_string());
    let clean = [
        file("chunk.rs", "pub fn wire_bytes(&self) -> Vec<u8> { v }\n"),
        file("save.rs", "let bytes = world.chunk_record_bytes(key, chunk);\n"),
        file("world.rs", "crate::chunk_record::encode(chunk, self.persistable_free_mask(key))\n"),
    ];
    assert_eq!(lint_sources(&clean, SITES), Vec::<String>::new(), "the clean fixture passes");

    // Dodge 1: a new helper in an allowed file hands a saver the bytes with no mask. The file stays
    // on the list, so only the pinned count can catch it.
    let helper = [
        file("chunk.rs", "pub fn wire_bytes(&self) -> Vec<u8> { v }\npub fn plain_bytes(&self) -> Vec<u8> { self.wire_bytes() }\n"),
        file("save.rs", "let bytes = chunk.plain_bytes();\n"),
    ];
    let problems = lint_sources(&helper, SITES);
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert!(problems[0].starts_with("chunk.rs: names the wire codec 2 times and the list pins 1"), "{problems:?}");
    // A reference in test code of an allowed file is not counted.
    let tested = [file("chunk.rs", "pub fn wire_bytes(&self) -> Vec<u8> { v }\n#[cfg(test)]\nmod tests {\n fn t() { c.wire_bytes(); }\n}\n")];
    assert_eq!(lint_sources(&tested, SITES), Vec::<String>::new());

    // Dodge 2: a production call that encodes a record with no mask, on one line or over several,
    // with a type annotation, with the encoder imported bare, or taken as a value.
    for (what, text) in [
        ("one line", "let b = crate::chunk_record::encode(chunk, None);\n"),
        ("over lines", "let b = chunk_record::encode(\n    c,\n    None,\n);\n"),
        ("nested first argument", "let b = chunk_record::encode(&make(a, b), None);\n"),
        ("typed none", "let b = chunk_record::encode(chunk, None::<&FreeMask>);\n"),
        ("bare import", "use crate::chunk_record::{encode, FreeMask};\n"),
        ("single import", "use crate::chunk_record::encode;\n"),
        ("as a value", "chunks.iter().map(chunk_record::encode);\n"),
    ] {
        let dodge = [file("save.rs", text)];
        let problems = lint_sources(&dodge, &[]);
        assert_eq!(problems.len(), 1, "{what}: {problems:?}");
        assert!(problems[0].starts_with("save.rs: "), "{what}: {problems:?}");
    }
    // Calls that carry a mask pass, in any shape; so does a maskless encode in test code.
    for text in [
        "let b = chunk_record::encode(chunk, free);\n",
        "let b = chunk_record::encode(chunk, Some(&mask));\n",
        "let b = chunk_record::encode(chunk, self.free.get(&key));\n",
        "let b = chunk_record::encode(c, w.persistable_free_mask(key)); // not None\n",
        "#[cfg(test)]\nmod tests {\n fn t() { chunk_record::encode(c, None); }\n}\n",
    ] {
        let fine = [file("save.rs", text)];
        assert_eq!(lint_sources(&fine, &[]), Vec::<String>::new(), "{text}");
    }

    // A stale entry fails; a test-only entry may match nothing.
    let stale = lint_sources(&[], SITES);
    assert_eq!(stale.len(), 1, "{stale:?}");
    assert!(lint_sources(&[], &[("sim_digest.rs", 2, "test-only")]).is_empty());
    // A wire reference outside the list still fails, with its line.
    let outside = lint_sources(&[file("save.rs", "let a = 1;\nlet b = chunk.wire_bytes();\n")], &[]);
    assert_eq!(outside.len(), 1);
    assert!(outside[0].starts_with("save.rs:2: names the wire codec and is not a wire site"), "{outside:?}");
}

#[test]
fn chunk_files_use_the_record_codec() {
    let src = src_dir();
    let mut files = Vec::new();
    rust_files(&src, &mut files);
    assert!(files.len() > 200, "the walk found the source tree ({} files)", files.len());
    let tests = test_files(&files);
    let mut production = Vec::new();
    for file in &files {
        let rel = file.strip_prefix(&src).unwrap().to_string_lossy().replace('\\', "/");
        let text = std::fs::read_to_string(file).expect("read");
        if rel.starts_with("test_integration/") || tests.contains(file) || text.trim_start().starts_with("#![cfg(test)]") {
            continue;
        }
        production.push((rel, text));
    }
    let problems = lint_sources(&production, WIRE_SITES);
    assert!(
        problems.is_empty(),
        "a chunk file is written and read through chunk_record (T §11.2); the wire codec belongs to the wire sites:\n{}",
        problems.join("\n")
    );
}
