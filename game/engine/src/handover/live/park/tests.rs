//! Fixed codec/cryptographic component controls, not evidence of GameState park.
use super::*;
use crate::handover::{context::RootContext, live::eligibility::Seat};
use nostr::{SecretKey, ToBech32};

fn fixture() -> (Keys, Authority, Fence, Attachment) {
    let mut secret = [0; 32];
    secret[31] = 1;
    let keys = Keys::new(SecretKey::from_slice(&secret).unwrap());
    let key = keys.public_key().to_bytes();
    let root = RootContext::new(
        key,
        &keys.public_key().to_bech32().unwrap(),
        1_792_003_600,
        &["wss://relay.example".into()],
        1_792_000_000,
    )
    .unwrap();
    let authority = Authority::root(&root, [0x22; 16]).unwrap();
    let fence = Fence::issue(
        [0x44; 16],
        [0x55; 16],
        &authority,
        Seat {
            slot: 3,
            generation: 7,
            key,
        },
        key,
    )
    .unwrap();
    let attachment = Attachment::checked(
        [0x44; 16],
        3,
        [0x66; 16],
        GameplayContext::WorldLocal {
            scope: [0x33; 16],
            player: WorldPlayer::Npub(key),
        },
        5,
        5,
    )
    .unwrap();
    (keys, authority, fence, attachment)
}

/// A signed component claim only. Actual-link signing uses from_parked and
/// has separate genuine admission/owner controls; this does not emulate park.
fn signed_claim(
    keys: &Keys,
    authority: &Authority,
    fence: &Fence,
    attachment: Attachment,
) -> Proof {
    let bytes = keys
        .sign_schnorr(&nostr::secp256k1::Message::from_digest(
            fence.message(authority, attachment).unwrap(),
        ))
        .serialize();
    Proof {
        transfer: fence.transfer,
        nonce: fence.nonce,
        fence: fence.digest(authority).unwrap(),
        signature: [
            bytes[..32].try_into().unwrap(),
            bytes[32..].try_into().unwrap(),
        ],
    }
}

