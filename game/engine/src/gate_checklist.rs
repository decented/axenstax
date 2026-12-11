//! Rail polish (spec B §5.6) — telling a player why the Gate does not take them, in words a child can act on.
//!
//! **The arch window's checklist** ([`layout_checks`]): when an arch carries no line because it is not laid out,
//! its window lists what the layout needs, each part ticked or crossed, by the same rules as
//! `gates::layout_of` (the arch on top, two empty cells under it, a track buffer that ends there, solid posts
//! both sides, a straight level run-up of `gates::RUN_UP_CELLS` track cells, the Signal Lamp beside the last).
//! Every part ticked is exactly `layout_of` saying yes (the tests hold the two to it).
//!
//! **A ride started part-way** ([`RideWatch`]): a ridden cart that rolls into a working arch's buffer without the
//! whole run-up behind it goes through the arch and nothing happens. Each seat's own client watches the cells its
//! cart rolls over (a local seat's cart from its own ECS; a joiner's from the authority's latest word on the
//! mirrored cart) and counts the run-up as `cart::tick_carts` does, so the rider is told
//! [`START_FROM_THE_LAMP`]. No packet carries it: a joiner already knows the working arches (packet 83) and
//! sees its own cart move.

// The arch window (native only) draws the checklist; the web build reads only the ride note.
#![cfg_attr(target_arch = "wasm32", allow(dead_code))]

use crate::block;
use crate::gates::{self, Cell, Layout};
use crate::world::World;

/// The arch window's heading over the checklist.
pub const NEEDS: &str = "This arch needs:";

/// One part of an arch's layout (and, last, its line).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Need {
    /// The Gate Arch block on top.
    Arch,
    /// The two cells under it empty.
    ClearUnder,
    /// A cell of track under those, with one flat track neighbour only, so a cart stops there.
    Buffer,
    /// A column of full solid blocks each side of the track, from the track up to the arch's row.
    Posts,
    /// At least `gates::RUN_UP_CELLS` straight, level track cells leading out of the buffer.
    RunUp,
    /// A Signal Lamp beside the run-up's last cell.
    Lamp,
    /// A contact chosen for the line (asked by the arch window, not the layout).
    Contact,
}

impl Need {
    /// What the arch window says for this part.
    pub const fn label(self) -> &'static str {
        match self {
            Need::Arch => "A Gate Arch on top",
            Need::ClearUnder => "Two empty spaces under the arch",
            Need::Buffer => "Track under those, ending there",
            Need::Posts => "Solid blocks up both sides",
            Need::RunUp => "16 straight, flat track pieces leading out",
            Need::Lamp => "A Signal Lamp beside the last track piece",
            Need::Contact => "A contact chosen for the line",
        }
    }
}

/// One line of the checklist: the part, and whether it is there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Check {
    pub need: Need,
    pub ok: bool,
}

/// How far along a run-up the checklist follows the track (`layout_of` follows it to its end).
const FOLLOW_CAP: i32 = 1024;

/// The six layout parts of the arch at `keystone`, in the order a player builds them. All six `ok` exactly when
/// `gates::layout_of` finds a layout. Which way the run-up leaves: the buffer's one track neighbour when it
/// has one, else the side with the longest straight track (so the run-up and lamp are judged even before the
/// buffer is right).
pub fn layout_checks(world: &World, keystone: Cell) -> Vec<Check> {
    let at = |c: Cell| world.get_block(c.0, c.1, c.2);
    let buffer = gates::buffer_of(keystone);
    let (bx, by, bz) = buffer;
    let clear = (1..gates::KEYSTONE_ABOVE_BUFFER).all(|dy| at((bx, by + dy, bz)) == block::AIR);
    let links: Vec<Cell> =
        if at(buffer) == crate::rail::TRACK { gates::track_links(world, buffer).collect() } else { Vec::new() };
    let terminus = links.len() == 1 && links[0].1 == by;
    let out = if terminus {
        Some((links[0].0 - bx, links[0].2 - bz))
    } else {
        [(1, 0), (-1, 0), (0, 1), (0, -1)]
            .into_iter()
            .filter(|&(dx, dz)| at((bx + dx, by, bz + dz)) == crate::rail::TRACK)
            .max_by_key(|&o| follow(world, buffer, o))
    };
    let (run, lamp) = out.map_or((0, false), |o| follow(world, buffer, o));
    let posts_across = |(ax, az): (i32, i32)| {
        [1, -1].into_iter().all(|side| {
            (0..=gates::KEYSTONE_ABOVE_BUFFER).all(|dy| gates::full_solid(world, (bx + ax * side, by + dy, bz + az * side)))
        })
    };
    let posts = match out {
        Some((dx, dz)) => posts_across((dz, dx)),
        None => posts_across((1, 0)) || posts_across((0, 1)),
    };
    vec![
        Check { need: Need::Arch, ok: at(keystone) == block::GATE_ARCH },
        Check { need: Need::ClearUnder, ok: clear },
        Check { need: Need::Buffer, ok: terminus },
        Check { need: Need::Posts, ok: posts },
        Check { need: Need::RunUp, ok: run >= gates::RUN_UP_CELLS as i32 },
        Check { need: Need::Lamp, ok: lamp },
    ]
}

