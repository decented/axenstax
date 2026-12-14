//! Tier 3 S9-5 — `socket_lint` (plan §S9-5, "Every other writer"): a source lint, built as `chunk_record_lint` is
//! (production code only, read with `tick_determinism_lint::production_lines`, files under `pace_lint::rust_files`).
//!
//! A Great Work's socket counts only through a judged, committed hand placement (a local seat or a signed-in joiner); every other path can at most
//! make a socket Occupied. The lint holds that in four parts:
//! 1. the socket table (`SavedWork::sockets`) is written only by [`TABLE_WRITERS`]: `works::sockets::record` (the
//!    body of `commit_setter`), `works::sockets::clear_setter` (the one setter clear, the body of the `World::set_block`
//!    funnel's `keystone_left` and of the restore's `reconcile`), `works::save::wash` and `works::state::keys_mut` (the key rewrite of
//!    `bind_home` and the handover's `neutralise`) and `works::keys::seat_the_setters` (the restore's: whose setter, never
//!    whether one is set). A write is `&mut <..>.sockets`, an assignment or an index into it,
//!    or a mutating method on it;
//! 2. `World::set_block` keeps its `works::sockets::keystone_left` and `works::build::cell_written` calls;
//! 3. each mover in [`MOVERS`] (piston extend and retract, the Plan stamp loop, the Architect's Plaque search, a
//!    falling block's landing) calls `works::sockets::socket_refuses`, pinned per function; a stale entry fails;
//! 4. in [`MOVER_FILES`], any production function that writes a non-AIR block through `set_block` /
//!    `place_player_block*` and is neither a mover nor on [`WRITERS`] (each with its reason) fails, and so does a
//!    stale [`WRITERS`] entry. `worldedit.rs` is the operator's path, never refused by a Work, and not linted.

use super::chunk_record_lint::enclosing_fn;
use super::pace_lint::{rust_files, src_dir, test_files};
use super::tick_determinism_lint::production_lines;

/// The only production functions that may write the socket table: (file, function, why).
const TABLE_WRITERS: &[(&str, &str, &str)] = &[
    ("works/sockets.rs", "record", "commit_setter's body: records exactly the judged setter"),
    ("works/sockets.rs", "clear_setter", "the one setter clear (fix round), called by keystone_left (the set_block funnel: a Keystone gone from a Set socket during the step) and reconcile (the restore: a Set socket whose cell lost its Keystone); gives a spent hand back"),
    ("works/save.rs", "wash", "fork, export, import: a Person setter becomes Washed"),
    ("works/state.rs", "keys_mut", "the key rewrite of bind_home and of the handover's neutralise"),
    ("works/keys.rs", "seat_the_setters", "the restore's: an older row's setter becomes the split-screen seat its own seat record names; it fills no socket"),
];

/// The movers: each calls `socket_refuses` before it writes (file, function).
const MOVERS: &[(&str, &str)] = &[
    ("piston.rs", "extend"),
    ("piston.rs", "retract"),
    ("plan.rs", "tick_build_reporting"),
    ("plan.rs", "complete_build"),
    ("plan.rs", "stamp_companion"),
    ("falling_blocks.rs", "can_fall"),
];

/// Movers whose guard must name a particular cell (S9-5 carry-in): (file, function, the call it must make). A falling
/// block asks for its source cell as well as its landing, so a fall never empties a guarded socket.
const MOVER_CALLS: &[(&str, &str, &str)] = &[
    ("falling_blocks.rs", "can_fall", "socket_refuses(world, (x, y, z))"),
    ("falling_blocks.rs", "can_fall", "socket_refuses(world, (x, y - 1, z))"),
    // A Plan's second half (door top, bed head) is judged at its own destination cell, not the first half's.
    ("plan.rs", "stamp_companion", "socket_refuses(world, to)"),
];

/// The files whose block writers the lint reads.
const MOVER_FILES: &[&str] =
    &["piston.rs", "plan.rs", "falling_blocks.rs", "dispenser.rs", "sim_machines.rs", "explosion.rs", "fire.rs", "water.rs", "lava.rs"];