#[test]
fn ordered_park_canonical_domains_match_independent_fixed_layout_goldens() {
    let (_, authority, fence, attachment) = fixture();
    // Independently calculated from the documented byte layouts, protocol96,
    // and the secp256k1 generator's public x coordinate (secret scalar1). Protocol100
    // (living world Tier 2, integration of S6, S7 and S10): the fence and message
    // domains hash the protocol version, so those goldens were recomputed once with
    // 100 (the same independent computation, a short script over the layouts in
    // `park.rs`, reproduced the protocol-99 values of the Tier 2 base first); the
    // authority and attachment digests do not hash it and are
    // unchanged. Protocol 101 (off-hand plan, slice 2): the fence and message
    // goldens were recomputed again with 101 by the same independent script
    // (sha256 over the documented layouts, the generation a little-endian
    // u32); that script first reproduced the protocol-100 values above exactly,
    // and the 101 fence it gives is the code's. Protocol 102 (Tier 3 S1,
    // `WorldRules.pace`): the same script, which reproduced the 101 values
    // above exactly, gives the 102 fence and both messages. Protocol 103 (Tier 3 S2,
    // the Welcome): the same script, which reproduced all three 102 values exactly
    // again, gives the 103 fence and both messages. Protocol 104 (Tier 3 S3, the free
    // claim): the same script (sha256 over the layouts in `park.rs`), which reproduced all
    // three 103 values exactly, gives the 104 fence and both messages. Protocol 105 (Tier 3 S5,
    // `PlaceView.asks` and `closed_asks`): the same script, which reproduced all three 104 values
    // exactly, gives the 105 fence and both messages.
    // Protocol 102 on main (0.2.42) was recomputed by the same script and gave
    // 0fc9ceba.., 410b4826.. and 7ce3a5ed... Protocol 106 (main 0.2.42 merged into
    // Tier 3): the same script, which reproduced both the Tier 3 105 values and
    // main's 102 values exactly, gives the 106 fence and both messages.
    // Protocol 103 on main (0.2.43, the spyglass) was recomputed by the same script and gave
    // 9f230059.., 762431fa.. and be243c7e... Protocol 107 (main 0.2.43 merged into Tier 3,
    // 0.3.1): the same script, which reproduced both the Tier 3 106 values and main's 103
    // values exactly, gives the 107 fence and both messages. Protocol 108 (Tier 3 S11, the marked PlanData):
    // the same layouts recomputed in Python (`hashlib.sha256` over `park.rs`'s freeze and parked layouts,
    // from the authority and attachment digests above), which reproduced all three 107 values exactly
    // (ca9131e5.., ece93ce8.., 9fb8c011..), give the 108 fence and both messages. Protocol 109 (Tier 3 S12a,
    // the Gate: blocks 386 and 387 and packet 83): the same Python, which reproduced all three 108 values
    // exactly (35076e02.., 398825b6.., ae4d2747..), gives the 109 fence and both messages. Protocol 110 (Tier 3
    // S8a, the Gas Works): the same Python, which reproduced all three 109 values exactly (66becf71..,
    // ca3b75c7.., 7da68ef3..) and the 108 values again, gives the 110 fence and both messages. Protocol 111
    // (Tier 3 S6b-1, packet 81 PlanBody): the same layouts in Python, which reproduced all three 110 values
    // exactly (99ce1108.., b41e9068.., f4acd898..), give the 111 fence and both messages. Protocol 112
    // (Tier 3 S8g-2, the rope on the wire, merged above S6b-1's 111): the same Python, which reproduced all three
    // 111 values exactly (08752bda.., 1d4dfae4.., e9f5347a..), gives the 112 fence and both messages. Protocol 113
    // (Tier 3 S9, the Great Works, built as 111 and merged above S8g-2's 112): the same Python, which reproduced
    // all three 111 and 112 values exactly (34c05165.., 2c467c2b.., a8512ded..), gives the 113 fence and both
    // messages. Protocol 114 (Tier 3 S6b-2, packet 86 PlanUpload): the same Python, which reproduced all three 113
    // values exactly (cb5ebf5a.., 8f1bbc4a.., 009ea616..), gives the 114 fence and both messages. Protocol 115 (Tier 3 S8b P1, the blimp): the same Python reproduced all
    // three 114 values exactly (3164ad9d.., 4ccb47f6.., 291270ac..) and gives the 115 fence and both messages. Protocol 116 (Tier 3 S17,
    // the room notice): the same Python reproduced all three 115 values exactly (f8ff9506.., d9330700.., 2367d633..) and gives
    // the 116 fence and both messages. Protocol 117 (guardian copy GC-2, the name mark): the same Python reproduced all
    // three 116 values exactly (653bc4ef.., 70d3eb78.., c06ff944..) and gives the 117 fence and both messages. Protocol 118
    // (Tier 3 S12d, joiners ride out): the same Python reproduced all three 117 values exactly (e4a8ed26.., b6abfd0a..,
    // ac4ddd73..) and gives the 118 fence and both messages. Protocol 119 used the same byte layouts.
    // For protocol 120 we checked the independent calculation against all three protocol 119 values
    // (5d5a6880.., 81512062.., 5d2ba670..) before hashing the new version for the fence and both messages.
    // For v121, tools/fixtures/park-goldens.py 120 121 reproduced the three v120 values
    // (e0894144.., 4ccb416a.., 0410d03c..) and gave the v121 fence and both messages.
    // For scythes, tools/fixtures/park-goldens.py 121 122 verified all three v121
    // values before calculating the v122 fence and messages below.
    assert_eq!(
        hex::encode(authority_digest(&authority)),
        "30a50bb9c25270bddc7157141c13c3fbd7efc722c1cf66b8b043feee033b62c1"
    );
    assert_eq!(
        hex::encode(fence.digest(&authority).unwrap()),
        "edb1b69aa44607c0c178c0003603bde15b70aaaa591140e7eb8509fabf7bf2c5"
    );
    assert_eq!(
        hex::encode(attachment.digest()),
        "e1f19b214aa4ed0b8240c4f0cde1ba2083cea8cb1312a1c45be90f09c6abe80e"
    );
    assert_eq!(
        hex::encode(fence.message(&authority, attachment).unwrap()),
        "959769bce975862c34ebfe2ad9844b810d556462a29a2b9ca2304dc0b6eaa15f"
    );
    let imported = Attachment {
        context: GameplayContext::Imported(crate::personal_value::PersonalContext {
            participant: authority.persona(),
            lineage: [0x77; 16],
            generation: 0x1020_3040_5060_7080,
            transfer: [0x88; 16],
        }),
        ..attachment
    };
    assert_eq!(
        hex::encode(imported.digest()),
        "01108bf32ba2800f216fd37c08b1a9af6e9cfae0a760cb67db5513331b14eb3e"
    );
    assert_eq!(
        hex::encode(fence.message(&authority, imported).unwrap()),
        "c5886b81c10175c03794aeae3cb575f9bfe35c0b469b71e2c7233882bf1520f3"
    );
}

