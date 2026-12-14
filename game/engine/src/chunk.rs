//! Chunk storage — 16x16x16 sub-chunks.
//!
//! Spec 02 Section 2: Chunks are 16x16x16 blocks. Each sub-chunk stores block data
//! in a palette-compressed format. For the prototype, we use a flat u16 array.
//! Palette compression is a future optimisation.

use crate::block::{BlockId, AIR};

pub const CHUNK_SIZE: usize = 16;
pub const CHUNK_VOLUME: usize = CHUNK_SIZE * CHUNK_SIZE * CHUNK_SIZE;

/// Number of `u64` words in the per-voxel "player-placed" bitmask
/// (one bit per voxel). `CHUNK_VOLUME / 64`.
pub(crate) const PLACED_WORDS: usize = CHUNK_VOLUME / 64;
/// Serialized byte length of the placed mask (`CHUNK_VOLUME / 8`).
/// Internal to the chunk codec — not part of the crate API.
const PLACED_MASK_BYTES: usize = CHUNK_VOLUME / 8;

#[cfg(test)]
thread_local! {
    /// Test-only: how many full recounts ([`Chunk::recount_non_air`]) this
    /// thread has run. Per-thread, so parallel tests cannot disturb each other.
    static FULL_SCANS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Test-only reader for the thread's full-recount counter.
#[cfg(test)]
pub(crate) fn full_scans_on_this_thread() -> usize {
    FULL_SCANS.with(std::cell::Cell::get)
}

/// A 16x16x16 sub-chunk of block data.
#[derive(Clone)]
pub struct Chunk {
    /// Flat array of block IDs. Index = x + z * 16 + y * 256.
    blocks: [BlockId; CHUNK_VOLUME],
    /// How many cells of `blocks` are not `AIR`. Maintained on every write
    /// (`set`, `from_wire_bytes`) so [`Chunk::is_empty`] is O(1) — the world sims ask
    /// "does this column hold a real block?" per entity per tick. `blocks` is
    /// private, so those two are the only places it can change; the
    /// `non_air_count_*` tests pin the count against a full recount.
    non_air: u16,
    /// How many cells hold a piston (plain or sticky), and how many a hopper.
    /// Maintained exactly like `non_air` (in `set` and `from_wire_bytes`, the only
    /// writers of `blocks`), so the per-tick machine passes can skip every
    /// chunk that has none instead of reading all 4096 cells of every loaded
    /// chunk (`World::chunks_with_pistons` / `chunks_with_hoppers`). The
    /// `machine_counts_*` tests pin both against a full recount.
    pistons: u16,
    hoppers: u16,
    /// Local audio only. Skip every section without a turning wheel.
    /// Derived alongside the machine counts, never serialised.
    turning_wheels: u16,
    /// Living world S3 — how many cells hold a Commons Stone, and how many a
    /// Feast Marker. Maintained exactly like the machine counters, so the
    /// bloom feed and the Plot/Commons overlap checks skip every chunk that
    /// has none (`World::commons_areas` / `feast_markers`).
    commons: u16,
    feast_markers: u16,
    /// Living world Tier 2 S6 — how many cells hold a Commons Shelf. Kept like
    /// the counters above, so the shelf sweep and the bloom scan skip every
    /// chunk that has none (`World::shelf_cells_in_column`, `World::shelves`).
    shelves: u16,
    /// Growth pass — how many cells hold a crop (any stage, `growth::is_crop`),
    /// a Blighted Crop, and a planted sapling. Kept like the counters above, so
    /// the 100-tick growth scans skip every chunk that has none
    /// (`World::chunks_with_crops` / `chunks_with_saplings`) instead of reading
    /// all 4096 cells of every loaded chunk. Runtime only: never saved.
    crops: u16,
    blighted: u16,
    saplings: u16,
    /// How many cells hold a block that falls when unsupported (`block::falls`).
    /// Kept like the counters above, so the falling-block pass reads only the
    /// chunks that hold one.
    falling: u16,
    /// Spec 30 — packed per-voxel light: `(sky_light << 4) | block_light`.
    /// Each nibble is 0..15. Initialised to 0 (dark); world-gen + place
    /// hooks fill in via the `lighting` BFS module. Not persisted on
    /// save — recomputed on load via `lighting::initial_pass_for_column`.
    light: [u8; CHUNK_VOLUME],
    /// Spec 06 §2.2 anti-farming — one bit per voxel: set when a *player*
    /// placed the block in this cell. Breaking a player-placed block earns
    /// no proof-of-play hash/work (you still recover the item). Natural /
    /// world-gen blocks have the bit clear and earn work normally.
    /// Persisted alongside `blocks`; absent in pre-feature saves (all-natural).
    placed: [u64; PLACED_WORDS],
    /// Joined rendering only. A bare leaf delta has no placement bit. Preserve its colour
    /// until the next complete section replaces it with known provenance.
    unclassified_leaves: Option<Box<[u64; PLACED_WORDS]>>,
    /// True if the mesh needs rebuilding.
    pub mesh_dirty: bool,
    /// Spec 02 §7.5 — "this chunk must survive an unload": it differs from pure
    /// world-gen (a post-generation block / placed-bit change) or it came from a
    /// save / the network (`from_wire_bytes`). An unloaded column with any `persist`
    /// chunk moves to `World::evicted` instead of being dropped. Runtime-only:
    /// NOT serialised (`wire_bytes` / `from_wire_bytes` layout unchanged). Set by the
    /// `World` block setters outside world-gen; light writes never touch it.
    persist: bool,
}

impl Chunk {
    pub fn new() -> Self {
        Self {
            blocks: [AIR; CHUNK_VOLUME],
            non_air: 0,
            pistons: 0,
            hoppers: 0,
            turning_wheels: 0,
            commons: 0,
            feast_markers: 0,
            shelves: 0,
            crops: 0,
            blighted: 0,
            saplings: 0,
            falling: 0,
            light: [0; CHUNK_VOLUME],
            placed: [0; PLACED_WORDS],
            unclassified_leaves: None,
            mesh_dirty: true,
            persist: false,
        }
    }

    /// An all-air chunk lit as open sky (sky light 15 in every cell, no block
    /// light): what an absent section reads as. For a section a write conjures
    /// above a column's terrain (`World::conjured_chunk`).
    pub fn new_open_sky() -> Self {
        let mut c = Self::new();
        c.light = [15 << 4; CHUNK_VOLUME];
        c
    }

    /// Spec 02 §7.5 — must this chunk survive an unload? See the field doc.
    #[inline]
    pub fn persist(&self) -> bool {
        self.persist
    }

    /// Mark this chunk as persist-worthy (edited after generation, or loaded).
    #[inline]
    pub fn mark_persist(&mut self) {
        self.persist = true;
    }

    /// Keep slice 2b — clear the flag: a restored column whose run had not
    /// edited it (a load marks everything it reads).
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn clear_persist(&mut self) {
        self.persist = false;
    }

    /// Keep slice 2b — call `f` with the local `(x, y, z)` of every cell holding
    /// `block`. A flat scan of the array, so a whole world costs milliseconds.
    pub(crate) fn for_each_cell_of(&self, block: BlockId, mut f: impl FnMut(usize, usize, usize)) {
        if self.is_empty() {
            return;
        }
        for (i, &b) in self.blocks.iter().enumerate() {
            if b == block {
                f(i % CHUNK_SIZE, i / (CHUNK_SIZE * CHUNK_SIZE), (i / CHUNK_SIZE) % CHUNK_SIZE);
            }
        }
    }

    /// Tier 3 S3 (T §11.2) — [`Self::for_each_cell_of`] for every block `wanted` accepts, in one flat scan
    /// (the restore's check of power devices asks it once per chunk, not once per block id).
    pub(crate) fn for_each_cell_where(&self, wanted: impl Fn(BlockId) -> bool, mut f: impl FnMut(BlockId, usize, usize, usize)) {
        if self.is_empty() {
            return;
        }
        for (i, &b) in self.blocks.iter().enumerate() {
            if wanted(b) {
                f(b, i % CHUNK_SIZE, i / (CHUNK_SIZE * CHUNK_SIZE), (i / CHUNK_SIZE) % CHUNK_SIZE);
            }
        }
    }

    /// Convert local (x, y, z) to flat array index.
    /// x, y, z must be in 0..16.
    #[inline]
    fn index(x: usize, y: usize, z: usize) -> usize {
        debug_assert!(x < CHUNK_SIZE && y < CHUNK_SIZE && z < CHUNK_SIZE);
        x + z * CHUNK_SIZE + y * CHUNK_SIZE * CHUNK_SIZE
    }

    #[inline]
    pub fn get(&self, x: usize, y: usize, z: usize) -> BlockId {
        self.blocks[Self::index(x, y, z)]
    }

    #[inline]
    pub fn set(&mut self, x: usize, y: usize, z: usize, block: BlockId) {
        let slot = &mut self.blocks[Self::index(x, y, z)];
        let old = *slot;
        let was_air = old == AIR;
        *slot = block;
        match (was_air, block == AIR) {
            (true, false) => self.non_air += 1,
            (false, true) => self.non_air -= 1,
            _ => {}
        }
        if old != block {
            self.track_machine(old, false);
            self.track_machine(block, true);
        }
        self.mesh_dirty = true;
    }

    /// Keep the per-chunk block counters (machines, gatherings, shelves, crops,
    /// blighted crops, saplings) in step with a cell gaining
    /// (`add`) or losing a block.
    #[inline]
    fn track_machine(&mut self, block: BlockId, add: bool) {
        let counter = match block {
            crate::block::PISTON | crate::block::STICKY_PISTON => &mut self.pistons,
            crate::block::HOPPER => &mut self.hoppers,
            crate::block::WATER_WHEEL_TURNING => &mut self.turning_wheels,
            crate::block::COMMONS_STONE => &mut self.commons,
            crate::block::FEAST_MARKER => &mut self.feast_markers,
            crate::block::COMMONS_SHELF => &mut self.shelves,
            crate::block::BLIGHTED_CROP => &mut self.blighted,
            b if crate::growth::is_crop(b) => &mut self.crops,
            b if crate::block::is_sapling_block(b) => &mut self.saplings,
            b if crate::block::falls(b) => &mut self.falling,
            _ => return,
        };
        if add {
            *counter += 1;
        } else {
            *counter -= 1;
        }
    }

    /// Does this chunk hold at least one piston (plain or sticky)? O(1).
    #[inline]
    pub(crate) fn has_pistons(&self) -> bool {
        self.pistons != 0
    }

    /// Does this chunk hold at least one hopper? O(1).
    #[inline]
    pub(crate) fn has_hoppers(&self) -> bool {
        self.hoppers != 0
    }

    #[inline]
    pub(crate) fn has_turning_wheels(&self) -> bool {
        self.turning_wheels != 0
    }

    /// Does this chunk hold at least one Commons Stone? O(1).
    #[inline]
    pub(crate) fn has_commons(&self) -> bool {
        self.commons != 0
    }

    /// Does this chunk hold at least one Feast Marker? O(1).
    #[inline]
    pub(crate) fn has_feast_markers(&self) -> bool {
        self.feast_markers != 0
    }

    /// Does this chunk hold at least one Commons Shelf? O(1).
    #[inline]
    pub(crate) fn has_shelves(&self) -> bool {
        self.shelves != 0
    }

    /// Does this chunk hold at least one crop (any stage)? O(1).
    #[inline]
    pub(crate) fn has_crops(&self) -> bool {
        self.crops != 0
    }

    /// Does this chunk hold at least one Blighted Crop? O(1).
    #[inline]
    pub(crate) fn has_blighted(&self) -> bool {
        self.blighted != 0
    }

    /// Does this chunk hold at least one planted sapling? O(1).
    #[inline]
    pub(crate) fn has_saplings(&self) -> bool {
        self.saplings != 0
    }

    /// Does this chunk hold at least one block that falls when unsupported
    /// (`block::falls`)? O(1).
    #[inline]
    pub(crate) fn has_falling(&self) -> bool {
        self.falling != 0
    }

    /// Full recount of (crops, blighted crops, saplings) — the oracle the
    /// maintained counters are tested against. Test-only.
    #[cfg(test)]
    pub(crate) fn recount_farming(&self) -> (usize, usize, usize) {
        let count = |f: fn(BlockId) -> bool| self.blocks.iter().filter(|&&b| f(b)).count();
        (
            count(crate::growth::is_crop),
            count(|b| b == crate::block::BLIGHTED_CROP),
            count(crate::block::is_sapling_block),
        )
    }

    /// Full recount of (commons stones, feast markers) — the oracle the
    /// maintained counters are tested against. Test-only.
    #[cfg(test)]
    pub(crate) fn recount_gatherings(&self) -> (usize, usize) {
        let count = |id: BlockId| self.blocks.iter().filter(|&&b| b == id).count();
        (count(crate::block::COMMONS_STONE), count(crate::block::FEAST_MARKER))
    }

    /// Full recount of (pistons, hoppers) — the oracle the maintained
    /// counters are tested against. Test-only.
    #[cfg(test)]
    pub(crate) fn recount_machines(&self) -> (usize, usize) {
        let count = |f: fn(BlockId) -> bool| self.blocks.iter().filter(|&&b| f(b)).count();
        (
            count(|b| b == crate::block::PISTON || b == crate::block::STICKY_PISTON),
            count(|b| b == crate::block::HOPPER),
        )
    }

    /// Whether any cell holds a block `pred` accepts (a full scan of the 4096
    /// cells; for a load-time check, not a per-tick one).
    pub(crate) fn holds_any(&self, pred: impl Fn(BlockId) -> bool) -> bool {
        self.blocks.iter().any(|&b| pred(b))
    }

    /// Check if chunk is entirely air. O(1): reads the maintained
    /// [`Chunk::non_air_count`], never scans the cells.
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.non_air == 0
    }

    /// How many cells hold a block other than `AIR`. O(1).
    #[inline]
    pub(crate) fn non_air_count(&self) -> usize {
        usize::from(self.non_air)
    }

    /// Every cell holding a block other than `AIR`, as (flat cell index
    /// `x + z*16 + y*256`, block), in index order. Reads the array only — no
    /// world lookups (the chunk push's side-data scans, Phase B2a).
    pub(crate) fn non_air_cells(&self) -> impl Iterator<Item = (u16, BlockId)> + '_ {
        self.blocks
            .iter()
            .enumerate()
            .filter(|&(_, &b)| b != AIR)
            .map(|(i, &b)| (i as u16, b))
    }

    /// Phase B2b — do `self` and `other` hold the same blocks and the same
    /// player-placed bits? Light, `persist` and `mesh_dirty` are not content.
    pub(crate) fn same_content(&self, other: &Chunk) -> bool {
        self.non_air == other.non_air && self.blocks == other.blocks && self.placed == other.placed
    }

    /// Phase B2b — all air with no player-placed bit: the same content as an
    /// absent chunk.
    pub(crate) fn is_bare(&self) -> bool {
        self.non_air == 0 && self.placed.iter().all(|&w| w == 0)
    }

    /// Full recount of the non-air cells — the oracle the maintained count is
    /// tested against. Test-only; it bumps [`full_scans_on_this_thread`] so a
    /// test can pin that a code path never calls it.
    #[cfg(test)]
    pub(crate) fn recount_non_air(&self) -> usize {
        FULL_SCANS.with(|c| c.set(c.get() + 1));
        self.blocks.iter().filter(|&&b| b != AIR).count()
    }

    // ── Spec 06 §2.2 — per-voxel "player-placed" mask ────────────────

    /// True if the block at (x, y, z) was placed by a player (and so earns
    /// no proof-of-play work when broken). x, y, z must be in 0..16.
    #[inline]
    pub fn is_placed(&self, x: usize, y: usize, z: usize) -> bool {
        let idx = Self::index(x, y, z);
        (self.placed[idx / 64] >> (idx % 64)) & 1 == 1
    }

    pub(crate) fn preserve_leaf_colour(&mut self, idx: usize) {
        let mask = self.unclassified_leaves.get_or_insert_with(|| Box::new([0; PLACED_WORDS]));
        mask[idx / 64] |= 1 << (idx % 64);
    }

    pub(crate) fn natural_leaf(&self, x: usize, y: usize, z: usize) -> bool {
        let idx = Self::index(x, y, z);
        let unknown = self.unclassified_leaves.as_ref().map_or(0, |mask| mask[idx / 64]);
        (self.placed[idx / 64] | unknown) & (1 << (idx % 64)) == 0
    }

    /// Mark / unmark the block at (x, y, z) as player-placed.
    #[inline]
    pub fn set_placed(&mut self, x: usize, y: usize, z: usize, placed: bool) {
        let idx = Self::index(x, y, z);
        let word = &mut self.placed[idx / 64];
        let bit = 1u64 << (idx % 64);
        if placed {
            *word |= bit;
        } else {
            *word &= !bit;
        }
    }

    /// Tier 3 S3 (T §11.2) — the placed mask as its 64 words, in the order of the wire bytes, with
    /// every bit on an air cell cleared: the cells `chunk_record` may keep a free bit against (free
    /// implies placed and standing; a stale placed bit on air, as [`Self::placed_count`] knows, does
    /// not count). [D] (S3, review of C4, 2026-11-19).
    pub(crate) fn placed_solid_words(&self) -> [u64; PLACED_WORDS] {
        let mut out = self.placed;
        for (w, word) in out.iter_mut().enumerate() {
            let mut bits = *word;
            while bits != 0 {
                let b = bits.trailing_zeros() as usize;
                bits &= bits - 1;
                if self.blocks[w * 64 + b] == crate::block::AIR {
                    *word &= !(1u64 << b);
                }
            }
        }
        out
    }

    /// Living world Tier 2 S3 — how many non-air cells hold a player-placed
    /// bit. A stale bit on a cell that has since become AIR (a known gap) is
    /// not counted. Walks the set bits only, so an unbuilt chunk costs 64 word
    /// reads.
    pub fn placed_count(&self) -> u32 {
        let mut n = 0;
        for (w, &word) in self.placed.iter().enumerate() {
            let mut bits = word;
            while bits != 0 {
                let idx = w * 64 + bits.trailing_zeros() as usize;
                bits &= bits - 1;
                if self.blocks[idx] != crate::block::AIR {
                    n += 1;
                }
            }
        }
        n
    }

    // ── Spec 30 — per-voxel light data ─────────────────────────────

    /// Raw packed light byte at (x, y, z): `(sky << 4) | block`. Superseded
    /// by the split `block_light_at`/`sky_light_at` below, which is what
    /// lighting.rs actually uses.
    #[inline]
    #[allow(dead_code)]
    pub fn light_at(&self, x: usize, y: usize, z: usize) -> u8 {
        self.light[Self::index(x, y, z)]
    }

    /// Keep slice 1 — the whole packed light array, for `GameServer::sim_digest`.
    #[cfg(test)]
    pub(crate) fn light_bytes(&self) -> &[u8] {
        &self.light
    }

    /// 4-bit block-light value at (x, y, z), 0..=15.
    #[inline]
    pub fn block_light_at(&self, x: usize, y: usize, z: usize) -> u8 {
        self.light[Self::index(x, y, z)] & 0x0F
    }

    /// 4-bit sky-light value at (x, y, z), 0..=15.
    #[inline]
    pub fn sky_light_at(&self, x: usize, y: usize, z: usize) -> u8 {
        (self.light[Self::index(x, y, z)] >> 4) & 0x0F
    }

    /// Set the 4-bit block-light value at (x, y, z). Clamps to 0..=15.
    pub fn set_block_light_at(&mut self, x: usize, y: usize, z: usize, v: u8) {
        let idx = Self::index(x, y, z);
        let v = v & 0x0F;
        self.light[idx] = (self.light[idx] & 0xF0) | v;
    }

    /// Set the 4-bit sky-light value at (x, y, z). Clamps to 0..=15.
    pub fn set_sky_light_at(&mut self, x: usize, y: usize, z: usize, v: u8) {
        let idx = Self::index(x, y, z);
        let v = v & 0x0F;
        self.light[idx] = (self.light[idx] & 0x0F) | (v << 4);
    }

    /// Replace the entire light array (used by lighting BFS for bulk
    /// fills). Caller's responsibility to pass a properly-sized array.
    /// lighting.rs uses the per-cell `set_block_light_at`/`set_sky_light_at`
    /// instead — no caller for this bulk path.
    #[allow(dead_code)]
    pub fn set_light_bulk(&mut self, light: [u8; CHUNK_VOLUME]) {
        self.light = light;
        self.mesh_dirty = true;
    }

    /// Reset all light to 0 — used before a re-propagation pass. Same
    /// "no caller" story as `set_light_bulk` above.
    #[allow(dead_code)]
    pub fn clear_light(&mut self) {
        self.light = [0; CHUNK_VOLUME];
    }

    /// Serialize chunk to raw bytes: the little-endian `u16` block array
    /// followed by the little-endian `u64` placed mask. Light is not
    /// persisted (recomputed on load).
    pub fn wire_bytes(&self) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(CHUNK_VOLUME * 2 + PLACED_MASK_BYTES);
        for &block in &self.blocks {
            bytes.extend_from_slice(&block.to_le_bytes());
        }
        for &word in &self.placed {
            bytes.extend_from_slice(&word.to_le_bytes());
        }
        bytes
    }

    /// Phase B2b — hand `sink` exactly the bytes [`Self::wire_bytes`] returns,
    /// in order (each `u16` block, then each `u64` placed word, little-endian),
    /// a slice at a time through a small stack buffer: no allocation. For
    /// hashing a column (`chunk_verdict::column_hash`), where an 8.7 KB `Vec`
    /// per chunk per check added up.
    pub(crate) fn feed_wire_bytes(&self, mut sink: impl FnMut(&[u8])) {
        let mut buf = [0u8; 1024];
        for blocks in self.blocks.chunks(buf.len() / 2) {
            for (out, block) in buf.as_chunks_mut::<2>().0.iter_mut().zip(blocks) {
                *out = block.to_le_bytes();
            }
            sink(&buf[..blocks.len() * 2]);
        }
        for words in self.placed.chunks(buf.len() / 8) {
            for (out, word) in buf.as_chunks_mut::<8>().0.iter_mut().zip(words) {
                *out = word.to_le_bytes();
            }
            sink(&buf[..words.len() * 8]);
        }
    }

    /// Deserialize chunk from raw bytes. Accepts two lengths: the legacy
    /// pre-feature length (block array only — placed mask reads all-natural)
    /// and the current length (block array + placed mask). Any other length
    /// is rejected rather than silently truncated, matching the append-only
    /// WorldSave invariant.
    pub fn from_wire_bytes(data: &[u8]) -> Option<Self> {
        let block_bytes = CHUNK_VOLUME * 2;
        let has_mask = match data.len() {
            n if n == block_bytes => false,
            n if n == block_bytes + PLACED_MASK_BYTES => true,
            _ => return None,
        };
        let mut blocks = [AIR; CHUNK_VOLUME];
        let mut non_air = 0u16;
        let (mut pistons, mut hoppers, mut turning_wheels) = (0u16, 0u16, 0u16);
        let (mut commons, mut feast_markers) = (0u16, 0u16);
        let mut shelves = 0u16;
        let (mut crops, mut blighted, mut saplings) = (0u16, 0u16, 0u16);
        let mut falling = 0u16;
        for (i, chunk) in data[..block_bytes].as_chunks::<2>().0.iter().enumerate() {
            blocks[i] = u16::from_le_bytes(*chunk);
            non_air += u16::from(blocks[i] != AIR);
            match blocks[i] {
                crate::block::PISTON | crate::block::STICKY_PISTON => pistons += 1,
                crate::block::HOPPER => hoppers += 1,
                crate::block::WATER_WHEEL_TURNING => turning_wheels += 1,
                crate::block::COMMONS_STONE => commons += 1,
                crate::block::FEAST_MARKER => feast_markers += 1,
                crate::block::COMMONS_SHELF => shelves += 1,
                crate::block::BLIGHTED_CROP => blighted += 1,
                b if crate::growth::is_crop(b) => crops += 1,
                b if crate::block::is_sapling_block(b) => saplings += 1,
                b if crate::block::falls(b) => falling += 1,
                _ => {}
            }
        }
        let mut placed = [0u64; PLACED_WORDS];
        if has_mask {
            for (i, word) in data[block_bytes..].as_chunks::<8>().0.iter().enumerate() {
                placed[i] = u64::from_le_bytes(*word);
            }
        }
        Some(Self {
            blocks,
            non_air,
            pistons,
            hoppers,
            turning_wheels,
            commons,
            feast_markers,
            shelves,
            crops,
            blighted,
            saplings,
            falling,
            light: [0; CHUNK_VOLUME],
            placed,
            unclassified_leaves: None,
            mesh_dirty: true,
            // From a save or the network — never regenerate over it.
            persist: true,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::block::{STONE, DIRT, GRASS};

    #[test]
    fn turning_wheel_count_follows_swaps_and_both_chunk_layouts() {
        use crate::block::{WATER_WHEEL, WATER_WHEEL_TURNING};
        let mut c = Chunk::new_open_sky();
        c.set(0, 0, 0, WATER_WHEEL);
        assert!(!c.has_turning_wheels());
        for x in [0, 15, 0] {
            c.set(x, 0, 0, WATER_WHEEL_TURNING);
        }
        assert_eq!(c.turning_wheels, 2);
        let bytes = c.wire_bytes();
        for layout in [&bytes[..], &bytes[..CHUNK_VOLUME * 2]] {
            let mut back = Chunk::from_wire_bytes(layout).unwrap();
            assert_eq!(back.turning_wheels, 2);
            back.set(0, 0, 0, WATER_WHEEL);
            assert!(back.has_turning_wheels());
            back.set(15, 0, 0, AIR);
            assert!(!back.has_turning_wheels());
        }
    }

    #[test]
    fn new_is_all_air_and_empty() {
        let c = Chunk::new();
        assert!(c.is_empty());
        for y in 0..CHUNK_SIZE {
            for z in 0..CHUNK_SIZE {
                for x in 0..CHUNK_SIZE {
                    assert_eq!(c.get(x, y, z), AIR);
                }
            }
        }
    }

    #[test]
    fn set_then_get_matches() {
        let mut c = Chunk::new();
        c.set(1, 2, 3, STONE);
        c.set(15, 15, 15, GRASS);
        c.set(0, 0, 0, DIRT);
        assert_eq!(c.get(1, 2, 3), STONE);
        assert_eq!(c.get(15, 15, 15), GRASS);
        assert_eq!(c.get(0, 0, 0), DIRT);
        assert_eq!(c.get(2, 2, 2), AIR);
        assert!(!c.is_empty());
    }

    #[test]
    fn bytes_roundtrip_preserves_every_block() {
        // Deterministic fill across every id/position combo we can cheaply exercise.
        let mut c = Chunk::new();
        for y in 0..CHUNK_SIZE {
            for z in 0..CHUNK_SIZE {
                for x in 0..CHUNK_SIZE {
                    let id = ((x + y * 7 + z * 31) as u16) & 0x0F;
                    c.set(x, y, z, id);
                }
            }
        }
        let bytes = c.wire_bytes();
        assert_eq!(bytes.len(), CHUNK_VOLUME * 2 + PLACED_MASK_BYTES);
        let back = Chunk::from_wire_bytes(&bytes).expect("valid roundtrip");
        for y in 0..CHUNK_SIZE {
            for z in 0..CHUNK_SIZE {
                for x in 0..CHUNK_SIZE {
                    assert_eq!(back.get(x, y, z), c.get(x, y, z), "x={x} y={y} z={z}");
                }
            }
        }
    }

    #[test]
    fn from_bytes_accepts_legacy_and_masked_lengths_only() {
        assert!(Chunk::from_wire_bytes(&[]).is_none());
        assert!(Chunk::from_wire_bytes(&[0u8; 1]).is_none());
        assert!(Chunk::from_wire_bytes(&[0u8; CHUNK_VOLUME * 2 - 1]).is_none());
        // Legacy pre-feature length (no mask) is still valid.
        assert!(Chunk::from_wire_bytes(&[0u8; CHUNK_VOLUME * 2]).is_some());
        // A partial mask is rejected, not silently truncated.
        assert!(Chunk::from_wire_bytes(&[0u8; CHUNK_VOLUME * 2 + 1]).is_none());
        // Full block array + full placed mask is the new canonical length.
        assert!(Chunk::from_wire_bytes(&[0u8; CHUNK_VOLUME * 2 + PLACED_MASK_BYTES]).is_some());
        assert!(Chunk::from_wire_bytes(&[0u8; CHUNK_VOLUME * 2 + PLACED_MASK_BYTES + 1]).is_none());
    }

    // ── Spec 06 §2.2 — placed mask ───────────────────────────────────

    #[test]
    fn placed_defaults_false() {
        let c = Chunk::new();
        assert!(!c.is_placed(0, 0, 0));
        assert!(!c.is_placed(15, 15, 15));
    }

    #[test]
    fn set_placed_then_is_placed() {
        let mut c = Chunk::new();
        c.set_placed(3, 4, 5, true);
        assert!(c.is_placed(3, 4, 5));
        assert!(!c.is_placed(3, 4, 6), "neighbour bit must stay clear");
        c.set_placed(3, 4, 5, false);
        assert!(!c.is_placed(3, 4, 5), "clearing must reset the bit");
    }

    #[test]
    fn placed_mask_membership_is_exact_across_every_voxel() {
        // Deterministic scatter, then confirm exact per-voxel membership —
        // catches any word/bit indexing error.
        let mut c = Chunk::new();
        let mut want = std::collections::HashSet::new();
        for y in 0..CHUNK_SIZE {
            for z in 0..CHUNK_SIZE {
                for x in 0..CHUNK_SIZE {
                    if (x + y * 7 + z * 13) % 5 == 0 {
                        c.set_placed(x, y, z, true);
                        want.insert((x, y, z));
                    }
                }
            }
        }
        for y in 0..CHUNK_SIZE {
            for z in 0..CHUNK_SIZE {
                for x in 0..CHUNK_SIZE {
                    assert_eq!(
                        c.is_placed(x, y, z),
                        want.contains(&(x, y, z)),
                        "x={x} y={y} z={z}"
                    );
                }
            }
        }
    }

    #[test]
    fn placed_mask_survives_bytes_roundtrip() {
        let mut c = Chunk::new();
        c.set(1, 2, 3, STONE);
        c.set_placed(1, 2, 3, true);
        c.set_placed(15, 0, 7, true);
        let bytes = c.wire_bytes();
        assert_eq!(bytes.len(), CHUNK_VOLUME * 2 + PLACED_MASK_BYTES);
        let back = Chunk::from_wire_bytes(&bytes).expect("roundtrip");
        assert!(back.is_placed(1, 2, 3));
        assert!(back.is_placed(15, 0, 7));
        assert!(!back.is_placed(0, 0, 0));
        assert_eq!(back.get(1, 2, 3), STONE);
    }

    #[test]
    fn feed_bytes_hands_out_exactly_the_as_bytes_stream() {
        // Phase B2b: the column hash feeds a hasher straight from here, and
        // its value must not move off what `wire_bytes` defined it over.
        let mut c = Chunk::new();
        for i in 0..CHUNK_VOLUME {
            if i % 7 == 0 {
                c.set(i % 16, i / 256, (i / 16) % 16, (i as u16).wrapping_mul(31) | 1);
            }
        }
        c.set_placed(1, 2, 3, true);
        c.set_placed(15, 15, 15, true);
        let mut fed = Vec::new();
        c.feed_wire_bytes(|b| fed.extend_from_slice(b));
        assert_eq!(fed, c.wire_bytes());
    }

    #[test]
    fn from_bytes_legacy_without_mask_is_all_natural() {
        // A pre-feature save: exactly CHUNK_VOLUME*2 block bytes, no mask.
        let legacy = vec![0u8; CHUNK_VOLUME * 2];
        let c = Chunk::from_wire_bytes(&legacy).expect("legacy decodes");
        for y in 0..CHUNK_SIZE {
            for z in 0..CHUNK_SIZE {
                for x in 0..CHUNK_SIZE {
                    assert!(!c.is_placed(x, y, z), "legacy block must be natural");
                }
            }
        }
    }

    #[test]
    fn set_marks_mesh_dirty() {
        let mut c = Chunk::new();
        c.mesh_dirty = false;
        c.set(0, 0, 0, STONE);
        assert!(c.mesh_dirty, "set() must flag mesh dirty");
    }

    // ── maintained non-air count (O(1) `is_empty`) ───────────────────

    /// Tiny deterministic PRNG (xorshift64*) so the random-edit tests need no
    /// dependency and reproduce exactly.
    fn next(state: &mut u64) -> u64 {
        *state ^= *state >> 12;
        *state ^= *state << 25;
        *state ^= *state >> 27;
        state.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    fn assert_count_exact(c: &Chunk, what: &str) {
        assert_eq!(c.non_air_count(), c.recount_non_air(), "{what}: maintained count != full recount");
        assert_eq!(c.is_empty(), c.recount_non_air() == 0, "{what}: is_empty != (recount == 0)");
    }

    #[test]
    fn non_air_count_matches_full_recount_after_random_edits() {
        let mut c = Chunk::new();
        assert_count_exact(&c, "new");
        let mut rng = 0x9E37_79B9_7F4A_7C15u64;
        for step in 0..20_000 {
            let r = next(&mut rng);
            let (x, y, z) = ((r & 15) as usize, ((r >> 4) & 15) as usize, ((r >> 8) & 15) as usize);
            // A third of the writes are AIR (X->AIR and AIR->AIR), the rest
            // non-air (AIR->X and X->Y), so every transition is exercised.
            let block = if (r >> 16) % 3 == 0 { AIR } else { 1 + ((r >> 20) % 40) as u16 };
            c.set(x, y, z, block);
            assert_eq!(c.get(x, y, z), block);
            if step % 97 == 0 {
                assert_count_exact(&c, &format!("step {step}"));
            }
        }
        assert_count_exact(&c, "after 20,000 random edits");
        // Dig it all out: back to empty, count back to zero.
        for y in 0..CHUNK_SIZE {
            for z in 0..CHUNK_SIZE {
                for x in 0..CHUNK_SIZE {
                    c.set(x, y, z, AIR);
                }
            }
        }
        assert_eq!(c.non_air_count(), 0);
        assert!(c.is_empty());
        assert_count_exact(&c, "dug out");
    }

    #[test]
    fn non_air_count_covers_every_transition_and_the_full_volume() {
        let mut c = Chunk::new();
        c.set(3, 3, 3, AIR); // AIR -> AIR: no change
        assert_eq!((c.non_air_count(), c.is_empty()), (0, true));
        c.set(3, 3, 3, STONE); // AIR -> X
        assert_eq!((c.non_air_count(), c.is_empty()), (1, false));
        c.set(3, 3, 3, DIRT); // X -> Y: no change
        assert_eq!(c.non_air_count(), 1);
        c.set(3, 3, 3, STONE); // same block again: no change
        assert_eq!(c.non_air_count(), 1);
        c.set(3, 3, 3, AIR); // X -> AIR
        assert_eq!((c.non_air_count(), c.is_empty()), (0, true));
        // A completely solid chunk is CHUNK_VOLUME (4096) — fits the field.
        for y in 0..CHUNK_SIZE {
            for z in 0..CHUNK_SIZE {
                for x in 0..CHUNK_SIZE {
                    c.set(x, y, z, STONE);
                }
            }
        }
        assert_eq!(c.non_air_count(), CHUNK_VOLUME);
        assert_count_exact(&c, "solid");
    }

    #[test]
    fn non_air_count_is_exact_after_from_bytes_and_a_byte_roundtrip() {
        let mut c = Chunk::new();
        let mut rng = 0xDEAD_BEEF_CAFE_F00Du64;
        for _ in 0..3_000 {
            let r = next(&mut rng);
            c.set((r & 15) as usize, ((r >> 4) & 15) as usize, ((r >> 8) & 15) as usize, ((r >> 16) % 50) as u16);
        }
        let back = Chunk::from_wire_bytes(&c.wire_bytes()).expect("roundtrip");
        assert_eq!(back.non_air_count(), c.non_air_count());
        assert_count_exact(&back, "from_wire_bytes");
        // The legacy (no placed mask) layout counts the same way.
        let legacy = &c.wire_bytes()[..CHUNK_VOLUME * 2];
        assert_count_exact(&Chunk::from_wire_bytes(legacy).expect("legacy"), "from_wire_bytes legacy");
        // An all-air payload is empty; an edit after loading keeps the count exact.
        let mut empty = Chunk::from_wire_bytes(&[0u8; CHUNK_VOLUME * 2]).expect("all-air");
        assert!(empty.is_empty());
        empty.set(0, 0, 0, STONE);
        assert_count_exact(&empty, "edit after load");
        assert_eq!(empty.non_air_count(), 1);
    }

    // ── maintained Commons / Feast Marker counters (living world S3) ─

    #[test]
    fn gathering_counts_match_a_full_recount_after_random_edits() {
        use crate::block::{COMMONS_SHELF, COMMONS_STONE, FEAST_MARKER, FEAST_TABLE};
        let palette = [AIR, STONE, COMMONS_STONE, FEAST_MARKER, FEAST_TABLE, DIRT, COMMONS_SHELF];
        let exact = |c: &Chunk, what: &str| {
            let (commons, markers) = c.recount_gatherings();
            assert_eq!(c.has_commons(), commons > 0, "{what}: has_commons");
            assert_eq!(c.has_feast_markers(), markers > 0, "{what}: has_feast_markers");
            assert_eq!(usize::from(c.commons), commons, "{what}: commons counter");
            assert_eq!(usize::from(c.feast_markers), markers, "{what}: marker counter");
            // Tier 2 S6 — the Commons Shelf counter.
            let shelves = c.blocks.iter().filter(|&&b| b == COMMONS_SHELF).count();
            assert_eq!(usize::from(c.shelves), shelves, "{what}: shelf counter");
            assert_eq!(c.has_shelves(), shelves > 0, "{what}: has_shelves");
        };
        let mut c = Chunk::new();
        exact(&c, "new");
        let mut rng = 0x9E37_79B9_7F4A_7C15u64;
        for step in 0..20_000 {
            let r = next(&mut rng);
            let (x, y, z) = ((r & 15) as usize, ((r >> 4) & 15) as usize, ((r >> 8) & 15) as usize);
            c.set(x, y, z, palette[((r >> 16) % palette.len() as u64) as usize]);
            if step % 97 == 0 {
                exact(&c, &format!("step {step}"));
            }
        }
        exact(&c, "after 20,000 random edits");
        let back = Chunk::from_wire_bytes(&c.wire_bytes()).expect("round trip");
        exact(&back, "from_wire_bytes");
        assert_eq!(back.recount_gatherings(), c.recount_gatherings());
        let mut d = Chunk::new();
        d.set(1, 1, 1, COMMONS_STONE);
        d.set(1, 1, 1, COMMONS_STONE);
        d.set(2, 1, 1, FEAST_MARKER);
        exact(&d, "same block again");
        d.set(1, 1, 1, FEAST_MARKER);
        d.set(2, 1, 1, AIR);
        exact(&d, "swapped");
        assert!(!d.has_commons() && d.has_feast_markers());
    }

    // ── maintained crop / blighted crop / sapling counters ───────────

    fn assert_farming_exact(c: &Chunk, what: &str) {
        let (crops, blighted, saplings) = c.recount_farming();
        assert_eq!(c.has_crops(), crops > 0, "{what}: has_crops != (recount > 0)");
        assert_eq!(c.has_blighted(), blighted > 0, "{what}: has_blighted != (recount > 0)");
        assert_eq!(c.has_saplings(), saplings > 0, "{what}: has_saplings != (recount > 0)");
        assert_eq!(usize::from(c.crops), crops, "{what}: crop counter");
        assert_eq!(usize::from(c.blighted), blighted, "{what}: blighted counter");
        assert_eq!(usize::from(c.saplings), saplings, "{what}: sapling counter");
    }

    #[test]
    fn farming_counts_match_a_full_recount_after_random_edits() {
        use crate::block::{
            BLIGHTED_CROP, CARROT_STAGE_3, CORNFLOWER, SAPLING_BIRCH, SAPLING_OAK, SAPLING_RUBBER,
            WHEAT_STAGE_0,
        };
        let palette = [
            AIR, STONE, WHEAT_STAGE_0, CARROT_STAGE_3, CORNFLOWER, BLIGHTED_CROP, SAPLING_OAK,
            SAPLING_BIRCH, SAPLING_RUBBER, DIRT,
        ];
        let mut c = Chunk::new();
        assert_farming_exact(&c, "new");
        let mut rng = 0x5EED_1234_ABCD_9876u64;
        for step in 0..20_000 {
            let r = next(&mut rng);
            let (x, y, z) = ((r & 15) as usize, ((r >> 4) & 15) as usize, ((r >> 8) & 15) as usize);
            c.set(x, y, z, palette[((r >> 16) % palette.len() as u64) as usize]);
            if step % 89 == 0 {
                assert_farming_exact(&c, &format!("step {step}"));
            }
        }
        assert_farming_exact(&c, "after 20,000 random edits");
        // A byte round trip rebuilds the counters from the cells.
        let back = Chunk::from_wire_bytes(&c.wire_bytes()).expect("round trip");
        assert_farming_exact(&back, "from_wire_bytes");
        assert_eq!(back.recount_farming(), c.recount_farming());
        // Replacing one kind with another (a crop growing a stage, a crop blighting,
        // a sapling becoming a tree) moves the count between the right counters.
        let mut d = Chunk::new();
        d.set(1, 1, 1, WHEAT_STAGE_0);
        d.set(1, 1, 1, WHEAT_STAGE_0);
        assert_farming_exact(&d, "same block again");
        d.set(1, 1, 1, CARROT_STAGE_3);
        assert_farming_exact(&d, "crop -> another crop");
        d.set(1, 1, 1, BLIGHTED_CROP);
        assert_farming_exact(&d, "crop -> blighted");
        assert!(d.has_blighted() && !d.has_crops());
        d.set(1, 1, 1, SAPLING_OAK);
        assert_farming_exact(&d, "blighted -> sapling");
        d.set(1, 1, 1, AIR);
        assert_farming_exact(&d, "sapling -> air");
        assert!(!d.has_crops() && !d.has_blighted() && !d.has_saplings());
        // Fully packed: 4096 fits the u16 counter.
        for y in 0..CHUNK_SIZE {
            for z in 0..CHUNK_SIZE {
                for x in 0..CHUNK_SIZE {
                    d.set(x, y, z, WHEAT_STAGE_0);
                }
            }
        }
        assert_farming_exact(&d, "all wheat");
        assert_eq!(d.recount_farming().0, CHUNK_VOLUME);
    }

    #[test]
    fn falling_count_matches_a_full_recount_after_random_edits() {
        use crate::block::{GRAVEL, SAND, SAPLING_OAK};
        let exact = |c: &Chunk, what: &str| {
            let falling = c.blocks.iter().filter(|&&b| crate::block::falls(b)).count();
            assert_eq!(usize::from(c.falling), falling, "{what}: falling counter");
            assert_eq!(c.has_falling(), falling > 0, "{what}: has_falling");
        };
        let palette = [AIR, STONE, SAND, GRAVEL, SAPLING_OAK, DIRT];
        let mut c = Chunk::new();
        exact(&c, "new");
        let mut rng = 0xFA11_1234_ABCD_9876u64;
        for step in 0..20_000 {
            let r = next(&mut rng);
            let (x, y, z) = ((r & 15) as usize, ((r >> 4) & 15) as usize, ((r >> 8) & 15) as usize);
            c.set(x, y, z, palette[((r >> 16) % palette.len() as u64) as usize]);
            if step % 89 == 0 {
                exact(&c, &format!("step {step}"));
            }
        }
        let back = Chunk::from_wire_bytes(&c.wire_bytes()).expect("round trip");
        exact(&back, "from_wire_bytes");
        assert_eq!(back.falling, c.falling);
        let mut d = Chunk::new();
        d.set(1, 1, 1, SAND);
        d.set(1, 1, 1, GRAVEL);
        exact(&d, "sand -> gravel");
        d.set(1, 1, 1, STONE);
        exact(&d, "gravel -> stone");
        assert!(!d.has_falling());
    }

    // ── maintained piston / hopper counters ──────────────────────────

    fn assert_machines_exact(c: &Chunk, what: &str) {
        let (pistons, hoppers) = c.recount_machines();
        assert_eq!(c.has_pistons(), pistons > 0, "{what}: has_pistons != (recount > 0)");
        assert_eq!(c.has_hoppers(), hoppers > 0, "{what}: has_hoppers != (recount > 0)");
        assert_eq!(usize::from(c.pistons), pistons, "{what}: piston counter");
        assert_eq!(usize::from(c.hoppers), hoppers, "{what}: hopper counter");
    }

    #[test]
    fn machine_counts_match_a_full_recount_after_random_edits() {
        use crate::block::{HOPPER, PISTON, PISTON_HEAD, STICKY_PISTON};
        let palette = [AIR, STONE, PISTON, STICKY_PISTON, HOPPER, PISTON_HEAD, DIRT];
        let mut c = Chunk::new();
        assert_machines_exact(&c, "new");
        let mut rng = 0xD1B5_4A32_D192_ED03u64;
        for step in 0..20_000 {
            let r = next(&mut rng);
            let (x, y, z) = ((r & 15) as usize, ((r >> 4) & 15) as usize, ((r >> 8) & 15) as usize);
            c.set(x, y, z, palette[((r >> 16) % palette.len() as u64) as usize]);
            if step % 89 == 0 {
                assert_machines_exact(&c, &format!("step {step}"));
            }
        }
        assert_machines_exact(&c, "after 20,000 random edits");
        // A byte round trip rebuilds the counters from the cells.
        let back = Chunk::from_wire_bytes(&c.wire_bytes()).expect("round trip");
        assert_machines_exact(&back, "from_wire_bytes");
        assert_eq!(back.recount_machines(), c.recount_machines());
        // Overwriting a machine with itself, or with another machine kind, stays exact.
        let mut d = Chunk::new();
        d.set(1, 1, 1, PISTON);
        d.set(1, 1, 1, PISTON);
        assert_machines_exact(&d, "same block again");
        d.set(1, 1, 1, STICKY_PISTON);
        assert_machines_exact(&d, "piston -> sticky");
        d.set(1, 1, 1, HOPPER);
        assert_machines_exact(&d, "sticky -> hopper");
        d.set(1, 1, 1, AIR);
        assert_machines_exact(&d, "hopper -> air");
        assert!(!d.has_hoppers() && !d.has_pistons());
        // Fully packed with pistons: 4096 fits the u16 counter.
        for y in 0..CHUNK_SIZE {
            for z in 0..CHUNK_SIZE {
                for x in 0..CHUNK_SIZE {
                    d.set(x, y, z, PISTON);
                }
            }
        }
        assert_machines_exact(&d, "all pistons");
        assert_eq!(d.recount_machines().0, CHUNK_VOLUME);
    }
}
