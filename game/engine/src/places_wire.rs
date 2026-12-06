//! Packet 80, `PlaceState` (Tier 3 spec §11.3): the authority telling each joiner the Places in
//! its interest. Counts and bits only: a [`PlaceView`] holds no name and no key, and no progress
//! value either (the Turning rung's one coarse step, never a bar and never a number).
//!
//! * [`PlaceSent`] is the authority's per-joiner state (the `PeopleSent` pattern): the delivery
//!   number `seq`, whether the one full snapshot of this connection went, and what it last told
//!   the joiner for each key. It lives beside the joiner's chunk push, is dropped with it on a
//!   disconnect and is never saved.
//! * [`to_delivery`] turns a received packet into the input of the client's pure map rule
//!   ([`crate::places_client::RemotePlaces`]).
//!
//! The planning is pure over the Place table, the joiner's pushed columns and its standing key, so
//! it runs unchanged on a lending host, `--solo-hosted` and a dedicated server.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::authorship::AuthorKey;
use crate::places::boons::{is_safe, place_boons};
use crate::places::state::{step_of, Place, PlaceKey, PlaceKind, Places, Rung, RungPhase};
use crate::places_client::Delivery;

/// At most this many views, and this many `gone` entries, in one packet.
pub const MAX_PER_PACKET: usize = 64;
/// A change to `step` alone goes out at most this often (ticks, per key).
pub const STEP_ONLY_EVERY_TICKS: u64 = 200;
/// Every other change goes out on the next beat: the Places system's own step.
pub const BEAT_TICKS: u64 = crate::places::step::STEP_TICKS;
/// `PlaceView.turning` when no rung is Turning.
pub const NO_TURNING: u8 = 255;

/// One Place as a joiner is told of it. Nothing here names anyone or holds a key.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlaceView {
    pub cx: i32,
    pub cz: i32,
    pub incarnation: u32,
    /// The Hearth's height; `i16::MIN` for a Place with no Hearth (a village before its hearth).
    pub hearth_y: i16,
    /// `Stage` as a number: Wild 0, Camp 1, Hamlet 2, Village 3, Town 4.
    pub stage: u8,
    /// A village Place (`PlaceKind::Village`), not one a player founded with a Hearth. With
    /// `hearth_y` it tells a joiner's client a village with no hearth (it may place one) from a
    /// village with one and from a Hearth-founded Place (it may not): T §3.1, "the client's
    /// prediction".
    pub village: bool,
    pub alive: bool,
    /// Bit `Rung::index()` set for each Plentiful rung (Food 1, Wood 2, Stone 4, Iron 8, Air 16).
    pub plentiful: u8,
    /// The free material classes (`MaterialSet`: Wood 1, Stone 2, Iron 4).
    pub free: u8,
    pub safe: bool,
    pub fed: bool,
    /// The lowest rung that is Turning (`Rung::index()`), or [`NO_TURNING`].
    pub turning: u8,
    /// `places::state::step_of` of that rung: 0 to 3, 0 when none is Turning.
    pub step: u8,
    pub you_are_member: bool,
    /// The Place's current asks (`Place::asks`, ask ids, 0 an empty slot), as its last recount set them
    /// (S5, protocol 105).
    pub asks: [u8; 3],
    /// Bit N set while ask N, shown at the previous recount, is closed until the next one
    /// (`Place::closed_asks`, S5 decision 8).
    pub closed_asks: u16,
    /// Tier 3 S9-9 (v111) — the Place's Great Works, one slot per Work id (id − 1): the stone, a state code and
    /// per-viewer flags (`works_wire::place_works`). No name, key, count or progress.
    pub works: [Option<crate::works_wire::WorkView>; crate::works_wire::WORKS_PER_PLACE],
}

/// A told key whose Place is gone from this joiner's view: removed, forgotten or out of interest.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlaceGone {
    pub cx: i32,
    pub cz: i32,
    pub incarnation: u32,
}

/// The payload of `PacketType::PlaceState`, authority to joiner.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlaceStatePacket {
    pub seq: u32,
    pub full: bool,
    pub places: Vec<PlaceView>,
    pub gone: Vec<PlaceGone>,
}

impl PlaceView {
    pub const fn key(&self) -> PlaceKey {
        PlaceKey::new(self.cx, self.cz)
    }
}

