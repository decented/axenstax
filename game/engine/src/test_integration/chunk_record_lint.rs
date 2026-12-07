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
//!
//! [D] (S3, review of C3r, 2026-11-19): a site is pinned to its APPROVED FUNCTION, not only to a count
//! for its file: each wire reference must sit inside the function the list names for it, and so must each
//! production call of `chunk_record::encode` ([`ENCODE_SITES`]: `World::chunk_record_bytes`, which obtains the
//! mask, and the handover pack's `pack_parts`, which hands it each chunk's mask). A call moved into a wrapper in an allowed file therefore fails, whatever the file's
//! count; and an import that renames the module (`use crate::chunk_record as record`, `use
//! super::chunk_record as ..`, `chunk_record::{self as ..}`, a glob) or the encoder (`chunk_record::{encode as
//! ..}`) fails outright, because the call that follows would no longer carry the path the lint reads.

use super::pace_lint::{rust_files, src_dir, test_files};
use super::tick_determinism_lint::production_lines;

/// The wire sites: the only production files that may name the wire codec, the function each reference sits
/// in, how many references that function makes (whole identifiers, in production code), and why.
const WIRE_SITES: &[(&str, &str, usize, &str)] = &[
    ("chunk.rs", "wire_bytes", 1, "defines the wire codec: the block array and the placed mask, with no free bits"),
    ("chunk.rs", "feed_wire_bytes", 1, "the same bytes fed to a hasher with no allocation"),
    ("chunk.rs", "from_wire_bytes", 1, "the decoder of the same bytes"),
    ("chunk_record.rs", "encode", 1, "the record codec is the wire bytes plus the free section"),
    ("chunk_record.rs", "decode", 2, "the record codec reads the wire bytes, then the free section"),
    ("chunk_push.rs", "empty_chunk_bytes", 1, "the chunk push packet carries the wire bytes (LZ4); free bits never go on the wire"),
    ("chunk_push.rs", "build_chunk_packets", 1, "the same packet for a held chunk"),
    ("chunk_intake.rs", "apply", 1, "a pushed chunk is decoded from the wire bytes on the joiner"),
    ("chunk_verdict.rs", "column_hash", 1, "the column hash is over the wire byte stream, which the note carries"),
    ("sim_digest.rs", "digest_chunks", 2, "the digest hashes the wire bytes plus its own `free_cells` line (T §11.2, decisions: it does not take the record)"),
];

/// The functions that may call `chunk_record::encode` in production code, as (file, function): the one
/// call every chunk writer goes through, which obtains the chunk's free mask.
const ENCODE_SITES: &[(&str, &str)] = &[
    ("world.rs", "chunk_record_bytes"),
    ("handover/checkpoint/pack.rs", "pack_parts"),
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
/// imported bare (so it could be called as `encode(.., None)` elsewhere), and any import that renames
/// the module or the encoder, or globs it (a call through the new name carries no path to read).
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
        let words: Vec<&str> = group.split(|c: char| !is_ident(c)).collect();
        if words.contains(&"encode") {
            found.push("`encode` is imported bare from `chunk_record`; call it as `chunk_record::encode(chunk, mask)`".to_string());
        }
        if words.contains(&"as") || group.contains('*') {
            found.push("`chunk_record` is imported under a new name or as a glob; name it by its path, `chunk_record::..`".to_string());
        }
    }
    for (at, _) in text.match_indices("chunk_record") {
        let before_ok = !text[..at].chars().next_back().is_some_and(is_ident);
        let rest = &text[at + "chunk_record".len()..];
        if !before_ok || rest.chars().next().is_some_and(is_ident) {
            continue;
        }
        let rest = rest.trim_start();
        let renamed = rest.strip_prefix("as").is_some_and(|r| r.starts_with(|c: char| c.is_whitespace()));
        if renamed || rest.starts_with("::*") {
            found.push("`chunk_record` is imported under a new name or as a glob; name it by its path, `chunk_record::..`".to_string());
        }
    }
    found.dedup();
    found
}

