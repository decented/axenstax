//! Tier 3 S9-2 — the saved shape of the Great Works (`WorldSave` field 69, `works`), its caps, its keys and
//! the check a decoded field must pass (plan §S9-2, §3; Spec 02 field 69; Spec W §4.4).
//!
//! The field is ONE byte blob ([`SavedWorksBlob`], the bincode of [`SavedWorks`]), so a decoder that charges a
//! nested value by its parts (the handover's `bounded_decode`) charges it as bytes, and every intake measures
//! it ([`over_cap`]) before anything is decoded. The table in play and its reservation are [`super::table`].
//!
//! The only identity a row holds is a [`WorkKey`]: a verified persona's npub, the home credit, a sofa seat, or a
//! carried one of either ([`WorkKey::Someone`]). No name, no runtime key, no hash of either. The integers are ids, days,
//! ticks, parts, cells, ring indexes, sizes, hand counts and the capped working figures; none is a count about
//! a person (`no_saved_field_carries_a_number_about_a_person`).

use serde::{Deserialize, Serialize};

use crate::places::state::{Cell, PlaceKey};

/// The whole field's encoded size, at most (the blob's `rows`).
pub const MAX_WORKS_BYTES: u64 = 1024 * 1024;
/// Works in a field, at most, whatever their size (plan v2: `MAX_PLACES`, places/state.rs).
pub const MAX_WORKS: usize = 1024;
/// A Work's Keystone sockets (one row each), at most.
pub const MAX_SOCKET_ROWS: usize = super::def::MAX_SOCKETS;
/// Local seats a socket's seat record may name (split-screen has at most four; a seat index, never a count).
pub const MAX_LOCAL_SEATS: u8 = 8;
/// Persons in the `laid` record, at most (a working figure).
pub const MAX_LAID_KEYS: usize = 64;
/// The cells a person's `laid` entry stops at: the cells that make a "Laid the <stage>" deed (Spec W §3.4, call 8).
pub const LAID_CAP: u8 = 32;
/// Garden cells recorded with their planter, at most (a working figure, S9-6).
pub const MAX_PLANTED: usize = 512;
/// Ring columns counted as grown, at most: the 456 columns of the ring (a working figure, S9-6).
pub const MAX_GROWN: usize = 456;
/// Deeds, at most.
pub const MAX_DEEDS: usize = 256;
/// Thanks, at most.
pub const MAX_THANKS: usize = 64;
/// Ribbons, at most.
pub const MAX_RIBBONS: usize = 64;
/// Raisings, at most.
pub const MAX_RAISINGS: usize = 4;
/// The highest deed kind this build knows (plan §5: 0 chose it .. 5 at the raising; append-only).
pub const MAX_DEED_KIND: u8 = 5;
/// The sizes a raised Work can be: 0 under way, 1 lesser, 2 full.
pub const SIZE_FULL: u8 = 2;
/// An npub's length: `npub1` and 58 bech32 characters (32 bytes and a checksum).
pub const NPUB_LEN: usize = 63;

/// Who did something in a Work (plan §3). Ordered so a sorted list is canonical. A saved tag: append only.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum WorkKey {
    /// A verified persona, as its npub (checked by [`is_npub`] at every decode).
    Npub(String),
    /// Seat 0 without a proven persona: one participant, the home credit, the owner's once it binds
    /// (`keys::bind_home`). In a row saved before [`WorkKey::Seat`], any local seat without one.
    Home,
    /// A home credit or a sofa seat carried through a handover. Never a person, never shown by name.
    Someone,
    /// Split-screen seat 1 to 7 of this machine: a person of its own, beside whoever is at seat 0. It is the chair,
    /// not who sits in it: a later player at the same seat is the same participant, it is never shown as a number or
    /// a name, it never binds to a persona and it never leaves this machine.
    Seat(u8),
}

/// Who set a Keystone socket.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Setter {
    Person(WorkKey),
    /// A villager's hand (Spec W §3.5).
    Hand,
    /// A person's setter after a fork, an export or an import: the socket stays filled, by nobody.
    Washed,
}

/// One thanks (S9-8). No name: a label is resolved at display.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Thanks {
    pub from: WorkKey,
    pub to: WorkKey,
    pub part: u8,
    pub day: u32,
}

