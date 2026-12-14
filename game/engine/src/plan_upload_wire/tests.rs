//! Tier 3 S6b-2 (Agent 1) — packet 86 on the wire: pinned bytes, the bounded quote decode, the refusal codes.

use super::*;
use crate::protocol::{deserialize_header, safe_deserialize, serialize_packet, PacketType};

#[test]
fn a_build_head_is_tag_86_variant_0_then_its_fields() {
    let head = PlanUploadUp::Head(UploadHead {
        seq: 0x0102_0304,
        purpose: UploadPurpose::Build { anchor: [-5, 70, 9], rot: 3, hotbar_slot: 2 },
        form_marker: [0x5a; 32],
        len: 40_000,
        chunks: 3,
    });
    let bytes = serialize_packet(PacketType::PlanUpload, &head);
    assert_eq!(bytes[0], 86);
    let (tag, p) = deserialize_header(&bytes).unwrap();
    assert_eq!(tag, PacketType::PlanUpload);
    assert_eq!(&p[0..4], &0u32.to_le_bytes(), "Head = 0");
    assert_eq!(&p[4..8], &0x0102_0304u32.to_le_bytes(), "seq");
    assert_eq!(&p[8..12], &0u32.to_le_bytes(), "Build = 0");
    assert_eq!(&p[12..16], &(-5i32).to_le_bytes(), "anchor");
    assert_eq!(&p[20..24], &9i32.to_le_bytes());
    assert_eq!((p[24], p[25]), (3, 2), "rot, hotbar slot");
    assert_eq!(&p[26..58], &[0x5a; 32], "form marker");
    assert_eq!(&p[58..62], &40_000u32.to_le_bytes(), "len");
    assert_eq!(&p[62..64], &3u16.to_le_bytes(), "chunks");
    assert_eq!(p.len(), 64, "no held marker (plan final §8)");
    assert_eq!(safe_deserialize::<PlanUploadUp>(p).unwrap(), head);
}

#[test]
fn a_capture_head_chunk_and_cancel_pin_their_bytes() {
    let head = PlanUploadUp::Head(UploadHead { seq: 1, purpose: UploadPurpose::Capture { mint_seq: 77 }, form_marker: [1; 32], len: 5, chunks: 1 });
    let p = bincode::serialize(&head).unwrap();
    assert_eq!(&p[8..12], &1u32.to_le_bytes(), "Capture = 1");
    assert_eq!(&p[12..16], &77u32.to_le_bytes(), "mint_seq");
    assert_eq!(p.len(), 16 + 32 + 4 + 2);
    let chunk = PlanUploadUp::Chunk { seq: 4, index: 2, bytes: vec![9, 8, 7] };
    let p = bincode::serialize(&chunk).unwrap();
    assert_eq!(&p[0..4], &1u32.to_le_bytes(), "Chunk = 1");
    assert_eq!(&p[4..8], &4u32.to_le_bytes());
    assert_eq!(&p[8..10], &2u16.to_le_bytes());
    assert_eq!(&p[10..18], &3u64.to_le_bytes(), "length prefix");
    assert_eq!(&p[18..], &[9, 8, 7]);
    let cancel = PlanUploadUp::Cancel { seq: 6 };
    assert_eq!(bincode::serialize(&cancel).unwrap(), [2, 0, 0, 0, 6, 0, 0, 0], "Cancel = 2, fixed size");
}

#[test]
fn the_replies_pin_their_bytes() {
    let ack = bincode::serialize(&PlanUploadDown::Ack { seq: 3, index: 1 }).unwrap();
    assert_eq!(ack, [0, 0, 0, 0, 3, 0, 0, 0, 1, 0]);
    let ready = PlanUploadDown::Ready { seq: 3, marker: [7; 32], rows: QuoteRows(vec![(1, 10), (4, 2)]) };
    let p = bincode::serialize(&ready).unwrap();
    assert_eq!(&p[0..4], &1u32.to_le_bytes(), "Ready = 1");
    assert_eq!(&p[8..40], &[7; 32]);
    assert_eq!(&p[40..48], &2u64.to_le_bytes(), "two rows");
    assert_eq!(&p[48..54], &[1, 0, 10, 0, 0, 0], "(id u16, count u32)");
    assert_eq!(safe_deserialize::<PlanUploadDown>(&p).unwrap(), ready);
    let none = bincode::serialize(&PlanUploadDown::None { seq: 3, why: 10, detail: 4 }).unwrap();
    assert_eq!(none, [2, 0, 0, 0, 3, 0, 0, 0, 10, 4]);
    let taken = bincode::serialize(&PlanUploadDown::Taken { seq: 3 }).unwrap();
    assert_eq!(taken, [3, 0, 0, 0, 3, 0, 0, 0]);
}

