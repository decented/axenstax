//! Living world S2 — who built a block (spec `docs/superpowers/specs/2026-11-09-living-world-tier2.md` §2).
//!
//! The placed mask says that "a player" put a block somewhere; this table says
//! which player, for the blocks whose author is known. It lives on the machine
//! that owns the world (single-player, a lending host, a dedicated server): it
//! is saved with the world, never sent on the wire, and never shown per person.
//! Three readers: Commons protection (a block in a Commons can be broken only
//! by its author), bloom's built-together term `b`, and succession (S5).
//!
//! * **Identity.** [`AuthorKey`] is `Local(seat)` for a seat on this machine and
//!   `Npub(bech32)` for a verified joiner (matching `PlotOwner`). A guest has no
//!   key: its blocks are anonymous, like every block placed before this build.
//! * **Store.** [`Authorship`]: per chunk, the recorded cells (u16) in order, each with
//!   an [`AuthorId`] (u16) into a world key table.
//! * **One funnel.** The author entry of a cell goes on every
//!   `World::set_placed` call (a break, a piston move, a falling block, and a
//!   placement alike), and when a cell becomes AIR (`World::set_block`).
//!   [`World::record_author`] is called AFTER `set_placed(true)`, only at the
//!   sites that know who is acting; a block that moves (a piston, a fall) carries its
//!   author to its new cell (Tier 3 S2, T §7.5: it landed anonymous at Tier 2).
//! * **Saved** as one appended `WorldSave` field ([`SavedAuthorship`]) in a
//!   canonical order: keys sorted, chunks and cells sorted, so the same world
//!   always encodes (and digests) to the same bytes.
//! * **Plan starters.** A Plan build runs over many ticks and may span a reload,
//!   so the key of whoever started it is kept beside the build's anchor, in the
//!   same table and the same save record (not inside `ConstructionAnchorData`,
//!   which is saved positionally).

use ahash::AHashMap;
use serde::{Deserialize, Serialize};

use crate::chunk::CHUNK_SIZE;

/// Most recorded cells in one chunk (a chunk has 4096 cells, so this is every
/// one of them; the bound is for a record that claims more).
pub const MAX_ENTRIES_PER_CHUNK: usize = 4096;
/// Most keys in the world table. Past it a new author's placements are anonymous.
pub const MAX_KEYS: usize = 65_535;
/// Most distinct authors bloom counts in one region.
pub const MAX_COUNTED_AUTHORS: usize = 8;

/// Index of a key in the world table.
pub type AuthorId = u16;

/// A chunk's position, `(cx, cy, cz)`.
pub type ChunkPos = (i32, i32, i32);

/// Who placed a block.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum AuthorKey {
    /// A seat on the machine that owns the world (the host, a split-screen seat).
    Local(u8),
    /// A verified joiner, by npub (bech32).
    Npub(String),
}

impl AuthorKey {
    /// The key of a Builder commission's commissioner: the alpha identity
    /// bridge writes `local-player-N` for a local seat, anything else is an
    /// npub. Empty means unknown.
    pub fn from_commissioner(commissioner: &str) -> Option<Self> {
        if commissioner.is_empty() {
            return None;
        }
        match commissioner.strip_prefix("local-player-") {
            Some(n) => n.parse::<u8>().ok().map(Self::Local),
            None => Some(Self::Npub(commissioner.to_string())),
        }
    }

    /// The key of a local seat.
    pub fn seat(pidx: usize) -> Option<Self> {
        u8::try_from(pidx).ok().map(Self::Local)
    }
}

/// The local cell index of block `(x, y, z)` in its chunk (the chunk's own
/// flat index: `x + 16 z + 256 y`).
#[inline]
pub fn cell_of(x: i32, y: i32, z: i32) -> u16 {
    let s = CHUNK_SIZE as i32;
    (x.rem_euclid(s) + s * z.rem_euclid(s) + s * s * y.rem_euclid(s)) as u16
}

/// The chunk holding block `(x, y, z)`.
#[inline]
pub fn chunk_of(x: i32, y: i32, z: i32) -> ChunkPos {
    let s = CHUNK_SIZE as i32;
    (x.div_euclid(s), y.div_euclid(s), z.div_euclid(s))
}

/// A cell index back to its local `(x, y, z)`.
#[inline]
pub fn local_of(cell: u16) -> (usize, usize, usize) {
    let c = cell as usize;
    (c % CHUNK_SIZE, c / (CHUNK_SIZE * CHUNK_SIZE), (c / CHUNK_SIZE) % CHUNK_SIZE)
}

/// One chunk's recorded cells, kept in cell order. A save copies them as they
/// stand: sorting every chunk again at each autosave held the game up in a world
/// with much building in it (Spec 02 §8.4).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Cells(Vec<(u16, AuthorId)>);

impl Cells {
    /// Where `cell` is, or where it belongs.
    fn find(&self, cell: u16) -> Result<usize, usize> {
        // A load, and a wall built row by row, mostly add at the end.
        match self.0.last() {
            Some(&(last, _)) if last >= cell => self.0.binary_search_by_key(&cell, |&(c, _)| c),
            _ => Err(self.0.len()),
        }
    }

    fn get(&self, cell: u16) -> Option<AuthorId> {
        self.find(cell).ok().map(|i| self.0[i].1)
    }

    fn insert(&mut self, cell: u16, id: AuthorId) {
        match self.find(cell) {
            Ok(i) => self.0[i].1 = id,
            Err(i) => self.0.insert(i, (cell, id)),
        }
    }

    fn remove(&mut self, cell: u16) {
        if let Ok(i) = self.find(cell) {
            self.0.remove(i);
        }
    }

    fn retain(&mut self, mut keep: impl FnMut(u16, AuthorId) -> bool) {
        self.0.retain(|&(cell, id)| keep(cell, id));
    }
}

/// The world's authorship table. Runtime form of [`SavedAuthorship`].
#[derive(Clone, Debug, Default)]
pub struct Authorship {
    keys: Vec<AuthorKey>,
    ids: AHashMap<AuthorKey, AuthorId>,
    chunks: AHashMap<ChunkPos, Cells>,
    /// Plan builds in progress: anchor position to the key of who started it.
    starters: AHashMap<(i32, i32, i32), Starter>,
    // Runtime only. A Stop offered for one job must never stop its replacement,
    // even if the same person starts the same Plan in the same spot.
    next_job: u64,
}