/// One Great Work in a Place. Final in S9-2: footer 86's encoding does not change in a later step.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedWork {
    /// The definition (`works::def`).
    pub id: u8,
    pub place: PlaceKey,
    /// The Place's incarnation when the Work was chosen: a later Place at the same key is another Place.
    pub incarnation: u32,
    /// The Foundation Stone's cell.
    pub stone: Cell,
    pub stage: u8,
    pub step: u8,
    pub step_started_tick: u64,
    pub started_day: u32,
    pub finished_day: Option<u32>,
    /// 0 under way, 1 lesser, 2 full.
    pub size: u8,
    /// The persona the home credit is (plan §3): an `Npub` or nothing.
    pub home_as: Option<WorkKey>,
    pub stage_anchor: Option<Cell>,
    pub stage_starter: Option<WorkKey>,
    /// The stage build's starter was a proven persona (S9-4 fix round 2): Stop then asks for that persona proven
    /// at the seat now, never the home credit bound to it. Only beside an `Npub` starter.
    pub stage_starter_proven: bool,
    pub last_hand_day: u32,
    pub hands_ready: u8,
    pub hands_used_keystones: u8,
    pub hands_used_raise: u8,
    /// (socket index, who set it), at most [`MAX_SOCKET_ROWS`], each index below the Work's own socket count.
    pub sockets: Vec<(u8, Setter)>,
    /// (socket index, local seat) for each `Person` setter set at a local seat in the Keystones step (S9-5 fix round:
    /// one Person setter per seat per step, whoever the seat was signed in as). This machine's seats only: never
    /// shown, never sent, dropped at every boundary and when the step completes; a socket's entry goes with its
    /// setter.
    pub socket_seats: Vec<(u8, u8)>,
    /// Working figure: the Build cells of this stage each person laid by hand and that still hold what they laid
    /// (S9-4 fix round: distinct cells, so laying one cell again and again is one cell; a cell written again by
    /// anyone leaves its entry), each person at most [`LAID_CAP`] cells, a cell in one entry at most.
    pub laid: Vec<(WorkKey, Vec<Cell>)>,
    /// Working figure: garden cells and who planted them.
    pub planted: Vec<(Cell, WorkKey)>,
    /// Working figure: (ring index, kind, top y, planter).
    pub grown: Vec<(u16, u8, i16, Option<WorkKey>)>,
    /// (kind, part, key).
    pub deeds: Vec<(u8, u8, WorkKey)>,
    pub thanks: Vec<Thanks>,
    /// (cell, giver).
    pub ribbons: Vec<(Cell, WorkKey)>,
    /// (day, size).
    pub raisings: Vec<(u32, u8)>,
}

impl SavedWork {
    /// A Work just chosen: everything else empty.
    pub fn chosen(id: u8, place: PlaceKey, incarnation: u32, stone: Cell, tick: u64, day: u32) -> Self {
        Self {
            id,
            place,
            incarnation,
            stone,
            stage: 0,
            step: 0,
            step_started_tick: tick,
            started_day: day,
            finished_day: None,
            size: 0,
            home_as: None,
            stage_anchor: None,
            stage_starter: None,
            stage_starter_proven: false,
            last_hand_day: 0,
            hands_ready: 0,
            hands_used_keystones: 0,
            hands_used_raise: 0,
            sockets: Vec::new(),
            socket_seats: Vec::new(),
            laid: Vec::new(),
            planted: Vec::new(),
            grown: Vec::new(),
            deeds: Vec::new(),
            thanks: Vec::new(),
            ribbons: Vec::new(),
            raisings: Vec::new(),
        }
    }

    /// Still being raised (no finish day).
    pub fn under_way(&self) -> bool {
        self.finished_day.is_none()
    }