/// `layout_of`'s run-up walk from `buffer` along `out`: how many straight level track cells lead out (to the
/// lamp's cell when the lamp is found), and whether the Signal Lamp stands beside one at least
/// `gates::RUN_UP_CELLS` out.
fn follow(world: &World, buffer: Cell, out: (i32, i32)) -> (i32, bool) {
    let at = |c: Cell| world.get_block(c.0, c.1, c.2);
    let (bx, by, bz) = buffer;
    let across = (out.1, out.0);
    let cell = |k: i32| (bx + out.0 * k, by, bz + out.1 * k);
    let lamp_beside =
        |c: Cell| [1, -1].into_iter().any(|side| at((c.0 + across.0 * side, c.1, c.2 + across.1 * side)) == block::SIGNAL_LAMP);
    let mut straight = 0;
    for k in 1..=FOLLOW_CAP {
        let here = cell(k);
        if at(here) != crate::rail::TRACK {
            break;
        }
        if k >= gates::RUN_UP_CELLS as i32 && lamp_beside(here) {
            return (k, true);
        }
        let (before, after) = (cell(k - 1), cell(k + 1));
        if gates::track_links(world, here).any(|n| n != before && n != after) {
            break;
        }
        straight = k;
    }
    (straight, false)
}

/// What a rider is told when their cart rolls into a working arch without the whole run-up behind it.
pub const START_FROM_THE_LAMP: &str = "Start from the lamp to ride the line.";

/// What a rider is told when the Gate's arrival cart has stopped with them in it (`cart::HoldsRider`).
pub const HOP_OFF: &str = "Jump to get out of the cart.";

/// What a seat's [`RideWatch`] noticed this step.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RideNote {
    /// The cart rolled into a working arch's buffer with too short a run: [`START_FROM_THE_LAMP`].
    StartFromTheLamp,
    /// The cart has stopped with the rider still in it: [`HOP_OFF`].
    StoppedSeated,
}

/// How many ticks a ridden cart must not move before its rider is told how to get out (half a second).
pub const STILL_TICKS: u32 = 10;

/// How many cells short of the lamp a ride may first be seen and still count as started from it.
pub const LAMP_SLACK: i32 = 2;

/// One seat's watch on the cart it rides, kept by its own client (module doc). Fresh for each ride.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RideWatch {
    /// Which ride (the client's own key for the cart: a local entity, or a joiner's mirrored id).
    ride: Option<u64>,
    /// Where the cart was last seen, and its cell.
    last: Option<(glam::Vec3, Cell)>,
    /// The run-up counted so far, as `cart::tick_carts` counts it.
    count: u32,
    /// Ticks the cart has not moved.
    still: u32,
}

impl RideWatch {
    /// The seat rides nothing: the next ride starts afresh.
    pub fn clear(&mut self) {
        *self = Self::default();
    }