#[test]
fn quote_rows_decode_is_bounded() {
    let rows = |n: usize| -> Vec<(u16, u32)> { (0..n).map(|i| (i as u16 + 1, 1)).collect() };
    let ok = bincode::serialize(&rows(MAX_QUOTE_ROWS)).unwrap();
    assert_eq!(safe_deserialize::<QuoteRows>(&ok).unwrap().0.len(), 512, "512 rows pass");
    let over = bincode::serialize(&rows(MAX_QUOTE_ROWS + 1)).unwrap();
    assert!(safe_deserialize::<QuoteRows>(&over).is_err(), "513 fail");
    // A length that claims more than the cap is refused before any row is read.
    let mut lie = (u64::MAX).to_le_bytes().to_vec();
    lie.extend_from_slice(&[1, 0, 1, 0, 0, 0]);
    assert!(safe_deserialize::<QuoteRows>(&lie).is_err());
    let falling = bincode::serialize(&vec![(5u16, 1u32), (4, 1)]).unwrap();
    assert!(safe_deserialize::<QuoteRows>(&falling).is_err(), "a falling id fails");
    let repeated = bincode::serialize(&vec![(5u16, 1u32), (5, 1)]).unwrap();
    assert!(safe_deserialize::<QuoteRows>(&repeated).is_err(), "a repeated id fails");
    let zero = bincode::serialize(&vec![(5u16, 0u32)]).unwrap();
    assert!(safe_deserialize::<QuoteRows>(&zero).is_err(), "a zero count fails");
    assert_eq!(safe_deserialize::<QuoteRows>(&bincode::serialize(&Vec::<(u16, u32)>::new()).unwrap()).unwrap(), QuoteRows::default(), "Creative's empty quote");
}

#[test]
fn quote_digest_is_domain_separated_and_order_sensitive() {
    let a = quote_digest(&[(1, 2), (3, 4)]);
    assert_eq!(a, quote_digest(&[(1, 2), (3, 4)]));
    assert_ne!(a, quote_digest(&[(1, 2), (3, 5)]));
    assert_ne!(a, quote_digest(&[(3, 4), (1, 2)]));
    let mut h = Sha256::new();
    h.update(bincode::serialize(&[(1u16, 2u32), (3, 4)][..]).unwrap());
    assert_ne!(a, <[u8; 32]>::from(h.finalize()), "the domain string is in it");
}

#[test]
fn plan_build_is_fixed_size() {
    use crate::protocol::{ItemAction, ItemActionPacket};
    let mk = |b: u8| ItemActionPacket {
        seq: u32::from(b),
        action: ItemAction::PlanBuild { upload_seq: u32::from(b), anchor: [i32::from(b); 3], rot: b, marker: [b; 32], hotbar_slot: b, quote: [b; 32] },
        events_applied: 0,
        hand: crate::hands::Hand::Main,
    };
    let a = bincode::serialize(&mk(0)).unwrap();
    let b = bincode::serialize(&mk(255)).unwrap();
    assert_eq!(a.len(), b.len(), "no length-bearing field");
    assert_eq!(a.len(), 98);
}

#[test]
fn refusal_codes_round_trip_and_unknown_reads_not_now() {
    for code in 0..=18u8 {
        assert_eq!(UploadRefusal::from_wire(code).to_wire(), code);
    }
    assert_eq!(UploadRefusal::from_wire(19), UploadRefusal::NotNow);
    assert_eq!((UploadRefusal::ForeignPlot.to_wire(), UploadRefusal::SignIn.to_wire(), UploadRefusal::NoRoomForBuilder.to_wire()), (15, 16, 17));
    assert!(UploadRefusal::Malformed.is_strike() && !UploadRefusal::Busy.is_strike() && !UploadRefusal::Unsound.is_strike());
}