    /// Every key the row holds, mutably (for a rewrite or a wash).
    pub(crate) fn keys_mut(&mut self) -> impl Iterator<Item = &mut WorkKey> {
        let sockets = self.sockets.iter_mut().filter_map(|(_, s)| match s {
            Setter::Person(k) => Some(k),
            Setter::Hand | Setter::Washed => None,
        });
        self.home_as
            .iter_mut()
            .chain(self.stage_starter.iter_mut())
            .chain(sockets)
            .chain(self.laid.iter_mut().map(|(k, _)| k))
            .chain(self.planted.iter_mut().map(|(_, k)| k))
            .chain(self.grown.iter_mut().filter_map(|g| g.3.as_mut()))
            .chain(self.deeds.iter_mut().map(|d| &mut d.2))
            .chain(self.thanks.iter_mut().flat_map(|t| [&mut t.from, &mut t.to]))
            .chain(self.ribbons.iter_mut().map(|(_, k)| k))
    }

    /// Every key the row holds.
    pub(crate) fn keys(&self) -> Vec<&WorkKey> {
        let sockets = self.sockets.iter().filter_map(|(_, s)| match s {
            Setter::Person(k) => Some(k),
            Setter::Hand | Setter::Washed => None,
        });
        self.home_as
            .iter()
            .chain(self.stage_starter.iter())
            .chain(sockets)
            .chain(self.laid.iter().map(|(k, _)| k))
            .chain(self.planted.iter().map(|(_, k)| k))
            .chain(self.grown.iter().filter_map(|g| g.3.as_ref()))
            .chain(self.deeds.iter().map(|d| &d.2))
            .chain(self.thanks.iter().flat_map(|t| [&t.from, &t.to]))
            .chain(self.ribbons.iter().map(|(_, k)| k))
            .collect()
    }

    /// The data half of `bind_home` (plan §3, S9-3 wraps it with the participant rule and `rev`): `home_as`
    /// becomes `npub` and every `Home` in the row becomes it too. Grows the row by at most what
    /// [`ROW_RESERVE`] and the worst form of its refusable rows already hold.
    pub fn rewrite_home(&mut self, npub: &str) {
        let to = WorkKey::Npub(npub.to_string());
        for k in self.keys_mut() {
            if *k == WorkKey::Home {
                *k = to.clone();
            }
        }
        self.home_as = Some(to);
    }

    /// Two keys of the row became one (a bound home credit, a handover's `Someone`): one thanks for each giver, the
    /// first, and one Ribbon for each thanks, as [`check_row`] holds a row to.
    pub(crate) fn one_thanks_each(&mut self) {
        let mut givers = std::collections::BTreeSet::new();
        self.thanks.retain(|t| givers.insert(t.from.clone()));
        self.ribbons.retain(|(_, giver)| givers.remove(giver));
    }

    /// Is every row within its cap (a write past one is refused or not recorded)?
    pub fn within_caps(&self) -> bool {
        self.sockets.len() <= MAX_SOCKET_ROWS
            && self.socket_seats.len() <= MAX_SOCKET_ROWS
            && self.laid.len() <= MAX_LAID_KEYS
            && self.laid.iter().all(|(_, cells)| cells.len() <= usize::from(LAID_CAP))
            && self.planted.len() <= MAX_PLANTED
            && self.grown.len() <= MAX_GROWN
            && self.deeds.len() <= MAX_DEEDS
            && self.thanks.len() <= MAX_THANKS
            && self.ribbons.len() <= MAX_RIBBONS
            && self.raisings.len() <= MAX_RAISINGS
    }
}

/// Field 69 as it is decoded: the rows in the order they were chosen, then the stage-build locks waiting to be
/// spilled (S9-4 fix round).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedWorks {
    pub works: Vec<SavedWork>,
    /// The locks of stage builds that ended with no bag to go to (the stone broken in the first stage, a restore
    /// that dropped the Work), each waiting for the next machine sweep to spill it at its anchor. Kept in the
    /// field so a save between that end and the sweep keeps the lock (S9-4 fix round, review blocker). No person.
    pub spills: Vec<SavedSpill>,
}

/// One stage build's lock waiting to be spilled at its anchor: the block kinds and how many of each, in block-id
/// order, each kind once and every count above 0.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedSpill {
    pub anchor: Cell,
    pub lock: Vec<(crate::block::BlockId, u32)>,
}

/// Block kinds in one waiting spill, at most (a stage Plan's kinds; every block id this build knows fits).
pub const MAX_SPILL_KINDS: usize = 512;