/// The view of one Place for a joiner (`member`: the joiner's standing key is one of its members).
/// Everything is the table's own: the boons come from the one `place_boons`, `safe` from the
/// one `is_safe`, the step from the one `step_of`.
pub fn view_of(place: &Place, member: bool) -> PlaceView {
    let boons = place_boons(place);
    let turning = Rung::ALL.iter().find(|r| place.rungs[r.index()].phase() == RungPhase::Turning);
    let plentiful = Rung::ALL
        .iter()
        .filter(|r| place.rungs[r.index()].is_plentiful())
        .fold(0u8, |bits, r| bits | (1 << r.index()));
    PlaceView {
        cx: place.key.cx,
        cz: place.key.cz,
        incarnation: place.incarnation,
        hearth_y: place.hearth.map_or(i16::MIN, |c| i16::try_from(c.1).unwrap_or(i16::MIN)),
        stage: place.stage() as u8,
        village: place.kind == PlaceKind::Village,
        alive: place.alive(),
        plentiful,
        free: crate::places::boons::announced_free(boons.free),
        safe: is_safe(place),
        fed: boons.fed,
        turning: turning.map_or(NO_TURNING, |r| r.index() as u8),
        step: turning.map_or(0, |r| step_of(&place.rungs[r.index()])),
        you_are_member: member,
        asks: place.asks,
        closed_asks: place.closed_asks,
        works: [None; crate::works_wire::WORKS_PER_PLACE],
    }
}

/// The client's input from a received packet: at most [`MAX_PER_PACKET`] of each list are read.
pub fn to_delivery(packet: PlaceStatePacket) -> Delivery<PlaceView> {
    Delivery {
        seq: packet.seq,
        full: packet.full,
        views: packet.places.into_iter().take(MAX_PER_PACKET).map(|v| (v.key(), v.incarnation, v)).collect(),
        gone: packet.gone.into_iter().take(MAX_PER_PACKET).map(|g| (PlaceKey::new(g.cx, g.cz), g.incarnation)).collect(),
    }
}

/// What the authority last told one joiner for one key.
#[derive(Clone, Copy, Debug)]
struct Told {
    view: PlaceView,
    sent_tick: u64,
}

/// What the authority keeps per joiner connection.
#[derive(Debug, Default)]
pub struct PlaceSent {
    /// The last delivery number used (the first packet of a connection is 1).
    seq: u32,
    snapshot_sent: bool,
    told: BTreeMap<PlaceKey, Told>,
}

impl PlaceSent {
    /// Keys this joiner is currently told of. Test-only.
    #[cfg(test)]
    pub fn told_len(&self) -> usize {
        self.told.len()
    }

    /// The last `seq` this connection used. Test-only.
    #[cfg(test)]
    pub fn last_seq(&self) -> u32 {
        self.seq
    }

