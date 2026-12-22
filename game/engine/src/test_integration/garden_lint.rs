//! Tier 3 S9-6 — `garden_lint` (plan §S9-6, brief): a source lint, built as `socket_lint` is (production code only,
//! read with `tick_determinism_lint::production_lines`, files under `pace_lint::rust_files`).
//!
//! A Great Work's garden counts by growth events, so every place that grows something must tell the garden:
//! 1. each growth write site in [`SITES`] calls its hook (pinned per function): the growth pass's crop step and its
//!    sapling step (the planter taken BEFORE the sapling's cell is cleared, the tree recorded after), bone meal and
//!    fertiliser by hand, a dispenser's bone meal and a joiner's crop accelerator on the authority;
//! 2. any other production function that advances a crop (`next_stage(` / `bonemeal_advance(`) or grows a tree
//!    (`place_tree(`) is a site or on [`EXEMPT`] with its reason, and a stale entry fails.

use super::chunk_record_lint::enclosing_fn;
use super::pace_lint::{rust_files, src_dir, test_files};
use super::tick_determinism_lint::production_lines;

/// The growth write sites: (file, function, the calls it must make).
const SITES: &[(&str, &str, &[&str])] = &[
    ("growth.rs", "advance_crops_blight", &["works::garden::grow_crop("]),
    ("growth.rs", "advance_saplings", &["works::garden::sapling_grows(", "works::garden::tree_grew("]),
    ("dispenser.rs", "realise_order", &["works::garden::grow_crop("]),
    ("game_loop.rs", "update_and_render_frame", &["works::garden::grow_crop("]),
    ("hosted_server.rs", "apply_edit_world", &["works::garden::grow_crop("]),
];

/// Functions that name a growth call but grow nothing in the world: (file, function, why).
const EXEMPT: &[(&str, &str, &str)] = &[
    ("growth.rs", "next_stage", "the crop ladder itself (pure)"),
    ("growth.rs", "bonemeal_advance", "pure: the caller writes through the hook"),
    ("tree_shapes.rs", "place_tree", "the tree shapes themselves (pure)"),
    ("pick_block.rs", "crop_item", "pick-block reads the ladder"),
    ("game_loop/target_readout/field.rs", "reading", "the hoe reads the ladder without editing the world"),
    ("use_edits.rs", "accelerations", "the server's judge of a crop accelerator reads the ladder; apply_edit_world writes"),
    ("use_edits.rs", "on_ladder", "a judge reads the ladder"),
    ("use_edits.rs", "at_or_past", "a judge reads the ladder"),
    ("world.rs", "place_trees", "world-gen trees are no growth"),
    ("works/garden.rs", "is_planting", "the garden's own rule"),
    ("growth.rs", "later_stage", "compares two stages without advancing either"),
    ("growth.rs", "restore", "validates a saved clock against the existing stage"),
    ("growth.rs", "quota", "counts the checks needed to finish this stage"),
    ("growth.rs", "cell_written", "maintains the clock after a block write, without advancing a crop"),
    ("crafting.rs", "break_time_ticks", "checks ripeness for the scythe bonus without growing a crop"),
    ("works/garden.rs", "is_ripe", "the garden's own rule"),
];

/// What marks a function as one that grows something.
const TRIGGERS: &[&str] = &["next_stage(", "bonemeal_advance(", "place_tree("];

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

