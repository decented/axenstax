//! Tier 3 S3 (T §11.2, "Chunk records") — the chunk file's one codec.
//!
//! A chunk file is the chunk's wire bytes ([`Chunk::wire_bytes`]: the `u16` block array, then the
//! placed mask, 8,704 bytes) followed, only when the chunk has at least one free cell, by its free
//! mask: 64 little-endian `u64`, 512 bytes, 9,216 in all. Free provenance (T §6.2) therefore lives
//! in the same file, and the same atomic write, as the blocks it describes, so whatever a save
//! leaves on disk a free block is never read as paid.
//!
//! Every site that writes, reads, binds or digests a chunk file goes through here: the saves, the
//! export and the web save, the handover pack, the Keep checkpoint's manifest and records. The wire
//! codec (the chunk push, the pushed-chunk intake, `chunk_verdict`, `sim_digest`) stays on
//! [`Chunk::wire_bytes`] and carries no free bits; the lint `chunk_files_use_the_record_codec`
//! (`test_integration/chunk_record_lint.rs`) keeps a new disk site from using it.
//!
//! The same on every target.

use crate::chunk::{Chunk, CHUNK_VOLUME, PLACED_WORDS};

/// Bytes of the blocks alone (a record from before the placed mask).
pub(crate) const BLOCKS_LEN: usize = CHUNK_VOLUME * 2;
/// Bytes of the blocks and the placed mask: the wire bytes, and a record with no free cell.
pub(crate) const WIRE_LEN: usize = BLOCKS_LEN + CHUNK_VOLUME / 8;
/// Bytes of the whole record: the wire bytes and the free mask.
pub(crate) const FREE_LEN: usize = WIRE_LEN + PLACED_WORDS * 8;

/// A chunk's free mask: one bit per cell, in the order of the placed mask.
pub(crate) type FreeMask = [u64; PLACED_WORDS];

/// True for each length a chunk record may have.
pub(crate) fn is_record_len(len: u64) -> bool {
    [BLOCKS_LEN, WIRE_LEN, FREE_LEN].iter().any(|&n| n as u64 == len)
}

/// `mask` with every bit off a placed, standing cell cleared (free implies placed, and an air cell
/// holds nothing to be free), or `None` when no bit is left. [D] (S3, review of C4, 2026-11-19): a
/// free bit on air is dropped as one on an unplaced cell is, so a damaged record cannot restore
/// free provenance on air.
fn on_placed_cells(chunk: &Chunk, mask: &FreeMask) -> Option<FreeMask> {
    let mut kept = [0u64; PLACED_WORDS];
    for ((out, &free), placed) in kept.iter_mut().zip(mask).zip(chunk.placed_solid_words()) {
        *out = free & placed;
    }
    kept.iter().any(|&w| w != 0).then_some(kept)
}

/// The record of `chunk` with free mask `free`: the wire bytes, plus the 512-byte free section only
/// when the mask has a bit set on a placed cell. A bit on a cell that is not placed, or is air, is dropped.
pub(crate) fn encode(chunk: &Chunk, free: Option<&FreeMask>) -> Vec<u8> {
    let mut bytes = chunk.wire_bytes();
    if let Some(mask) = free.and_then(|m| on_placed_cells(chunk, m)) {
        bytes.reserve(PLACED_WORDS * 8);
        for word in mask {
            bytes.extend_from_slice(&word.to_le_bytes());
        }
    }
    bytes
}

