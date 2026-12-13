//! Tier 3 S6b-1 (B1) — packet 81 on the wire: pinned bytes, the head's bounds and exact chunk lengths.

use super::*;
use crate::protocol::{deserialize_header, safe_deserialize, serialize_packet, PacketType, MAX_PACKET_SIZE};

#[test]
fn a_request_is_tag_81_then_its_number_then_the_cell() {
    let req = PlanBodyRequest { seq: 0x0102_0304, cell: [-5, 70, 1_000_000], shelf: None };
    let bytes = serialize_packet(PacketType::PlanBody, &req);
    assert_eq!(bytes[0], 81);
    assert_eq!(bytes.len(), 1 + 4 + 12 + 1, "a plaque's read");
    assert_eq!(&bytes[1..5], &0x0102_0304u32.to_le_bytes());
    assert_eq!(&bytes[5..9], &(-5i32).to_le_bytes());
    assert_eq!(&bytes[9..13], &70i32.to_le_bytes());
    assert_eq!(&bytes[13..17], &1_000_000i32.to_le_bytes());
    let (tag, payload) = deserialize_header(&bytes).unwrap();
    assert_eq!(tag, PacketType::PlanBody);
    assert_eq!(safe_deserialize::<PlanBodyRequest>(payload).unwrap(), req);
    assert!(safe_deserialize::<PlanBodyRequest>(&payload[..15]).is_err(), "short is not a request");
}

/// A shelf's read names the design it asks for. A request of the size it was before the shelf is nothing at all: not a
/// read, an ack or a cancel.
#[test]
fn a_shelfs_request_names_its_design_and_an_old_size_request_is_nothing() {
    let req = PlanBodyRequest { seq: 3, cell: [1, 2, 3], shelf: Some([0xab; 32]) };
    let bytes = serialize_packet(PacketType::PlanBody, &req);
    assert_eq!((bytes.len(), bytes[17]), (1 + 4 + 12 + 1 + 32, 1));
    assert_eq!(&bytes[18..], &[0xab; 32]);
    assert_eq!(safe_deserialize::<PlanBodyRequest>(&bytes[1..]).unwrap(), req);
    let old = bincode::serialize(&(3u32, [1i32, 2, 3])).unwrap();
    assert_eq!(old.len(), 16);
    assert!(safe_deserialize::<PlanBodyRequest>(&old).is_err());
    assert!(safe_deserialize::<PlanBodyAck>(&old).is_err());
    assert!(safe_deserialize::<PlanBodyCancel>(&old).is_err());
}

#[test]
fn a_head_is_variant_0_then_seq_cell_marker_price_length_and_chunks() {
    let head = PlanBodyReply::Head { seq: 9, cell: [1, 2, 3], marker: [0x5a; 32], free: true, len: 40_000, chunks: 3 };
    let bytes = serialize_packet(PacketType::PlanBody, &head);
    let (tag, p) = deserialize_header(&bytes).unwrap();
    assert_eq!(tag, PacketType::PlanBody);
    assert_eq!(&p[0..4], &0u32.to_le_bytes(), "Head = 0");
    assert_eq!(&p[4..8], &9u32.to_le_bytes());
    assert_eq!(&p[8..12], &1i32.to_le_bytes());
    assert_eq!(&p[16..20], &3i32.to_le_bytes());
    assert_eq!(&p[20..52], &[0x5a; 32], "the marker");
    assert_eq!(p[52], 1, "free");
    assert_eq!(&p[53..57], &40_000u32.to_le_bytes(), "the deflated length");
    assert_eq!(&p[57..], &3u16.to_le_bytes(), "the chunks close it");
    assert_eq!(safe_deserialize::<PlanBodyReply>(p).unwrap(), head);
}

#[test]
fn a_chunk_is_variant_1_then_seq_index_and_its_bytes() {
    let chunk = PlanBodyReply::Chunk { seq: 9, index: 2, bytes: vec![7, 8, 9] };
    let bytes = serialize_packet(PacketType::PlanBody, &chunk);
    let p = &bytes[1..];
    assert_eq!(&p[0..4], &1u32.to_le_bytes(), "Chunk = 1");
    assert_eq!(&p[4..8], &9u32.to_le_bytes());
    assert_eq!(&p[8..10], &2u16.to_le_bytes());
    assert_eq!(&p[10..18], &3u64.to_le_bytes(), "the length");
    assert_eq!(&p[18..], &[7, 8, 9]);
    assert_eq!(safe_deserialize::<PlanBodyReply>(p).unwrap(), chunk);
}