#[derive(Clone, Copy, Debug)]
struct Starter {
    id: AuthorId,
    job: u64,
}

impl Authorship {
    pub fn new() -> Self {
        Self::default()
    }

    /// Nothing recorded at all.
    pub fn is_empty(&self) -> bool {
        self.chunks.is_empty() && self.starters.is_empty()
    }

    /// Forget everything (a world reset).
    pub fn clear(&mut self) {
        *self = Self::default();
    }

    fn intern(&mut self, key: &AuthorKey) -> Option<AuthorId> {
        if let Some(&id) = self.ids.get(key) {
            return Some(id);
        }
        if self.keys.len() >= MAX_KEYS {
            return None;
        }
        let id = self.keys.len() as AuthorId;
        self.keys.push(key.clone());
        self.ids.insert(key.clone(), id);
        Some(id)
    }

    /// Record `key` as the author of `cell` in `chunk`; `None` (a guest, an
    /// unknown placer) leaves the cell anonymous, replacing any earlier author.
    /// A full chunk or a full key table also leaves it anonymous.
    pub fn set(&mut self, chunk: ChunkPos, cell: u16, key: Option<&AuthorKey>) {
        let id = key.and_then(|k| self.intern(k));
        let Some(id) = id else {
            self.clear_cell(chunk, cell);
            return;
        };
        let map = self.chunks.entry(chunk).or_default();
        if map.0.len() >= MAX_ENTRIES_PER_CHUNK && map.get(cell).is_none() {
            return;
        }
        map.insert(cell, id);
    }

    /// Drop the author of one cell (the clear funnel).
    pub fn clear_cell(&mut self, chunk: ChunkPos, cell: u16) {
        if let Some(map) = self.chunks.get_mut(&chunk) {
            map.remove(cell);
            if map.0.is_empty() {
                self.chunks.remove(&chunk);
            }
        }
    }

    /// The author of `cell`, if recorded.
    pub fn get(&self, chunk: ChunkPos, cell: u16) -> Option<&AuthorKey> {
        let id = self.chunks.get(&chunk)?.get(cell)?;
        self.keys.get(id as usize)
    }

    /// Cells recorded in `chunk`.
    pub fn len_in_chunk(&self, chunk: ChunkPos) -> usize {
        self.chunks.get(&chunk).map_or(0, |m| m.0.len())
    }

    /// Total cells recorded (all chunks).
    #[cfg(test)]
    pub fn total(&self) -> usize {
        self.chunks.values().map(|m| m.0.len()).sum()
    }

