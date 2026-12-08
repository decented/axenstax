//! Tier 3 S9-3 — the works phase (`SimSystem::Works`, plan §S9-3): one function every authority path calls once
//! every [`STEP_TICKS`] ticks of the world's counter, for a world with a pace, outside Creative, and never in a
//! `--no-lend` process.
//!
//! Where it runs, so the same things have happened before it on every path:
//! - the authority (a dedicated server, a Keep's world, and a lending host or `--solo-hosted` inside the authority
//!   window): in `GameServer::tick`, right after the Places phase and before the mob simulation;
//! - standalone: in `GameState::tick`, right after the falling-blocks, fluids and machines block (every 4th tick,
//!   and 20 is a multiple of 4), before bloom, mob AI and the death sweep.
//!
//! So on a works beat this tick's falling blocks, machines, player physics and Places phase come first, and the
//! mobs and the death sweep after (`the_works_phase_runs_after_..._on_standalone_lent_and_dedicated`).
//!
//! In S9-3 the phase holds one rule, the backstop for a stone gone by a path that did not tell the table (the
//! funnel, `World::set_block`, tells it for every write): a Work is dropped only on evidence, its stone's own
//! section resident (live, or in the evicted store, which block reads see through) and holding no Foundation Stone
//! ([`stone_gone`]). An absent section is no evidence, whatever else of the column is resident. Later steps add theirs (S9-4 the Build pass, S9-5 hands, S9-6 the garden, S9-7
//! the Raise, [`run_with`], which takes the local seats' bodies). Idle cost: one `is_empty`.

use crate::world::World;

/// The phase's cadence, the Places system's.
pub const STEP_TICKS: u64 = crate::places::step::STEP_TICKS;

/// Is this tick one of the works phase's?
pub const fn is_step_tick(tick_counter: u64) -> bool {
    tick_counter.is_multiple_of(STEP_TICKS)
}

/// Should the works phase run on this world at all (the caller adds the beat and its `SimSystem::Works` gate)?
/// A world with a pace, not Creative, and Works awake (not `--no-lend`).
pub fn runs_here(world: &World) -> bool {
    world.pace != 0 && !world.places.creative && !super::pick::asleep()
}

/// One run of the works phase on `world`, the authority's. Call it on [`is_step_tick`] ticks only, where
/// [`runs_here`] says so.
pub fn run(world: &mut World, tick_counter: u64) {
    let _ = run_with(world, tick_counter, &[]);
}

/// [`run`] with the local seats' bodies the Raise reads (S9-7), returning the cells a raising wrote: the authority
/// pushes them as block changes (`pending_block_changes`), standalone remeshes them.
pub fn run_with(world: &mut World, tick_counter: u64, bodies: &[super::raise::SeatBody]) -> Vec<crate::places::state::Cell> {
    if world.works.is_empty() {
        return Vec::new();
    }
    let gone: Vec<crate::places::state::Cell> = world
        .works
        .iter()
        .map(|w| w.stone)
        .filter(|&c| stone_gone(world, c))
        .collect();
    for c in gone {
        super::pick::stone_cleared(world, c);
    }
    // S9-4 — the Build step scan (its budget is world-wide).
    super::build::scan_beat(world, tick_counter);
    // S9-5 — villager hands, and a Keystones step whose sockets are all set.
    super::sockets::beat(world, tick_counter);
    // S9-6 — the garden's recheck, and a Grown step whose set is complete.
    super::garden::beat(world, tick_counter);
    // S9-7 — the Raise: holds counted after this beat's hands (`sockets::beat` above), and raising day.
    super::raise::beat(world, tick_counter, bodies)
}

/// Is the stone at `c` gone, on evidence (fix round, review minor)? Its own section must be resident, live or evicted
/// (`World::chunk_for_block_read`), and hold something other than a Foundation Stone at the cell. A wholly absent
/// column, or a column where only another section is resident, says nothing: the row stays (a load's `reconcile`
/// judges it against the final layout).
fn stone_gone(world: &World, c: crate::places::state::Cell) -> bool {
    let (cx, cy, cz) = World::block_to_chunk(c.0, c.1, c.2);
    world.chunk_for_block_read(cx, cy, cz).is_some() && world.get_block(c.0, c.1, c.2) != crate::block::WORK_STONE
}