    /// This tick's packets for the joiner, in `seq` order (none when nothing is due or changed).
    ///
    /// `held`: every column the joiner has been pushed (`ClientChunkPush::sent_columns`); interest
    /// is the live Places with at least one of their 81 columns among them. `key`: the joiner's
    /// standing key, for `you_are_member`. The first packet of a connection is the one full
    /// snapshot, sent as soon as the joiner holds a column (even with no Place in interest);
    /// after it, changes go out on the beat ([`BEAT_TICKS`]), a change to `step` alone at most
    /// once per [`STEP_ONLY_EVERY_TICKS`] per key, and a told key that leaves interest, is removed
    /// or forgotten gets one `gone` under the incarnation it was told under.
    pub fn plan(
        &mut self,
        tick: u64,
        places: &Places,
        held: impl IntoIterator<Item = (i32, i32)>,
        key: Option<&AuthorKey>,
        works: impl Fn(&Place) -> [Option<crate::works_wire::WorkView>; crate::works_wire::WORKS_PER_PLACE],
    ) -> Vec<PlaceStatePacket> {
        let mut held = held.into_iter().peekable();
        if !self.snapshot_sent {
            if held.peek().is_none() {
                // Nothing pushed yet: wait without spending the snapshot.
                self.told.clear();
                return Vec::new();
            }
        } else if !tick.is_multiple_of(BEAT_TICKS) {
            return Vec::new();
        }
        // After the snapshot an empty `held` is real interest loss (the joiner let go of every
        // pushed column): the interest set below is empty and every told key gets its `gone`.
        // Tier 3 S9-9 — and the source of every halo over a held column (one bucket per column), so a joiner in a
        // Great Work's halo is told of the Place whose gift covers it.
        let mut interest: BTreeSet<PlaceKey> = BTreeSet::new();
        for (cx, cz) in held {
            if let Some(p) = places.place_at_column(cx, cz).filter(|p| !p.removed()) {
                interest.insert(p.key);
            }
            interest.extend(crate::places::boons::halo_sources_at_column(places, cx, cz));
        }
        let member = |p: &Place| key.is_some_and(|k| p.members.contains_key(k));

        let mut views: Vec<PlaceView> = Vec::new();
        let mut gone: Vec<PlaceGone> = Vec::new();
        if !self.snapshot_sent {
            for k in &interest {
                let place = &places.places[k];
                views.push(PlaceView { works: works(place), ..view_of(place, member(place)) });
            }
        } else {
            for k in &interest {
                let place = &places.places[k];
                let now = PlaceView { works: works(place), ..view_of(place, member(place)) };
                let send = match self.told.get(k) {
                    None => true,
                    Some(t) if t.view.incarnation != now.incarnation => true,
                    Some(t) if t.view == now => false,
                    // Which rung is Turning, and its step, are one class: the coarse one.
                    Some(t) if PlaceView { step: now.step, turning: now.turning, ..t.view } == now => {
                        tick >= t.sent_tick.saturating_add(STEP_ONLY_EVERY_TICKS)
                    }
                    Some(_) => true,
                };
                if send {
                    views.push(now);
                }
            }
            for (k, t) in &self.told {
                if !interest.contains(k) {
                    gone.push(PlaceGone { cx: k.cx, cz: k.cz, incarnation: t.view.incarnation });
                }
            }
        }
        for g in &gone {
            self.told.remove(&PlaceKey::new(g.cx, g.cz));
        }
        for v in &views {
            self.told.insert(v.key(), Told { view: *v, sent_tick: tick });
        }

        let full = !self.snapshot_sent;
        self.snapshot_sent = true;
        let count = views.len().div_ceil(MAX_PER_PACKET).max(gone.len().div_ceil(MAX_PER_PACKET)).max(usize::from(full));
        let mut out = Vec::with_capacity(count);
        for i in 0..count {
            self.seq = self.seq.saturating_add(1);
            out.push(PlaceStatePacket {
                seq: self.seq,
                full: full && i == 0,
                places: views.iter().skip(i * MAX_PER_PACKET).take(MAX_PER_PACKET).copied().collect(),
                gone: gone.iter().skip(i * MAX_PER_PACKET).take(MAX_PER_PACKET).copied().collect(),
            });
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::places::state::{PlaceKind, RungState, FULL};

    fn place(cx: i32, cz: i32, incarnation: u32) -> Place {
        let mut p = Place::new(PlaceKey::new(cx, cz), PlaceKind::Hearth, incarnation);
        p.hearth = Some((cx * 16, 70, cz * 16));
        p
    }

    fn table(ps: impl IntoIterator<Item = Place>) -> Places {
        let mut t = Places::default();
        for p in ps {
            t.places.insert(p.key, p);
        }
        t
    }

    const NONE: [Option<crate::works_wire::WorkView>; crate::works_wire::WORKS_PER_PLACE] = [None; crate::works_wire::WORKS_PER_PLACE];

    /// `PlaceView` has exactly these fields and no name or key among them; it is 33 bincode bytes with no Work
    /// (29 before S9-9 appended the four Work slots, 24 before protocol 105 appended the asks and the closed asks),
    /// and it carries the table's asks.
    #[test]
    fn a_place_view_destructures_exhaustively_and_is_33_bytes() {
        let mut p = place(1, 2, 7);
        p.asks = [4, 6, 7];
        p.closed_asks = (1 << 5) | (1 << 12);
        let v = view_of(&p, true);
        let PlaceView { cx, cz, incarnation, hearth_y, stage, village, alive, plentiful, free, safe, fed, turning, step, you_are_member, asks, closed_asks, works } = v;
        assert_eq!(works, NONE, "a Place with no Work");
        assert_eq!((asks, closed_asks), ([4, 6, 7], (1 << 5) | (1 << 12)), "the table's own asks and ticks");
        assert_eq!((cx, cz, incarnation, hearth_y), (1, 2, 7, 70));
        assert_eq!((stage, village, alive, plentiful, free, safe, fed, turning, step, you_are_member), (0, false, false, 0, 0, false, false, NO_TURNING, 0, true));
        let bytes = bincode::serialize(&v).expect("a view serialises");
        assert_eq!(bytes.len(), 33);
        assert_eq!(&bytes[24..29], &[4, 6, 7, 0x20, 0x10], "the three asks, then the ticks as a little-endian u16");
        assert_eq!(&bytes[29..], &[0, 0, 0, 0], "appended last: four empty Work slots");
        assert_eq!(bincode::deserialize::<PlaceView>(&bytes).expect("and back"), v);
        let g = PlaceGone { cx: 1, cz: 2, incarnation: 7 };
        assert_eq!(bincode::serialize(&g).unwrap().len(), 12);
    }

    #[test]
    fn a_view_carries_bits_and_a_step_never_a_progress() {
        let mut p = place(0, 0, 1);
        p.life_known = true;
        p.life = 900;
        p.rungs[Rung::Food.index()] = RungState { progress: FULL, plentiful: true };
        p.rungs[Rung::Wood.index()] = RungState { progress: 800_000_000, plentiful: false };
        let v = view_of(&p, false);
        assert_eq!((v.plentiful, v.alive, v.fed), (1, true, true));
        assert_eq!((v.turning, v.step), (Rung::Wood.index() as u8, 2));
        // A Plentiful rung on the way down sits in the same range and has step 0.
        p.rungs[Rung::Wood.index()] = RungState { progress: 800_000_000, plentiful: true };
        let v = view_of(&p, false);
        assert_eq!((v.turning, v.step, v.plentiful), (NO_TURNING, 0, 3));
    }

    #[test]
    fn plan_waits_for_a_column_then_sends_one_full_snapshot_in_consecutive_seqs() {
        let t = table((0..100).map(|i| place(i * 9, 0, i as u32 + 1)));
        let mut sent = PlaceSent::default();
        assert!(sent.plan(0, &t, [], None, |_| NONE).is_empty(), "nothing pushed: nothing sent");
        let held: Vec<(i32, i32)> = (0..100).map(|i| (i * 9, 0)).collect();
        let first = sent.plan(3, &t, held.clone(), None, |_| NONE);
        assert_eq!(first.len(), 2, "100 views are two packets");
        assert_eq!((first[0].seq, first[0].full, first[0].places.len()), (1, true, 64));
        assert_eq!((first[1].seq, first[1].full, first[1].places.len()), (2, false, 36));
        assert!(sent.plan(20, &t, held, None, |_| NONE).is_empty(), "no second snapshot, and no change");
    }

    #[test]
    fn plan_tells_a_change_on_the_beat_a_gone_once_and_step_alone_every_200_ticks() {
        let mut t = table([place(0, 0, 1)]);
        let mut sent = PlaceSent::default();
        let held = [(0, 0)];
        assert_eq!(sent.plan(0, &t, held, None, |_| NONE).len(), 1);
        // A change to the stage-side fields goes out on the next beat only.
        t.places.get_mut(&PlaceKey::new(0, 0)).unwrap().life_known = true;
        t.places.get_mut(&PlaceKey::new(0, 0)).unwrap().life = 900;
        assert!(sent.plan(7, &t, held, None, |_| NONE).is_empty(), "not a beat");
        let p = sent.plan(20, &t, held, None, |_| NONE);
        assert_eq!((p.len(), p[0].full, p[0].places[0].alive), (1, false, true));
        // Step (and which rung is Turning) alone: held back until 200 ticks since the last view for the key.
        t.places.get_mut(&PlaceKey::new(0, 0)).unwrap().rungs[0] = RungState { progress: 700_000_000, plentiful: false };
        let v = view_of(&t.places[&PlaceKey::new(0, 0)], false);
        assert_eq!(v.step, 1);
        assert!(sent.plan(40, &t, held, None, |_| NONE).is_empty(), "step alone waits");
        assert!(sent.plan(200, &t, held, None, |_| NONE).is_empty(), "199 ticks on");
        assert_eq!(sent.plan(220, &t, held, None, |_| NONE).len(), 1, "200 on");
        // Out of interest: one gone under the told incarnation, and the key leaves `told`.
        let g = sent.plan(240, &t, [(100, 100)], None, |_| NONE);
        assert_eq!((g.len(), g[0].gone.clone()), (1, vec![PlaceGone { cx: 0, cz: 0, incarnation: 1 }]));
        assert_eq!(sent.told_len(), 0);
        assert!(sent.plan(260, &t, [(100, 100)], None, |_| NONE).is_empty(), "once");
        // Back in interest: told afresh.
        assert_eq!(sent.plan(280, &t, held, None, |_| NONE)[0].places.len(), 1);
    }

    #[test]
    fn a_removed_place_is_gone_and_a_new_incarnation_replaces_without_one() {
        let mut t = table([place(0, 0, 1)]);
        let mut sent = PlaceSent::default();
        let held = [(0, 0)];
        sent.plan(0, &t, held, None, |_| NONE);
        t.places.get_mut(&PlaceKey::new(0, 0)).unwrap().kind = PlaceKind::Removed;
        let g = sent.plan(20, &t, held, None, |_| NONE);
        assert_eq!(g[0].gone, vec![PlaceGone { cx: 0, cz: 0, incarnation: 1 }]);
        t.places.insert(PlaceKey::new(0, 0), place(0, 0, 5));
        let v = sent.plan(40, &t, held, None, |_| NONE);
        assert_eq!((v[0].places[0].incarnation, v[0].gone.len()), (5, 0));
        // Forgotten and refounded between two beats: a view under the new incarnation, no gone.
        t.places.insert(PlaceKey::new(0, 0), place(0, 0, 9));
        let v = sent.plan(60, &t, held, None, |_| NONE);
        assert_eq!((v[0].places[0].incarnation, v[0].gone.len()), (9, 0));
    }

    /// A safe Place (Hamlet or above, alive) at `(cx, cz)` whose halo runs over columns `min..=max`.
    fn haloed(t: &mut Places, cx: i32, cz: i32, min: (i32, i32), max: (i32, i32)) {
        let mut p = place(cx, cz, 4);
        p.life = 800;
        p.life_known = true;
        p.rungs = [RungState { progress: FULL, plentiful: true }; 5];
        t.places.insert(p.key, p);
        let mut halos = t.halos.clone();
        halos.push(crate::places::state::Halo { source: PlaceKey::new(cx, cz), incarnation: 4, min, max });
        t.set_halos(halos);
    }

    /// Tier 3 S9-9 — a joiner holding only columns outside every footprint, inside a Great Work's halo, is told of the
    /// halo's source (so its client can say what covers it); a halo of another incarnation, or one that does not
    /// cover a held column, adds nothing.
    #[test]
    fn a_joiner_outside_every_footprint_but_inside_a_halo_has_the_source_in_interest() {
        let mut t = Places::default();
        haloed(&mut t, 20, 0, (5, -5), (35, 5));
        haloed(&mut t, 60, 0, (50, -5), (70, 5));
        let mut stale = place(-30, 0, 2);
        stale.life = 800;
        t.places.insert(stale.key, stale);
        let mut halos = t.halos.clone();
        halos.push(crate::places::state::Halo { source: PlaceKey::new(-30, 0), incarnation: 1, min: (-40, -5), max: (12, 5) });
        t.set_halos(halos);
        assert!(t.place_at_column(10, 0).is_none(), "column 10 is in no footprint");
        let mut sent = PlaceSent::default();
        let out = sent.plan(0, &t, [(10, 0)], None, |_| NONE);
        let keys: Vec<PlaceKey> = out.iter().flat_map(|p| p.places.iter().map(|v| v.key())).collect();
        assert_eq!(keys, vec![PlaceKey::new(20, 0)], "the halo's source alone");
        // Leaving the halo is interest loss: the source gets its `gone` on the beat.
        let out = sent.plan(BEAT_TICKS, &t, [(40, 0)], None, |_| NONE);
        assert_eq!(out[0].gone.len(), 1, "told gone");
    }

    /// Tier 3 S9-9 — the halo half of interest reads one bucket per held column, never the whole halo list.
    #[test]
    fn interest_halo_lookups_are_one_bucket_per_held_column() {
        let mut t = Places::default();
        for i in 0..6 {
            haloed(&mut t, 100 * i, 0, (100 * i - 10, -10), (100 * i + 10, 10));
        }
        let held: Vec<(i32, i32)> = (0..7).map(|k| (205 + k, 0)).collect();
        let _ = crate::places::boons::take_halo_buckets_read();
        let mut sent = PlaceSent::default();
        let out = sent.plan(0, &t, held.iter().copied(), None, |_| NONE);
        assert_eq!(crate::places::boons::take_halo_buckets_read(), held.len(), "one bucket per held column");
        let keys: Vec<PlaceKey> = out.iter().flat_map(|p| p.places.iter().map(|v| v.key())).collect();
        assert_eq!(keys, vec![PlaceKey::new(200, 0)]);
    }
}
