//! Tier 3 S1 — a world's pace is fixed when it is made (spec T §2.2).
//!
//! * `no_command_can_write_the_pace`: there is no `/pace`, under any name or alias.
//! * `only_the_named_paths_write_the_pace`: a source lint, built the way
//!   `tick_determinism_lint` is. It reads every `.rs` file under `src/`,
//!   production code only (`#[cfg(test)]` items skipped, `//` comments stripped,
//!   and the files those items declare, such as `tests.rs`, left out; so is
//!   `test_integration/`), and fails on any line that assigns a pace (`.pace =`,
//!   not `==`) or initialises a `pace:` field, unless the line is on [`ALLOWED`]:
//!   the creation, copy, reading and replication paths and the carriers that copy
//!   the value without deciding it. An entry that no longer matches the lines it
//!   names fails too, so the list cannot go stale.
//! * `an_unknown_pace_is_refused`: a meta, a `WorldRules` and `--pace`.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use super::tick_determinism_lint::production_lines;

/// `(file under src/, the line's code, trimmed, how many lines have exactly that text)`:
/// every write path and carrier. Each entry says why. An entry whose lines are not
/// found, or found a different number of times, fails the lint.
const ALLOWED: &[(&str, &str, usize)] = &[
    // ── creation ──────────────────────────────────────────────────────────────
    // The create dialog: the one place the lobby writes a pace (0 for a Creative or Blank Canvas world).
    ("menu.rs", "meta.pace = if create_has_a_turn(creative_flag, &world_type_flag) { pace_flag.clamp(1, 3) } else { 0 };", 1),
    // A dedicated server's fresh world (`--pace` / `AXENSTAX_PACE`, Steady by default).
    ("server_main.rs", "meta.pace = new_world_pace(&cfg);", 1),
    // A fresh Keep world (`AXENSTAX_PACE` if set, else Steady).
    ("keep_world.rs", "meta.pace = asked.unwrap_or(2);", 1),
    // A Place trial's fresh arena world (the menu's `PlayScenario` launch): the pace its tuning names.
    ("place_trial/turn.rs", "meta.pace = trial_pace(def);", 1),
    // ── copies and reading ────────────────────────────────────────────────────
    // `save::fork_world`: the fork copies the source's value into the struct it builds.
    ("save.rs", "pace: source_meta.pace,", 1),
    // `save::recovered_meta`: a torn world_meta.json takes the pace from the Places carrier.
    ("save.rs", "meta.pace = save.places.as_ref().map_or(0, |p| p.pace);", 1),
    // ── replication ───────────────────────────────────────────────────────────
    // A joined client's `WorldRules::apply_to_meta`: the server's value into its local copy.
    ("protocol.rs", "meta.pace = self.pace;", 1),
    // ── carriers: copy the value, decide nothing ──────────────────────────────
    // `WorldMeta::new`: no turn until a creation path chooses one.
    ("save.rs", "pace: 0,", 1),
    // `WorldMeta::from_folder`: a world with no world_meta.json predates the turn.
    ("save.rs", "pace: Default::default(),", 1),
    // The three display-only lobby list entries of the web build (no real pace until the blob loads).
    ("menu.rs", "pace: 0,", 3),
    // `WorldRules::default`: an explicit 0, not a read of `WorldMeta::new`.
    ("protocol.rs", "Self { pace: 0, ..Self::from_meta(&crate::save::WorldMeta::new(\"\")) }", 1),
    // `WorldRules::from_meta`: the wire record of a saved world.
    ("protocol.rs", "pace: meta.pace,", 1),
    // `GameServer::world_rules`: the same record, built from the live world a joiner is told of.
    ("server.rs", "pace: self.world.pace,", 1),
    // `World::new`: no turn until `apply_meta_rules` mirrors the meta's value.
    ("world.rs", "pace: 0,", 1),
    // `World::apply_meta_rules`: the simulation's copy of the meta's value.
    ("world.rs", "self.pace = if meta.pace <= crate::save::PACE_MAX { meta.pace } else { 0 };", 1),
];

pub(super) fn src_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("src")
}