/// Blocks in one waiting spill, of one kind and in all, at most (S9-4 fix round 2, recheck major): a stage lock
/// holds at most one block per paid cell, and a stage Plan has at most `MAX_FOOTPRINT^2 * MAX_HEIGHT` cells (pinned
/// against the bundled stage Plans by `a_spill_past_what_a_stage_lock_can_hold_is_refused`), so a malformed field
/// cannot make the first sweep spawn millions of stacks.
pub const MAX_SPILL_COUNT: u32 = (crate::plan::MAX_FOOTPRINT * crate::plan::MAX_FOOTPRINT * crate::plan::MAX_HEIGHT) as u32;

/// Waiting spills in a field, at most: a spill takes the place of a removed Work's row, and a table holds at most
/// [`MAX_WORKS`] rows between two machine sweeps (`Works::queue_spill` refuses one past it, logged).
pub const MAX_SPILLS: usize = MAX_WORKS;

/// The encoded size of the largest waiting spill ([`MAX_SPILL_KINDS`] kinds). Never more than [`ROW_RESERVE`], so
/// the spill of a Work's lock always fits in the room its removed row gave back
/// (`a_waiting_spill_fits_in_the_room_of_the_row_it_replaces`).
pub const SPILL_RESERVE: u64 = 12 + 8 + MAX_SPILL_KINDS as u64 * 6;

/// Field 69 as a save holds it: the bincode of [`SavedWorks`], kept as bytes.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedWorksBlob {
    /// Encoded as one byte string (`plan_keep_save::blob`, the same bytes bincode writes for a `Vec<u8>`), so a
    /// decoder that charges a sequence by its elements (the handover's) charges it as bytes.
    #[serde(with = "blob")]
    pub rows: Vec<u8>,
}

/// Field 69's byte string: written as `plan_keep_save::blob` writes one (a `u64` length and the bytes), and read
/// with its declared length measured before a byte is copied (S9-2 fix round, review M3): past
/// [`MAX_WORKS_BYTES`] it is refused, uncopied. The native reader never asks for one past the cap (it skips the
/// field unread, `save::TailReader::works`); the handover's exact checkpoint reader refuses the member.
pub(crate) mod blob {
    use super::MAX_WORKS_BYTES;
    use serde::de::{Deserializer, Error, SeqAccess, Visitor};
    use serde::ser::Serializer;

    pub fn serialize<S: Serializer>(bytes: &impl AsRef<[u8]>, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_bytes(bytes.as_ref())
    }

    /// `deserialize_bytes`, not `deserialize_byte_buf`: a slice reader (bincode's `from_slice`, the handover's
    /// reader) then lends the bytes, and nothing is copied before [`fits`] has measured them.
    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<u8>, D::Error> {
        d.deserialize_bytes(Blob)
    }

    fn fits<E: Error>(n: usize) -> Result<(), E> {
        if n as u64 > MAX_WORKS_BYTES {
            return Err(E::custom("a Works field past its cap"));
        }
        Ok(())
    }

    struct Blob;

    impl<'de> Visitor<'de> for Blob {
        type Value = Vec<u8>;

        fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
            f.write_str("the Works blob")
        }

        fn visit_bytes<E: Error>(self, v: &[u8]) -> Result<Vec<u8>, E> {
            fits(v.len())?;
            copied(v.len());
            Ok(v.to_vec())
        }

        fn visit_byte_buf<E: Error>(self, v: Vec<u8>) -> Result<Vec<u8>, E> {
            fits(v.len())?;
            copied(v.len());
            Ok(v)
        }

        /// A self-describing format (JSON) writes bytes as a list of numbers: counted as they come.
        fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Vec<u8>, A::Error> {
            let mut out = Vec::new();
            while let Some(b) = seq.next_element::<u8>()? {
                fits(out.len() + 1)?;
                out.push(b);
            }
            copied(out.len());
            Ok(out)
        }
    }

    #[cfg(test)]
    thread_local! {
        /// Test seam (S9-2 fix round, review M3): the largest Works blob a reader on this thread materialised.
        static LARGEST: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    }

    #[cfg(test)]
    fn copied(n: usize) {
        LARGEST.with(|l| l.set(l.get().max(n)));
    }

    #[cfg(not(test))]
    fn copied(_: usize) {}

    /// The largest Works blob materialised on this thread since the last call (test builds only).
    #[cfg(test)]
    pub(crate) fn take_largest_copy() -> usize {
        LARGEST.with(|l| l.replace(0))
    }
}