/// The other non-AIR writers in [`MOVER_FILES`], and why each may at most make a socket Occupied: (file, function, why).
const WRITERS: &[(&str, &str, &str)] = &[
    ("falling_blocks.rs", "tick_falling_blocks", "moves only where can_fall allows: never out of nor into a guarded cell (a mover)"),
    ("sim_machines.rs", "tick_campfires", "a campfire's own cell changes state"),
    ("fire.rs", "ignite", "fire goes only into AIR: an Open socket stays one a Keystone cannot reach until it burns out"),
    ("fire.rs", "tick", "fire spreads only into AIR (as ignite)"),
    ("water.rs", "tick_spread", "water: a socket holding water is still Open"),
    ("water.rs", "freeze_adjacent_lava", "lava beside water becomes obsidian in its own cell: a socket at most Occupied"),
    ("lava.rs", "place_flow", "lava and the obsidian it freezes to: a socket at most Occupied, never Set"),
    ("lava.rs", "tick_spread", "lava and the stone it makes: a socket at most Occupied, never Set"),
];

fn is_ident(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

/// Methods that change a `Vec`.
const MUTATORS: &[&str] = &[
    "push", "retain", "retain_mut", "clear", "remove", "swap_remove", "insert", "truncate", "iter_mut", "drain", "extend", "sort",
    "sort_by", "sort_by_key", "sort_unstable", "dedup", "dedup_by", "swap", "last_mut", "first_mut", "get_mut", "append", "resize",
    "split_off", "pop", "fill", "as_mut", "as_mut_slice", "reverse",
];

/// Every write to a `.sockets` field in `code` (one line, or the line and what follows it).
fn socket_table_writes(code: &str) -> usize {
    let mut n = 0;
    for (at, _) in code.match_indices(".sockets") {
        let after = &code[at + ".sockets".len()..];
        if after.chars().next().is_some_and(is_ident) {
            continue;
        }
        let before = code[..at].trim_end();
        // The receiver's start: walk back over the identifier path to see `&mut`.
        let recv_start = before.rfind(|c: char| !(is_ident(c) || c == '.' || c == ':' || c == '(' || c == ')' || c == '*')).map_or(0, |i| i + 1);
        let prefix = before[..recv_start].trim_end();
        let rest = after.trim_start();
        let method = rest.strip_prefix('.').map(|m| m.chars().take_while(|c| is_ident(*c)).collect::<String>());
        let writes = prefix.ends_with("&mut")
            || (rest.starts_with('=') && !rest.starts_with("=="))
            || rest.starts_with("+=")
            || rest.starts_with('[')
            || method.is_some_and(|m| MUTATORS.contains(&m.as_str()));
        n += usize::from(writes);
    }
    n
}

/// The top-level arguments of the call whose `(` opens `rest`.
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
    args.into_iter().map(|a| a.trim().to_string()).collect()
}

/// The block writes on the code line at `idx` (the call's text may run on to the next lines): how many write a
/// block other than AIR.
fn non_air_writes(code: &[(usize, String)], idx: usize) -> usize {
    let line = &code[idx].1;
    let joined: String = code[idx..code.len().min(idx + 8)].iter().map(|(_, l)| l.as_str()).collect::<Vec<_>>().join(" ");
    let mut n = 0;
    for name in ["set_block", "place_player_block_as_deciding", "place_player_block_as", "place_player_block"] {
        for (at, _) in line.match_indices(name) {
            let before = line[..at].chars().next_back();
            let after = &line[at + name.len()..];
            if before != Some('.') || after.chars().next().is_some_and(is_ident) || !after.trim_start().starts_with('(') {
                continue;
            }
            // `joined` begins with this line, so the call's offset in it is its offset in the line.
            let args = call_args(joined[at + name.len()..].trim_start());
            let block = args.get(3).map(String::as_str).unwrap_or("");
            if !(block == "AIR" || block.ends_with("::AIR")) {
                n += 1;
            }
        }
    }
    n
}

/// The functions in `code` whose body names `needle` (as code).
fn fns_naming(code: &[(usize, String)], needle: &str) -> Vec<String> {
    code.iter().enumerate().filter(|(_, (_, l))| l.contains(needle)).filter_map(|(i, _)| enclosing_fn(code, i)).collect()
}

