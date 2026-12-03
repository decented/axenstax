//! `/import <path>` (#10) — import a Minecraft `.schem` (Sponge) schematic from
//! a file into the plan registry, ready to use with `/buildguide <name>`. The
//! plan name is the file stem. Native-only (reads the filesystem); the in-page
//! file-picker for WASM is a follow-up.
//!
//! Builder aid (`OpLevel::None`, not a cheat) — it only adds a blueprint.

use crate::commands::dispatch::{CommandContext, CommandResult};
use crate::commands::registry::{Command, OpLevel};

pub struct ImportSchemCommand;

impl Command for ImportSchemCommand {
    fn name(&self) -> &'static str {
        "import"
    }
    fn aliases(&self) -> &'static [&'static str] {
        &["importschem"]
    }
    fn help(&self) -> &'static str {
        "Import a Minecraft .schem into the blueprint registry"
    }
    fn usage(&self) -> &'static str {
        "/import <path-to.schem>"
    }
    fn min_op_level(&self) -> OpLevel {
        OpLevel::None
    }

    fn execute(&self, ctx: &mut CommandContext, args: &[String]) -> CommandResult {
        if args.is_empty() {
            let m = "usage: /import <path-to.schem>".to_string();
            ctx.error(m.clone());
            return CommandResult::Error(m);
        }
        let path = args.join(" ");

        #[cfg(target_arch = "wasm32")]
        {
            let _ = path;
            let m = "Schematic import is native-only for now.".to_string();
            ctx.error(m.clone());
            CommandResult::Error(m)
        }

        #[cfg(not(target_arch = "wasm32"))]
        {
            import_at(ctx, &path, &crate::admin::AdminPaths::for_this_machine())
        }
    }
}

/// `/import <path>` against the household at `paths` (this machine's, from [`ImportSchemCommand::execute`]):
/// Tier 3 S11 H3b-2 (decision 10) — "Bring Plans in" is asked first, for the seat that typed it.
#[cfg(not(target_arch = "wasm32"))]
fn import_at(ctx: &mut CommandContext, path: &str, paths: &crate::admin::AdminPaths) -> CommandResult {
    let plans_in = crate::plan_file_action::plans_in_at(ctx.player_idx, paths);
    import_if(ctx, path, plans_in)
}