    /// The recorded cells of one chunk, in cell order.
    pub fn cells_in_chunk(&self, chunk: ChunkPos) -> impl Iterator<Item = (u16, AuthorId)> + '_ {
        self.chunks.get(&chunk).into_iter().flat_map(|m| m.0.iter().copied())
    }

    /// Drop every entry of `chunk` for which `keep(cell)` is false; returns how many went.
    pub fn retain_in_chunk(&mut self, chunk: ChunkPos, mut keep: impl FnMut(u16) -> bool) -> usize {
        let Some(map) = self.chunks.get_mut(&chunk) else { return 0 };
        let before = map.0.len();
        map.retain(|cell, _| keep(cell));
        let gone = before - map.0.len();
        if map.0.is_empty() {
            self.chunks.remove(&chunk);
        }
        gone
    }

    /// Every chunk that holds an entry (unordered).
    pub fn chunk_positions(&self) -> Vec<ChunkPos> {
        self.chunks.keys().copied().collect()
    }

    /// Drop every entry of a chunk (it is gone from the world).
    pub fn drop_chunk(&mut self, chunk: ChunkPos) {
        self.chunks.remove(&chunk);
    }

    /// Forget every cell `key` is the author of whose column lies in
    /// `min_x..=max_x` by `min_z..=max_z` (any height), and every Plan starter
    /// of theirs anchored there. The block stays; it becomes nobody's. Returns
    /// how many entries went (succession, S5).
    pub fn clear_key_in_box(&mut self, key: &AuthorKey, min_x: i32, max_x: i32, min_z: i32, max_z: i32) -> usize {
        let Some(&id) = self.ids.get(key) else { return 0 };
        let s = CHUNK_SIZE as i32;
        let (cx0, cx1) = (min_x.div_euclid(s), max_x.div_euclid(s));
        let (cz0, cz1) = (min_z.div_euclid(s), max_z.div_euclid(s));
        let in_box = |x: i32, z: i32| x >= min_x && x <= max_x && z >= min_z && z <= max_z;
        let touched: Vec<ChunkPos> = self
            .chunks
            .keys()
            .filter(|&&(cx, _, cz)| cx >= cx0 && cx <= cx1 && cz >= cz0 && cz <= cz1)
            .copied()
            .collect();
        let mut gone = 0usize;
        for pos in touched {
            let Some(map) = self.chunks.get_mut(&pos) else { continue };
            let before = map.0.len();
            map.retain(|cell, a| {
                let (lx, _, lz) = local_of(cell);
                !(a == id && in_box(pos.0 * s + lx as i32, pos.2 * s + lz as i32))
            });
            gone += before - map.0.len();
            if map.0.is_empty() {
                self.chunks.remove(&pos);
            }
        }
        let before = self.starters.len();
        self.starters.retain(|&(x, _, z), a| !(a.id == id && in_box(x, z)));
        gone + (before - self.starters.len())
    }

    // ── Plan starters ────────────────────────────────────────────────

    /// Note who started the Plan build anchored at `anchor`.
    pub fn set_starter(&mut self, anchor: (i32, i32, i32), key: Option<&AuthorKey>) {
        match key.and_then(|k| self.intern(k)) {
            Some(id) => {
                self.record_start(anchor, id);
            }
            None => {
                self.starters.remove(&anchor);
            }
        }
    }

    fn record_start(&mut self, anchor: (i32, i32, i32), id: AuthorId) {
        self.next_job = self.next_job.checked_add(1).expect("build generation exhausted");
        self.starters.insert(anchor, Starter { id, job: self.next_job });
    }

    pub(crate) fn job_for(&self, anchor: (i32, i32, i32), key: &AuthorKey) -> Option<u64> {
        let starter = self.starters.get(&anchor)?;
        (self.keys.get(starter.id as usize) == Some(key)).then_some(starter.job)
    }

    /// Would [`Self::set_starter`] record `key` (it is in the key table, or the table has room)? A start that
    /// must record its starter asks before it takes anything (Tier 3 S9-4 fix round 2).
    pub fn can_record(&self, key: &AuthorKey) -> bool {
        self.ids.contains_key(key) || self.keys.len() < MAX_KEYS
    }

    /// Who started the build at `anchor`, if known.
    pub fn starter(&self, anchor: (i32, i32, i32)) -> Option<&AuthorKey> {
        self.keys.get(self.starters.get(&anchor)?.id as usize)
    }

    /// The build at `anchor` is over (done or cancelled).
    pub fn clear_starter(&mut self, anchor: (i32, i32, i32)) {
        self.starters.remove(&anchor);
    }

    /// Drop starters whose anchor no longer exists.
    pub fn retain_starters(&mut self, mut anchor_exists: impl FnMut((i32, i32, i32)) -> bool) {
        self.starters.retain(|&a, _| anchor_exists(a));
    }

    // ── Readers ──────────────────────────────────────────────────────

    /// Distinct authors among the cells `live` accepts in the given chunks,
    /// counted up to `cap`. `live(chunk, cell)` says whether the cell still
    /// holds a placed block (so a stale entry never counts).
    pub fn distinct_authors(
        &self,
        chunks: impl IntoIterator<Item = ChunkPos>,
        cap: usize,
        mut live: impl FnMut(ChunkPos, u16) -> bool,
    ) -> usize {
        let mut seen: Vec<AuthorId> = Vec::with_capacity(cap);
        'outer: for chunk in chunks {
            let Some(map) = self.chunks.get(&chunk) else { continue };
            for &(cell, id) in &map.0 {
                if seen.contains(&id) || !live(chunk, cell) {
                    continue;
                }
                seen.push(id);
                if seen.len() >= cap {
                    break 'outer;
                }
            }
        }
        seen.len()
    }

    // ── Saving ───────────────────────────────────────────────────────

    /// The canonical saved form: only referenced keys, sorted by key; chunks and
    /// cells sorted. `None` when there is nothing to keep, so a world without
    /// authorship saves exactly as it did before the field existed.
    pub fn to_saved(&self) -> Option<SavedAuthorship> {
        if self.is_empty() {
            return None;
        }
        let mut used: Vec<&AuthorKey> = Vec::new();
        let mut seen = vec![false; self.keys.len()];
        let mut note = |id: AuthorId| {
            if let Some(slot) = seen.get_mut(id as usize)
                && !*slot
            {
                *slot = true;
                used.push(&self.keys[id as usize]);
            }
        };
        for map in self.chunks.values() {
            for &(_, id) in &map.0 {
                note(id);
            }
        }
        for starter in self.starters.values() {
            note(starter.id);
        }
        used.sort_unstable();
        // One look-up per key, not per cell: a key is a string.
        let table: Vec<AuthorId> = self
            .keys
            .iter()
            .map(|key| used.binary_search(&key).map_or(AuthorId::MAX, |at| at as AuthorId))
            .collect();
        let remap = |id: AuthorId| table[id as usize];
        let mut chunks: Vec<(i32, i32, i32, Vec<(u16, AuthorId)>)> = self
            .chunks
            .iter()
            .map(|(&(cx, cy, cz), map)| {
                (cx, cy, cz, map.0.iter().map(|&(c, id)| (c, remap(id))).collect())
            })
            .collect();
        chunks.sort_unstable_by_key(|c| (c.0, c.1, c.2));
        let mut starters: Vec<(i32, i32, i32, AuthorId)> =
            self.starters.iter().map(|(&(x, y, z), s)| (x, y, z, remap(s.id))).collect();
        starters.sort_unstable();
        Some(SavedAuthorship { keys: used.into_iter().cloned().collect(), chunks, starters })
    }

    /// The table a saved record describes. A present-but-invalid part (an
    /// unknown key index, a cell out of range, a repeated cell, a repeated
    /// key, more entries than a chunk may hold) is dropped with a warning:
    /// authorship is never a reason to refuse a load.
    pub fn from_saved(saved: &SavedAuthorship) -> Self {
        let mut out = Self::new();
        let mut table: Vec<Option<AuthorId>> = Vec::with_capacity(saved.keys.len().min(MAX_KEYS));
        for (i, key) in saved.keys.iter().enumerate() {
            if i >= MAX_KEYS {
                log::warn!("world.dat: the authorship key table is longer than {MAX_KEYS}; the rest is dropped");
                break;
            }
            if out.ids.contains_key(key) {
                log::warn!("world.dat: a repeated authorship key is dropped");
                table.push(out.ids.get(key).copied());
                continue;
            }
            table.push(out.intern(key));
        }
        let mut dropped = 0usize;
        for (cx, cy, cz, cells) in &saved.chunks {
            let pos = (*cx, *cy, *cz);
            for &(cell, author) in cells {
                let id = table.get(author as usize).copied().flatten();
                let ok = usize::from(cell) < CHUNK_SIZE * CHUNK_SIZE * CHUNK_SIZE
                    && id.is_some()
                    && out.len_in_chunk(pos) < MAX_ENTRIES_PER_CHUNK
                    && out.get(pos, cell).is_none();
                match (ok, id) {
                    (true, Some(id)) => {
                        out.chunks.entry(pos).or_default().insert(cell, id);
                    }
                    _ => dropped += 1,
                }
            }
        }
        for &(x, y, z, author) in &saved.starters {
            match table.get(author as usize).copied().flatten() {
                Some(id) => {
                    out.record_start((x, y, z), id);
                }
                None => dropped += 1,
            }
        }
        if dropped > 0 {
            log::warn!("world.dat: {dropped} invalid authorship record(s) dropped");
        }
        out
    }
}

/// The saved authorship record (`WorldSave.block_authors`). Positional bincode:
/// a change to this type, or to [`AuthorKey`], is a `SAVE_LAYOUT_REVISION` bump.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedAuthorship {
    /// The keys, sorted. An author in `chunks` or `starters` is an index into it.
    pub keys: Vec<AuthorKey>,
    /// `(cx, cy, cz, [(cell, author)])`, sorted by chunk then cell.
    pub chunks: Vec<(i32, i32, i32, Vec<(u16, AuthorId)>)>,
    /// `(x, y, z, author)` of each Plan build's anchor, sorted.
    pub starters: Vec<(i32, i32, i32, AuthorId)>,
}

