//! Keep slice 1 — permanent guard: no wall clock and no OS randomness in the
//! authority's tick paths (Spec 01 §4.1.4 "Tick determinism"). A tick must be a
//! function of the world, the tick counter, the seed and the events it was
//! fed; `Instant`, `SystemTime` or `getrandom` in it makes two runs of the
//! same input part (the twin test, `twin_run.rs`, would see that only if its
//! fixture happened to reach the line).
//!
//! Scans the production code (`#[cfg(test)]` items skipped, `//` comments
//! stripped) of the files in [`covered_files`] for the words `Instant`,
//! `SystemTime` and `getrandom` (`web_time::Instant` included). That is
//! [`TICK_PATH_FILES`] plus every `sim_*` and `*_ai` module, and the test prints
//! the full list. It is a hand-written list, not a call graph: a module that
//! `GameServer::tick` reaches and that isn't listed is not checked (for one,
//! `proof_of_play.rs` draws a world's secret from the OS and isn't scanned). The
//! only sanctioned uses are in [`ALLOWED`]; each needs a comment saying why it
//! cannot change an outcome. An allowlist entry that no longer matches exactly
//! one line fails too, so the list can't go stale.

/// The scanned files, relative to `src/`, beyond the `sim_*.rs` and `*_ai.rs`
/// that [`covered_files`] finds by listing the directory, so a new sim phase or
/// species is covered without editing this.
const TICK_PATH_FILES: &[&str] = &[
    "server.rs",
    "server_stream.rs",
    "server_death.rs",
    "server_machines.rs",
    "block_machines.rs",
    "fire.rs",
    "water.rs",
    "lava.rs",
    "fluids.rs",
    "falling_blocks.rs",
    "leaf_decay.rs",
    "hopper.rs",
    "spawning.rs",
    "mob_ai.rs",
    "species_ai.rs",
    "breeding.rs",
    "tether.rs",
    "entity.rs",
    "combat.rs",
    "explosion.rs",
    "power.rs",
    "cart.rs",
    "furnace.rs",
    "campfire.rs",
    "piston.rs",
    "growth.rs",
    "dispenser.rs",
    "composter.rs",
    "drying_rack.rs",
    "bee_hive.rs",
    "snowfall.rs",
    "rubber.rs",
    "salt_lick.rs",
    "bounty.rs",
    "brigand_hideout_gen.rs",
    "latent_print.rs",
    "weather.rs",
    "wind.rs",
    "reputation_day.rs",
    "villager.rs",
    "plan.rs",
    "riding.rs",
    "window_ops.rs",
    "window_events.rs",
    "spawn_protection.rs",
    "survival.rs",
    "animal_products.rs",
    "satoshi.rs",
    "lighting.rs",
    "chunk_stream.rs",
    "nostrich.rs",
    "companion.rs",
    "quest_npcs.rs",
    // Keep slice 2b — a checkpoint's bytes depend on neither clock nor process.
    "authority_checkpoint/mod.rs",
    "authority_checkpoint/codec.rs",
    "authority_checkpoint/volatile.rs",
    "authority_checkpoint/players.rs",
    "authority_checkpoint/manifest.rs",
    "authority_checkpoint/restore.rs",
    // Tier 3 S1 — the Places system and everything it reads: the table steps on the tick
    // counter and integers only (T §11.1). Every production file of `places/` by name
    // (the lint does not recurse; the `tests*.rs` files are `#[cfg(test)]` modules).
    "places/boons.rs",
    "places/capacity.rs",
    "places/crews.rs",
    "places/grove.rs",
    "places/hearth.rs",
    "places/hooks.rs",
    "places/land.rs",
    "places/materials.rs",
    "places/mill.rs",
    "places/mod.rs",
    "places/protect.rs",
    "places/saved.rs",
    "places/scan.rs",
    "places/standing.rs",
    "places/state.rs",
    "places/step.rs",
    "places/village.rs",
    "places/works.rs",
    "places_edit.rs",
    "places_phase.rs",
    "places_reads.rs",
    // Tier 3 S2 — who lit a keg decides whether its blast clears a place's blocks.
    "places_fuse.rs",
    // Tier 3 S2 (T §7.2) — the deeds Gave and Feasted are decided in these: a Strict guest's Shelf
    // commit, a joiner's Feast and the shares every Feast hands out.
    "hosted_server/strict_container.rs",
    "hosted_server/feast.rs",
    "feast.rs",
    // Tier 3 S2 (T §7.3) — the Welcome is decided in these: a joiner's request (Mirror), a Strict
    // seat's typed action, and the guest candidates both list.
    "hosted_server/hearth_view.rs",
    "hosted_server/strict_item.rs",
    "places_save.rs",
    "bloom/scan.rs",
    "bloom/eco.rs",
    "bloom/natural.rs",
    // Tier 3 S6a — the keep: what a plaque is bound to, what the sweep retires, what a copy is given.
    "plan_wash.rs",
    "plan_keep.rs",
    "plan_keep_save.rs",
    "plan_copy.rs",
    // Tier 3 S12a — the lines: which arch works, what a set allocates, what a write retires.
    "gates.rs",
];

