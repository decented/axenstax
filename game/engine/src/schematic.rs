//! Minecraft schematic import (#10) — read a Sponge `.schem` (gzipped NBT) and
//! convert it to an AxeNStax `PlanData` blueprint (then usable with the
//! build-guide / Vendor / etc.). The block palette is mapped best-effort: known
//! Minecraft blocks map to their AxeNStax equivalent, air is skipped, and
//! anything unmapped falls back to `STONE` so the **shape** is preserved.
//!
//! `.litematic` (a different, more complex packed-long format) is deferred —
//! `.schem` (Sponge v2/v3) is the common interchange format.
//!
//! Spec: `docs/foundations/2026-06-16-schematic-import.md`.

use crate::block;
use crate::block::BlockId;
use crate::nbt::{self, Nbt};
use crate::plan::{CapturedCell, PlanData};
use std::collections::HashMap;
use std::io::Read as _;

/// Ceiling on a `.schem`'s decompressed NBT. Tier 3 S11 (T10): 16 MiB (was 256 MiB, `nbt::MAX_ALLOC_BYTES`):
/// a schematic within the Plan bounds holds at most 32,768 blocks, whose block data is at most 160 KiB.
pub const MAX_SCHEM_DECOMPRESSED_BYTES: u64 = 16 * 1024 * 1024;

/// Tier 3 S11 (decision 10, T10) — the most a `.schem` file (compressed) may hold: 1 MiB, checked before the
/// read and on the stream. Native only, as `/import`'s read is.
#[cfg(not(target_arch = "wasm32"))]
pub const MAX_SCHEM_FILE_BYTES: u64 = 1024 * 1024;

/// Max per-axis size. Tier 3 S11 (T10): the Plan bounds (`plan_wash::MAX_AXIS`, 32; was 255, the `u8` limit).
pub const MAX_AXIS: i32 = crate::plan_wash::MAX_AXIS as i32;