impl SavedAuthorship {
    /// Does any key name a seat on the machine that wrote the save?
    pub fn has_seat_keys(&self) -> bool {
        self.keys.iter().any(|k| matches!(k, AuthorKey::Local(_)))
    }

    /// For a handover's transfer copy: the source's seat 0 becomes its npub,
    /// and any other seat's blocks become anonymous (a split-screen seat has no
    /// proven identity to carry). Re-canonicalises.
    pub fn neutralise(&mut self, source_npub: &str) {
        if !self.has_seat_keys() {
            return;
        }
        let mut table = Authorship::from_saved(self);
        let local: Vec<AuthorKey> = table.keys.iter().filter(|k| matches!(k, AuthorKey::Local(_))).cloned().collect();
        let mapped = AuthorKey::Npub(source_npub.to_string());
        for key in local {
            let id = table.ids[&key];
            let to = (key == AuthorKey::Local(0)).then(|| table.intern(&mapped)).flatten();
            for map in table.chunks.values_mut() {
                match to {
                    Some(to) => map.0.iter_mut().filter(|(_, v)| *v == id).for_each(|(_, v)| *v = to),
                    None => map.retain(|_, v| v != id),
                }
            }
            match to {
                Some(to) => table.starters.values_mut().filter(|v| v.id == id).for_each(|v| v.id = to),
                None => table.starters.retain(|_, v| v.id != id),
            }
        }
        table.chunks.retain(|_, m| !m.0.is_empty());
        *self = table.to_saved().unwrap_or_default();
    }
}

// ── The rules (pure) ─────────────────────────────────────────────────

/// The toast for a break refused because someone else built the block.
pub const SOMEONE_ELSE_BUILT_TOAST: &str = "Someone else built this.";

/// Bloom's built-together term `b` for `n` distinct authors: 0 for fewer than
/// two, else `1 - exp(-(n-1)/2)` (n capped at [`MAX_COUNTED_AUTHORS`]).
pub fn built_together(n: usize) -> f32 {
    let n = n.min(MAX_COUNTED_AUTHORS);
    if n < 2 {
        0.0
    } else {
        1.0 - (-((n - 1) as f32) / 2.0).exp()
    }
}

/// Is a block someone else's? The cell's recorded author is not `who`. An
/// unknown author is nobody's: free.
pub fn is_someone_elses(recorded: Option<&AuthorKey>, who: Option<&AuthorKey>) -> bool {
    match recorded {
        None => false,
        Some(author) => Some(author) != who,
    }
}

impl crate::GameState {
    /// Commons protection for a LOCAL seat's edit of the block at `cell`
    /// (building over it, or using a tool or bucket on it): true, with the
    /// "someone else built this" toast, when the cell is in a Commons and a
    /// block another author built. Creative bypasses; a joined client's table
    /// is empty (its server judges), so it never refuses here.
    pub(crate) fn commons_blocks_local_edit(&mut self, pidx: usize, cell: [i32; 3]) -> bool {
        self.commons_blocks_local_edit_as(pidx, cell, false)
    }

    /// [`Self::commons_blocks_local_edit`] for a site that may be a transformation of the cell
    /// (`transform`: a hoe, a salting, a tap, bone meal, T §6.2): that is no break, so the guest
    /// rule (T §7.5) lets it through; the Commons and Hearth rules above it do not.
    pub(crate) fn commons_blocks_local_edit_as(&mut self, pidx: usize, cell: [i32; 3], transform: bool) -> bool {
        if self.is_creative {
            return false;
        }
        // Tier 3 §7.5 — the same sites refuse an edit of the Hearth a standing Place names, or of a
        // Works block inside a Place, when the break rule would (a tool, a bucket or a block over it).
        let there = self.world.get_block(cell[0], cell[1], cell[2]);
        if (there == crate::block::HEARTH || crate::places::works::is_works_block(there))
            && !self.joined()
            && let Err(why) = self.judge_hearth_edit(pidx, cell, there, crate::block::AIR)
        {
            self.toast = Some((why.toast().to_string(), web_time::Instant::now() + std::time::Duration::from_secs(2)));
            return true;
        }
        if self.world.authors.is_empty() {
            return false;
        }
        // Tier 3 S2 (review of B3) — a door's (and a bed's) two halves go together (the break clears
        // the other half, `clear_pair`), so both cells are asked before either is cleared: a refused
        // companion refuses the whole break.
        if self.local_cell_protected(pidx, cell, transform) {
            return true;
        }
        if let Some(other) = self.pair_companion_of(cell)
            && self.local_cell_protected(pidx, other, transform)
        {
            return true;
        }
        false
    }

    /// The other half of the two-cell block at `cell` (a door's, or since playtest 12-01 P3 a
    /// bed's: what a break there clears together with it, `two_cell::companion`, the rule the
    /// server's `clear_pair` uses), if its matching half stands.
    pub(crate) fn pair_companion_of(&self, cell: [i32; 3]) -> Option<[i32; 3]> {
        crate::two_cell::companion(&self.world, cell)
    }

    /// The Commons rule and the guest rule (T §7.5) for one cell, with the toast of the refusal.
    fn local_cell_protected(&mut self, pidx: usize, cell: [i32; 3], transform: bool) -> bool {
        let who = self.author_for_seat(pidx);
        if !self.world.commons_protects(cell[0], cell[1], cell[2], who.as_ref()) {
            // Tier 3 S2 (T §7.5, the guest rule): a block another player placed, in a place the
            // seat is not of.
            // Its line is the Commons' ("Someone else built this."), so a guest seat and a guest
            // joiner (`SomeoneElsesBuild`) are told the same thing.
            if !transform && self.guest_seat_may_not_break(pidx, cell) {
                self.toast = Some((
                    SOMEONE_ELSE_BUILT_TOAST.to_string(),
                    web_time::Instant::now() + std::time::Duration::from_secs(2),
                ));
                return true;
            }
            return false;
        }
        self.toast = Some((
            SOMEONE_ELSE_BUILT_TOAST.to_string(),
            web_time::Instant::now() + std::time::Duration::from_secs(2),
        ));
        true
    }