// ── Sizes ────────────────────────────────────────────────────────────

fn len<T: Serialize>(t: &T) -> u64 {
    bincode::serialized_size(t).expect("a Work row always encodes")
}

/// The npub that stands in for a `Home` in a row's worst form: every valid npub is this long.
const WORST_NPUB: &str = "npub1qqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqq";

/// The encoded size of the non-refusable part of the worst row a Work under way can grow into: every
/// `Option` `Some`, every key an `Npub`, eight sockets set by persons, 256 deeds, four raisings, and the
/// refusable rows empty (their length prefixes counted). The reservation a pick takes, and the most a row's
/// non-refusable writes can grow it by (the refusable rows' growth by a later `bind_home` is in their worst
/// form, [`bound`]). Pinned against the encoder by `row_reserve_covers_the_worst_non_refusable_row`.
pub const ROW_RESERVE: u64 = 20_678;

/// The row [`ROW_RESERVE`] is the size of (the test that pins the constant builds it).
#[cfg(test)]
pub(crate) fn worst_non_refusable_row() -> SavedWork {
    let key = || WorkKey::Npub(WORST_NPUB.to_string());
    let mut w = SavedWork::chosen(u8::MAX, PlaceKey::new(i32::MAX, i32::MAX), u32::MAX, (i32::MAX, 0, i32::MAX), u64::MAX, u32::MAX);
    w.finished_day = Some(u32::MAX);
    w.home_as = Some(key());
    w.stage_anchor = Some((0, 0, 0));
    w.stage_starter = Some(key());
    w.sockets = (0..MAX_SOCKET_ROWS as u8).map(|i| (i, Setter::Person(key()))).collect();
    w.socket_seats = (0..MAX_SOCKET_ROWS as u8).map(|i| (i, MAX_LOCAL_SEATS - 1)).collect();
    w.deeds = (0..MAX_DEEDS).map(|_| (0, 0, key())).collect();
    w.raisings = vec![(u32::MAX, SIZE_FULL); MAX_RAISINGS];
    w
}

/// A key as it can be at worst: a `Home` may become an npub when the home credit binds.
fn worst_key(k: &WorkKey) -> WorkKey {
    match k {
        WorkKey::Home => WorkKey::Npub(WORST_NPUB.to_string()),
        other => other.clone(),
    }
}

/// The refusable rows of `w` in their worst form, as their encoded size without the length prefixes.
fn refusable_worst(w: &SavedWork) -> u64 {
    // A `laid` entry is counted as full (LAID_CAP cells) from its first cell, so a later cell is drawn on the room
    // the entry's append already asked for and never asks again.
    let full = vec![(0i32, 0i32, 0i32); usize::from(LAID_CAP)];
    let laid: u64 = w.laid.iter().map(|(k, _)| len(&(worst_key(k), &full))).sum();
    let planted: u64 = w.planted.iter().map(|(c, k)| len(&(c, worst_key(k)))).sum();
    let grown: u64 = w.grown.iter().map(|g| len(&(g.0, g.1, g.2, g.3.as_ref().map(worst_key)))).sum();
    let thanks: u64 = w
        .thanks
        .iter()
        .map(|t| len(&Thanks { from: worst_key(&t.from), to: worst_key(&t.to), part: t.part, day: t.day }))
        .sum();
    let ribbons: u64 = w.ribbons.iter().map(|(c, k)| len(&(c, worst_key(k)))).sum();
    laid + planted + grown + thanks + ribbons
}