/// The name of the function the code line at `idx` sits in: the nearest `fn <name>` on that line or above it
/// (a function nested inside another is read as the nearer one). `None` outside any function.
pub(super) fn enclosing_fn(code: &[(usize, String)], idx: usize) -> Option<String> {
    for (_, line) in code[..=idx].iter().rev() {
        let mut last = None;
        for (at, _) in line.match_indices("fn ") {
            if !line[..at].chars().next_back().is_some_and(is_ident) {
                let name: String = line[at + 3..].trim_start().chars().take_while(|c| is_ident(*c)).collect();
                if !name.is_empty() {
                    last = Some(name);
                }
            }
        }
        if last.is_some() {
            return last;
        }
    }
    None
}

/// Does this line call (or name) `chunk_record::encode`?
fn names_the_encoder(code: &str) -> bool {
    const PATH: &str = "chunk_record::encode";
    code.match_indices(PATH).any(|(at, _)| !code[at + PATH.len()..].chars().next().is_some_and(is_ident))
}

/// The lint over `files` (path under `src/`, text), each already known to be production code, against
/// the wire `sites` and the `encoders` allowed to call the record encoder: every problem as a message.
fn lint_sources(files: &[(String, String)], sites: &[(&str, &str, usize, &str)], encoders: &[(&str, &str)]) -> Vec<String> {
    let mut problems = Vec::new();
    let mut seen = vec![false; sites.len()];
    let mut encoder_seen = vec![false; encoders.len()];
    for (rel, text) in files {
        let code = production_lines(text);
        // The wire references, by the function they sit in.
        let mut by_fn: Vec<(Option<String>, usize, usize)> = Vec::new();
        for (idx, (n, c)) in code.iter().enumerate() {
            let refs = wire_name_refs(c);
            if refs == 0 {
                continue;
            }
            let f = enclosing_fn(&code, idx);
            match by_fn.iter_mut().find(|(g, _, _)| *g == f) {
                Some(entry) => entry.1 += refs,
                None => by_fn.push((f, refs, *n)),
            }
        }
        let file_has_sites = sites.iter().any(|(f, _, _, _)| f == rel);
        for (f, refs, line) in &by_fn {
            let pinned = f.as_deref().and_then(|name| sites.iter().position(|(sf, sn, _, _)| sf == rel && *sn == name));
            match pinned {
                Some(i) => {
                    seen[i] = true;
                    if *refs != sites[i].2 {
                        problems.push(format!(
                            "{rel}: `{}` names the wire codec {refs} times and the list pins {} ({}); a new reference here is a new way to write a chunk without its free bits: change the pin only if it cannot reach a chunk file",
                            sites[i].1, sites[i].2, sites[i].3
                        ));
                    }
                }
                None if file_has_sites => problems.push(format!(
                    "{rel}:{line}: `{}` names the wire codec {refs} time(s) and is not an approved function of this wire site; a call moved into a wrapper is a new way to write a chunk without its free bits",
                    f.as_deref().unwrap_or("(no function)")
                )),
                None => problems.push(format!("{rel}:{line}: names the wire codec and is not a wire site")),
            }
        }
        // Each production call of the record encoder sits in an approved function.
        for (idx, (n, c)) in code.iter().enumerate() {
            if !names_the_encoder(c) {
                continue;
            }
            let f = enclosing_fn(&code, idx);
            let ok = f.as_deref().and_then(|name| encoders.iter().position(|(ef, en)| ef == rel && *en == name));
            match ok {
                Some(i) => encoder_seen[i] = true,
                None => problems.push(format!(
                    "{rel}:{n}: `{}` calls `chunk_record::encode` and is not an approved encoder; a chunk record is built by `World::chunk_record_bytes`, which obtains the free mask",
                    f.as_deref().unwrap_or("(no function)")
                )),
            }
        }
        let joined: String = code.iter().map(|(_, c)| format!("{c}\n")).collect();
        for m in maskless_encodes(&joined) {
            problems.push(format!("{rel}: {m}"));
        }
    }
    for (i, (file, name, count, why)) in sites.iter().enumerate() {
        let read = files.iter().any(|(rel, _)| rel == file);
        if !read && !TEST_ONLY_TODAY.contains(file) {
            problems.push(format!("allow-list entry is stale ({file}::{name}: {why}): the file is not read"));
        } else if read && !seen[i] {
            problems.push(format!("allow-list entry is stale ({file}::{name}: {why}): the function names no wire reference"));
        } else if seen[i] && *count == 0 {
            problems.push(format!("allow-list entry is stale ({file}::{name}: {why}): it pins no reference"));
        }
    }
    for (i, (file, name)) in encoders.iter().enumerate() {
        if !encoder_seen[i] && files.iter().any(|(rel, _)| rel == file) {
            problems.push(format!("encoder entry is stale ({file}::{name}): the function does not call `chunk_record::encode`"));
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

/// [D] (S3, review of C4, 2026-11-19), extended [D] (S3, review of C3r, 2026-11-19): a fixture for each dodge
/// the reviews found. The lists are small ones of their own, so the fixtures do not depend on the real tree.
#[test]
fn the_record_lint_fails_each_dodge_and_passes_the_clean_tree() {
    const SITES: &[(&str, &str, usize, &str)] = &[("chunk.rs", "wire_bytes", 1, "defines the codec")];
    const ENCODERS: &[(&str, &str)] = &[("world.rs", "chunk_record_bytes")];
    let file = |rel: &str, text: &str| (rel.to_string(), text.to_string());
    let clean = [
        file("chunk.rs", "pub fn wire_bytes(&self) -> Vec<u8> { v }\n"),
        file("save.rs", "let bytes = world.chunk_record_bytes(key, chunk);\n"),
        file("world.rs", "pub fn chunk_record_bytes(&self) -> Vec<u8> {\n    crate::chunk_record::encode(chunk, self.persistable_free_mask(key))\n}\n"),
    ];
    assert_eq!(lint_sources(&clean, SITES, ENCODERS), Vec::<String>::new(), "the clean fixture passes");

    // Dodge 1: a new helper in an allowed file hands a saver the bytes with no mask. The file stays
    // on the list, and so does the function that makes the one pinned reference.
    let helper = [
        file("chunk.rs", "pub fn wire_bytes(&self) -> Vec<u8> { v }\npub fn plain_bytes(&self) -> Vec<u8> { self.wire_bytes() }\n"),
        file("save.rs", "let bytes = chunk.plain_bytes();\n"),
    ];
    let problems = lint_sources(&helper, SITES, ENCODERS);
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert!(problems[0].starts_with("chunk.rs:2: `plain_bytes` names the wire codec 1 time(s) and is not an approved function"), "{problems:?}");
    // A reference in test code of an allowed file is not counted.
    let tested = [file("chunk.rs", "pub fn wire_bytes(&self) -> Vec<u8> { v }\n#[cfg(test)]\nmod tests {\n fn t() { c.wire_bytes(); }\n}\n")];
    assert_eq!(lint_sources(&tested, SITES, ENCODERS), Vec::<String>::new());
    // A second reference inside the approved function still fails the count.
    let twice = [file("chunk.rs", "pub fn wire_bytes(&self) -> Vec<u8> { let a = self.wire_bytes(); a }\n")];
    let problems = lint_sources(&twice, SITES, ENCODERS);
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert!(problems[0].starts_with("chunk.rs: `wire_bytes` names the wire codec 2 times and the list pins 1"), "{problems:?}");

    // Dodge 1b (the review of C3r): the one existing call moved into a wrapper in the same allowed file. The
    // file's count is unchanged, so only the function pin can catch it; the same for the encoder.
    const CODEC: &[(&str, &str, usize, &str)] = &[("chunk_record.rs", "encode", 1, "the record codec")];
    let record_ok = [file("chunk_record.rs", "pub fn encode(c: &Chunk) -> Vec<u8> {\n    c.wire_bytes()\n}\n")];
    assert_eq!(lint_sources(&record_ok, CODEC, &[]), Vec::<String>::new());
    let moved = [file(
        "chunk_record.rs",
        "pub fn encode(c: &Chunk) -> Vec<u8> {\n    plain(c)\n}\nfn plain(c: &Chunk) -> Vec<u8> {\n    c.wire_bytes()\n}\n",
    )];
    let problems = lint_sources(&moved, CODEC, &[]);
    assert_eq!(problems.len(), 2, "{problems:?}");
    assert!(problems.iter().any(|p| p.starts_with("chunk_record.rs:5: `plain` names the wire codec")), "{problems:?}");
    assert!(problems.iter().any(|p| p.contains("chunk_record.rs::encode") && p.contains("names no wire reference")), "{problems:?}");
    let wrapped = [
        file("chunk.rs", "pub fn wire_bytes(&self) -> Vec<u8> { v }\n"),
        file(
            "world.rs",
            "pub fn chunk_record_bytes(&self) -> Vec<u8> {\n    self.encode_with(chunk, self.mask(key))\n}\nfn encode_with(&self, c: &Chunk, m: Option<&FreeMask>) -> Vec<u8> {\n    crate::chunk_record::encode(c, m)\n}\n",
        ),
    ];
    let problems = lint_sources(&wrapped, SITES, ENCODERS);
    assert!(problems.iter().any(|p| p.starts_with("world.rs:5: `encode_with` calls `chunk_record::encode` and is not an approved encoder")), "{problems:?}");
    assert!(problems.iter().any(|p| p.starts_with("encoder entry is stale (world.rs::chunk_record_bytes)")), "{problems:?}");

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
        let problems = lint_sources(&dodge, &[], &[]);
        assert!(!problems.is_empty() && problems.iter().all(|p| p.starts_with("save.rs")), "{what}: {problems:?}");
        assert!(problems.iter().any(|p| !p.contains("not an approved encoder")), "{what}: the maskless reading itself fires: {problems:?}");
    }
    // Dodge 3 (the review of C3r): the module (or the encoder) renamed by an import, so the call that follows
    // carries no `chunk_record::encode` path. The import itself fails.
    for (what, text) in [
        ("crate alias", "use crate::chunk_record as record;\nlet b = record::encode(chunk, None);\n"),
        ("super alias", "use super::chunk_record as record;\nlet b = record::encode(chunk, None);\n"),
        ("alias in a group", "use crate::{chunk_record as rec, world::World};\nlet b = rec::encode(c, None);\n"),
        ("self alias", "use crate::chunk_record::{self as rec, FreeMask};\n"),
        ("encoder alias", "use crate::chunk_record::{encode as enc, FreeMask};\nlet b = enc(c, None);\n"),
        ("glob", "use crate::chunk_record::*;\nlet b = encode(c, None);\n"),
    ] {
        let dodge = [file("save.rs", text)];
        let problems = lint_sources(&dodge, &[], &[]);
        assert!(!problems.is_empty() && problems.iter().all(|p| p.starts_with("save.rs: ")), "{what}: {problems:?}");
    }
    // Calls that carry a mask pass, in any shape (inside the approved function); so does a maskless encode in
    // test code, and a module named like the lint's text in prose.
    for body in [
        "let b = chunk_record::encode(chunk, free);",
        "let b = chunk_record::encode(chunk, Some(&mask));",
        "let b = chunk_record::encode(chunk, self.free.get(&key));",
        "let b = chunk_record::encode(c, w.persistable_free_mask(key)); // not None",
    ] {
        let text = format!("fn chunk_record_bytes() {{\n    {body}\n}}\n");
        let fine = [file("world.rs", &text)];
        assert_eq!(lint_sources(&fine, &[], ENCODERS), Vec::<String>::new(), "{body}");
    }
    let in_test = [file("save.rs", "#[cfg(test)]\nmod tests {\n fn t() { chunk_record::encode(c, None); }\n}\n")];
    assert_eq!(lint_sources(&in_test, &[], &[]), Vec::<String>::new());
    let plain_use = [file("save.rs", "use crate::chunk_record::{decode, FreeMask};\nuse crate::chunk_record;\n")];
    assert_eq!(lint_sources(&plain_use, &[], &[]), Vec::<String>::new());

    // A stale entry fails; a test-only entry may match nothing.
    let stale = lint_sources(&[], SITES, &[]);
    assert_eq!(stale.len(), 1, "{stale:?}");
    assert!(lint_sources(&[], &[("sim_digest.rs", "digest_chunks", 2, "test-only")], &[]).is_empty());
    // A wire reference outside the list still fails, with its line.
    let outside = lint_sources(&[file("save.rs", "let a = 1;\nlet b = chunk.wire_bytes();\n")], &[], &[]);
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
    let problems = lint_sources(&production, WIRE_SITES, ENCODE_SITES);
    assert!(
        problems.is_empty(),
        "a chunk file is written and read through chunk_record (T §11.2); the wire codec belongs to the wire sites:\n{}",
        problems.join("\n")
    );
}