    /// Tier 3 S2 (T §7.5) — would the guest rule refuse seat `pidx` breaking (or building over) the
    /// block at `cell`? The one decision every local site asks (the break path, the tool and bucket
    /// arms, a placement over a block). Creative bypasses it; a joined client's table is empty (its
    /// server judges).
    pub(crate) fn guest_seat_may_not_break(&self, pidx: usize, cell: [i32; 3]) -> bool {
        let key = crate::places::standing::standing_key(crate::places::standing::Body::Seat(pidx as u8));
        !self.joined()
            && crate::places::protect::guest_may_not_break(&self.world, (cell[0], cell[1], cell[2]), key.as_ref(), self.is_creative)
    }

    /// Tier 3 S1 — a local seat's Hearth edit (a placement of one, or turning the block `old` that
    /// stands at `cell` into `new`) through the one authority function (`places_edit::judge`), with
    /// the seat's standing key. Creative bypasses the break rule.
    pub(crate) fn judge_hearth_edit(
        &self,
        pidx: usize,
        cell: [i32; 3],
        old: crate::block::BlockId,
        new: crate::block::BlockId,
    ) -> Result<crate::places_edit::HearthEdit, crate::places::hearth::Refusal> {
        let key = crate::places::standing::standing_key(crate::places::standing::Body::Seat(pidx as u8));
        crate::places_edit::judge(&self.world, (cell[0], cell[1], cell[2]), old, new, key.as_ref(), self.is_creative)
    }

    /// Tier 3 S1 (T §3.1) — a joined client's prediction of the Hearth placement order from the
    /// Places it has been told of (`RemotePlaces`), asked before any item is taken or block
    /// predicted, Mirror and Strict alike: `Some(line)` means place nothing and show the line (a
    /// village's hearth already set, a claimed footprint, or no key on open land), `None` means
    /// place (the authority decides restore, founding and `MAX_PLACES`). In a world with no pace a
    /// Hearth is an ordinary block. See [`crate::places_client::hearth_placement_refusal`].
    pub(crate) fn hearth_placement_refusal(&self, x: i32, z: i32) -> Option<&'static str> {
        self.remote_client.as_ref().and_then(|rc| {
            crate::places_client::hearth_placement_refusal(rc.is_keyless(), self.world.pace, rc.remote_places(), x, z)
        })
    }

    /// Playtest 12-01 (P3) — why seat `pidx` may not put a bed's foot into `foot` (pointing the
    /// way its camera looks), asked before the bed is taken: no room for the head
    /// (`bed::placement_refusal`: AIR on solid ground), or, outside Creative, the head would stand
    /// in another player's plot (the authority refuses a joiner's head the same way,
    /// `HostedServer::cell_permitted`).
    pub(crate) fn bed_placement_refusal(&self, pidx: usize, foot: [i32; 3]) -> Option<&'static str> {
        let fwd = self.players[pidx].camera.forward();
        let f = crate::block_shape::facing_from_forward(fwd.x, fwd.z);
        crate::bed::placement_refusal(&self.world, &self.registry, foot, f).or_else(|| {
            let head = crate::bed::placed_head(foot, crate::bed::foot_meta(f))?;
            (!self.is_creative && crate::plot::is_in_foreign_plot(&self.world.plots, head[0], head[2], pidx))
                .then_some(crate::bed::NO_ROOM_TOAST)
        })
    }

    /// The author key a local seat's placements are recorded under. `None` on a
    /// joined client: its copy of the world is the server's to record, and its
    /// own table stays empty.
    pub(crate) fn author_for_seat(&self, pidx: usize) -> Option<AuthorKey> {
        if self.joined() {
            return None;
        }
        AuthorKey::seat(pidx)
    }

    /// Tier 3 S2 (T §7.2) — seat `pidx` has just placed or planted the block at `cell`, recorded
    /// under its key: the guest's pending row and seen set (`places::standing::note_author`), beside
    /// every local `record_author`. Nothing on a joined client (its server records and notes it).
    /// `free` is the placement's own free decision (S3): a free placement makes no Built deed row.
    pub(crate) fn note_local_author(&mut self, pidx: usize, cell: [i32; 3], free: bool) {
        let Some(key) = self.author_for_seat(pidx) else { return };
        let name = self.hosted_server.as_ref().and_then(|hs| hs.roster_name(&key)).unwrap_or_default();
        crate::places::standing::note_author(&mut self.world, (cell[0], cell[1], cell[2]), &key, &name, free);
    }

    /// Tier 3 S2 (T §7.2) — the items a Commons Shelf at `pos` holds now; `None` if the block there
    /// is no Shelf (or a joined client, whose server notes the transfer).
    pub(crate) fn local_shelf_items(&self, pos: (i32, i32, i32)) -> Option<i64> {
        if self.joined() || self.world.get_block(pos.0, pos.1, pos.2) != crate::block::COMMONS_SHELF {
            return None;
        }
        let chest = self.world.chest_at(pos)?;
        Some(chest.slots.iter().flatten().map(|s| i64::from(s.count)).sum())
    }

    /// Tier 3 S2 (T §7.2) — the Shelf hook for a local seat: the Commons Shelf at `cell` now holds
    /// `delta` more items (fewer, if negative) after seat `pidx`'s window clicks. Nothing on a
    /// joined client (its server notes the op it served).
    pub(crate) fn note_local_shelf(&mut self, pidx: usize, cell: [i32; 3], delta: i32) {
        let Some(key) = self.author_for_seat(pidx) else { return };
        let name = self.hosted_server.as_ref().and_then(|hs| hs.roster_name(&key)).unwrap_or_default();
        let day = crate::shelf::day_of_tick(self.tick_counter);
        crate::places::standing::note_shelf_transfer(&mut self.world, (cell[0], cell[1], cell[2]), &key, &name, day, delta);
    }

    /// Tier 3 S2 (T §7.2) — seat `pidx` is about to change the block at `cell` by hand (a break, a
    /// replacement, a bucket's fill, an erasure): `places::standing::note_cleared`, called just before
    /// the change at every local site that applies an accepted hand edit. A transformation (hoe, bone
    /// meal, salt, tap) never calls it.
    pub(crate) fn note_local_cleared(&mut self, pidx: usize, cell: [i32; 3]) {
        let Some(key) = self.author_for_seat(pidx) else { return };
        crate::places::standing::note_cleared(&mut self.world, (cell[0], cell[1], cell[2]), &key);
    }
}