/// `/import <path>` once "Bring Plans in" has answered `plans_in` for the seat that typed it (Tier 3 S11
/// H3b-2, decision 10): refused before the file is opened, so a denied import reads nothing.
#[cfg(not(target_arch = "wasm32"))]
fn import_if(ctx: &mut CommandContext, path: &str, plans_in: Result<(), &'static str>) -> CommandResult {
    if let Err(why) = plans_in {
        ctx.error(why.to_string());
        return CommandResult::Error(why.to_string());
    }
    {
        // Tier 3 S11 (T10) — the compressed read is bounded.
        let bytes = match crate::schematic::read_schem_file(std::path::Path::new(&path)) {
            Ok(b) => b,
            Err(e) => {
                let m = format!("Can't read '{path}': {e}");
                ctx.error(m.clone());
                return CommandResult::Error(m);
            }
        };
        let name = std::path::Path::new(&path)
            .file_stem()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| "imported".to_string());
        match crate::schematic::parse_schem(&bytes, name.clone()) {
            Ok(plan) => {
                let cells = plan.cells.len();
                ctx.world.plan_registry.add(plan);
                ctx.success(format!(
                    "Imported '{name}' ({cells} blocks). Use /buildguide {name}"
                ));
                CommandResult::Success
            }
            Err(e) => {
                let m = format!("Import failed: {e}");
                ctx.error(m.clone());
                CommandResult::Error(m)
            }
        }
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;
    use crate::commands::registry::CommandRegistry;
    use crate::player_slot::PlayerSlot;
    use crate::world::World;
    use std::io::Write;

    /// `/import` as the seat typing it, with "Bring Plans in" answering `plans_in`.
    fn run_if(world: &mut World, path: &std::path::Path, plans_in: Result<(), &'static str>) -> (CommandResult, Vec<String>) {
        let mut t = 0u32;
        let mut s = 4u32;
        let mut creative = false;
        let mut players = vec![PlayerSlot::new(0, glam::Vec3::new(0.0, 70.0, 0.0), 0.5)];
        let mut log = Vec::new();
        let (mut ch, mut ev, mut ps) = (false, false, false);
        let reg = CommandRegistry::new();
        let mut ctx = CommandContext {
            world,
            world_time: &mut t,
            world_time_step: &mut s,
            is_creative: &mut creative,
            play_mode: &mut crate::play_mode::PlayMode::Survival,
            seed: 42,
            world_name: "test",
            players: &mut players,
            player_idx: 0,
            op_level: OpLevel::None,
            current_tick: 0,
            log: &mut log,
            registry: &reg,
            cheats_used_marker: &mut ch,
            ever_creative_marker: &mut ev,
            pure_survival_broken_marker: &mut ps,
        };
        let r = super::import_if(&mut ctx, &path.to_string_lossy(), plans_in);
        (r, log.iter().map(|l| l.text.clone()).collect())
    }

    fn run(world: &mut World, path: &std::path::Path) -> (CommandResult, Vec<String>) {
        run_if(world, path, Ok(()))
    }

    fn named(out: &mut Vec<u8>, tag: u8, name: &str) {
        out.push(tag);
        out.extend_from_slice(&(name.len() as u16).to_be_bytes());
        out.extend_from_slice(name.as_bytes());
    }

    /// A gzipped Sponge v2 `.schem`: `w` x `h` x `l`, a stone-only palette, and `blocks` indices of 0.
    fn schem(w: i16, h: i16, l: i16, blocks: usize) -> Vec<u8> {
        schem_with(w, h, l, &vec![0u8; blocks])
    }

    /// As [`schem`], with `data` as the `BlockData` bytes.
    fn schem_with(w: i16, h: i16, l: i16, data: &[u8]) -> Vec<u8> {
        let mut nbt = Vec::new();
        named(&mut nbt, 10, "Schematic");
        for (k, v) in [("Width", w), ("Height", h), ("Length", l)] {
            named(&mut nbt, 2, k);
            nbt.extend_from_slice(&v.to_be_bytes());
        }
        named(&mut nbt, 10, "Palette");
        named(&mut nbt, 3, "minecraft:stone");
        nbt.extend_from_slice(&0i32.to_be_bytes());
        nbt.push(0);
        named(&mut nbt, 7, "BlockData");
        nbt.extend_from_slice(&(data.len() as i32).to_be_bytes());
        nbt.extend_from_slice(data);
        nbt.push(0);
        let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
        gz.write_all(&nbt).unwrap();
        gz.finish().unwrap()
    }

    fn file(dir: &std::path::Path, name: &str, bytes: &[u8]) -> std::path::PathBuf {
        let p = dir.join(name);
        std::fs::write(&p, bytes).unwrap();
        p
    }

    /// T10 — `/import` refuses a schematic whose declared size passes the Plan bounds (32 a side), or whose
    /// block data does not hold exactly one index per declared cell, before it allocates the schematic's body;
    /// a compressed file past its bound is refused unread; a good one is imported as a sound Plan.
    #[test]
    fn the_import_command_refuses_a_schematic_past_the_plan_bounds_or_its_volume_before_allocating() {
        let dir = std::env::temp_dir().join(format!("axenstax-import-t10-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut world = World::new();
        let allocations = || crate::schematic::BODY_ALLOCATIONS.with(|c| c.get());
        let refused = [
            ("wide.schem", schem(33, 1, 1, 33), "too large"),
            ("short.schem", schem(2, 2, 2, 7), "holds 7 blocks"),
            ("long.schem", schem(2, 2, 2, 9), "holds 9 blocks"),
            ("lying.schem", schem(32, 32, 32, 1), "holds 1 blocks"),
        ];
        for (name, bytes, why) in refused {
            let before = allocations();
            let (r, log) = run(&mut world, &file(&dir, name, &bytes));
            assert!(matches!(r, CommandResult::Error(ref m) if m.contains(why)), "{name}: {r:?} {log:?}");
            assert_eq!(allocations(), before, "{name}: refused on its header, before the body was allocated");
            assert!(world.plan_registry.find_by_plan_name(name.trim_end_matches(".schem")).is_none(), "{name}: nothing added");
        }
        // Past the compressed bound: refused unread (the bytes need not even be gzip).
        let big = file(&dir, "big.schem", &vec![0u8; crate::schematic::MAX_SCHEM_FILE_BYTES as usize + 1]);
        let (r, _) = run(&mut world, &big);
        assert!(matches!(r, CommandResult::Error(ref m) if m.contains("larger than")), "{r:?}");
        // A good one, at the bound of 32 a side.
        let before = allocations();
        let (r, log) = run(&mut world, &file(&dir, "cube.schem", &schem(32, 32, 32, 32 * 32 * 32)));
        assert!(matches!(r, CommandResult::Success), "{r:?} {log:?}");
        assert_eq!(allocations(), before + 1);
        let plan = &world.plan_registry.find_by_plan_name("cube").expect("imported").plan;
        assert!(crate::plan_wash::is_sound(plan, crate::plan_wash::blocks()));
        assert_eq!(plan.cells.len(), 32 * 32 * 32);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// S11b G1, S11-12 (T10) — block data holding the declared count of indices and then one index that never
    /// ends (every byte after them has its continue bit set) is refused on the stream, before the body is
    /// allocated: the unterminated index counts as one more than the volume.
    #[test]
    fn the_import_command_refuses_block_data_ending_inside_an_index_before_allocating() {
        let dir = std::env::temp_dir().join(format!("axenstax-import-t10-tail-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut world = World::new();
        let allocations = || crate::schematic::BODY_ALLOCATIONS.with(|c| c.get());
        let mut data = vec![0u8; 8];
        data.extend(std::iter::repeat_n(0x80u8, 200_000));
        let before = allocations();
        let (r, log) = run(&mut world, &file(&dir, "tail.schem", &schem_with(2, 2, 2, &data)));
        // S11b G3b (S11-12): refused as unfinished, before any count.
        assert!(matches!(r, CommandResult::Error(ref m) if m.contains("ends inside a block")), "{r:?} {log:?}");
        assert_eq!(allocations(), before, "refused on the stream, before the body was allocated");
        assert!(world.plan_registry.find_by_plan_name("tail").is_none(), "nothing added");
        // The same count, every index ended: imported.
        let (r, log) = run(&mut world, &file(&dir, "ended.schem", &schem_with(2, 2, 2, &[0u8; 8])));
        assert!(matches!(r, CommandResult::Success), "{r:?} {log:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// S11b G3b (S11-12) — seven whole indices and an eighth the block data ends inside, for an eight-cell
    /// schematic: the count matches the volume, but the last index is unfinished, so the import is refused on
    /// the stream, before the body is allocated (it was imported with seven blocks).
    #[test]
    fn the_import_command_refuses_an_unfinished_index_that_brings_the_count_to_the_volume() {
        let dir = std::env::temp_dir().join(format!("axenstax-import-t10-short-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut world = World::new();
        let allocations = || crate::schematic::BODY_ALLOCATIONS.with(|c| c.get());
        let mut data = vec![0u8; 7];
        data.push(0x80);
        let before = allocations();
        let (r, log) = run(&mut world, &file(&dir, "short.schem", &schem_with(2, 2, 2, &data)));
        assert!(matches!(r, CommandResult::Error(ref m) if m.contains("ends inside a block")), "{r:?} {log:?}");
        assert_eq!(allocations(), before, "refused on the stream, before the body was allocated");
        assert!(world.plan_registry.find_by_plan_name("short").is_none(), "nothing added");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Ruling R-H3b2-3, review M2 — the real `/import` path: the command asks "Bring Plans in" for the seat
    /// that typed it (`import_at`, which `execute` calls with this machine's household; here a household on a
    /// temporary root) before it reads. Seat 0 plays as the persona signed in, another seat as none: the limit
    /// off for that persona refuses seat 0 and not seat 1; off machine-wide, it refuses seat 1 too; refused,
    /// the command says the limit's words and the file is never opened. Lifted, seat 0 imports.
    #[test]
    fn the_import_command_is_refused_when_bring_plans_in_is_off() {
        use crate::admin::test_rig::Rig;
        use crate::admin::Body;
        use crate::capability::Limit;
        use crate::plan_file_action::NO_PLANS_IN;
        let dir = std::env::temp_dir().join(format!("axenstax-import-execute-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let reads = || crate::schematic::SCHEM_FILE_READS.with(|c| c.get());
        let mut world = World::new();
        let mut rig = Rig::new("s11-import-execute");
        let typed = |world: &mut World, seat: usize, name: &str, paths: &crate::admin::AdminPaths| {
            let good = file(&dir, &format!("{name}.schem"), &schem(2, 1, 1, 2));
            let (mut t, mut st, mut creative) = (0u32, 4u32, false);
            let mut players = vec![
                PlayerSlot::new(0, glam::Vec3::new(0.0, 70.0, 0.0), 0.5),
                PlayerSlot::new(1, glam::Vec3::new(2.0, 70.0, 0.0), 0.5),
            ];
            let mut log = Vec::new();
            let (mut ch, mut ev, mut ps) = (false, false, false);
            let reg = CommandRegistry::new();
            let mut ctx = CommandContext {
                world,
                world_time: &mut t,
                world_time_step: &mut st,
                is_creative: &mut creative,
                play_mode: &mut crate::play_mode::PlayMode::Survival,
                seed: 42,
                world_name: "test",
                players: &mut players,
                player_idx: seat,
                op_level: OpLevel::None,
                current_tick: 0,
                log: &mut log,
                registry: &reg,
                cheats_used_marker: &mut ch,
                ever_creative_marker: &mut ev,
                pure_survival_broken_marker: &mut ps,
            };
            let r = super::import_at(&mut ctx, &good.to_string_lossy(), paths);
            (r, log.iter().map(|l| l.text.clone()).collect::<Vec<_>>())
        };
        let refused = |world: &mut World, seat: usize, name: &str, paths: &crate::admin::AdminPaths, why: &str| {
            let before = reads();
            let (r, log) = typed(world, seat, name, paths);
            assert!(matches!(r, CommandResult::Error(ref m) if m == NO_PLANS_IN), "{why}: {r:?}");
            assert!(log.iter().any(|l| l == NO_PLANS_IN), "{why}: {log:?}");
            assert_eq!(reads(), before, "{why}: refused before the file was read");
            assert!(world.plan_registry.find_by_plan_name(name).is_none(), "{why}: nothing added");
        };
        let imported = |world: &mut World, seat: usize, name: &str, paths: &crate::admin::AdminPaths, why: &str| {
            let before = reads();
            let (r, log) = typed(world, seat, name, paths);
            assert!(matches!(r, CommandResult::Success), "{why}: {r:?} {log:?}");
            assert_eq!(reads(), before + 1, "{why}: the file is read once");
            assert!(world.plan_registry.find_by_plan_name(name).is_some(), "{why}: imported");
        };

        let admin = nostr::Keys::generate();
        rig.claim(&admin).unwrap();
        let child = nostr::Keys::generate().public_key();
        crate::save::with_signed_in_persona(Some(&child.to_hex()), || {
            let paths = rig.paths.clone();
            rig.add(&admin, Body::Limits { subject: Some(child), off: [Limit::PlansIn].into(), guests: None }).unwrap();
            refused(&mut world, 0, "shed0", &paths, "off for seat 0's persona");
            imported(&mut world, 1, "shed1", &paths, "seat 1 plays as no persona, which the limit does not name");
            rig.add(&admin, Body::Limits { subject: None, off: [Limit::PlansIn].into(), guests: None }).unwrap();
            refused(&mut world, 1, "shed2", &paths, "off machine-wide");
            rig.add(&admin, Body::Limits { subject: None, off: Default::default(), guests: None }).unwrap();
            rig.add(&admin, Body::Limits { subject: Some(child), off: Default::default(), guests: None }).unwrap();
            imported(&mut world, 0, "shed3", &paths, "lifted");
        });
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Decision 10 — `/import` obeys "Bring Plans in", asked before it reads: with the limit off for the seat's
    /// persona (or machine-wide, for a seat with none) the command is refused with the limit's own line, the
    /// file is never opened (the read counter does not move) and nothing is added; "send Plans out" being off
    /// does not stop it (the two are independent); allowed, the same file imports.
    #[test]
    fn the_import_command_obeys_bring_plans_in_and_reads_nothing_when_denied() {
        use crate::admin::test_rig::Rig;
        use crate::admin::Body;
        use crate::capability::Limit;
        use crate::plan_file_action::{plans_in, NO_PLANS_IN};
        let dir = std::env::temp_dir().join(format!("axenstax-import-plans-in-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let good = file(&dir, "hut.schem", &schem(2, 1, 1, 2));
        let reads = || crate::schematic::SCHEM_FILE_READS.with(|c| c.get());
        let mut rig = Rig::new("h3b2-import-plans-in");
        let admin = nostr::Keys::generate();
        rig.claim(&admin).unwrap();
        let child = nostr::Keys::generate().public_key();
        let mut world = World::new();

        // "Send Plans out" off: the import still runs.
        rig.add(&admin, Body::Limits { subject: Some(child), off: [Limit::PlansOut].into(), guests: None }).unwrap();
        assert_eq!(plans_in(rig.store.household(), Some(child)), Ok(()));
        // Bring Plans in off for the child, then machine-wide (a seat with no persona).
        for subject in [Some(child), None] {
            rig.add(&admin, Body::Limits { subject, off: [Limit::PlansIn].into(), guests: None }).unwrap();
            let me = subject;
            let answer = plans_in(rig.store.household(), me);
            assert_eq!(answer, Err(NO_PLANS_IN), "{subject:?}");
            let before = reads();
            let (r, log) = run_if(&mut world, &good, answer);
            assert!(matches!(r, CommandResult::Error(ref m) if m == NO_PLANS_IN), "{r:?}");
            assert!(log.iter().any(|l| l == NO_PLANS_IN), "{log:?}");
            assert_eq!(reads(), before, "{subject:?}: refused before the file was read");
            assert!(world.plan_registry.find_by_plan_name("hut").is_none(), "nothing added");
        }
        // Allowed (the limits lifted): the same file is read and imported.
        rig.add(&admin, Body::Limits { subject: None, off: Default::default(), guests: None }).unwrap();
        rig.add(&admin, Body::Limits { subject: Some(child), off: Default::default(), guests: None }).unwrap();
        let answer = plans_in(rig.store.household(), Some(child));
        assert_eq!(answer, Ok(()));
        let before = reads();
        let (r, log) = run_if(&mut world, &good, answer);
        assert!(matches!(r, CommandResult::Success), "{r:?} {log:?}");
        assert_eq!(reads(), before + 1, "control: the allowed import reads the file");
        assert!(world.plan_registry.find_by_plan_name("hut").is_some());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