/// `(file, text the line contains)` — the sanctioned uses, none of them on the
/// path `GameServer::tick` runs: identities drawn when a server is built or on
/// an event, compared for equality and never rolled, and the client's own
/// loading-screen timers.
const ALLOWED: &[(&str, &str)] = &[
    // `GameServer::new` — the run id, so a lent day offer or a handover carry
    // is matched to its run, and the first calendar id. Compared, never rolled.
    // Twin tests derive it from the seed (`TestHost::start_seeded`).
    ("server.rs", "let run_id = { let mut id = [0; 16]; getrandom::fill"),
    // `fresh_calendar_id` — a new world's calendar id, drawn at world entry on
    // a client, and matched against a joiner record's night mark. Compared,
    // never rolled.
    ("sim_clock.rs", "getrandom::fill(&mut id)"),
    // `DayClock::new` — the reputation clock's owner id, matched against day
    // pulses (`DayConsumer::consume`). Compared, never rolled.
    ("reputation_day.rs", "getrandom::fill(&mut owner)"),
    // `quest_npcs::random_id` — a gameplay identity, drawn on a quest
    // engagement or a world attach (`quest_play`, `gameplay_attachment`), never
    // by a tick. Compared, never rolled. A scripted engagement would part twins
    // (Spec 01 §4.1.4: event paths aren't covered).
    ("quest_npcs.rs", "getrandom::fill(&mut value)"),
    // `GameServer::too_big_logged` and `GameServer::save` — when the save
    // guard last logged a refused save, so the dedicated server's log line
    // repeats at most every 10 minutes. Only a log line; the save is refused
    // either way and nothing in the world reads it.
    ("server.rs", "too_big_logged: std::cell::Cell<Option<std::time::Instant>>"),
    ("server.rs", "let now = std::time::Instant::now();"),
    // `GameState::begin_load` — how long a client shows a toast.
    ("chunk_stream.rs", "web_time::Instant::now() + std::time::Duration::from_secs(10)"),
    // `GameState` world entry — how long a joiner's loading screen waits for
    // the pushed spawn ring.
    ("chunk_stream.rs", "web_time::Instant::now() + JOIN_RING_WAIT_LIMIT"),
    // `GameState::join_ring_pending` — the end of that same wait.
    ("chunk_stream.rs", "web_time::Instant::now() >= deadline"),
];

const FORBIDDEN: &[&str] = &["Instant", "SystemTime", "getrandom"];

/// Does `line` use a forbidden word (as a whole identifier)?
fn forbidden_word(line: &str) -> Option<&'static str> {
    for &word in FORBIDDEN {
        let mut from = 0;
        while let Some(i) = line[from..].find(word) {
            let start = from + i;
            let end = start + word.len();
            let ident = |c: char| c.is_ascii_alphanumeric() || c == '_';
            let before = line[..start].chars().next_back().is_some_and(ident);
            let after = line[end..].chars().next().is_some_and(ident);
            if !before && !after {
                return Some(word);
            }
            from = end;
        }
    }
    None
}

/// The production lines of a Rust source: `//` comments stripped, and every
/// item under `#[cfg(test)]` / `#[cfg(all(test, ...))]` skipped (a one-line
/// item to its `;`, a block item to its matching `}`). Yields
/// `(1-based line number, code)`.
pub(super) fn production_lines(src: &str) -> Vec<(usize, String)> {
    let mut out = Vec::new();
    let mut lines = src.lines().enumerate().peekable();
    while let Some((n, raw)) = lines.next() {
        let code = raw.split("//").next().unwrap_or("").to_string();
        let t = code.trim_start();
        if t.starts_with("#[cfg(test)]") || t.starts_with("#[cfg(all(test") {
            // Skip the attributed item: further attributes, then either a
            // `;`-terminated line or a brace-balanced block.
            let mut depth: i64 = 0;
            let mut opened = false;
            for (_, raw) in lines.by_ref() {
                let code = raw.split("//").next().unwrap_or("");
                let t = code.trim_start();
                if !opened && t.starts_with("#[") {
                    continue;
                }
                for c in code.chars() {
                    match c {
                        '{' => {
                            depth += 1;
                            opened = true;
                        }
                        '}' => depth -= 1,
                        _ => {}
                    }
                }
                if (opened && depth <= 0) || (!opened && code.trim_end().ends_with(';')) {
                    break;
                }
            }
            continue;
        }
        out.push((n + 1, code));
    }
    out
}

/// Every forbidden use in `src` (the file `name`) that no [`ALLOWED`] entry
/// covers, as messages; and how many lines each allow entry matched.
fn scan(name: &str, src: &str, allow_hits: &mut [usize]) -> Vec<String> {
    let mut bad = Vec::new();
    for (n, code) in production_lines(src) {
        let Some(word) = forbidden_word(&code) else { continue };
        let allowed = ALLOWED
            .iter()
            .position(|(file, needle)| *file == name && code.contains(needle));
        match allowed {
            Some(i) => allow_hits[i] += 1,
            None => bad.push(format!("{name}:{n}: `{word}` in a tick path: {}", code.trim())),
        }
    }
    bad
}