impl crate::world::World {
    /// Record who placed the block at `(x, y, z)`; `None` leaves it anonymous.
    /// Call after the placement has set the placed bit, at a site that knows
    /// who is acting.
    pub fn record_author(&mut self, x: i32, y: i32, z: i32, key: Option<&AuthorKey>) {
        self.authors.set(chunk_of(x, y, z), cell_of(x, y, z), key);
    }

    /// The recorded author of the block at `(x, y, z)`, if its placed bit is
    /// still set and the cell holds a block (a stale entry, or one on AIR left
    /// by a blast or a fire, never answers).
    pub fn author_at(&self, x: i32, y: i32, z: i32) -> Option<&AuthorKey> {
        if self.authors.is_empty()
            || !self.is_placed(x, y, z)
            || self.get_block(x, y, z) == crate::block::AIR
        {
            return None;
        }
        self.authors.get(chunk_of(x, y, z), cell_of(x, y, z))
    }

    /// Set a block, flag it player-placed and record its author.
    ///
    /// A paid placement: the cell carries no free bit. Every placing arm that has made the free
    /// decision ([`Self::place_player_block_as_deciding`]) passes it through; this one stays for the
    /// paths that are never free (the Plan stamp until its cells are decided per cell, and world
    /// systems).
    pub fn place_player_block_as(&mut self, x: i32, y: i32, z: i32, block: crate::block::BlockId, key: Option<&AuthorKey>) {
        self.place_player_block_as_deciding(x, y, z, block, key, false);
    }

    /// Tier 3 S3 (T §6.2) — [`Self::place_player_block_as`] with the placement's free decision
    /// (`places::free_here`, made once before any taker ran): a free placement marks the cell's free
    /// bit right after the placed bit and the author; a paid one leaves the cell with none.
    pub fn place_player_block_as_deciding(
        &mut self,
        x: i32,
        y: i32,
        z: i32,
        block: crate::block::BlockId,
        key: Option<&AuthorKey>,
        free: bool,
    ) {
        self.place_player_block(x, y, z, block);
        self.record_author(x, y, z, key);
        if free {
            self.set_free_cell(x, y, z);
        } else {
            self.clear_free_cell(x, y, z);
        }
    }

    /// Would `who` breaking (or building over) the block at `(x, y, z)` be
    /// refused by Commons protection? True in a Commons footprint when the
    /// cell has a recorded author who is someone else. The creative bypass is
    /// the caller's.
    pub fn commons_protects(&self, x: i32, y: i32, z: i32, who: Option<&AuthorKey>) -> bool {
        if self.authors.is_empty() {
            return false;
        }
        if !is_someone_elses(self.author_at(x, y, z), who) {
            return false;
        }
        // The marker itself is anyone's to take down (the Tier 1 rule): a
        // Commons nobody can remove would be a claim, not a shared place.
        if self.get_block(x, y, z) == crate::block::COMMONS_STONE {
            return false;
        }
        self.commons_areas().iter().any(|c| c.overlaps(x, x, z, z))
    }

    /// Distinct recorded authors of placed blocks in region `(cx, cz)` (a chunk
    /// column), up to [`MAX_COUNTED_AUTHORS`].
    pub fn authors_in_region(&self, cx: i32, cz: i32) -> usize {
        if self.authors.is_empty() {
            return 0;
        }
        let chunks = (0..=crate::world::MAX_CHUNK_Y).map(|cy| (cx, cy, cz));
        self.authors.distinct_authors(chunks, MAX_COUNTED_AUTHORS, |pos, cell| {
            let (lx, ly, lz) = local_of(cell);
            self.get_chunk(pos.0, pos.1, pos.2)
                .is_some_and(|c| c.is_placed(lx, ly, lz) && c.get(lx, ly, lz) != crate::block::AIR)
        })
    }