    /// The seat's cart `ride` is at `pos` this tick (a local cart's own position, or the authority's latest
    /// word on a mirrored one), with `layouts` the working arches' layouts the client knows. A hop to another
    /// cell counts against the arch whose run-up it moves in on (as the trigger does); a hop into that arch's
    /// buffer with fewer than `gates::RUN_UP_CELLS` counted is [`RideNote::StartFromTheLamp`]. A ride first seen
    /// within [`LAMP_SLACK`] cells of a lamp is taken to have started there (a joiner hears of its seat a tick or
    /// two after the cart sets off). A cart that has not moved for [`STILL_TICKS`] while it `holds` its rider
    /// (the caller's word: `cart::HoldsRider` on a local cart) is [`RideNote::StoppedSeated`], once a stop.
    pub fn step(&mut self, ride: u64, pos: glam::Vec3, holds: bool, layouts: &[Layout]) -> Option<RideNote> {
        let at = (pos.x.floor() as i32, pos.y.floor() as i32, pos.z.floor() as i32);
        if self.ride != Some(ride) {
            let credit = layouts
                .iter()
                .find_map(|g| g.run_up_index(at).filter(|&k| k + LAMP_SLACK >= g.cells).map(|k| (g.cells - k) as u32))
                .unwrap_or(0);
            *self = Self { ride: Some(ride), last: Some((pos, at)), count: credit, ..Self::default() };
            return None;
        }
        let (last_pos, from) = self.last.replace((pos, at)).unwrap_or((pos, at));
        let mut note = None;
        if from != at {
            match layouts.iter().find(|g| g.count_after_hop(1, from, at) > 0) {
                Some(gate) => {
                    self.count = gate.count_after_hop(self.count, from, at);
                    if gate.enters_buffer(from, at) && self.count < gates::RUN_UP_CELLS {
                        note = Some(RideNote::StartFromTheLamp);
                    }
                }
                None => self.count = 0,
            }
        }
        if pos != last_pos || !holds {
            self.still = 0;
        } else if self.still < STILL_TICKS {
            self.still += 1;
            if self.still == STILL_TICKS {
                // A stop starts the run-up count again (as the trigger's does).
                self.count = 0;
                note = note.or(Some(RideNote::StoppedSeated));
            }
        }
        note
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BUFFER: Cell = (0, 70, 0);

    /// The checklist's layout parts, in order, as booleans.
    fn oks(w: &World, keystone: Cell) -> Vec<bool> {
        layout_checks(w, keystone).iter().map(|c| c.ok).collect()
    }

    /// Every part ticked exactly when `layout_of` says yes, and the parts named by `missing` crossed.
    fn expect(w: &World, keystone: Cell, missing: &[Need], what: &str) {
        let checks = layout_checks(w, keystone);
        let crossed: Vec<Need> = checks.iter().filter(|c| !c.ok).map(|c| c.need).collect();
        assert_eq!(crossed, missing, "{what}: {checks:?}");
        assert_eq!(gates::layout_of(w, keystone).is_some(), missing.is_empty(), "{what}: the checklist agrees with layout_of");
    }

    #[test]
    fn a_laid_out_arch_ticks_every_part() {
        let mut w = World::new();
        let keystone = crate::test_integration::gate_join::build_arch(&mut w, BUFFER);
        assert_eq!(oks(&w, keystone), vec![true; 6]);
        expect(&w, keystone, &[], "the rig");
    }

    #[test]
    fn each_part_missing_is_crossed_alone() {
        type Break = fn(&mut World);
        let cases: [(&str, Break, &[Need]); 9] = [
            ("the arch gone", |w| w.set_block(0, 73, 0, block::STONE), &[Need::Arch]),
            ("a block under the arch", |w| w.set_block(0, 72, 0, block::STONE), &[Need::ClearUnder]),
            ("water under the arch", |w| w.set_block(0, 71, 0, block::WATER), &[Need::ClearUnder]),
            ("a branch off the buffer", |w| w.set_block(0, 70, 1, crate::rail::TRACK), &[Need::Buffer]),
            ("a post short", |w| w.set_block(1, 72, 0, block::AIR), &[Need::Posts]),
            ("a slab in a post", |w| w.set_block(-1, 71, 0, block::STONE_SLAB), &[Need::Posts]),
            ("the run-up short", |w| w.set_block(0, 70, -16, block::AIR), &[Need::RunUp, Need::Lamp]),
            ("the lamp gone", |w| w.set_block(1, 70, -16, block::STONE), &[Need::Lamp]),
            ("a bend in the run-up", |w| w.set_block(1, 70, -8, crate::rail::TRACK), &[Need::RunUp, Need::Lamp]),
        ];
        for (what, brk, missing) in cases {
            let mut w = World::new();
            let keystone = crate::test_integration::gate_join::build_arch(&mut w, BUFFER);
            brk(&mut w);
            expect(&w, keystone, missing, what);
        }
    }

    #[test]
    fn no_buffer_still_judges_the_run_up_beside_it() {
        let mut w = World::new();
        let keystone = crate::test_integration::gate_join::build_arch(&mut w, BUFFER);
        w.set_block(0, 70, 0, block::AIR);
        expect(&w, keystone, &[Need::Buffer], "the buffer track gone: the run-up and lamp are still seen");
        let mut w = World::new();
        let keystone = crate::test_integration::gate_join::build_arch(&mut w, BUFFER);
        for k in 0..=16 {
            w.set_block(0, 70, -k, block::AIR);
        }
        w.set_block(1, 70, -16, block::AIR);
        expect(&w, keystone, &[Need::Buffer, Need::RunUp, Need::Lamp], "an arch with posts and no track yet");
    }

    #[test]
    fn a_longer_run_up_counts_to_its_lamp() {
        let mut w = World::new();
        let keystone = crate::test_integration::gate_join::build_arch(&mut w, BUFFER);
        w.set_block(1, 70, -16, block::AIR);
        for k in 17..=20 {
            w.set_block(0, 69, -k, block::STONE);
            w.set_block(0, 70, -k, crate::rail::TRACK);
        }
        expect(&w, keystone, &[Need::Lamp], "20 cells, no lamp");
        w.set_block(-1, 70, -20, block::SIGNAL_LAMP);
        expect(&w, keystone, &[], "the lamp beside the 20th");
    }

    #[test]
    fn every_label_is_short_and_plain() {
        for need in [Need::Arch, Need::ClearUnder, Need::Buffer, Need::Posts, Need::RunUp, Need::Lamp, Need::Contact] {
            let label = need.label();
            assert!(label.len() <= 48, "{label}");
            assert!(!label.ends_with('.'), "a checklist line, not a sentence: {label}");
        }
    }

    /// The rig's layout: buffer at [`BUFFER`], run-up along -z, 16 cells.
    fn rig_layout() -> Layout {
        let mut w = World::new();
        let keystone = crate::test_integration::gate_join::build_arch(&mut w, BUFFER);
        gates::layout_of(&w, keystone).unwrap()
    }

    fn up(k: i32) -> Cell {
        (BUFFER.0, BUFFER.1, BUFFER.2 - k)
    }

    /// Where a cart on run-up cell `k` is drawn (`cart::cell_centre`).
    fn on(k: i32) -> glam::Vec3 {
        crate::cart::cell_centre(up(k))
    }

    /// Roll a watch over cells `from` down to the buffer, one hop a step; the notes it made.
    fn roll(watch: &mut RideWatch, from: i32, layouts: &[Layout]) -> Vec<RideNote> {
        (0..=from).rev().filter_map(|k| watch.step(1, on(k), true, layouts)).collect()
    }

    #[test]
    fn a_ride_from_part_way_is_told_to_start_from_the_lamp() {
        let layouts = [rig_layout()];
        for start in [1, 8, 13] {
            let mut watch = RideWatch::default();
            assert_eq!(roll(&mut watch, start, &layouts), vec![RideNote::StartFromTheLamp], "from run-up cell {start}");
        }
        let mut watch = RideWatch::default();
        assert!(roll(&mut watch, 16, &layouts).is_empty(), "control: the whole run-up says nothing (the Gate takes the rider)");
        let mut watch = RideWatch::default();
        assert!(roll(&mut watch, 15, &[]).is_empty(), "no working arch: nothing to say");
    }

    #[test]
    fn a_stop_with_the_rider_in_is_told_once_and_starts_the_count_again() {
        let layouts = [rig_layout()];
        let mut watch = RideWatch::default();
        for k in (8..=16).rev() {
            watch.step(1, on(k), true, &layouts);
        }
        let stop: Vec<_> = (0..STILL_TICKS * 3).filter_map(|_| watch.step(1, on(8), true, &layouts)).collect();
        assert_eq!(stop, vec![RideNote::StoppedSeated], "told once, after the cart stood still for a while");
        let notes: Vec<_> = (0..=7).rev().filter_map(|k| watch.step(1, on(k), true, &layouts)).collect();
        assert_eq!(notes, vec![RideNote::StartFromTheLamp], "the run-up counted again from the stop");
    }

    #[test]
    fn a_short_pause_is_not_a_stop() {
        let layouts = [rig_layout()];
        let mut watch = RideWatch::default();
        watch.step(1, on(16), true, &layouts);
        let notes: Vec<_> = (0..STILL_TICKS - 1).filter_map(|_| watch.step(1, on(16), true, &layouts)).collect();
        assert!(notes.is_empty(), "a late update or two says nothing");
        assert!(roll(&mut watch, 15, &layouts).is_empty(), "and the whole run-up still counts");
    }

    #[test]
    fn a_stop_is_told_only_for_a_cart_that_holds_its_rider() {
        let layouts = [rig_layout()];
        let mut watch = RideWatch::default();
        watch.step(1, on(0), false, &layouts);
        let notes: Vec<_> = (0..STILL_TICKS * 3).filter_map(|_| watch.step(1, on(0), false, &layouts)).collect();
        assert!(notes.is_empty(), "a parked cart that ends its ride (any other cart) is not told");
    }

    #[test]
    fn a_ride_first_seen_just_off_the_lamp_counts_from_the_lamp() {
        let layouts = [rig_layout()];
        let mut watch = RideWatch::default();
        assert!(roll(&mut watch, 14, &layouts).is_empty(), "first seen two cells on: a joiner's late first look");
        let mut watch = RideWatch::default();
        assert_eq!(roll(&mut watch, 13, &layouts), vec![RideNote::StartFromTheLamp], "three cells on: part-way");
    }

    #[test]
    fn a_new_ride_starts_a_fresh_watch() {
        let layouts = [rig_layout()];
        let mut watch = RideWatch::default();
        for k in (2..=16).rev() {
            watch.step(1, on(k), true, &layouts);
        }
        // Another cart, picked up at cell 1: its own count, from nothing.
        watch.step(2, on(1), true, &layouts);
        assert_eq!(watch.step(2, on(0), true, &layouts), Some(RideNote::StartFromTheLamp));
    }
}