/// What a row holds against the cap (plan §S9-2, B9): its encoded size now plus everything it can still grow
/// by without asking. A Work under way: [`ROW_RESERVE`] plus its refusable rows in their worst form. A finished
/// Work: the whole row in its worst form, with `home_as` bound (only a `bind_home` can still grow it without
/// asking, and an unbound one still can: S9-2 fix round, review M1; thanks and Ribbons ask). Never less than the
/// row's encoded size, and a bind never moves it.
pub fn bound(w: &SavedWork) -> u64 {
    if w.under_way() {
        ROW_RESERVE + refusable_worst(w)
    } else {
        let mut worst = w.clone();
        for k in worst.keys_mut() {
            *k = worst_key(k);
        }
        if worst.home_as.is_none() {
            worst.home_as = Some(WorkKey::Npub(WORST_NPUB.to_string()));
        }
        len(&worst)
    }
}

/// A row's encoded size.
pub fn encoded(w: &SavedWork) -> u64 {
    len(w)
}

/// The encoded size of an empty `SavedWorks` (its row count and its spill count).
pub const TABLE_OVERHEAD: u64 = 16;

/// A waiting spill's encoded size.
pub fn spill_encoded(s: &SavedSpill) -> u64 {
    len(s)
}

/// Why one waiting spill is not one this build keeps, or `Ok`: its anchor inside the world's height, at most
/// [`MAX_SPILL_KINDS`] kinds, each kind once, in block-id order, every count above 0, and no more than
/// [`MAX_SPILL_COUNT`] blocks of a kind or in all.
pub fn check_spill(s: &SavedSpill) -> Result<(), &'static str> {
    if !in_height(s.anchor.1) {
        return Err("a spill outside the world");
    }
    if s.lock.is_empty() || s.lock.len() > MAX_SPILL_KINDS {
        return Err("a spill with no kind or past its cap");
    }
    if s.lock.iter().any(|&(_, n)| n == 0) || s.lock.windows(2).any(|p| p[0].0 >= p[1].0) {
        return Err("a spill out of order or with nothing in a kind");
    }
    if s.lock.iter().map(|&(_, n)| u64::from(n)).sum::<u64>() > u64::from(MAX_SPILL_COUNT) {
        return Err("a spill past what a stage lock can hold");
    }
    Ok(())
}

// ── Checks ───────────────────────────────────────────────────────────

pub(crate) const BECH32: &[u8; 32] = b"qpzry9x8gf2tvdw0s3jn54khce6mua7l";

pub(crate) fn polymod(values: impl Iterator<Item = u8>) -> u32 {
    const GEN: [u32; 5] = [0x3b6a_57b2, 0x2650_8e6d, 0x1ea1_19fa, 0x3d42_33dd, 0x2a14_62b3];
    let mut chk: u32 = 1;
    for v in values {
        let top = chk >> 25;
        chk = ((chk & 0x01ff_ffff) << 5) ^ u32::from(v);
        for (i, g) in GEN.iter().enumerate() {
            if (top >> i) & 1 == 1 {
                chk ^= g;
            }
        }
    }
    chk
}

/// A well-formed npub (NIP-19): `npub1`, 63 bytes, lowercase bech32 with a good checksum, 32 bytes of key
/// and zero padding. Pure, so the web build checks a field the same way.
pub fn is_npub(s: &str) -> bool {
    let b = s.as_bytes();
    if b.len() != NPUB_LEN || !s.starts_with("npub1") {
        return false;
    }
    let Some(data) = b[5..].iter().map(|c| BECH32.iter().position(|x| x == c).map(|p| p as u8)).collect::<Option<Vec<u8>>>()
    else {
        return false;
    };
    let hrp = b"npub";
    let expanded = hrp.iter().map(|c| c >> 5).chain([0]).chain(hrp.iter().map(|c| c & 31)).chain(data.iter().copied());
    // 52 groups carry 260 bits: the 256 of the key, then four of padding, which must be zero.
    polymod(expanded) == 1 && data[51] & 0x0f == 0
}