/// Plan final §R.5b (A3) — 16 and 17 render notes 44's and 45's own words, through one function.
#[test]
fn upload_refusals_16_and_17_render_notes_44_and_45() {
    use crate::item_actions::ItemNote;
    assert_eq!(Some(UploadRefusal::SignIn.words()), ItemNote::SignInToBuild.toast());
    assert_eq!(Some(UploadRefusal::NoRoomForBuilder.words()), ItemNote::NoRoomForBuilder.toast());
    assert_eq!(UploadRefusal::SignIn.words(), "Sign in to build in someone else's world.");
    for code in 0..=18u8 {
        let why = UploadRefusal::from_wire(code);
        if why.is_strike() {
            assert_eq!(why.words(), COULD_NOT_READ, "a strike is never announced as one");
        }
        assert!(!why.words().is_empty());
    }
}

/// v121 — leaving a drawing: the purpose, the challenge and its answer, each at its appended place.
#[test]
fn leaving_a_drawing_appends_to_every_list() {
    use crate::plan_mark::{MarkKey, ShelfAct, ShelfProof};
    let head = PlanUploadUp::Head(UploadHead { seq: 7, purpose: UploadPurpose::Leave { plaque: [1, 70, -3] }, form_marker: [4; 32], len: 10, chunks: 1 });
    let bytes = bincode::serialize(&head).unwrap();
    assert_eq!(&bytes[..12], &[0, 0, 0, 0, 7, 0, 0, 0, 2, 0, 0, 0], "Head = 0, its number, Leave = 2");
    assert_eq!(safe_deserialize::<PlanUploadUp>(&bytes).unwrap(), head);
    let prove = PlanUploadUp::Prove { seq: 7, sig: [9; 64] };
    let bytes = bincode::serialize(&prove).unwrap();
    assert_eq!((bytes.len(), &bytes[..8]), (72, &[3, 0, 0, 0, 7, 0, 0, 0][..]), "Prove = 3, its number, then the signature");
    assert_eq!(safe_deserialize::<PlanUploadUp>(&bytes).unwrap(), prove);
    assert!(safe_deserialize::<PlanUploadUp>(&bytes[..71]).is_err(), "a short signature is nothing");
    let proof = ShelfProof {
        act: ShelfAct::Leave,
        nonce: [1; 32],
        mark: MarkKey([2; 32]),
        design_hash: [3; 32],
        world_session: [4; 32],
        place: crate::places::state::PlaceKey::new(1, 2),
        incarnation: 5,
        persona: [6; 32],
    };
    let ask = PlanUploadDown::Challenge { seq: 7, proof };
    let bytes = bincode::serialize(&ask).unwrap();
    assert_eq!(&bytes[..8], &[4, 0, 0, 0, 7, 0, 0, 0], "Challenge = 4");
    assert_eq!(safe_deserialize::<PlanUploadDown>(&bytes).unwrap(), ask);
}

/// v121 — a shelf's refusals keep their codes, and a code from a newer server still says something.
#[test]
fn a_shelfs_refusal_codes_are_pinned() {
    use crate::works::library_shelf::ShelfRefusal as R;
    let all = [
        R::NotKeptHere, R::NoLibrary, R::Quiet, R::Copy, R::NoMark, R::NotKeepable, R::AlreadyHere, R::ShelfFull, R::WorldFull, R::NotYours,
        R::Stale, R::Failed, R::NoNonce, R::NotOnShelf, R::NotAllowed, R::NotSaved,
        R::MakersShare, R::ShelvesFull, R::SharedSpot, R::MarksFull,
    ];
    for (code, why) in all.into_iter().enumerate() {
        assert_eq!((usize::from(why.to_wire()), R::from_wire(code as u8)), (code, why));
    }
    assert_eq!(R::from_wire(20), R::Failed);
}