#[test]
fn ordered_park_fixed_codec_pins_append_only_tags_lengths_and_caps() {
    let (keys, authority, fence, attachment) = fixture();
    let proof = signed_claim(&keys, &authority, &fence, attachment);
    for (frame, tag, tagged_length) in [
        (Frame::FreezeFence { fence }, 13u32, 137),
        (Frame::Parked { proof }, 14, 133),
    ] {
        let bytes = frame.encode().unwrap();
        assert_eq!(&bytes[..4], &tag.to_le_bytes());
        assert_eq!(bytes.len() + 1, tagged_length);
        assert_eq!(Frame::decode(&bytes).unwrap(), frame);
        assert_eq!(frame.transfer(), fence.transfer);
        let mut trailing = bytes.clone();
        trailing.push(0);
        assert!(Frame::decode(&trailing).is_err());
        assert!(Frame::decode(&bytes[..bytes.len() - 1]).is_err());
        let mut oversized = bytes;
        oversized.resize(WIRE_CAP, 0);
        assert!(Frame::decode(&oversized).is_err());
    }
}

#[test]
fn ordered_park_signature_reconstructs_context_life_nonce_authority_and_role() {
    let (keys, authority, fence, attachment) = fixture();
    let proof = signed_claim(&keys, &authority, &fence, attachment);
    proof.verify(&fence, &authority, attachment).unwrap();
    for changed in [
        Attachment {
            transfer: [1; 16],
            ..attachment
        },
        Attachment {
            player_index: 4,
            ..attachment
        },
        Attachment {
            session: [2; 16],
            ..attachment
        },
        Attachment {
            life: 6,
            observed_life: 6,
            ..attachment
        },
        Attachment {
            context: GameplayContext::WorldLocal {
                scope: [4; 16],
                player: WorldPlayer::Npub(authority.persona()),
            },
            ..attachment
        },
        Attachment {
            context: GameplayContext::Imported(crate::personal_value::PersonalContext {
                participant: authority.persona(),
                lineage: [0x77; 16],
                generation: 2,
                transfer: [0x88; 16],
            }),
            ..attachment
        },
    ] {
        assert!(proof.verify(&fence, &authority, changed).is_err());
    }
    for changed in [
        Fence {
            transfer: [3; 16],
            ..fence
        },
        Fence {
            nonce: [4; 16],
            ..fence
        },
        Fence {
            generation: 8,
            ..fence
        },
        Fence {
            authority: [5; 32],
            ..fence
        },
        Fence {
            participant: [6; 32],
            ..fence
        },
        Fence {
            runtime: [7; 32],
            ..fence
        },
    ] {
        assert!(proof.verify(&changed, &authority, attachment).is_err());
    }
    let mut bad = proof;
    bad.signature[0][0] ^= 1;
    assert!(bad.verify(&fence, &authority, attachment).is_err());
    let other = Keys::new(SecretKey::from_slice(&[2; 32]).unwrap());
    assert!(
        signed_claim(&other, &authority, &fence, attachment)
            .verify(&fence, &authority, attachment)
            .is_err()
    );
    // Even a valid signature of the fence digest has the wrong role/domain.
    let sig = keys
        .sign_schnorr(&nostr::secp256k1::Message::from_digest(
            fence.digest(&authority).unwrap(),
        ))
        .serialize();
    bad = proof;
    bad.signature = [sig[..32].try_into().unwrap(), sig[32..].try_into().unwrap()];
    assert!(bad.verify(&fence, &authority, attachment).is_err());
}