    /// Crash reconciliation, on a restore: chunk files and the world record are
    /// written separately, so an entry may point at a cell that is no longer
    /// placed (or at a chunk that is gone). Drop those. Also drops Plan
    /// starters whose build is not in the world.
    pub fn reconcile_authors(&mut self) {
        let mut dropped = 0usize;
        for pos in self.authors.chunk_positions() {
            let placed_cells: Option<Vec<u16>> = self.chunk_for_block_read(pos.0, pos.1, pos.2).map(|c| {
                self.authors
                    .cells_in_chunk(pos)
                    .filter(|&(cell, _)| {
                        let (lx, ly, lz) = local_of(cell);
                        c.is_placed(lx, ly, lz)
                    })
                    .map(|(cell, _)| cell)
                    .collect()
            });
            match placed_cells {
                None => {
                    dropped += self.authors.len_in_chunk(pos);
                    self.authors.drop_chunk(pos);
                }
                Some(mut keep) => {
                    keep.sort_unstable();
                    dropped += self.authors.retain_in_chunk(pos, |cell| keep.binary_search(&cell).is_ok());
                }
            }
        }
        let anchors = &self.construction_anchors;
        self.authors.retain_starters(|a| anchors.contains_key(&a));
        if dropped > 0 {
            log::warn!("world load: {dropped} authorship entr(ies) pointed at cells no longer placed; dropped");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::block;
    use crate::world::World;

    fn npub(s: &str) -> AuthorKey {
        AuthorKey::Npub(s.to_string())
    }

    #[test]
    fn cell_and_local_agree_and_match_the_chunk_index() {
        for &(x, y, z) in &[(0, 0, 0), (15, 15, 15), (-1, -1, -1), (17, 33, -20), (5, 255, 9)] {
            let cell = cell_of(x, y, z);
            let (lx, ly, lz) = local_of(cell);
            assert_eq!(
                (lx as i32, ly as i32, lz as i32),
                (x.rem_euclid(16), y.rem_euclid(16), z.rem_euclid(16)),
                "{x},{y},{z}"
            );
        }
        // The cell index is the chunk's own flat index.
        let mut w = World::new();
        w.set_block(3, 5, 7, block::STONE);
        let c = w.get_chunk(0, 0, 0).unwrap();
        assert_eq!(c.get(3, 5, 7), block::STONE);
        assert_eq!(cell_of(3, 5, 7) as usize, 3 + 7 * 16 + 5 * 256);
    }

    #[test]
    fn commissioner_strings_map_to_keys() {
        assert_eq!(AuthorKey::from_commissioner("local-player-0"), Some(AuthorKey::Local(0)));
        assert_eq!(AuthorKey::from_commissioner("local-player-3"), Some(AuthorKey::Local(3)));
        assert_eq!(AuthorKey::from_commissioner("local-player-x"), None);
        assert_eq!(AuthorKey::from_commissioner(""), None);
        assert_eq!(AuthorKey::from_commissioner("npub1abc"), Some(npub("npub1abc")));
    }

    #[test]
    fn set_get_replace_and_clear() {
        let mut a = Authorship::new();
        assert!(a.is_empty());
        a.set((0, 0, 0), 7, Some(&AuthorKey::Local(0)));
        assert_eq!(a.get((0, 0, 0), 7), Some(&AuthorKey::Local(0)));
        a.set((0, 0, 0), 7, Some(&npub("a")));
        assert_eq!(a.get((0, 0, 0), 7), Some(&npub("a")), "a later placer replaces");
        a.set((0, 0, 0), 7, None);
        assert_eq!(a.get((0, 0, 0), 7), None, "an anonymous placement clears");
        assert!(a.is_empty(), "the empty chunk map is gone");
        a.set((1, 2, 3), 9, Some(&AuthorKey::Local(1)));
        a.clear_cell((1, 2, 3), 9);
        assert!(a.is_empty());
    }

    #[test]
    fn a_full_key_table_and_a_full_chunk_leave_new_placements_anonymous() {
        let mut a = Authorship::new();
        for i in 0..MAX_KEYS {
            assert!(a.intern(&npub(&i.to_string())).is_some());
        }
        a.set((0, 0, 0), 1, Some(&npub("one-more")));
        assert_eq!(a.get((0, 0, 0), 1), None, "a 65,536th key is anonymous");
        a.set((0, 0, 0), 1, Some(&npub("3")));
        assert_eq!(a.get((0, 0, 0), 1), Some(&npub("3")), "an existing key still works");

        let mut b = Authorship::new();
        for cell in 0..MAX_ENTRIES_PER_CHUNK as u16 {
            b.set((0, 0, 0), cell, Some(&AuthorKey::Local(0)));
        }
        assert_eq!(b.len_in_chunk((0, 0, 0)), 4096);
    }

    /// Placing, replacing and breaking in any order, against a plain sorted map.
    #[test]
    fn a_chunks_cells_stay_in_order_through_any_play() {
        let mut a = Authorship::new();
        let mut expected = std::collections::BTreeMap::new();
        let at = (2, -1, 7);
        let mut dice = 0x9E37_79B9_u32;
        for step in 0..20_000 {
            dice ^= dice << 13;
            dice ^= dice >> 17;
            dice ^= dice << 5;
            let cell = (dice % 4096) as u16;
            if dice & 0x3000_0000 == 0 {
                a.clear_cell(at, cell);
                expected.remove(&cell);
            } else {
                let seat = (dice >> 12) as u8 % 4;
                a.set(at, cell, Some(&AuthorKey::Local(seat)));
                expected.insert(cell, seat);
            }
            assert_eq!(a.get(at, cell), expected.get(&cell).map(|&seat| AuthorKey::Local(seat)).as_ref(), "{step}");
        }
        a.retain_in_chunk(at, |cell| cell % 3 != 0);
        expected.retain(|cell, _| cell % 3 != 0);
        assert_eq!(a.len_in_chunk(at), expected.len());
        let saved = a.to_saved().unwrap();
        let cells: Vec<_> = saved.chunks[0].3.iter().map(|&(cell, id)| (cell, saved.keys[id as usize].clone())).collect();
        assert_eq!(cells, expected.into_iter().map(|(cell, seat)| (cell, AuthorKey::Local(seat))).collect::<Vec<_>>());
        assert_eq!(Authorship::from_saved(&saved).to_saved(), Some(saved));
    }

    #[test]
    fn the_saved_form_is_canonical_whatever_the_order_of_building() {
        let build = |order: &[(i32, u16, AuthorKey)]| {
            let mut a = Authorship::new();
            for (cx, cell, k) in order {
                a.set((*cx, 0, 0), *cell, Some(k));
            }
            a.set_starter((5, 6, 7), Some(&npub("zed")));
            a.to_saved().unwrap()
        };
        let one = [(0, 3, npub("zed")), (2, 9, AuthorKey::Local(1)), (0, 1, npub("amy")), (-1, 4, AuthorKey::Local(0))];
        let mut two = one.clone();
        two.reverse();
        assert_eq!(build(&one), build(&two), "same world, same bytes");
        let saved = build(&one);
        assert!(saved.keys.windows(2).all(|w| w[0] < w[1]), "keys sorted: {:?}", saved.keys);
        assert!(saved.chunks.windows(2).all(|w| (w[0].0, w[0].1, w[0].2) < (w[1].0, w[1].1, w[1].2)));
        assert!(saved.chunks.iter().all(|c| c.3.windows(2).all(|w| w[0].0 < w[1].0)), "cells sorted");
        let bytes = bincode::serialize(&saved).unwrap();
        assert_eq!(bytes, bincode::serialize(&build(&two)).unwrap());
    }

    #[test]
    fn a_save_round_trips_and_unused_keys_are_not_kept() {
        let mut a = Authorship::new();
        a.set((0, 0, 0), 1, Some(&npub("a")));
        a.set((0, 0, 0), 2, Some(&npub("b")));
        a.set_starter((1, 2, 3), Some(&AuthorKey::Local(2)));
        a.clear_cell((0, 0, 0), 2);
        let saved = a.to_saved().unwrap();
        assert_eq!(saved.keys, vec![AuthorKey::Local(2), npub("a")], "b has no cell left");
        let back = Authorship::from_saved(&saved);
        assert_eq!(back.get((0, 0, 0), 1), Some(&npub("a")));
        assert_eq!(back.starter((1, 2, 3)), Some(&AuthorKey::Local(2)));
        assert_eq!(back.to_saved().unwrap(), saved);
        assert!(Authorship::new().to_saved().is_none(), "nothing recorded saves as absent");
    }

    #[test]
    fn invalid_records_are_dropped_not_refused() {
        let saved = SavedAuthorship {
            keys: vec![AuthorKey::Local(0), npub("a"), AuthorKey::Local(0)],
            chunks: vec![
                (0, 0, 0, vec![(1, 0), (2, 9), (4096, 0), (3, 1), (3, 0)]),
                (1, 0, 0, vec![(5, 1)]),
            ],
            starters: vec![(1, 2, 3, 77), (4, 5, 6, 1)],
        };
        let t = Authorship::from_saved(&saved);
        assert_eq!(t.get((0, 0, 0), 1), Some(&AuthorKey::Local(0)));
        assert_eq!(t.get((0, 0, 0), 2), None, "unknown key index");
        assert_eq!(t.get((0, 0, 0), 3), Some(&npub("a")), "the first of a repeated cell stands");
        assert_eq!(t.len_in_chunk((0, 0, 0)), 2, "bad cell index 4096 and the repeat are dropped");
        assert_eq!(t.get((1, 0, 0), 5), Some(&npub("a")));
        assert_eq!(t.starter((1, 2, 3)), None);
        assert_eq!(t.starter((4, 5, 6)), Some(&npub("a")));
    }

    #[test]
    fn built_together_calibration() {
        assert_eq!(built_together(0), 0.0);
        assert_eq!(built_together(1), 0.0, "one builder is never together");
        assert!((built_together(2) - 0.3935).abs() < 1e-3);
        assert!((built_together(3) - 0.6321).abs() < 1e-3);
        assert!((built_together(5) - 0.8647).abs() < 1e-3);
        assert!(built_together(8) > 0.96);
        assert_eq!(built_together(8), built_together(100), "capped at eight");
        let mut last = 0.0;
        for n in 0..=8 {
            let b = built_together(n);
            assert!(b >= last && (0.0..1.0).contains(&b), "{n}: {b}");
            last = b;
        }
    }

    #[test]
    fn unknown_author_is_free_and_own_is_free() {
        let me = AuthorKey::Local(0);
        assert!(!is_someone_elses(None, Some(&me)));
        assert!(!is_someone_elses(None, None));
        assert!(!is_someone_elses(Some(&me), Some(&me)));
        assert!(is_someone_elses(Some(&me), Some(&npub("x"))));
        assert!(is_someone_elses(Some(&me), None), "a guest cannot break an authored block");
    }

    #[test]
    fn the_clear_funnel_drops_the_author_and_a_stale_entry_never_answers() {
        let mut w = World::new();
        w.place_player_block_as(3, 70, 3, block::STONE, Some(&AuthorKey::Local(0)));
        assert_eq!(w.author_at(3, 70, 3), Some(&AuthorKey::Local(0)));
        w.set_placed(3, 70, 3, false);
        assert_eq!(w.author_at(3, 70, 3), None);
        assert!(w.authors.is_empty(), "the funnel dropped the entry itself");
        // A natural block has no author even if one is recorded by mistake.
        w.set_block(4, 70, 3, block::STONE);
        w.record_author(4, 70, 3, Some(&AuthorKey::Local(0)));
        assert_eq!(w.author_at(4, 70, 3), None);
    }

    #[test]
    fn reconciliation_drops_entries_that_are_not_placed_and_orphan_starters() {
        let mut w = World::new();
        w.place_player_block_as(3, 70, 3, block::STONE, Some(&AuthorKey::Local(0)));
        w.place_player_block_as(5, 70, 3, block::STONE, Some(&npub("a")));
        // A crash left an entry for a cell whose bit is clear (the chunk file is older than the record).
        w.authors.set(chunk_of(6, 70, 3), cell_of(6, 70, 3), Some(&npub("a")));
        // And one for a chunk that is not there at all.
        w.authors.set((40, 0, 40), 5, Some(&npub("a")));
        w.authors.set_starter((9, 9, 9), Some(&npub("a")));
        w.reconcile_authors();
        assert_eq!(w.authors.total(), 2);
        assert_eq!(w.author_at(3, 70, 3), Some(&AuthorKey::Local(0)));
        assert_eq!(w.author_at(5, 70, 3), Some(&npub("a")));
        assert_eq!(w.authors.starter((9, 9, 9)), None, "no build there");
    }

    #[test]
    fn distinct_authors_counts_only_live_placed_blocks_and_caps() {
        let mut w = World::new();
        for i in 0..12 {
            w.place_player_block_as(i, 70, 1, block::STONE, Some(&npub(&format!("k{i}"))));
        }
        assert_eq!(w.authors_in_region(0, 0), MAX_COUNTED_AUTHORS, "capped");
        let mut w = World::new();
        w.place_player_block_as(1, 70, 1, block::STONE, Some(&npub("a")));
        w.place_player_block_as(2, 70, 1, block::STONE, Some(&npub("a")));
        assert_eq!(w.authors_in_region(0, 0), 1);
        w.place_player_block_as(40, 70, 1, block::STONE, Some(&npub("b")));
        assert_eq!(w.authors_in_region(0, 0), 1, "the other region is not this one");
        w.place_player_block_as(3, 200, 1, block::STONE, Some(&npub("b")));
        assert_eq!(w.authors_in_region(0, 0), 2, "any height of the column counts");
        w.set_block(3, 200, 1, block::AIR);
        assert_eq!(w.authors_in_region(0, 0), 1, "a block burnt away leaves no author behind");
    }

    #[test]
    fn neutralise_maps_seat_zero_and_anonymises_other_seats() {
        let mut a = Authorship::new();
        a.set((0, 0, 0), 1, Some(&AuthorKey::Local(0)));
        a.set((0, 0, 0), 2, Some(&AuthorKey::Local(1)));
        a.set((0, 0, 0), 3, Some(&npub("friend")));
        a.set_starter((1, 1, 1), Some(&AuthorKey::Local(0)));
        let mut saved = a.to_saved().unwrap();
        saved.neutralise("npub1me");
        assert!(!saved.has_seat_keys());
        let t = Authorship::from_saved(&saved);
        assert_eq!(t.get((0, 0, 0), 1), Some(&npub("npub1me")));
        assert_eq!(t.get((0, 0, 0), 2), None);
        assert_eq!(t.get((0, 0, 0), 3), Some(&npub("friend")));
        assert_eq!(t.starter((1, 1, 1)), Some(&npub("npub1me")));
    }
}