/// The chunk and free mask a record holds. Accepts exactly 8,192 bytes (blocks only: every cell
/// natural), 8,704 and 9,216; keeps only free bits on placed, non-air cells; reads an all-zero section as
/// `None`; any other length is `None` (damaged), which each reader handles as it handles a damaged
/// chunk today.
pub(crate) fn decode(bytes: &[u8]) -> Option<(Chunk, Option<FreeMask>)> {
    match bytes.len() {
        BLOCKS_LEN | WIRE_LEN => Some((Chunk::from_wire_bytes(bytes)?, None)),
        FREE_LEN => {
            let (wire, section) = bytes.split_at(WIRE_LEN);
            let chunk = Chunk::from_wire_bytes(wire)?;
            let mut mask = [0u64; PLACED_WORDS];
            for (word, raw) in mask.iter_mut().zip(section.as_chunks::<8>().0) {
                *word = u64::from_le_bytes(*raw);
            }
            let free = on_placed_cells(&chunk, &mask);
            Some((chunk, free))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::block;

    fn chunk_with_placed(cells: &[(usize, usize, usize)]) -> Chunk {
        let mut c = Chunk::new();
        for &(x, y, z) in cells {
            c.set(x, y, z, block::STONE);
            c.set_placed(x, y, z, true);
        }
        c
    }

    fn bit(x: usize, y: usize, z: usize) -> (usize, u64) {
        let idx = x + z * 16 + y * 256;
        (idx / 64, 1u64 << (idx % 64))
    }

    #[test]
    fn chunk_records_of_three_lengths_decode_and_any_other_is_damaged() {
        let c = chunk_with_placed(&[(1, 2, 3), (4, 5, 6)]);
        let mut free = [0u64; PLACED_WORDS];
        let (w, b) = bit(1, 2, 3);
        free[w] |= b;

        // Every length from 0 to 9,300 that is not one of the three is damaged.
        let full = encode(&c, Some(&free));
        assert_eq!(full.len(), FREE_LEN);
        let mut padded = full.clone();
        padded.resize(9_300, 0);
        for len in 0..=9_300usize {
            let got = decode(&padded[..len]);
            if matches!(len, 8_192 | 8_704 | 9_216) {
                assert!(got.is_some(), "{len} bytes is a record");
            } else {
                assert!(got.is_none(), "{len} bytes is damaged");
            }
        }
        assert!([8_192u64, 8_704, 9_216].iter().all(|&n| is_record_len(n)));
        assert!(!is_record_len(8_193) && !is_record_len(0));
        assert_eq!((BLOCKS_LEN, WIRE_LEN, FREE_LEN), (8_192, 8_704, 9_216));

        // A round trip of each length.
        let (back, mask) = decode(&full).expect("the whole record");
        assert_eq!(back.wire_bytes(), c.wire_bytes());
        assert_eq!(mask, Some(free));

        let plain = encode(&c, None);
        assert_eq!(plain, c.wire_bytes(), "no free cell: exactly the wire bytes");
        let (back, mask) = decode(&plain).expect("the wire bytes");
        assert_eq!(back.wire_bytes(), c.wire_bytes());
        assert_eq!(mask, None);

        let (back, mask) = decode(&plain[..BLOCKS_LEN]).expect("the legacy blocks");
        assert_eq!(mask, None);
        assert!(!back.is_placed(1, 2, 3), "a record of blocks alone reads every cell natural");
        assert_eq!(back.get(1, 2, 3), block::STONE);

        // A free bit on a cell that is not placed is dropped, on the way out and on the way in.
        let mut stray = free;
        let (w, b) = bit(9, 9, 9);
        stray[w] |= b;
        let bytes = encode(&c, Some(&stray));
        assert_eq!(decode(&bytes).expect("decodes").1, Some(free), "the stray bit is not written");
        let mut forged = c.wire_bytes();
        for word in stray {
            forged.extend_from_slice(&word.to_le_bytes());
        }
        assert_eq!(decode(&forged).expect("decodes").1, Some(free), "a forged stray bit is not read");

        // A mask with bits only off placed cells writes no section at all, and a zero section reads as none.
        let mut only_stray = [0u64; PLACED_WORDS];
        only_stray[w] |= b;
        assert_eq!(encode(&c, Some(&only_stray)), c.wire_bytes());
        assert_eq!(encode(&c, Some(&[0u64; PLACED_WORDS])), c.wire_bytes());
        let mut zeroed = c.wire_bytes();
        zeroed.extend_from_slice(&[0u8; PLACED_WORDS * 8]);
        assert_eq!(zeroed.len(), FREE_LEN);
        assert_eq!(decode(&zeroed).expect("decodes").1, None, "an all-zero section is none");
        let mut only_forged = c.wire_bytes();
        for word in only_stray {
            only_forged.extend_from_slice(&word.to_le_bytes());
        }
        assert_eq!(decode(&only_forged).expect("decodes").1, None, "a section of stray bits only is none");
    }

    /// [D] (S3, review of C4, 2026-11-19): the encoder compares bytes, not decodes. A mask with a bit
    /// off a placed cell and another on air encodes to exactly the bytes of the clean mask.
    #[test]
    fn a_mixed_mask_encodes_to_the_bytes_of_the_clean_mask() {
        let mut c = chunk_with_placed(&[(1, 2, 3), (4, 5, 6)]);
        c.set_placed(7, 7, 7, true); // a stale placed bit on air
        let mut clean = [0u64; PLACED_WORDS];
        let (w, b) = bit(1, 2, 3);
        clean[w] |= b;
        let mut mixed = clean;
        for cell in [(9, 9, 9), (7, 7, 7)] {
            let (w, b) = bit(cell.0, cell.1, cell.2);
            mixed[w] |= b; // off a placed cell; on air
        }
        let from_clean = encode(&c, Some(&clean));
        assert_eq!(from_clean.len(), FREE_LEN);
        assert_eq!(encode(&c, Some(&mixed)), from_clean, "the same bytes, with no decode between");

        // A mask whose every bit is unusable writes the wire bytes alone.
        let mut unusable = [0u64; PLACED_WORDS];
        for cell in [(9, 9, 9), (7, 7, 7)] {
            let (w, b) = bit(cell.0, cell.1, cell.2);
            unusable[w] |= b;
        }
        assert_eq!(encode(&c, Some(&unusable)), c.wire_bytes());
    }

    /// [D] (S3, review of C4, 2026-11-19): a free bit on an air cell is dropped as one on an unplaced
    /// cell is. An all-air record with a placed and a free bit set decodes with no free cell.
    #[test]
    fn an_all_air_record_with_placed_and_free_bits_decodes_with_no_free_cell() {
        let mut air = Chunk::new();
        air.set_placed(3, 4, 5, true);
        assert_eq!(air.get(3, 4, 5), block::AIR);
        let mut free = [0u64; PLACED_WORDS];
        let (w, b) = bit(3, 4, 5);
        free[w] |= b;

        let mut forged = air.wire_bytes();
        for word in free {
            forged.extend_from_slice(&word.to_le_bytes());
        }
        assert_eq!(forged.len(), FREE_LEN);
        let (back, mask) = decode(&forged).expect("decodes");
        assert_eq!(mask, None, "no free cell on air");
        assert!(back.is_empty());

        // The encoder agrees: the bit is not written.
        assert_eq!(encode(&air, Some(&free)), air.wire_bytes());

        // The same bit on a standing, placed cell is kept (the filter drops air only).
        let mut stone = Chunk::new();
        stone.set(3, 4, 5, block::STONE);
        stone.set_placed(3, 4, 5, true);
        assert_eq!(decode(&encode(&stone, Some(&free))).expect("decodes").1, Some(free));
    }
}