#[test]
fn a_none_is_variant_2_then_seq_and_why() {
    let none = PlanBodyReply::None { seq: 9, why: NoBody::Changed.to_wire() };
    let bytes = serialize_packet(PacketType::PlanBody, &none);
    assert_eq!(&bytes[1..], &[2, 0, 0, 0, 9, 0, 0, 0, 8]);
    assert_eq!(safe_deserialize::<PlanBodyReply>(&bytes[1..]).unwrap(), none);
}

#[test]
fn a_full_chunk_packet_fits_the_packet_bound() {
    let chunk = PlanBodyReply::Chunk { seq: u32::MAX, index: MAX_CHUNKS - 1, bytes: vec![0xff; CHUNK] };
    let bytes = serialize_packet(PacketType::PlanBody, &chunk);
    assert!((bytes.len() as u64) < MAX_PACKET_SIZE);
    assert_eq!(safe_deserialize::<PlanBodyReply>(&bytes[1..]).unwrap(), chunk);
}

#[test]
fn every_why_code_is_pinned_and_an_unknown_one_reads_as_not_now() {
    use NoBody::*;
    let all = [NotNow, OutOfReach, NotThatBlock, NotKept, Asleep, RefusedMark, TooLarge, Busy, Changed, TimedOut];
    for (code, why) in all.iter().enumerate() {
        assert_eq!(why.to_wire(), code as u8);
        assert_eq!(NoBody::from_wire(code as u8), *why);
    }
    assert_eq!(NoBody::from_wire(10), NotNow);
    assert_eq!(NoBody::from_wire(255), NotNow);
    assert_eq!(TooLarge.words(), "This Plan was not kept here.");
    assert_eq!(Busy.words(), "Try again in a moment.");
    assert_eq!(TimedOut.words(), "Try again in a moment.");
    assert_eq!(Changed.words(), "This changed while you were looking. Look again.");
    assert_eq!(NotNow.words(), "");
}

#[test]
fn the_body_bound_is_the_keeps_and_its_chunks_fit_exactly() {
    assert_eq!(MAX_BODY, 1024 * 1024);
    assert_eq!(chunk_count(MAX_BODY as usize), usize::from(MAX_CHUNKS));
}

#[test]
fn a_head_is_in_bounds_from_one_byte_to_max_body_with_the_exact_chunk_count() {
    assert!(!head_in_bounds(0, 0), "an empty body");
    assert!(!head_in_bounds(0, 1));
    assert!(head_in_bounds(1, 1));
    assert!(!head_in_bounds(1, 2), "a chunk too many");
    assert!(!head_in_bounds(1, 0), "a chunk too few");
    assert!(head_in_bounds(CHUNK as u32, 1));
    assert!(!head_in_bounds(CHUNK as u32, 2));
    assert!(head_in_bounds(CHUNK as u32 + 1, 2));
    assert!(head_in_bounds(MAX_BODY as u32, 64), "exactly the bound");
    assert!(!head_in_bounds(MAX_BODY as u32 + 1, 65), "one byte over, 65 chunks");
    assert!(!head_in_bounds(MAX_BODY as u32 + 1, 64), "one byte over, 64 chunks");
    assert!(!head_in_bounds(u32::MAX, u16::MAX));
}

#[test]
fn every_chunk_but_the_last_is_exactly_16384_bytes() {
    let len = (2 * CHUNK + 5) as u32;
    assert_eq!(chunk_len(len, 0), Some(CHUNK));
    assert_eq!(chunk_len(len, 1), Some(CHUNK));
    assert_eq!(chunk_len(len, 2), Some(5));
    assert_eq!(chunk_len(len, 3), None);
    assert_eq!(chunk_len(CHUNK as u32, 0), Some(CHUNK));
    assert_eq!(chunk_len(CHUNK as u32, 1), None);
    assert_eq!(chunk_len(1, 0), Some(1));
    assert_eq!(chunk_len(MAX_BODY as u32, MAX_CHUNKS - 1), Some(CHUNK));
    assert_eq!(chunk_len(MAX_BODY as u32, MAX_CHUNKS), None);
    assert_eq!(chunk_len(0, 0), None);
}

#[test]
fn the_servers_split_matches_the_clients_lengths() {
    for len in [1, CHUNK - 1, CHUNK, CHUNK + 1, 3 * CHUNK + 77] {
        let blob = vec![0u8; len];
        let parts: Vec<usize> = chunks_of(&blob).map(<[u8]>::len).collect();
        assert_eq!(parts.len(), chunk_count(len));
        for (i, n) in parts.iter().enumerate() {
            assert_eq!(Some(*n), chunk_len(len as u32, i as u16), "chunk {i} of {len}");
        }
    }
}
