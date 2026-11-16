//! The joined client's map of Places (Tier 3 spec §11.3, "What the client
//! keeps", "Tombstones", "Full snapshot"). Pure and generic over the view
//! payload: the `PlaceView` wire type is plugged in by a later step.
//!
//! Rule, in the order it is checked: while waiting for the first full snapshot a
//! packet is held (at most 256, the oldest dropped); a `full` packet at or below
//! `floor` is ignored whole before anything is dropped; a packet below `floor`
//! is ignored whole; then each entry is taken by incarnation first, then `seq`.

// BRIDGE: the `PlaceState` packet handler on the joined client — replace when S1's
// wire step plugs `PlaceView` in and calls this; then this allow goes.
#![allow(dead_code)]

use std::collections::BTreeMap;

use crate::places::state::PlaceKey;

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
    /// Is a key held as a tombstone, and under which incarnation and `seq`?
    pub fn tombstone(&self, key: PlaceKey) -> Option<(u32, u32)> {
        match self.entries.get(&key) {
            Some(Entry { incarnation, seq, slot: Slot::Tombstone }) => Some((*incarnation, *seq)),
            _ => None,
        }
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
