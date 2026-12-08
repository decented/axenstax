//! The joined client's map of Places (Tier 3 spec §11.3, "What the client
//! keeps", "Tombstones", "Full snapshot"). The map rule is pure and generic over the
//! view payload; `RemoteClient` plugs in the `PlaceView` wire type (`places_wire`), and the
//! thin functions at the end ([`boons_at`], [`safe_at`], [`inside_a_live_place`]) are what the
//! joined client predicts from.
//!
//! Rule, in the order it is checked: while waiting for the first full snapshot a
//! packet is held (at most 256, the oldest dropped); a `full` packet at or below
//! `floor` is ignored whole before anything is dropped; a packet below `floor`
//! is ignored whole; then each entry is taken by incarnation first, then `seq`.

// Some accessors below are read by tests and by the later hunger step only.
#![allow(dead_code)]

use std::collections::BTreeMap;

use crate::places::boons::{Boons, MaterialSet};
use crate::places::state::{PlaceKey, Stage};
use crate::places_wire::PlaceView;

/// The map's cap: live views and tombstones together.
pub const MAP_CAP: usize = 2_048;
/// Packets held while waiting for the first full snapshot.
pub const HELD_CAP: usize = 256;

/// One `PlaceState` delivery: a view or a `gone` per key, with the incarnation
/// each was sent under.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Delivery<V> {
    pub seq: u32,
    pub full: bool,
    pub views: Vec<(PlaceKey, u32, V)>,
    pub gone: Vec<(PlaceKey, u32)>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Slot<V> {
    View(V),
    Tombstone,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Entry<V> {
    incarnation: u32,
    seq: u32,
    slot: Slot<V>,
}

/// What the client keeps of the Places it has been told of.
#[derive(Clone, Debug)]
pub struct RemotePlaces<V> {
    entries: BTreeMap<PlaceKey, Entry<V>>,
    /// The `seq` of the last full snapshot's first packet (raised by the cap).
    floor: u32,
    taken: bool,
    held: Vec<Delivery<V>>,
    cap: usize,
}

impl<V> Default for RemotePlaces<V> {
    fn default() -> Self {
        Self::with_cap(MAP_CAP)
    }
}

impl<V> RemotePlaces<V> {
    pub fn with_cap(cap: usize) -> Self {
        Self { entries: BTreeMap::new(), floor: 0, taken: false, held: Vec::new(), cap }
    }

    /// Back to waiting: a join, a reconnect, a different world, leaving.
    pub fn clear(&mut self) {
        *self = Self::with_cap(self.cap);
    }

    pub fn floor(&self) -> u32 {
        self.floor
    }
    /// Has the first full snapshot been taken?
    pub fn is_waiting(&self) -> bool {
        !self.taken
    }
    pub fn held_len(&self) -> usize {
        self.held.len()
    }
    /// Live views and tombstones together.
    pub fn len(&self) -> usize {
        self.entries.len()
    }
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
    pub fn tombstones(&self) -> usize {
        self.entries.values().filter(|e| matches!(e.slot, Slot::Tombstone)).count()
    }

    /// The live view held for a key, with its incarnation. A tombstone answers `None`.
    pub fn view(&self, key: PlaceKey) -> Option<(u32, &V)> {
        match self.entries.get(&key) {
            Some(Entry { incarnation, slot: Slot::View(v), .. }) => Some((*incarnation, v)),
            _ => None,
        }
    }
    /// The `seq` a live view was heard under (a tombstone and an unknown key answer `None`).
    pub fn seq_of(&self, key: PlaceKey) -> Option<u32> {
        match self.entries.get(&key) {
            Some(Entry { seq, slot: Slot::View(_), .. }) => Some(*seq),
            _ => None,
        }
    }
    /// Is a key held as a tombstone, and under which incarnation and `seq`?
    pub fn tombstone(&self, key: PlaceKey) -> Option<(u32, u32)> {
        match self.entries.get(&key) {
            Some(Entry { incarnation, seq, slot: Slot::Tombstone }) => Some((*incarnation, *seq)),
            _ => None,
        }
    }
    /// The live view whose 9 x 9 footprint holds chunk column `(cx, cz)`, with its key and
    /// incarnation. Footprints never overlap, so there is at most one.
    pub fn live_at_column(&self, cx: i32, cz: i32) -> Option<(PlaceKey, u32, &V)> {
        let lo = PlaceKey::new(cx.saturating_sub(4), i32::MIN);
        let hi = PlaceKey::new(cx.saturating_add(4), i32::MAX);
        self.entries.range(lo..=hi).find_map(|(k, e)| match &e.slot {
            Slot::View(v) if k.contains_column(cx, cz) => Some((*k, e.incarnation, v)),
            _ => None,
        })
    }
    /// Every live view, in key order.
    pub fn live(&self) -> impl Iterator<Item = (PlaceKey, u32, &V)> {
        self.entries.iter().filter_map(|(k, e)| match &e.slot {
            Slot::View(v) => Some((*k, e.incarnation, v)),
            Slot::Tombstone => None,
        })
    }

    /// Take one delivery.
    pub fn receive(&mut self, d: Delivery<V>) {
        if !self.taken {
            if d.full {
                self.take_snapshot(d);
            } else {
                if self.held.len() >= HELD_CAP {
                    self.held.remove(0);
                    log::warn!("places: held a 257th PlaceState packet before the snapshot; dropped the oldest");
                }
                self.held.push(d);
            }
            return;
        }
        if d.full {
            if d.seq <= self.floor {
                return;
            }
            self.drop_older_than(d.seq);
            self.floor = d.seq;
        } else if d.seq < self.floor {
            return;
        }
        self.apply(d);
    }

    fn take_snapshot(&mut self, d: Delivery<V>) {
        self.taken = true;
        self.drop_older_than(d.seq);
        self.floor = d.seq;
        let mut held = std::mem::take(&mut self.held);
        held.sort_by_key(|p| p.seq);
        self.apply(d);
        for p in held {
            if p.seq >= self.floor {
                self.apply(p);
            }
        }
    }

    fn drop_older_than(&mut self, seq: u32) {
        self.entries.retain(|_, e| e.seq >= seq);
    }

    fn takes(&self, key: PlaceKey, incarnation: u32, seq: u32) -> bool {
        match self.entries.get(&key) {
            None => true,
            Some(e) => incarnation > e.incarnation || (incarnation == e.incarnation && seq > e.seq),
        }
    }

    fn apply(&mut self, d: Delivery<V>) {
        let seq = d.seq;
        for (key, incarnation, view) in d.views {
            if self.takes(key, incarnation, seq) {
                self.entries.insert(key, Entry { incarnation, seq, slot: Slot::View(view) });
            }
        }
        for (key, incarnation) in d.gone {
            if self.takes(key, incarnation, seq) {
                self.entries.insert(key, Entry { incarnation, seq, slot: Slot::Tombstone });
            }
        }
        self.enforce_cap();
    }

    /// Past the cap, the tombstones with the lowest `seq` go first, and the floor
    /// rises to the highest `seq` dropped, so an old packet for a dropped key is
    /// still ignored. Live views are never dropped (interest bounds them).
    fn enforce_cap(&mut self) {
        let Some(excess) = self.entries.len().checked_sub(self.cap).filter(|e| *e > 0) else { return };
        let mut stones: Vec<(u32, PlaceKey)> = self
            .entries
            .iter()
            .filter(|(_, e)| matches!(e.slot, Slot::Tombstone))
            .map(|(k, e)| (e.seq, *k))
            .collect();
        stones.sort_unstable();
        for (seq, key) in stones.into_iter().take(excess) {
            self.entries.remove(&key);
            self.floor = self.floor.max(seq);
        }
    }
}

// ── What the joined client predicts from ─────────────────────────────

/// The Place (by key) whose safety covers block column `(x, z)`, as the client's views say:
/// the live view whose footprint holds it, when that view is safe; otherwise (Tier 3 S9-9) the
/// lowest-keyed safe view whose raised Great Work's halo covers it (`PlaceView.works`, a state Raised
/// lesser or full, the Work's gift `extra_chunks` past the footprint), as `places::boons::safe_at`
/// answers on the authority. A prediction only: a death's keep is the authority's (`DiedOf`).
pub fn safe_at(places: &RemotePlaces<PlaceView>, x: i32, z: i32) -> Option<PlaceKey> {
    let (cx, cz) = (PlaceKey::column_of(x), PlaceKey::column_of(z));
    if let Some((k, _, _)) = places.live_at_column(cx, cz).filter(|(_, _, v)| v.safe) {
        return Some(k);
    }
    places
        .live()
        .filter(|(_, _, v)| v.safe)
        .filter(|(k, _, v)| halo_reach(v).is_some_and(|r| (cx - k.cx).abs() <= r && (cz - k.cz).abs() <= r))
        .map(|(k, _, _)| k)
        .min()
}

/// The widest halo a view's raised Works give, in chunk columns from the Place's key column (the footprint's half
/// plus the gift's `extra_chunks`), as `works::raise::rebuild_halos` reckons it.
fn halo_reach(v: &PlaceView) -> Option<i32> {
    let half = (crate::places::state::FOOTPRINT / 2) as i32;
    v.works
        .iter()
        .enumerate()
        .filter_map(|(i, w)| {
            let w = w.as_ref()?;
            let def = crate::works::def::work(u8::try_from(i + 1).ok()?)?;
            let gift = match w.state {
                crate::works_wire::STATE_RAISED_FULL => def.gift_full.as_ref(),
                crate::works_wire::STATE_RAISED_LESSER => def.gift_lesser.as_ref(),
                _ => None,
            }
            .filter(|g| g.kind == crate::works::def::GiftKind::QuietNights)?;
            Some(half + i32::from(gift.extra_chunks))
        })
        .max()
}

/// `places::boons::boons_at` for a joined client, answered from its `RemotePlaces` (live views
/// only; a tombstone answers nothing). `turn` is the world's pace and `creative` its mode, which
/// the client knows and the view does not carry: like the authority, a world with no pace or in
/// Creative grants nothing but `safe`. The authority alone decides whether an edit was free; this
/// only predicts (placement without a take, the eat animation).
pub fn boons_at(places: &RemotePlaces<PlaceView>, turn: u8, creative: bool, x: i32, z: i32) -> Boons {
    let safe = safe_at(places, x, z).is_some();
    let nothing = Boons { safe, ..Boons::default() };
    if turn == 0 || creative {
        return nothing;
    }
    match places.live_at_column(PlaceKey::column_of(x), PlaceKey::column_of(z)) {
        Some((_, _, v)) if v.alive => Boons {
            fed: v.fed,
            free: MaterialSet(v.free),
            safe,
            crews: v.stage >= Stage::Village as u8,
            air: v.stage >= Stage::Town as u8,
        },
        _ => nothing,
    }
}

/// Tier 3 S3 (C5, T §11.3) — the joined client's free claim for placing `placeable` at `cell`: the block
/// it would put there when that placement is free on this client's view, else `None` (the placement is
/// paid and the client's takers run as they always did). It is `class_of(block)` and the Place's `free`
/// bits from `RemotePlaces` (`Material::bit`: Wood 1, Stone 2, Iron 4), false with no pace and in
/// Creative ([`boons_at`]), and in a `--no-lend` process, where the server tells every view `free` 0.
/// The authority alone decides whether the edit was free; this only predicts, and the prediction is the
/// claim the edit carries (`InputPacket.edit_free`). Made once, at prediction, before any taker.
pub fn free_placement(
    places: &RemotePlaces<PlaceView>,
    turn: u8,
    creative: bool,
    placeable: Option<crate::block::BlockId>,
    cell: (i32, i32, i32),
) -> Option<crate::block::BlockId> {
    placeable.filter(|&b| {
        crate::places::materials::class_of(b)
            .is_some_and(|class| boons_at(places, turn, creative, cell.0, cell.2).free.contains(class))
    })
}

/// Tier 3 S3 (C5) — the one decide-then-take of a placement, shared by the local arm and the joined
/// one: `free` is the decision, made before this call; a free placement is the block it names and
/// runs NO taker (`take` is not called, so nothing leaves the stack and no auto-refill runs), and the
/// answer's `bool` says it was free (the claim a joined client's edit carries). A paid one runs `take`
/// as it always did. A client that took on a predicted free placement would leave its window one block
/// short of the server's copy, which takes nothing for a free one.
pub fn decide_then_take(
    free: Option<crate::block::BlockId>,
    take: impl FnOnce() -> Option<crate::block::BlockId>,
) -> (Option<crate::block::BlockId>, bool) {
    match free {
        Some(block) => (Some(block), true),
        None => (take(), false),
    }
}

/// The live view of the Place a joined client's column `(x, z)` is in, for what a seat sees at a
/// Place's edge (T §11.4): a world with no pace or in Creative has none, as the authority's
/// `places::boons::live_place_at`.
pub fn standing_view_at(places: &RemotePlaces<PlaceView>, turn: u8, creative: bool, x: i32, z: i32) -> Option<PlaceView> {
    if turn == 0 || creative {
        return None;
    }
    places.live_at_column(PlaceKey::column_of(x), PlaceKey::column_of(z)).map(|(_, _, v)| *v)
}

/// Does block column `(x, z)` lie inside a live Place this client has been told of? The keyless
/// client prediction (T §3.1) reads the same views through [`hearth_placement_refusal`].
pub fn inside_a_live_place(places: &RemotePlaces<PlaceView>, x: i32, z: i32) -> bool {
    places.live_at_column(PlaceKey::column_of(x), PlaceKey::column_of(z)).is_some()
}

/// A joined client's prediction of T §3.1's placement order, from what it has been told
/// (`RemotePlaces`), as one decision made before any item is taken or block predicted. `None`
/// means place (the authority then decides restore, founding and `MAX_PLACES`); `Some(line)` means
/// take nothing, predict nothing and show the line. In a world with no pace (`pace == 0`) a Hearth
/// is an ordinary block: `None`. Otherwise, for the Hearth at block column `(x, z)`:
/// * inside a live Place it was told of: a village with no hearth places (keyed or keyless); a
///   village with one answers `TOAST_HAS_HEARTH`; a Hearth-founded Place answers `TOAST_CLAIMED`;
/// * else, if the new 9 x 9 footprint would overlap a live Place it was told of: `TOAST_CLAIMED`;
/// * else (open land): a `keyless` client (its `JoinRequest` carried no `auth_event`) answers
///   `TOAST_SIGN_IN`, a keyed one places.
///
/// It never sees a Removed Place, so the authority can still refuse what this lets through.
pub fn hearth_placement_refusal(
    keyless: bool,
    pace: u8,
    places: &RemotePlaces<PlaceView>,
    x: i32,
    z: i32,
) -> Option<&'static str> {
    use crate::places::hearth::{TOAST_CLAIMED, TOAST_HAS_HEARTH, TOAST_SIGN_IN};
    if pace == 0 {
        return None;
    }
    let (cx, cz) = (PlaceKey::column_of(x), PlaceKey::column_of(z));
    if let Some((_, _, v)) = places.live_at_column(cx, cz) {
        return match (v.village, v.hearth_y != i16::MIN) {
            (true, false) => None,
            (true, true) => Some(TOAST_HAS_HEARTH),
            (false, _) => Some(TOAST_CLAIMED),
        };
    }
    let at = PlaceKey::new(cx, cz);
    if let Some((_, _, place)) = places.live().find(|(k, _, _)| at.overlaps(*k)) {
        return Some(if place.village { crate::places::hearth::TOAST_VILLAGE } else { TOAST_CLAIMED });
    }
    keyless.then_some(TOAST_SIGN_IN)
}