/// The npub of `key` (bech32 of the 32 bytes, as NIP-19 writes it). Pure, so the web build and a key that is not a
/// curve point (a test's) encode alike; field 69 checks the form only ([`is_npub`]). S9-3: the one encoder a
/// `WorkKey::Npub` is made with (`works::keys`).
pub fn npub_of(key: &[u8; 32]) -> String {
    let mut data = Vec::new();
    let (mut acc, mut bits) = (0u32, 0u32);
    for b in key {
        acc = (acc << 8) | u32::from(*b);
        bits += 8;
        while bits >= 5 {
            bits -= 5;
            data.push(((acc >> bits) & 31) as u8);
        }
    }
    data.push(((acc << (5 - bits)) & 31) as u8);
    let hrp = b"npub";
    let expanded: Vec<u8> = hrp.iter().map(|c| c >> 5).chain([0]).chain(hrp.iter().map(|c| c & 31)).chain(data.iter().copied()).chain([0; 6]).collect();
    let m = polymod(expanded.into_iter()) ^ 1;
    data.extend((0..6).map(|i| ((m >> (5 * (5 - i))) & 31) as u8));
    let mut s = String::from("npub1");
    s.extend(data.iter().map(|d| BECH32[usize::from(*d)] as char));
    s
}

/// Is `y` inside the world (`0..WORLD_HEIGHT`)?
fn in_height(y: i32) -> bool {
    (0..crate::world::WORLD_HEIGHT).contains(&y)
}

/// Why one row is not one this build keeps, or `Ok`: every row within its cap; every `Npub` a valid npub (so
/// 63 bytes, as [`ROW_RESERVE`] assumes); every cell inside the world's height; the definition known, the stage
/// and step inside it; `home_as` an `Npub` or nothing; sizes, deed kinds and raisings known. The one rule both
/// the reader ([`validate`]) and every write of the table in play (`super::table`) hold a row to, so no write
/// makes a row the next load discards (S9-2 fix round, review M2).
pub fn check_row(w: &SavedWork) -> Result<(), &'static str> {
    if !w.within_caps() {
        return Err("a row past its cap");
    }
    if w.keys().into_iter().any(|k| matches!(k, WorkKey::Npub(n) if !is_npub(n))) {
        return Err("a key that is not an npub");
    }
    if w.keys().into_iter().any(|k| matches!(k, WorkKey::Seat(s) if !(1..MAX_LOCAL_SEATS).contains(s))) {
        return Err("a seat this machine does not have");
    }
    if !matches!(w.home_as, None | Some(WorkKey::Npub(_))) {
        return Err("a home credit bound to no persona");
    }
    if w.stage_starter_proven && !matches!(w.stage_starter, Some(WorkKey::Npub(_))) {
        return Err("a proven starter that is no persona");
    }
    let Some(def) = super::def::work(w.id) else { return Err("an unknown Work") };
    let Some(stage) = def.stages.get(usize::from(w.stage)) else { return Err("an unknown stage") };
    if usize::from(w.step) > stage.steps.len() {
        return Err("an unknown step");
    }
    let cells = std::iter::once(w.stone.1)
        .chain(w.stage_anchor.map(|c| c.1))
        .chain(w.planted.iter().map(|(c, _)| c.1))
        .chain(w.ribbons.iter().map(|(c, _)| c.1))
        .chain(w.grown.iter().map(|g| i32::from(g.2)))
        .chain(w.laid.iter().flat_map(|(_, cs)| cs.iter().map(|c| c.1)));
    if !cells.into_iter().all(in_height) {
        return Err("a cell outside the world");
    }
    // S9-5 — a socket is recorded once, by its index in the Work's one Keystones step; the fix round holds the index
    // to the Work's own sockets (a Lighthouse has four), so a field cannot complete the step on sockets it lacks.
    let sockets = super::sockets::keystones_def(def).map_or(0, |(_, _, _, s)| s.len()).min(MAX_SOCKET_ROWS);
    let mut socket_seen = std::collections::BTreeSet::<u8>::new();
    if !w.sockets.iter().all(|(i, _)| usize::from(*i) < sockets && socket_seen.insert(*i)) {
        return Err("a socket set twice or past the Work's sockets");
    }
    // A seat record only beside a Person setter of the same socket, once each per socket and per seat (one Person
    // setter per seat per step), naming a local seat; and only while the Keystones step is under way (the step's end,
    // the wash and the handover drop every one; an empty record beside a carried Person setter stays legal).
    let mut seat_seen = std::collections::BTreeSet::<u8>::new();
    let mut seat_used = std::collections::BTreeSet::<u8>::new();
    if !w.socket_seats.iter().all(|&(i, seat)| {
        seat < MAX_LOCAL_SEATS
            && seat_seen.insert(i)
            && seat_used.insert(seat)
            && w.sockets.iter().any(|(j, s)| *j == i && matches!(s, Setter::Person(_)))
    }) {
        return Err("a seat record beside no person's socket");
    }
    if !w.socket_seats.is_empty() && super::sockets::in_keystones(def, w).is_none() {
        return Err("a seat record outside the Keystones step");
    }
    // S9-6 — a planted cell once, in a column of the Work's garden ring; a grown column once, by its ring index.
    let mut planted_seen = std::collections::BTreeSet::new();
    if !w.planted.iter().all(|(c, _)| super::garden::ring_index(def, w.stone, c.0, c.2).is_some() && planted_seen.insert(*c)) {
        return Err("a planting twice or outside the garden ring");
    }
    let ring = super::garden::ring_len(def);
    let mut grown_seen = std::collections::BTreeSet::new();
    if !w.grown.iter().all(|g| usize::from(g.0) < ring && grown_seen.insert(g.0)) {
        return Err("a grown column twice or outside the garden ring");
    }
    let mut laid_cells = std::collections::BTreeSet::new();
    if !w.laid.iter().flat_map(|(_, cs)| cs.iter()).all(|c| laid_cells.insert(*c)) {
        return Err("a laid cell counted twice");
    }
    // S9-7 carry-in — every cell the Work writes or reads lies inside the world (its height, and no column sum past
    // `i32`): the raising never half-writes, and the garden ring's arithmetic never overflows.
    if !super::def::fits_world(w.id, w.stone) {
        return Err("a Work that reaches outside the world");
    }
    if w.size > SIZE_FULL || (w.size > 0) == w.under_way() {
        return Err("a size that does not match the finish");
    }
    // S9-9 carry-in — what the live writers never make: a second thanks from one giver, a Ribbon row whose thanks does
    // not exist, or two Ribbons for one thanks.
    let mut givers = std::collections::BTreeSet::new();
    if !w.thanks.iter().all(|t| givers.insert(&t.from)) {
        return Err("a second thanks from one giver");
    }
    let mut hung = std::collections::BTreeSet::new();
    if !w.ribbons.iter().all(|(_, g)| givers.contains(g) && hung.insert(g)) {
        return Err("a Ribbon with no thanks, or twice");
    }
    if w.deeds.iter().any(|d| d.0 > MAX_DEED_KIND) || w.raisings.iter().any(|r| r.1 == 0 || r.1 > SIZE_FULL) {
        return Err("an unknown deed or raising");
    }
    Ok(())
}