/// The lint over `files` (path under `src/`, text, each production code): every problem as a message.
fn lint_sources(files: &[(String, String)], writers: &[(&str, &str, &str)]) -> Vec<String> {
    let mut problems = Vec::new();
    let mut writer_seen = vec![false; writers.len()];
    let mut mover_seen = vec![false; MOVERS.len()];
    let mut table_seen = vec![false; TABLE_WRITERS.len()];
    let mut set_block_ok = false;
    for (rel, text) in files {
        let code = production_lines(text);
        // 1. the socket table.
        for (i, (n, l)) in code.iter().enumerate() {
            if socket_table_writes(l) == 0 {
                continue;
            }
            let f = enclosing_fn(&code, i).unwrap_or_default();
            match TABLE_WRITERS.iter().position(|(file, func, _)| file == rel && *func == f) {
                Some(k) => table_seen[k] = true,
                None => problems.push(format!("{rel}:{}: `{f}` writes a Work's socket table; only works::sockets::commit_setter, the funnel, reconcile, the wash and bind_home may", n + 1)),
            }
        }
        // 1b. the one setter clear is called only by the funnel's keystone_left and the restore's reconcile.
        if rel == "works/sockets.rs" {
            for f in fns_naming(&code, "clear_setter(") {
                if !matches!(f.as_str(), "clear_setter" | "keystone_left" | "reconcile") {
                    problems.push(format!("{rel}: `{f}` clears a setter; only keystone_left and reconcile may"));
                }
            }
        }
        // 2. the funnel.
        if rel == "world.rs" {
            let in_set_block: Vec<&str> =
                code.iter().enumerate().filter(|(i, _)| enclosing_fn(&code, *i).as_deref() == Some("set_block")).map(|(_, (_, l))| l.as_str()).collect();
            set_block_ok = in_set_block.iter().any(|l| l.contains("works::sockets::keystone_left("))
                && in_set_block.iter().any(|l| l.contains("works::build::cell_written("));
        }
        // 3. the movers.
        let guarded = fns_naming(&code, "socket_refuses(");
        for (k, (file, func)) in MOVERS.iter().enumerate() {
            if file == rel {
                mover_seen[k] = true;
                if !guarded.iter().any(|g| g == func) {
                    problems.push(format!("{rel}: the mover `{func}` no longer asks works::sockets::socket_refuses before it writes"));
                }
            }
        }
        // 3b. the movers that must name a particular cell.
        for (file, func, call) in MOVER_CALLS {
            if file == rel && !fns_naming(&code, call).iter().any(|g| g == func) {
                problems.push(format!("{rel}: the mover `{func}` no longer asks works::sockets::{call}"));
            }
        }
        // 4. the other writers.
        if MOVER_FILES.contains(&rel.as_str()) {
            for i in 0..code.len() {
                if non_air_writes(&code, i) == 0 {
                    continue;
                }
                let f = enclosing_fn(&code, i).unwrap_or_default();
                if MOVERS.iter().any(|(file, func)| file == rel && *func == f) {
                    continue;
                }
                match writers.iter().position(|(file, func, _)| file == rel && *func == f) {
                    Some(k) => writer_seen[k] = true,
                    None => problems.push(format!(
                        "{rel}:{}: `{f}` writes a block and is neither a mover that asks works::sockets::socket_refuses nor a listed writer",
                        code[i].0 + 1
                    )),
                }
            }
        }
    }
    if files.iter().any(|(r, _)| r == "world.rs") && !set_block_ok {
        problems.push("world.rs: World::set_block must call works::sockets::keystone_left and works::build::cell_written".to_string());
    }
    for (k, seen) in mover_seen.iter().enumerate() {
        if !seen {
            problems.push(format!("the mover {:?} is in no file the lint read (stale entry)", MOVERS[k]));
        }
    }
    for (k, seen) in writer_seen.iter().enumerate() {
        if !seen {
            problems.push(format!("the writer {:?} writes no block any more (stale entry)", (writers[k].0, writers[k].1)));
        }
    }
    for (k, seen) in table_seen.iter().enumerate() {
        if !seen && files.iter().any(|(r, _)| r == TABLE_WRITERS[k].0) {
            problems.push(format!("the socket-table writer {:?} writes nothing (stale entry)", (TABLE_WRITERS[k].0, TABLE_WRITERS[k].1)));
        }
    }
    problems
}

/// The production files of the tree.
fn production_tree() -> Vec<(String, String)> {
    let src = src_dir();
    let mut files = Vec::new();
    rust_files(&src, &mut files);
    let tests = test_files(&files);
    let mut out = Vec::new();
    for file in &files {
        let rel = file.strip_prefix(&src).unwrap().to_string_lossy().replace('\\', "/");
        let text = std::fs::read_to_string(file).expect("read");
        if rel.starts_with("test_integration/") || tests.contains(file) || text.trim_start().starts_with("#![cfg(test)]") {
            continue;
        }
        out.push((rel, text));
    }
    out
}