fn src_dir() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src")
}

/// What the lint covers: [`TICK_PATH_FILES`] plus every `sim_*` and `*_ai`
/// module in `src/`, sorted.
fn covered_files() -> Vec<String> {
    let mut files: Vec<String> = TICK_PATH_FILES.iter().map(|s| s.to_string()).collect();
    for entry in std::fs::read_dir(src_dir()).expect("read src/") {
        let name = entry.expect("dir entry").file_name().to_string_lossy().into_owned();
        // `sim_*_tests.rs` are `#[cfg(test)] #[path]` test modules.
        let sim_phase = name.starts_with("sim_") && name.ends_with(".rs") && !name.ends_with("_tests.rs");
        if sim_phase || name.ends_with("_ai.rs") {
            files.push(name);
        }
    }
    files.sort();
    files.dedup();
    files
}

#[test]
fn no_wall_clock_or_os_randomness_in_tick_paths() {
    let dir = src_dir();
    let files = covered_files();
    eprintln!("tick determinism lint covers {} files: {}", files.len(), files.join(" "));
    let mut allow_hits = vec![0usize; ALLOWED.len()];
    let mut bad = Vec::new();
    for name in &files {
        let src = std::fs::read_to_string(dir.join(name))
            .unwrap_or_else(|e| panic!("tick-path file {name} unreadable: {e}"));
        bad.extend(scan(name, &src, &mut allow_hits));
    }
    assert!(
        bad.is_empty(),
        "wall clock / OS randomness in a tick path (Spec 01 §4.1.4 tick determinism). \
         Derive it from the tick counter, the seed and positions instead, or — if it can \
         never change an outcome — add it to ALLOWED with the reason:\n{}",
        bad.join("\n")
    );
    for (i, hits) in allow_hits.iter().enumerate() {
        assert_eq!(
            *hits, 1,
            "ALLOWED entry {:?} matched {hits} lines, not 1: update or remove it",
            ALLOWED[i]
        );
    }
}

/// The globs really do find what they are there for.
#[test]
fn the_tick_lint_lists_the_species_and_sim_phases() {
    let files = covered_files();
    for name in ["bear_ai.rs", "bee_ai.rs", "goat_ai.rs", "horse_ai.rs", "hyena_ai.rs", "mob_ai.rs", "rabbit_ai.rs", "species_ai.rs", "squid_ai.rs", "sim_clock.rs", "sim_machines.rs", "sim_mobs.rs", "sim_death.rs"] {
        assert!(files.iter().any(|f| f == name), "{name} is not covered: {files:?}");
    }
    assert!(!files.iter().any(|f| f.ends_with("_tests.rs")), "{files:?}");
}

/// Tier 3 S1 — every production file of `places/` is on the list by name: a new one that
/// is not fails here rather than going unscanned (the lint does not recurse).
#[test]
fn every_production_file_of_places_is_covered() {
    let files = covered_files();
    for entry in std::fs::read_dir(src_dir().join("places")).expect("read src/places") {
        let name = entry.expect("dir entry").file_name().to_string_lossy().into_owned();
        if name.starts_with("tests") || !name.ends_with(".rs") {
            continue;
        }
        let path = format!("places/{name}");
        assert!(files.contains(&path), "{path} is not covered by the tick determinism lint");
    }
}

/// Tier 3 S2 (T §7.2, §7.3) — the files that decide the deeds Gave and Feasted and the Welcome are
/// on the list: a Strict guest's Shelf commit, a joiner's Feast and the shares every Feast hands
/// out, and the two paths a joiner's Welcome is served on.
#[test]
fn the_deed_paths_are_covered() {
    let files = covered_files();
    for name in ["hosted_server/strict_container.rs", "hosted_server/feast.rs", "feast.rs", "hosted_server/hearth_view.rs", "hosted_server/strict_item.rs"] {
        assert!(files.iter().any(|f| f == name), "{name} is not covered by the tick determinism lint: {files:?}");
    }
}

/// The scanner itself: a new use is caught, comments and test items are not.
#[test]
fn the_tick_lint_catches_a_new_clock_and_skips_tests_and_comments() {
    let src = "\
fn tick(&mut self) {
    // Instant::now() in a comment is fine
    let t = std::time::Instant::now();
}
#[cfg(test)]
mod tests {
    fn bench() { let t = std::time::Instant::now(); }
}
fn after() { let mut b = [0u8; 4]; getrandom::fill(&mut b).unwrap(); }
fn instantly() { let Instantaneous = 1; }
";
    let mut hits = vec![0usize; ALLOWED.len()];
    let bad = scan("server.rs", src, &mut hits);
    assert_eq!(bad.len(), 2, "{bad:?}");
    assert!(bad[0].starts_with("server.rs:3:"), "{bad:?}");
    assert!(bad[1].starts_with("server.rs:9:"), "{bad:?}");
}