/// Why a decoded field is not one this build keeps, or `Ok` (plan §S9-2, Decode): at most [`MAX_WORKS`] rows;
/// every row by [`check_row`]; one row per Work of a Place's incarnation; every waiting spill by [`check_spill`];
/// and the whole field, with every Work's reservation and every spill, within the cap (a field no legal sequence of
/// writes can make).
pub fn validate(saved: &SavedWorks) -> Result<(), String> {
    if saved.works.len() > MAX_WORKS {
        return Err(format!("more than {MAX_WORKS} Works"));
    }
    let mut seen = std::collections::BTreeSet::new();
    let mut committed = TABLE_OVERHEAD;
    for (i, w) in saved.works.iter().enumerate() {
        check_row(w).map_err(|why| format!("row {i}: {why}"))?;
        if !seen.insert((w.place, w.incarnation, w.id)) {
            return Err(format!("row {i}: a Work twice in one Place"));
        }
        committed = committed.saturating_add(bound(w));
    }
    if saved.spills.len() > MAX_SPILLS {
        return Err(format!("more than {MAX_SPILLS} waiting spills"));
    }
    for (i, sp) in saved.spills.iter().enumerate() {
        check_spill(sp).map_err(|why| format!("spill {i}: {why}"))?;
        committed = committed.saturating_add(spill_encoded(sp));
    }
    if committed > MAX_WORKS_BYTES {
        return Err(format!("the Works and their reservations are past the {MAX_WORKS_BYTES}-byte cap"));
    }
    Ok(())
}