#[test]
fn ordered_park_projection_rejects_unsigned_missing_namespace_and_unapplied_life() {
    let (_, _, _, a) = fixture();
    for context in [
        GameplayContext::Guest {
            session: a.session,
            generation: 1,
        },
        GameplayContext::WorldLocal {
            scope: [3; 16],
            player: WorldPlayer::LegacyLocal(0),
        },
    ] {
        assert!(Attachment::checked(a.transfer, a.player_index, a.session, context, 5, 5).is_err());
    }
    assert!(Attachment::checked(a.transfer, a.player_index, [0; 16], a.context, 5, 5).is_err());
    assert!(Attachment::checked(a.transfer, a.player_index, a.session, a.context, 5, 6).is_err());
}

#[test]
fn ordered_park_counts_actual_overlapping_allocations_before_both_encodings() {
    let (_, _, fence, _) = fixture();
    let frame = Frame::FreezeFence { fence };
    let encoded = EncodedControl::new(&frame, 0).unwrap();
    let wire = encoded.tagged(0).unwrap();
    assert!(encoded.0.capacity() <= WIRE_CAP && wire.capacity() <= WIRE_CAP);
    let simultaneous = control_bytes(0, encoded.0.capacity(), wire.capacity());
    assert!(simultaneous <= CONTROL_CAP);
    assert!(EncodedControl::new(&frame, CONTROL_CAP).is_err());
    assert!(encoded.tagged(CONTROL_CAP - simultaneous + 1).is_err());
    assert!(encoded.tagged(CONTROL_CAP - simultaneous).is_ok());
    assert!(encoded.tagged(usize::MAX).is_err());
    assert!(
        EncodedControl::new(
            &Frame::Notice {
                transfer: fence.transfer,
                paused: true
            },
            0
        )
        .is_err()
    );
}

#[test]
fn ordered_park_incoming_census_counts_actual_inner_outer_and_outgoing_overlap() {
    let (_, _, fence, _) = fixture();
    let encoded = EncodedControl::new(&Frame::FreezeFence { fence }, 0).unwrap();
    for count in [16, 32] {
        let mut batch = Vec::new();
        batch.try_reserve_exact(count).unwrap();
        for _ in 0..count {
            let mut wire = encoded.tagged(0).unwrap();
            wire.try_reserve_exact(WIRE_CAP - wire.len()).unwrap();
            assert_eq!(wire.len(), 137);
            assert_eq!(wire.capacity(), WIRE_CAP);
            check_incoming_control(&wire[1..], wire.capacity()).unwrap();
            batch.push(wire);
        }
        let actual_inner = batch.iter().map(Vec::capacity).sum();
        let actual_outer = batch.capacity() * size_of::<Vec<u8>>();
        assert_eq!(
            check_incoming_batch(512, actual_inner, actual_outer).is_ok(),
            count == 16
        );
    }
    let mut short = encoded.tagged(0).unwrap();
    short.try_reserve_exact(WIRE_CAP + 1 - short.len()).unwrap();
    assert!(
        Frame::decode(&short[1..]).is_ok(),
        "valid short encoding alone is insufficient"
    );
    assert!(check_incoming_control(&short[1..], short.capacity()).is_err());
    assert!(check_incoming_batch(usize::MAX, 0, 0).is_err());
}