pub(super) fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let mut entries: Vec<_> = std::fs::read_dir(dir).expect("read src").map(|e| e.expect("entry").path()).collect();
    entries.sort();
    for path in entries {
        if path.is_dir() {
            rust_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

/// The module name a `mod NAME;` line declares, if it is one.
fn declared_module(line: &str) -> Option<&str> {
    let rest = strip_vis(line.trim_start());
    let name = rest.strip_prefix("mod ")?.split(';').next()?;
    (rest.contains(';') && !name.contains(['{', ' '])).then_some(name.trim())
}

/// The name of an inline module a `mod NAME {` line opens, if it is one.
fn opened_module(line: &str) -> Option<&str> {
    let name = strip_vis(line.trim_start()).strip_prefix("mod ")?.split('{').next()?.trim();
    (line.contains('{') && !name.contains([';', ' ']) && !name.is_empty()).then_some(name)
}

fn strip_vis(rest: &str) -> &str {
    rest.strip_prefix("pub(crate) ").or_else(|| rest.strip_prefix("pub(super) ")).or_else(|| rest.strip_prefix("pub ")).unwrap_or(rest)
}

/// `#[path = "x.rs"]` on an attribute line.
fn path_attribute(line: &str) -> Option<&str> {
    let rest = line.trim_start().strip_prefix("#[path")?.trim_start().strip_prefix('=')?.trim_start().strip_prefix('"')?;
    rest.split('"').next()
}

fn is_cfg_test(line: &str) -> bool {
    let t = line.trim_start();
    t.starts_with("#[cfg(test)]") || t.starts_with("#[cfg(all(test")
}

/// The braces of a code line, with string literals and the char literals `'{'` and `'}'`
/// blanked so that they do not count.
fn brace_delta(code: &str) -> i64 {
    let code = code.replace("'{'", "").replace("'}'", "");
    let mut delta = 0;
    let mut in_str = false;
    let mut chars = code.chars();
    while let Some(c) = chars.next() {
        match (in_str, c) {
            (true, '\\') => {
                chars.next();
            }
            (true, '"') => in_str = false,
            (false, '"') => in_str = true,
            (false, '{') => delta += 1,
            (false, '}') => delta -= 1,
            _ => {}
        }
    }
    delta
}

/// One `mod NAME;` declaration found in a file: the files it can resolve to (`NAME.rs` or
/// `NAME/mod.rs`, or the `#[path]` file) and whether the declaration is itself test-only
/// (a `#[cfg(test)]` on it or on an inline module around it).
#[derive(Debug, PartialEq)]
struct Decl {
    files: Vec<PathBuf>,
    test: bool,
}

/// Every out-of-line module `text` (the file at `file`) declares. A file's children live in
/// its own directory (`a/b.rs` into `a/b/`, a `mod.rs`, `lib.rs` or `main.rs` into its
/// directory), through any inline modules around the declaration; a `#[path]` outside an
/// inline module is relative to the declaring file's directory, inside one it follows the
/// inline modules' directory (the Rust reference's rule).
fn declarations(file: &Path, text: &str) -> Vec<Decl> {
    let stem = file.file_stem().and_then(|s| s.to_str()).unwrap_or("");
    let own_dir = file.parent().unwrap().to_path_buf();
    let child_dir = if matches!(stem, "mod" | "lib" | "main") { own_dir.clone() } else { file.with_extension("") };
    // (inline module name, cfg(test) on it, brace depth inside it)
    let mut inline: Vec<(String, bool, i64)> = Vec::new();
    let mut depth = 0i64;
    let (mut cfg_test, mut path_attr): (bool, Option<String>) = (false, None);
    let mut out = Vec::new();
    for raw in text.lines() {
        let code = raw.split("//").next().unwrap_or("");
        let t = code.trim_start();
        if t.is_empty() {
            continue;
        }
        if is_cfg_test(t) {
            cfg_test = true;
        } else if let Some(p) = path_attribute(t) {
            path_attr = Some(p.to_string());
        }
        if t.starts_with("#[") {
            continue;
        }
        if let Some(name) = declared_module(t) {
            let mut dir = child_dir.clone();
            for (n, _, _) in &inline {
                dir.push(n);
            }
            let files = match &path_attr {
                Some(p) if inline.is_empty() => vec![own_dir.join(p)],
                Some(p) => vec![dir.join(p)],
                None => vec![dir.join(format!("{name}.rs")), dir.join(name).join("mod.rs")],
            };
            out.push(Decl { files, test: cfg_test || inline.iter().any(|(_, test, _)| *test) });
        } else if let Some(name) = opened_module(t) {
            inline.push((name.to_string(), cfg_test, depth + 1));
        }
        cfg_test = false;
        path_attr = None;
        depth += brace_delta(code);
        while inline.last().is_some_and(|(_, _, d)| depth < *d) {
            inline.pop();
        }
    }
    out
}

/// The files that hold test code: the module files declared under `#[cfg(test)]`, and,
/// transitively, every file such a file declares in turn (`test_game_harness/tests/*.rs` are
/// test code because `test_game_harness.rs` declares them inside its `#[cfg(test)]` block).
/// `test_integration/` is all test code and is skipped by the caller.
pub(super) fn test_files(files: &[PathBuf]) -> BTreeSet<PathBuf> {
    let decls: Vec<(PathBuf, Vec<Decl>)> =
        files.iter().map(|f| (f.clone(), declarations(f, &std::fs::read_to_string(f).expect("read")))).collect();
    let mut out = BTreeSet::new();
    let mut grew = true;
    while grew {
        grew = false;
        for (file, ds) in &decls {
            let file_is_test = out.contains(file);
            for d in ds.iter().filter(|d| d.test || file_is_test) {
                for f in &d.files {
                    grew |= out.insert(f.clone());
                }
            }
        }
    }
    out
}

fn is_ident(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

/// Does `rest` (what follows a `pace:`) begin a type, not a value? A type is one of the listed
/// forms and then ends (`,` `)` `;` `=` `}` `>` or the end of the line); `u8::from(true)`,
/// `u8::MAX` and `u8::try_from(x)?` are values that begin with a type's name.
fn starts_a_type(rest: &str) -> bool {
    let rest = rest.trim_start();
    ["&mut u8", "Option<u8>", "&u8", "u8"].iter().any(|t| {
        rest.strip_prefix(t).is_some_and(|after| {
            let after = after.trim_start();
            after.is_empty() || after.starts_with([',', ')', ';', '=', '}', '>'])
        })
    })
}

/// Does this line of code assign a pace (`.pace =`, not `==`) or initialise a `pace:` field?
fn writes_a_pace(code: &str) -> bool {
    let mut from = 0;
    while let Some(i) = code[from..].find("pace") {
        let at = from + i;
        let end = at + 4;
        from = end;
        if code[end..].starts_with(is_ident) {
            continue; // `pace2`, `pacer`
        }
        let before = code[..at].chars().next_back();
        let rest = code[end..].trim_start();
        if before == Some('.') && rest.starts_with('=') && !rest.starts_with("==") {
            return true;
        }
        let word_start = !before.is_some_and(is_ident) && before != Some('.');
        if word_start && rest.starts_with(':') && !rest.starts_with("::") && !starts_a_type(&rest[1..]) {
            return true;
        }
    }
    false
}

#[test]
fn no_command_can_write_the_pace() {
    let registry = crate::commands::test_support::full_registry();
    assert!(registry.lookup("pace").is_none(), "there is no /pace");
    let mut seen = 0;
    for cmd in registry.iter() {
        seen += 1;
        assert!(!cmd.name().eq_ignore_ascii_case("pace"), "a command is named pace");
        assert!(
            !cmd.aliases().iter().any(|a| a.eq_ignore_ascii_case("pace")),
            "{} has the alias pace",
            cmd.name()
        );
    }
    assert!(seen > 10, "the registry was walked ({seen} commands)");
}

#[test]
fn the_pace_lint_reads_a_line_as_the_spec_says() {
    for write in ["meta.pace = 2;", "self.world.pace = x;", "Foo { pace: 3, a }", "pace: meta.pace,", "x.pace=1"] {
        assert!(writes_a_pace(write), "{write}");
    }
    for read in [
        "if meta.pace == 2 {",
        "pub pace: u8,",
        "fn f(pace: u8) {",
        "pace: &mut u8,",
        "let a = meta.pace;",
        "meta.pace <= 3",
        "meta.pace != 0",
        "new_pace: Option<u8>,",
        "cfg.new_pace = x;",
        "pace2: u8,",
        "x.pace2 = 1;",
        "crate::save::pace_from_word(w)",
    ] {
        assert!(!writes_a_pace(read), "{read}");
    }
}

#[test]
fn the_pace_lint_tells_a_type_from_an_expression_that_starts_with_one() {
    for value in [
        "WorldMeta { pace: u8::from(true), ..meta }",
        "pace: u8::MAX,",
        "pace: u8::try_from(x).unwrap_or(0),",
        "pace: Option::<u8>::None,",
        "pace: u8 as u8 + 1,",
    ] {
        assert!(writes_a_pace(value), "{value}");
    }
    for ty in ["pace: u8,", "pace: u8 }", "fn f(pace: u8) {", "pace: &mut u8)", "pace: &u8;", "pace: Option<u8>,", "let pace: u8 = 3;"] {
        assert!(!writes_a_pace(ty), "{ty}");
    }
}

/// `declarations` finds each module's file the way rustc does, and flags the test-only ones.
#[test]
fn the_pace_lint_follows_modules_declared_under_test_through_path_attributes() {
    let src = "mod prod;\n#[cfg(test)]\nmod unit;\n#[cfg(test)]\nmod tests {\n    #[path = \"quest.rs\"]\n    mod quest;\n    mod plain;\n}\n#[cfg(test)]\n#[path = \"side_tests.rs\"]\nmod side;\nfn f() { let s = \"{\"; }\nmod late;\n";
    let ds = declarations(Path::new("src/harness.rs"), src);
    let p = |s: &str| PathBuf::from(s);
    let want = vec![
        Decl { files: vec![p("src/harness/prod.rs"), p("src/harness/prod/mod.rs")], test: false },
        Decl { files: vec![p("src/harness/unit.rs"), p("src/harness/unit/mod.rs")], test: true },
        Decl { files: vec![p("src/harness/tests/quest.rs")], test: true },
        Decl { files: vec![p("src/harness/tests/plain.rs"), p("src/harness/tests/plain/mod.rs")], test: true },
        Decl { files: vec![p("src/side_tests.rs")], test: true },
        Decl { files: vec![p("src/harness/late.rs"), p("src/harness/late/mod.rs")], test: false },
    ];
    assert_eq!(ds, want);
    // A `mod.rs` and a `lib.rs` declare into their own directory.
    assert_eq!(declarations(Path::new("src/a/mod.rs"), "#[cfg(test)]\nmod t;\n")[0].files[0], p("src/a/t.rs"));
    assert_eq!(declarations(Path::new("src/lib.rs"), "#[cfg(test)]\nmod t;\n")[0].files[0], p("src/t.rs"));
}

/// Test-only status is transitive: what a test-only file declares is test code too.
#[test]
fn the_pace_lint_treats_the_whole_test_harness_tree_as_test_code() {
    let src = src_dir();
    let mut files = Vec::new();
    rust_files(&src, &mut files);
    let tests = test_files(&files);
    for name in ["test_game_harness/tests/export_import.rs", "test_game_harness/tests/authorship.rs", "joiner_stage_tests.rs"] {
        assert!(tests.contains(&src.join(name)), "{name} is test code");
    }
    assert!(!tests.contains(&src.join("hosted_server.rs")));
    assert!(!tests.contains(&src.join("menu.rs")));
}

#[test]
fn only_the_named_paths_write_the_pace() {
    let src = src_dir();
    let mut files = Vec::new();
    rust_files(&src, &mut files);
    assert!(files.len() > 200, "the walk found the source tree ({} files)", files.len());
    let tests = test_files(&files);
    let mut hits = vec![0usize; ALLOWED.len()];
    let mut bad = Vec::new();
    for file in &files {
        let rel = file.strip_prefix(&src).unwrap().to_string_lossy().replace('\\', "/");
        let text = std::fs::read_to_string(file).expect("read");
        if rel.starts_with("test_integration/") || tests.contains(file) || text.trim_start().starts_with("#![cfg(test)]") {
            continue;
        }
        for (n, code) in production_lines(&text) {
            if !writes_a_pace(&code) {
                continue;
            }
            let code = code.trim();
            match ALLOWED.iter().position(|(f, text, _)| *f == rel && *text == code) {
                Some(i) => hits[i] += 1,
                None => bad.push(format!("{rel}:{n}: writes a pace and is not on the list: {code}")),
            }
        }
    }
    assert!(bad.is_empty(), "the pace is written only on the paths T §2.2 names:\n{}", bad.join("\n"));
    for (i, (file, text, count)) in ALLOWED.iter().enumerate() {
        assert_eq!(hits[i], *count, "allow-list entry is stale ({file}: {text}): it must match exactly {count} line(s)");
    }
}

/// Every unknown pace refuses: a meta (a world from a newer build), a `WorldRules` (a malformed
/// join) and the dedicated server's and the Keep's own words.
#[test]
fn an_unknown_pace_is_refused() {
    use crate::save::{pace_from_word, WorldMeta, WorldsRootGuard, PACE_MAX};

    // The meta: every pace up to 3 is runnable, none above.
    let mut meta = WorldMeta::new("pace");
    for pace in 0..=PACE_MAX {
        meta.pace = pace;
        assert!(meta.runnable().is_ok(), "pace {pace}");
    }
    for pace in [PACE_MAX + 1, 9, 255] {
        meta.pace = pace;
        let why = meta.runnable().expect_err("a newer build's world");
        assert!(why.contains("update the game"), "{why}");
    }

    // The world folder: refused as a world from a newer build, nothing written over it.
    let _root = WorldsRootGuard::new("pace-unknown");
    meta.pace = 4;
    crate::save::save_world_meta("newer", &meta).expect("a fresh folder takes the meta");
    let why = crate::save::world_open_refusal("newer").expect("the lobby refuses the world");
    assert!(why.contains("pace 4"), "{why}");
    assert!(crate::save::peek_world_meta("newer").is_err());
    meta.pace = 0;
    assert!(crate::save::save_world_meta("newer", &meta).is_err(), "nothing is written over a world from a newer build");

    // An archive carrying one does not unpack.
    let mut newer = WorldMeta::new("archived");
    newer.pace = 7;
    let save = crate::save::minimal_world_save_for_tests(3);
    let bytes = crate::world_archive::pack_world(&newer, &save, &crate::world::World::new(), &[]).expect("pack");
    assert!(crate::world_archive::unpack_world(&bytes, &mut crate::world::World::new()).is_err());
    newer.pace = 3;
    let bytes = crate::world_archive::pack_world(&newer, &save, &crate::world::World::new(), &[]).expect("pack");
    assert_eq!(crate::world_archive::unpack_world(&bytes, &mut crate::world::World::new()).expect("pace 3 unpacks").0.pace, 3);

    // The wire: a WorldRules with a pace above 3 refuses the join as malformed.
    for pace in 0..=PACE_MAX {
        let rules = crate::protocol::WorldRules { pace, ..crate::protocol::WorldRules::default() };
        assert_eq!(crate::remote_client::join_pace_refusal(&rules), None, "pace {pace}");
    }
    let rules = crate::protocol::WorldRules { pace: 4, ..crate::protocol::WorldRules::default() };
    let why = crate::remote_client::join_pace_refusal(&rules).expect("refused");
    assert!(why.contains("malformed"), "{why}");

    // The words: only sprint, steady and saga.
    for (word, value) in [("sprint", 1), ("steady", 2), ("saga", 3), ("SAGA", 3), (" Steady ", 2)] {
        assert_eq!(pace_from_word(word), Some(value), "{word}");
    }
    for word in ["", "fast", "0", "4", "none", "sprint2"] {
        assert_eq!(pace_from_word(word), None, "{word:?}");
    }
    let args = |a: &[&str]| a.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    assert_eq!(crate::server_main::pace_choice(&args(&["--pace", "saga"])), Ok(Some(3)));
    let why = crate::server_main::pace_choice(&args(&["--pace", "fast"])).expect_err("the server refuses to start");
    assert!(why.contains("refusing to start"), "{why}");
    // A `--pace` with no value, or an empty one, refuses even where the environment names none.
    for bad in [&["--pace"][..], &["--pace", ""], &["--pace", "  "], &["--world", "w", "--pace"]] {
        let why = crate::server_main::pace_choice(&args(bad)).expect_err("a malformed --pace refuses");
        assert!(why.contains("refusing to start"), "{bad:?}: {why}");
    }
    assert_eq!(crate::keep_world::asked_pace(None), Ok(None));
    assert_eq!(crate::keep_world::asked_pace(Some("")), Ok(None));
    assert_eq!(crate::keep_world::asked_pace(Some("sprint")), Ok(Some(1)));
    assert!(crate::keep_world::asked_pace(Some("fast")).is_err());
}