#[test]
fn the_socket_lint_fails_each_dodge_and_passes_the_tree() {
    let tree = production_tree();
    assert!(tree.len() > 200, "the walk found the source tree");
    let problems = lint_sources(&tree, WRITERS);
    assert!(problems.is_empty(), "a Work's socket counts only through a judged commit (Spec W §3.4):\n{}", problems.join("\n"));

    let with = |rel: &str, edit: &dyn Fn(&str) -> String| -> Vec<String> {
        let files: Vec<(String, String)> = tree.iter().map(|(r, t)| (r.clone(), if r == rel { edit(t) } else { t.clone() })).collect();
        lint_sources(&files, WRITERS)
    };
    let extra = |rel: &str, body: &str| -> Vec<String> { with(rel, &|t| format!("{t}\nfn sneaky(world: &mut World, w: &mut SavedWork) {{\n{body}\n}}\n")) };
    // 1. Every shape of a socket-table write elsewhere.
    for body in [
        "    w.sockets.push((0, Setter::Hand));",
        "    let s = &mut w.sockets;",
        "    w.sockets = Vec::new();",
        "    w.sockets[0].1 = Setter::Hand;",
        "    w.sockets.retain(|_| false);",
        "    for s in w.sockets.iter_mut() {}",
        "    std::mem::take(&mut row.work.sockets);",
    ] {
        let p = extra("works/build.rs", body);
        assert!(p.iter().any(|m| m.contains("`sneaky` writes a Work's socket table")), "{body}: {p:?}");
    }
    let p = extra("works/build.rs", "    let n = w.sockets.len() + w.sockets.iter().count();");
    assert!(p.is_empty(), "a read is no write: {p:?}");
    let p = extra("works/sockets.rs", "    clear_setter(w, 0);");
    assert!(p.iter().any(|m| m.contains("`sneaky` clears a setter")), "{p:?}");
    // 2. The funnel.
    let p = with("world.rs", &|t| t.replace("crate::works::sockets::keystone_left(self, (x, y, z));", "let _ = (x, y, z);"));
    assert!(p.iter().any(|m| m.contains("keystone_left")), "{p:?}");
    // 3. A mover that stops asking.
    for (rel, from) in [
        ("piston.rs", "if lands.into_iter().any(|to| crate::works::sockets::socket_refuses(world, to)) {"),
        ("falling_blocks.rs", "if crate::works::sockets::socket_refuses(world, (x, y, z)) || crate::works::sockets::socket_refuses(world, (x, y - 1, z)) {"),
        ("plan.rs", "if crate::works::sockets::socket_refuses(world, (wx, wy, wz)) {"),
    ] {
        let p = with(rel, &|t| t.replace(from, "if false {"));
        assert!(p.iter().any(|m| m.contains("no longer asks")), "{rel}: {p:?}");
    }
    // 3b. A fall that stops asking for its source, or for its landing.
    for half in ["crate::works::sockets::socket_refuses(world, (x, y, z)) || ", " || crate::works::sockets::socket_refuses(world, (x, y - 1, z))"] {
        let p = with("falling_blocks.rs", &|t| t.replace(half, ""));
        assert!(p.iter().any(|m| m.contains("no longer asks works::sockets::socket_refuses(world")), "{half}: {p:?}");
    }
    // 4. A new writer in a mover file, and a stale entry.
    let p = extra("piston.rs", "    world.set_block(1, 2, 3, block::STONE);");
    assert!(p.iter().any(|m| m.contains("`sneaky` writes a block")), "{p:?}");
    let p = extra("lava.rs", "    world.set_block(\n        1,\n        2,\n        3,\n        block::OBSIDIAN,\n    );");
    assert!(p.iter().any(|m| m.contains("`sneaky` writes a block")), "a call over several lines: {p:?}");
    let p = extra("piston.rs", "    world.set_block(1, 2, 3, block::AIR);");
    assert!(p.is_empty(), "an AIR write is no writer: {p:?}");
    let mut stale = WRITERS.to_vec();
    stale.push(("fire.rs", "no_such_fn", "gone"));
    assert!(lint_sources(&tree, &stale).iter().any(|m| m.contains("stale entry")));
}