/// The lint over `files`, with `exempt`: every problem as a message.
fn lint_sources(files: &[(String, String)], exempt: &[(&str, &str, &str)]) -> Vec<String> {
    let mut problems = Vec::new();
    let mut site_seen = vec![false; SITES.len()];
    let mut exempt_seen = vec![false; exempt.len()];
    for (rel, text) in files {
        let code = production_lines(text);
        let naming = |needle: &str| -> Vec<String> {
            code.iter().enumerate().filter(|(_, (_, l))| l.contains(needle)).filter_map(|(i, _)| enclosing_fn(&code, i)).collect()
        };
        for (k, (file, func, calls)) in SITES.iter().enumerate() {
            if file != rel {
                continue;
            }
            if code.iter().any(|(_, l)| l.contains(&format!("fn {func}(")) || l.contains(&format!("fn {func}<"))) {
                site_seen[k] = true;
            }
            for call in calls.iter() {
                if !naming(call).iter().any(|f| f == func) {
                    problems.push(format!("{rel}: the growth site `{func}` no longer calls {call}"));
                }
            }
        }
        let mut growers: Vec<String> = TRIGGERS.iter().flat_map(|t| naming(t)).collect();
        growers.sort();
        growers.dedup();
        for f in growers {
            let site = SITES.iter().any(|(file, func, _)| file == rel && *func == f);
            match exempt.iter().position(|(file, func, _)| file == rel && *func == f) {
                Some(k) => exempt_seen[k] = true,
                None if site => {}
                None => problems.push(format!("{rel}: `{f}` grows something and does not tell the garden (works::garden); add it to SITES or EXEMPT")),
            }
        }
    }
    for (k, seen) in site_seen.iter().enumerate() {
        if !seen {
            problems.push(format!("stale site: {:?}", SITES[k].0));
        }
    }
    for (k, seen) in exempt_seen.iter().enumerate() {
        if !seen {
            problems.push(format!("stale entry: {:?}", exempt[k]));
        }
    }
    problems
}

#[test]
fn the_garden_lint_fails_each_dodge_and_passes_the_tree() {
    let tree = production_tree();
    assert!(tree.len() > 200, "the walk found the source tree");
    let problems = lint_sources(&tree, EXEMPT);
    assert!(problems.is_empty(), "every growth tells the garden (Spec W §3.4):\n{}", problems.join("\n"));
    let with = |rel: &str, edit: &dyn Fn(&str) -> String| -> Vec<String> {
        let files: Vec<(String, String)> = tree.iter().map(|(r, t)| (r.clone(), if r == rel { edit(t) } else { t.clone() })).collect();
        lint_sources(&files, EXEMPT)
    };
    // 1. Each site that stops calling its hook.
    for (rel, from) in [
        ("growth.rs", "crate::works::garden::grow_crop(world, (x, y, z), next, tick);"),
        ("growth.rs", "let planter = crate::works::garden::sapling_grows(world, (x, y, z), tick);"),
        ("growth.rs", "crate::works::garden::tree_grew(world, &dirty[from..], planter, tick);"),
        ("dispenser.rs", "crate::works::garden::grow_crop(ctx.world, (tx, ty, tz), next, ctx.tick);"),
        ("game_loop.rs", "crate::works::garden::grow_crop(&mut self.world, (pos[0], pos[1], pos[2]), next, self.tick_counter);"),
        ("hosted_server.rs", "crate::works::garden::grow_crop(&mut self.server.world, (bc.x, bc.y, bc.z), bc.new_block, self.server.tick_counter);"),
    ] {
        assert!(tree.iter().any(|(r, t)| r == rel && t.contains(from)), "{rel}: the hook call is in the tree: {from}");
        let p = with(rel, &|t| t.replace(from, "let _ = ();"));
        assert!(p.iter().any(|m| m.contains("no longer calls")), "{rel}: {p:?}");
    }
    // 2. A new function that grows a crop, and a stale entry.
    let p = with("dispenser.rs", &|t| format!("{t}\nfn sneaky(world: &mut World) {{\n    let _ = crate::growth::next_stage(0);\n}}\n"));
    assert!(p.iter().any(|m| m.contains("`sneaky` grows something")), "{p:?}");
    let mut stale = EXEMPT.to_vec();
    stale.push(("fire.rs", "no_such_fn", "gone"));
    assert!(lint_sources(&tree, &stale).iter().any(|m| m.contains("stale entry")));
}