#[cfg(test)]
thread_local! {
    /// T10 — how many times this thread allocated a schematic's body (its palette, indices and cells): a test
    /// pins that a schematic refused on its header allocated none.
    pub(crate) static BODY_ALLOCATIONS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// S11b G3b (S11-12) — block data whose last index is unfinished (its last byte has the high bit set).
const ENDS_INSIDE: &str = "block data ends inside a block";

/// How many palette indices a packed varint stream holds (each ends at a byte with the high bit clear), with
/// no allocation. S11b G1 (S11-12): an index the stream ends inside (its last byte has the high bit set) counts
/// as one more, so the declared count followed by an unterminated index never matches the volume.
pub fn count_varints(bytes: &[i8]) -> usize {
    let ended = bytes.iter().filter(|&&b| (b as u8) & 0x80 == 0).count();
    ended + usize::from(bytes.last().is_some_and(|&b| (b as u8) & 0x80 != 0))
}

// Tier 3 S11 H3b-2 — how many times this thread reached `read_schem_file` (a refused `/import` reads nothing).
#[cfg(all(test, not(target_arch = "wasm32")))]
thread_local! {
    pub(crate) static SCHEM_FILE_READS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// T10 — the `.schem` file at `path`, compressed, read only when it is at most [`MAX_SCHEM_FILE_BYTES`]: the
/// size is checked before the read, and the read stops one byte past the bound.
#[cfg(not(target_arch = "wasm32"))]
pub fn read_schem_file(path: &std::path::Path) -> Result<Vec<u8>, String> {
    use std::io::Read;
    #[cfg(test)]
    SCHEM_FILE_READS.with(|c| c.set(c.get() + 1));
    let f = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let too_large = || format!("the file is larger than {} KiB", MAX_SCHEM_FILE_BYTES / 1024);
    if f.metadata().map_err(|e| e.to_string())?.len() > MAX_SCHEM_FILE_BYTES {
        return Err(too_large());
    }
    let mut bytes = Vec::new();
    f.take(MAX_SCHEM_FILE_BYTES + 1).read_to_end(&mut bytes).map_err(|e| e.to_string())?;
    if bytes.len() as u64 > MAX_SCHEM_FILE_BYTES {
        return Err(too_large());
    }
    Ok(bytes)
}

/// Decode a packed LEB128 varint stream (Sponge `BlockData`) into palette
/// indices. Each value is 7 bits/byte, little-endian, high bit = continue.
pub fn decode_varints(bytes: &[i8]) -> Vec<u32> {
    let mut out = Vec::new();
    let mut val: u32 = 0;
    let mut shift = 0u32;
    for &b in bytes {
        let byte = b as u8;
        // A varint longer than 5 bytes can't fit a u32; its extra bits are
        // dropped rather than shifted by ≥ 32 (a debug-build panic).
        val |= ((byte & 0x7f) as u32).checked_shl(shift).unwrap_or(0);
        if byte & 0x80 == 0 {
            out.push(val);
            val = 0;
            shift = 0;
        } else {
            shift = shift.saturating_add(7);
        }
    }
    out
}

/// Map a Minecraft block-state string (e.g. `minecraft:oak_stairs[facing=north]`)
/// to an AxeNStax block. `None` = air (skip the cell). Unmapped non-air blocks
/// fall back to `STONE` so the structure's shape survives the import.
pub fn map_mc_block(state: &str) -> Option<BlockId> {
    // Strip the namespace + any "[properties]".
    let name = state
        .strip_prefix("minecraft:")
        .unwrap_or(state)
        .split('[')
        .next()
        .unwrap_or("");
    match name {
        "air" | "cave_air" | "void_air" => None,
        "stone" | "granite" | "diorite" | "andesite" | "polished_granite"
        | "polished_diorite" | "polished_andesite" | "smooth_stone" => Some(block::STONE),
        "cobblestone" | "mossy_cobblestone" => Some(block::COBBLESTONE),
        "dirt" | "coarse_dirt" | "rooted_dirt" | "podzol" | "farmland" | "dirt_path" => {
            Some(block::DIRT)
        }
        "grass_block" => Some(block::GRASS),
        "sand" | "red_sand" | "soul_sand" | "soul_soil" => Some(block::SAND),
        "gravel" => Some(block::GRAVEL),
        "water" => Some(block::WATER),
        "bedrock" => Some(block::BEDROCK),
        "glass" | "white_stained_glass" | "tinted_glass" => Some(block::GLASS),
        "bricks" => Some(block::COBBLESTONE),
        n if n.ends_with("_planks") => Some(block::OAK_PLANKS),
        n if n.ends_with("_log") || n.ends_with("_wood") || n.ends_with("_stem") => {
            Some(block::OAK_LOG)
        }
        n if n.ends_with("_leaves") => Some(block::OAK_LEAVES),
        // Unmapped non-air: keep the shape with stone.
        _ => Some(block::STONE),
    }
}

/// Convert a parsed `.schem` NBT root into a `PlanData`. Handles Sponge v2
/// (palette + `BlockData` at the schematic level) and v3 (a `Blocks` compound
/// holding `Palette` + `Data`).
pub fn schem_to_plan(root: &Nbt, name: String) -> Result<PlanData, String> {
    // v3 nests everything under "Schematic"; v2 has it at the root.
    let c = root.get("Schematic").unwrap_or(root);

    let w = c.get("Width").and_then(Nbt::as_i16).ok_or("missing Width")? as i32;
    let h = c.get("Height").and_then(Nbt::as_i16).ok_or("missing Height")? as i32;
    let l = c.get("Length").and_then(Nbt::as_i16).ok_or("missing Length")? as i32;
    if w <= 0 || h <= 0 || l <= 0 {
        return Err("non-positive dimensions".to_string());
    }
    if w > MAX_AXIS || h > MAX_AXIS || l > MAX_AXIS {
        return Err(format!("schematic too large (max {MAX_AXIS} per axis)"));
    }

    // Palette (index → state) + block data: try v3 `Blocks{Palette,Data}` first,
    // then v2 `Palette` + `BlockData`.
    let (palette_tag, data_tag) = if let Some(blocks) = c.get("Blocks") {
        (
            blocks.get("Palette").ok_or("missing Blocks.Palette")?,
            blocks.get("Data").ok_or("missing Blocks.Data")?,
        )
    } else {
        (
            c.get("Palette").ok_or("missing Palette")?,
            c.get("BlockData").ok_or("missing BlockData")?,
        )
    };

    let palette_map = palette_tag.as_compound().ok_or("Palette is not a compound")?;
    let data = data_tag.as_byte_array().ok_or("block data is not a byte array")?;
    // Tier 3 S11 (T10) — the header's promise checked before the body is allocated: one index per cell of
    // the declared volume, no more and no fewer.
    let volume = (w * h * l) as usize;
    // S11b G3b (S11-12) — an unfinished last index is refused, as the preflight refuses it.
    if data.last().is_some_and(|&b| (b as u8) & 0x80 != 0) {
        return Err(ENDS_INSIDE.to_string());
    }
    let count = count_varints(data);
    if count != volume {
        return Err(format!("block data holds {count} blocks for a {w} x {h} x {l} schematic"));
    }

    // Invert: palette index → blockstate string.
    let mut by_index: HashMap<u32, &str> = HashMap::new();
    for (state, idx) in palette_map {
        if let Some(i) = idx.as_i32() {
            by_index.insert(i as u32, state.as_str());
        }
    }

    let indices = decode_varints(data);

    let mut cells = Vec::new();
    for (i, &pidx) in indices.iter().enumerate() {
        let Some(&state) = by_index.get(&pidx) else {
            continue; // index not in palette — skip
        };
        let Some(blk) = map_mc_block(state) else {
            continue; // air
        };
        let i = i as i32;
        // Sponge index order is YZX: i = x + z*W + y*W*L.
        let x = i % w;
        let z = (i / w) % l;
        let y = i / (w * l);
        cells.push(CapturedCell {
            rx: x as u8,
            ry: y as u8,
            rz: z as u8,
            block_id: blk,
            meta: 0,
        });
    }

    let plan = PlanData::from_imported(name, w as u8, l as u8, h as u8, cells);
    // T5 — a Plan made here is sound before it is stored (an all-air schematic has no cells).
    if !crate::plan_wash::is_sound(&plan, crate::plan_wash::blocks()) {
        return Err("the schematic holds nothing that can be built".to_string());
    }
    Ok(plan)
}

/// Full import path: gunzip the `.schem` bytes, NBT-parse, convert to a plan.
pub fn parse_schem(gzipped: &[u8], name: String) -> Result<PlanData, String> {
    parse_schem_capped(gzipped, name, MAX_SCHEM_DECOMPRESSED_BYTES)
}

fn parse_schem_capped(gzipped: &[u8], name: String, cap: u64) -> Result<PlanData, String> {
    // T10 (S11b, S11-12) — the header's promise checked on the stream first, holding neither the inflated
    // document nor its tree: the sizes within the Plan bounds, one index per declared cell.
    Preflight::new(flate2::read::GzDecoder::new(gzipped).take(cap.saturating_add(1))).run(cap)?;
    // T10: the body is the inflated document and the tree built from it.
    #[cfg(test)]
    BODY_ALLOCATIONS.with(|c| c.set(c.get() + 1));
    // Bounded gunzip: a small gzip bomb must fail, not OOM (audit 2026-09-27).
    let decoder = flate2::read::GzDecoder::new(gzipped);
    let buf = crate::save::read_bounded(decoder, cap)
        .map_err(|e| format!("gunzip failed: {e}"))?;
    let (_root_name, root) = nbt::parse(&buf).map_err(|e| format!("NBT parse failed: {e:?}"))?;
    schem_to_plan(&root, name)
}

// ── T10 preflight (S11b, S11-12) ─────────────────────────────────────

/// What one level of a `.schem` (its root compound, or the `Schematic` compound inside it) promises, as
/// [`schem_to_plan`] reads it: the three sizes (`None` when missing or not a short), the v2 `BlockData`'s
/// index count, and whether a `Blocks` compound is there, with its `Data`'s count. A data entry is
/// `Some(None)` when it is there but not a byte array. A repeated name: the last one counts, as in the tree.
#[derive(Default)]
struct Level {
    width: Option<i16>,
    height: Option<i16>,
    length: Option<i16>,
    block_data: Option<Option<usize>>,
    blocks: bool,
    blocks_data: Option<Option<usize>>,
}

/// Where a compound being walked sits.
#[derive(Clone, Copy)]
enum At {
    /// Of no interest: skipped.
    Elsewhere,
    /// Level 0 (the root) or 1 (`Schematic`).
    Level(usize),
    /// The `Blocks` compound of level 0 or 1.
    Blocks(usize),
}

/// T10 — reads a `.schem`'s NBT as a stream: each payload skipped or, for a block data array, its varint
/// ends counted through one fixed buffer, so a refused schematic allocates nothing past its header.
struct Preflight<'a> {
    r: std::io::Take<flate2::read::GzDecoder<&'a [u8]>>,
    buf: [u8; 8192],
    levels: [Level; 2],
    schematic: bool,
}

impl<'a> Preflight<'a> {
    fn new(r: std::io::Take<flate2::read::GzDecoder<&'a [u8]>>) -> Self {
        Preflight { r, buf: [0; 8192], levels: [Level::default(), Level::default()], schematic: false }
    }

    /// Walk the document, then check what [`schem_to_plan`] checks before it allocates, in its words. The
    /// rest of the stream is read through (into nothing) first, so a document past `cap` (the reader reads at
    /// most one byte more) or a damaged stream is refused as the bounded inflate refused it.
    fn run(mut self, cap: u64) -> Result<(), String> {
        let walked = self.walk();
        let drained = std::io::copy(&mut self.r, &mut std::io::sink());
        if self.r.limit() == 0 {
            return Err(format!("gunzip failed: import exceeds {cap}-byte decompression limit (possible bomb)"));
        }
        drained.map_err(|e| format!("gunzip failed: {e}"))?;
        walked.map_err(|e| match e.kind() {
            std::io::ErrorKind::UnexpectedEof => "NBT parse failed: the document ends early".to_string(),
            std::io::ErrorKind::InvalidData => format!("NBT parse failed: {e}"),
            _ => format!("gunzip failed: {e}"),
        })?;
        let c = &self.levels[usize::from(self.schematic)];
        let w = i32::from(c.width.ok_or("missing Width")?);
        let h = i32::from(c.height.ok_or("missing Height")?);
        let l = i32::from(c.length.ok_or("missing Length")?);
        if w <= 0 || h <= 0 || l <= 0 {
            return Err("non-positive dimensions".to_string());
        }
        if w > MAX_AXIS || h > MAX_AXIS || l > MAX_AXIS {
            return Err(format!("schematic too large (max {MAX_AXIS} per axis)"));
        }
        let data = if c.blocks { c.blocks_data.ok_or("missing Blocks.Data")? } else { c.block_data.ok_or("missing BlockData")? };
        let count = data.ok_or("block data is not a byte array")?;
        let volume = (w * h * l) as usize;
        if count != volume {
            return Err(format!("block data holds {count} blocks for a {w} x {h} x {l} schematic"));
        }
        Ok(())
    }

    /// The root: a compound's levels read; any other root holds no level (refused as missing Width).
    fn walk(&mut self) -> std::io::Result<()> {
        if self.byte()? == 10 {
            self.name()?;
            self.compound(At::Level(0), 1)?;
        }
        Ok(())
    }

    fn bad(why: &str) -> std::io::Error {
        std::io::Error::new(std::io::ErrorKind::InvalidData, why.to_string())
    }

    fn exact(&mut self, n: usize) -> std::io::Result<()> {
        let Self { r, buf, .. } = self;
        r.read_exact(&mut buf[..n])
    }

    fn byte(&mut self) -> std::io::Result<u8> {
        self.exact(1)?;
        Ok(self.buf[0])
    }

    fn short(&mut self) -> std::io::Result<i16> {
        self.exact(2)?;
        Ok(i16::from_be_bytes([self.buf[0], self.buf[1]]))
    }

    fn array_len(&mut self) -> std::io::Result<u64> {
        self.exact(4)?;
        let n = i32::from_be_bytes([self.buf[0], self.buf[1], self.buf[2], self.buf[3]]);
        u64::try_from(n).map_err(|_| Self::bad("a negative length"))
    }

    /// A tag's name: the bytes when they could be one of the names looked for (16 or fewer), else skipped.
    fn name(&mut self) -> std::io::Result<([u8; 16], usize)> {
        self.exact(2)?;
        let n = usize::from(u16::from_be_bytes([self.buf[0], self.buf[1]]));
        let mut out = [0u8; 16];
        if n <= out.len() {
            self.r.read_exact(&mut out[..n])?;
            Ok((out, n))
        } else {
            self.skip(n as u64)?;
            Ok((out, usize::MAX))
        }
    }

    fn skip(&mut self, n: u64) -> std::io::Result<()> {
        let copied = std::io::copy(&mut std::io::Read::take(&mut self.r, n), &mut std::io::sink())?;
        if copied < n {
            return Err(std::io::ErrorKind::UnexpectedEof.into());
        }
        Ok(())
    }

    /// A byte array's payload, its varint ends counted ([`count_varints`]) a buffer at a time.
    fn count_array(&mut self) -> std::io::Result<usize> {
        let mut left = self.array_len()?;
        let mut count = 0;
        let mut open = false;
        while left > 0 {
            let n = left.min(self.buf.len() as u64) as usize;
            self.exact(n)?;
            count += self.buf[..n].iter().filter(|&&b| b & 0x80 == 0).count();
            open = self.buf[n - 1] & 0x80 != 0;
            left -= n as u64;
        }
        // S11b G3b (S11-12) — an index the array ends inside is refused, whatever the count (seven whole
        // indices and an unfinished eighth would otherwise match an eight-cell volume and import seven).
        if open {
            return Err(Self::bad(ENDS_INSIDE));
        }
        Ok(count)
    }

    fn compound(&mut self, at: At, depth: u32) -> std::io::Result<()> {
        if depth > crate::nbt::MAX_DEPTH {
            return Err(Self::bad("nested too deep"));
        }
        loop {
            let tag = self.byte()?;
            if tag == 0 {
                return Ok(());
            }
            let (raw, n) = self.name()?;
            let name: &[u8] = raw.get(..n).unwrap_or(&[]);
            match (at, name) {
                (At::Level(i), b"Width" | b"Height" | b"Length") => {
                    let value = if tag == 2 { Some(self.short()?) } else { self.payload(tag, depth)?; None };
                    let level = &mut self.levels[i];
                    *match name {
                        b"Width" => &mut level.width,
                        b"Height" => &mut level.height,
                        _ => &mut level.length,
                    } = value;
                }
                (At::Level(i), b"BlockData") => {
                    let count = if tag == 7 { Some(self.count_array()?) } else { self.payload(tag, depth)?; None };
                    self.levels[i].block_data = Some(count);
                }
                (At::Level(0), b"Schematic") => {
                    self.schematic = true;
                    self.levels[1] = Level::default();
                    if tag == 10 { self.compound(At::Level(1), depth + 1)? } else { self.payload(tag, depth)? }
                }
                (At::Level(i), b"Blocks") => {
                    self.levels[i].blocks = true;
                    self.levels[i].blocks_data = None;
                    if tag == 10 { self.compound(At::Blocks(i), depth + 1)? } else { self.payload(tag, depth)? }
                }
                (At::Blocks(i), b"Data") => {
                    let count = if tag == 7 { Some(self.count_array()?) } else { self.payload(tag, depth)?; None };
                    self.levels[i].blocks_data = Some(count);
                }
                _ => self.payload(tag, depth)?,
            }
        }
    }

    /// Skip one payload of `tag`.
    fn payload(&mut self, tag: u8, depth: u32) -> std::io::Result<()> {
        let fixed = |tag: u8| match tag {
            1 => Some(1u64),
            2 => Some(2),
            3 | 5 => Some(4),
            4 | 6 => Some(8),
            _ => None,
        };
        match tag {
            1..=6 => self.skip(fixed(tag).unwrap_or(0)),
            7 => {
                let n = self.array_len()?;
                self.skip(n)
            }
            8 => {
                self.exact(2)?;
                let n = u64::from(u16::from_be_bytes([self.buf[0], self.buf[1]]));
                self.skip(n)
            }
            9 => {
                let element = self.byte()?;
                let n = self.array_len()?;
                if depth >= crate::nbt::MAX_DEPTH {
                    return Err(Self::bad("nested too deep"));
                }
                match (element, fixed(element)) {
                    (_, Some(size)) => self.skip(n.saturating_mul(size)),
                    (0, _) if n == 0 => Ok(()),
                    (7..=12, _) => (0..n).try_for_each(|_| self.payload(element, depth + 1)),
                    _ => Err(Self::bad("a list of an unknown tag")),
                }
            }
            10 => self.compound(At::Elsewhere, depth + 1),
            11 => {
                let n = self.array_len()?;
                self.skip(n.saturating_mul(4))
            }
            12 => {
                let n = self.array_len()?;
                self.skip(n.saturating_mul(8))
            }
            _ => Err(Self::bad("an unknown tag")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn varints_decode_multibyte_values() {
        // 0x05 → 5; [0xAC,0x02] → 0x2C | (0x02<<7) = 300; 0x00 → 0.
        let bytes: Vec<i8> = vec![5, 0xACu8 as i8, 0x02, 0];
        assert_eq!(decode_varints(&bytes), vec![5, 300, 0]);
    }

    #[test]
    fn block_mapping_handles_air_known_and_unknown() {
        assert_eq!(map_mc_block("minecraft:air"), None);
        assert_eq!(map_mc_block("minecraft:stone"), Some(block::STONE));
        assert_eq!(map_mc_block("minecraft:oak_planks"), Some(block::OAK_PLANKS));
        assert_eq!(
            map_mc_block("minecraft:spruce_planks"),
            Some(block::OAK_PLANKS)
        );
        assert_eq!(
            map_mc_block("minecraft:oak_stairs[facing=north]"),
            Some(block::STONE),
            "unmapped non-air keeps the shape as stone"
        );
    }

    #[test]
    fn schem_to_plan_decodes_palette_and_positions() {
        // A 2×1×1 schematic: index 0 = stone (palette 0), index 1 = air (palette 1).
        let mut palette = HashMap::new();
        palette.insert("minecraft:stone".to_string(), Nbt::Int(0));
        palette.insert("minecraft:air".to_string(), Nbt::Int(1));
        let mut root_map = HashMap::new();
        root_map.insert("Width".to_string(), Nbt::Short(2));
        root_map.insert("Height".to_string(), Nbt::Short(1));
        root_map.insert("Length".to_string(), Nbt::Short(1));
        root_map.insert("Palette".to_string(), Nbt::Compound(palette));
        // BlockData: varints [0, 1] (cell 0 = stone, cell 1 = air).
        root_map.insert("BlockData".to_string(), Nbt::ByteArray(vec![0, 1]));
        let root = Nbt::Compound(root_map);

        let plan = schem_to_plan(&root, "Imported".to_string()).unwrap();
        assert_eq!(plan.width, 2);
        assert_eq!(plan.height, 1);
        assert_eq!(plan.depth, 1);
        // Only the stone cell survives (air skipped); it's at (0,0,0).
        assert_eq!(plan.cells.len(), 1);
        assert_eq!(plan.cells[0].rx, 0);
        assert_eq!(plan.cells[0].block_id, block::STONE);
        // Tier 3 S11 (R-H1b-1) — a schematic turned into a new Plan is version 2, unmarked, and its own chain
        // link hashes the version-2 body.
        assert_eq!(plan.version, crate::plan::MARKED_PLAN_VERSION);
        assert_eq!(plan.mark, None);
        let mut unlinked = plan.clone();
        unlinked.derivation_chain.clear();
        assert_eq!(plan.derivation_chain[0].plan_hash, crate::plan::content_hash(&unlinked));
    }

    #[test]
    fn schem_rejects_oversize() {
        let mut root_map = HashMap::new();
        root_map.insert("Width".to_string(), Nbt::Short(300)); // > 32
        root_map.insert("Height".to_string(), Nbt::Short(1));
        root_map.insert("Length".to_string(), Nbt::Short(1));
        root_map.insert("Palette".to_string(), Nbt::Compound(HashMap::new()));
        root_map.insert("BlockData".to_string(), Nbt::ByteArray(vec![]));
        let root = Nbt::Compound(root_map);
        assert!(schem_to_plan(&root, "x".to_string()).is_err());
    }

    #[test]
    fn an_overlong_varint_does_not_panic() {
        // Nine continuation bytes then a terminator: shift passes 32.
        let bytes: Vec<i8> = [0xffu8; 9].iter().map(|&b| b as i8).chain([0x01]).collect();
        let out = decode_varints(&bytes);
        assert_eq!(out.len(), 1);
    }

    #[test]
    fn a_gzip_bomb_is_refused_not_inflated() {
        use std::io::Write;
        // Same code path as `parse_schem`, with a 1 MiB cap so the test is fast.
        let mut enc = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
        enc.write_all(&vec![0u8; 2 * 1024 * 1024]).unwrap();
        let gz = enc.finish().unwrap();
        let err = parse_schem_capped(&gz, "bomb".into(), 1024 * 1024).unwrap_err();
        assert!(err.contains("gunzip"), "{err}");
    }
}
