//! Tier 3 S9-9 piece 1 (plan §S9-9) — packet 85 and `ItemAction::Work` on a real dedicated `HostedServer` and a real
//! `RemoteClient`, in both inventory modes: the view goes only to the asker, under its opening; a refresh is bounded per
//! seat; a keyless joined Pick or stage build is refused; an op naming a stale opening or offer is answered
//! `LookAgain`; Mirror and Strict reach the one authority function through their production dispatchers, and Strict's
//! legacy packet stays rejected.
use super::c3d_client_edit_tests::{joined_in, Joined};
use super::*;
use crate::action_identity::InventoryMode;
use crate::joiner_actions::{Asked, Pending};
use crate::remote_client::RequestOutcome;
use crate::strict_requests::route_item;
use crate::works::testing;
use crate::works_wire::{WorkBody, WorkItemOp, WorkRequest, WorkTarget, WorkViewOp};

pub(super) const STONE: [i32; 3] = [42, 80, 40];

pub(super) fn modes() -> [InventoryMode; 2] {
    [InventoryMode::Mirror, InventoryMode::Strict]
}

/// A joiner beside a raised Lighthouse whose stone is two blocks off, and its plaque cell holding the plaque.
fn rig(tag: &str, mode: InventoryMode) -> (Joined, [i32; 3]) {
    let mut j = joined_in(tag, &[], false, mode);
    let place = crate::places::state::PlaceKey::new(STONE[0].div_euclid(16), STONE[2].div_euclid(16));
    let row = testing::raised(place, (STONE[0], STONE[1], STONE[2]));
    let plaque = crate::works::plaque::plaque_cell(&row).expect("a raised Work has a plaque");
    let w = &mut j.hs.server.world;
    w.set_block(STONE[0], STONE[1], STONE[2], crate::block::WORK_STONE);
    w.set_block(plaque.0, plaque.1, plaque.2, crate::block::WORK_PLAQUE);
    w.works.pick(row).expect("the row fits");
    (j, [plaque.0, plaque.1, plaque.2])
}

fn items(j: &mut Joined) -> Vec<(bool, u8)> {
    let (items, rest): (Vec<_>, Vec<_>) = std::mem::take(&mut j.rc.pending_outcomes).into_iter().partition(|o| matches!(o, RequestOutcome::Item(_)));
    j.rc.pending_outcomes = rest;
    items.into_iter().filter_map(|o| if let RequestOutcome::Item(out) = o { Some((out.accepted, out.note)) } else { None }).collect()
}

/// Send `op` the way the seat's mode sends it: Mirror's legacy request, Strict's typed item intent.
pub(super) fn send_op(j: &mut Joined, mode: InventoryMode, seq: u32, opening: u32, op: WorkItemOp) {
    send_op_at(j, mode, seq, STONE, opening, op);
}

/// [`send_op`] for the Work whose stone is at `stone`.
pub(super) fn send_op_at(j: &mut Joined, mode: InventoryMode, seq: u32, stone: [i32; 3], opening: u32, op: WorkItemOp) {
    let action = protocol::ItemAction::Work { stone, opening, op };
    if mode == InventoryMode::Mirror {
        j.rc.send_item_action(&protocol::ItemActionPacket { seq, action, events_applied: u32::MAX, hand: crate::hands::Hand::Main });
        return;
    }
    let pending = Pending { kind: Asked::Work { stone, plaque: op.at_plaque() }, mob: None, hotbar_slot: 0, held: None, hand: crate::hands::Hand::Main };
    let packet = protocol::ItemActionPacket { seq: 0, action, events_applied: 0, hand: crate::hands::Hand::Main };
    route_item(Some(&mut j.rc), &mut j.ui, &j.inv, &j.armour, &None, &mut j.actions, pending, packet)
        .expect("routed")
        .expect("a Strict seat sends the Work op typed");
}

/// Ticks that read the outcomes before `Joined::pump` would hand them to its inbox.
fn hear(j: &mut Joined) -> Vec<(bool, u8)> {
    let mut out = Vec::new();
    for _ in 0..3 {
        j.hs.tick();
        j.rc.poll();
        out.extend(items(j));
    }
    out
}

pub(super) fn heard(j: &mut Joined, mode: InventoryMode, seq: u32, opening: u32, op: WorkItemOp) -> Vec<(bool, u8)> {
    let _ = items(j);
    send_op(j, mode, seq, opening, op);
    hear(j)
}

pub(super) const fn refused(note: crate::item_actions::ItemNote) -> (bool, u8) {
    (false, note as u8)
}

#[test]
fn the_work_view_goes_only_to_the_asker() {
    for mode in modes() {
        let (mut j, plaque) = rig(&format!("wv-asker-{mode:?}"), mode);
        j.rc.open_work(WorkTarget::Stone(STONE));
        for _ in 0..3 {
            j.pump();
        }
        let Some(WorkBody::Stone { name, lines, choices, build, .. }) = j.rc.work_body().cloned() else { panic!("{mode:?}: the stone's body arrives") };
        assert_eq!(name.as_str().unwrap(), "The Lighthouse");
        assert!(lines.as_slice().iter().any(|l| l.as_str().unwrap() == "Raised."), "{mode:?}: the stone's lines");
        assert!(choices.as_slice().is_empty() && build.is_none(), "{mode:?}: nothing left to begin");
        assert_eq!(j.rc.work_replies_seen(), 1);
        // The plaque: labels only, no npub anywhere in what was sent.
        j.rc.open_work(WorkTarget::Plaque(plaque));
        for _ in 0..3 {
            j.pump();
        }
        let body = j.rc.work_body().cloned().expect("the plaque's body");
        assert!(matches!(body, WorkBody::Plaque { .. }));
        let bytes = bincode::serialize(&body).unwrap();
        assert!(!bytes.windows(5).any(|w| w == b"npub1"), "{mode:?}: a joiner is never sent a key");
        assert!(j.hs.work_slot_for_test(j.i).open().is_some_and(|o| o.target == Some(WorkTarget::Plaque(plaque))), "one open view, the newest");
        // Out of reach: told `None` once, and the view ends.
        let at = j.hs.server.players[j.i].player.pos;
        j.hs.server.players[j.i].player.pos.y = at.y + 40.0;
        for _ in 0..3 {
            j.pump();
        }
        assert_eq!(j.rc.work_target(), None, "{mode:?}: the server closed it");
        assert!(j.hs.work_slot_for_test(j.i).open().is_none());
        let seen = j.rc.work_replies_seen();
        for _ in 0..30 {
            j.pump();
        }
        assert_eq!(j.rc.work_replies_seen(), seen, "{mode:?}: told once");
    }
}

/// A second joined client standing as close as the asker hears nothing of the
/// asker's Work view, and the asker's plaque reply carries none of the Work's
/// persons, neither as an npub nor as the raw 32-byte key (the 2026-12 security
/// review).
#[test]
fn the_work_view_never_reaches_a_second_joiner() {
    for mode in modes() {
        let (mut j, plaque) = rig(&format!("wv-second-{mode:?}"), mode);
        let (mut other, _) = super::c3d_door_tests::second_guest(&mut j.hs);
        let before = other.work_replies_seen();
        for target in [WorkTarget::Stone(STONE), WorkTarget::Plaque(plaque)] {
            j.rc.open_work(target);
            for _ in 0..3 {
                j.pump();
                other.poll();
            }
            assert!(j.rc.work_body().is_some(), "{mode:?}: the asker has its {target:?} body");
            let bytes = bincode::serialize(j.rc.work_body().unwrap()).unwrap();
            for n in [1u8, 2] {
                let npub = testing::npub(n);
                assert!(!bytes.windows(npub.len()).any(|w| w == npub.as_bytes()), "{mode:?}: person {n}'s npub was sent");
                assert!(!bytes.windows(32).any(|w| w == [n; 32]), "{mode:?}: person {n}'s raw key was sent");
            }
        }
        assert_eq!(other.work_replies_seen(), before, "{mode:?}: the second joiner was sent a Work reply");
        assert!(other.work_body().is_none(), "{mode:?}: the second joiner holds no Work body");
    }
}

#[test]
fn work_view_refresh_is_bounded_per_seat_on_the_wire() {
    let (mut j, _) = rig("wv-refresh", InventoryMode::Mirror);
    j.rc.open_work(WorkTarget::Stone(STONE));
    for _ in 0..3 {
        j.pump();
    }
    let opening = j.rc.work_opening_offer().expect("open").0;
    let seen = j.rc.work_replies_seen();
    let refresh = WorkRequest { target: WorkTarget::Stone(STONE), op: WorkViewOp::Refresh, incarnation: 0, opening };
    for _ in 0..5 {
        j.rc.send_work_request_for_test(&refresh);
    }
    j.pump();
    assert_eq!(j.rc.work_replies_seen(), seen + 1, "five refreshes in one tick are answered once");
    let stale = WorkRequest { opening: opening + 9, ..refresh };
    for _ in 0..25 {
        j.pump();
    }
    let seen = j.rc.work_replies_seen();
    j.rc.send_work_request_for_test(&stale);
    j.pump();
    assert_eq!(j.rc.work_replies_seen(), seen, "a refresh naming another opening is ignored");
}

/// A keyless joiner is asked to sign in, whatever else its request says; nothing is chosen or started.
#[test]
fn a_keyless_pick_or_build_stage_asks_for_a_sign_in() {
    for mode in modes() {
        let (mut j, _) = rig(&format!("wv-keyless-{mode:?}"), mode);
        j.rc.open_work(WorkTarget::Stone(STONE));
        for _ in 0..3 {
            j.pump();
        }
        let (opening, offer) = j.rc.work_opening_offer().unwrap();
        let rows = j.hs.server.world.works.len();
        let sign_in = refused(crate::item_actions::ItemNote::SignInToHelp);
        assert_eq!(heard(&mut j, mode, 1, opening, WorkItemOp::Pick(1)), [sign_in], "{mode:?}");
        assert_eq!(heard(&mut j, mode, 2, opening, WorkItemOp::BuildStage { offer }), [sign_in], "{mode:?}");
        assert_eq!(heard(&mut j, mode, 3, opening, WorkItemOp::RaiseAgain), [refused(crate::item_actions::ItemNote::NotAgain)], "{mode:?}");
        assert_eq!(j.hs.server.world.works.len(), rows, "{mode:?}: nothing chosen");
    }
}

/// Bold plan test: a thanks under a stale opening or offer answers `LookAgain`; under the open view's own pair it is
/// judged (piece 1's bridge answers it `NotYet`; piece 2 serves it).
#[test]
fn a_thanks_with_a_stale_opening_or_offer_answers_look_again() {
    for mode in modes() {
        let (mut j, plaque) = rig(&format!("wv-stale-{mode:?}"), mode);
        j.rc.open_work(WorkTarget::Plaque(plaque));
        for _ in 0..3 {
            j.pump();
        }
        let (opening, offer) = j.rc.work_opening_offer().expect("open");
        assert_ne!(offer, 0, "{mode:?}: a body carries an offer");
        let look = refused(crate::item_actions::ItemNote::LookAgain);
        let thank = |offer| WorkItemOp::Thank { offer, to_slot: 0, part: 0 };
        assert_eq!(heard(&mut j, mode, 1, opening, thank(offer + 1)), [look], "{mode:?}: a stale offer");
        assert_eq!(heard(&mut j, mode, 2, opening + 1, thank(offer)), [look], "{mode:?}: a stale opening");
        let hang = WorkItemOp::HangRibbon { offer: offer + 1, thanks_slot: 0, cell: STONE, face: 0 };
        assert_eq!(heard(&mut j, mode, 3, opening, hang), [look], "{mode:?}: a Ribbon names its offer too");
        assert_ne!(heard(&mut j, mode, 4, opening, thank(offer)), [look], "{mode:?}: the open view's own pair is judged");
        // A close and a reopen: the old opening's offer stops standing.
        j.rc.close_work();
        j.rc.open_work(WorkTarget::Plaque(plaque));
        for _ in 0..3 {
            j.pump();
        }
        assert_eq!(heard(&mut j, mode, 5, opening, thank(offer)), [look], "{mode:?}: the old opening after a reopen");
    }
}

#[test]
fn mirror_and_strict_work_actions_go_through_their_production_dispatchers() {
    // Mirror: the legacy `ItemAction` reaches `serve_work_item`; Strict: the typed intent reaches `serve_strict_work`
    // with a terminal row. Both are judged by `work_op_for_joiner` (the same note for the same op).
    for mode in modes() {
        let (mut j, _) = rig(&format!("wv-dispatch-{mode:?}"), mode);
        assert_eq!(heard(&mut j, mode, 1, 0, WorkItemOp::Pick(1)), [refused(crate::item_actions::ItemNote::SignInToHelp)], "{mode:?}");
    }
    // Strict's legacy packet stays rejected: no outcome is served for it.
    let (mut j, _) = rig("wv-dispatch-legacy", InventoryMode::Strict);
    let _ = items(&mut j);
    j.rc.send_item_action(&protocol::ItemActionPacket {
        seq: 9,
        action: protocol::ItemAction::Work { stone: STONE, opening: 0, op: WorkItemOp::Pick(1) },
        events_applied: u32::MAX,
        hand: crate::hands::Hand::Main,
    });
    assert!(hear(&mut j).is_empty(), "a Strict seat's legacy Work op is not served");
    let src = include_str!("actions.rs");
    assert!(src.contains("protocol::ItemAction::Work { stone, opening, op } => {\n                            if !self.serve_strict_work("), "the typed arm");
    assert!(src.contains("protocol::ItemAction::Hearth { .. } | protocol::ItemAction::Work { .. }),"), "listed as window-free");
}

// ── S9-9 piece 2a: the joined Raise on the wire ──────────────────────

/// A joiner standing three blocks from a Lighthouse in its Raise step (`ready` villager hands, four needed), on the
/// fixture's site floor, between two works beats.
fn raising_rig(tag: &str, mode: InventoryMode, ready: u8, key: Option<[u8; 32]>) -> Joined {
    use crate::test_integration::works_raise as fx;
    let mut j = joined_in(tag, &[], false, mode);
    j.hs.server.world = fx::at_raise_with([crate::works::state::Setter::Person(crate::works::state::WorkKey::Home), crate::works::state::Setter::Hand, crate::works::state::Setter::Hand, crate::works::state::Setter::Hand], 3, ready);
    let s = fx::RAISE_STONE;
    j.hs.server.loaded_columns.insert((s.0.div_euclid(16), s.2.div_euclid(16)));
    j.hs.server.tick_counter = fx::T0 + 301;
    let sp = &mut j.hs.server.players[j.i];
    sp.player.pos = glam::Vec3::new(s.0 as f32 + 0.5, s.1 as f32, s.2 as f32 + 3.5);
    sp.verified_pubkey = key;
    j
}

fn raise_stone() -> [i32; 3] {
    let s = crate::test_integration::works_raise::RAISE_STONE;
    [s.0, s.1, s.2]
}

/// The Raise's count of hands holding, as the server's beat would read it `ahead` ticks from now.
fn holding(j: &Joined, ahead: u64) -> u8 {
    let w = &j.hs.server.world;
    let s = crate::test_integration::works_raise::RAISE_STONE;
    let at = w.works.at_stone(s).expect("the Work");
    crate::works::raise::view(w, at, j.hs.server.tick_counter + ahead, &j.hs.server.works_bodies()).map_or(0, |v| v.holding)
}

fn stage_step(j: &Joined) -> (u8, u8, bool) {
    let w = &j.hs.server.world;
    let r = w.works.get(w.works.at_stone(crate::test_integration::works_raise::RAISE_STONE).expect("the Work")).expect("the row");
    (r.stage, r.step, r.under_way())
}

fn raise_heard(j: &mut Joined, mode: InventoryMode, seq: u32, stone: [i32; 3], op: WorkItemOp) -> Vec<(bool, u8)> {
    let _ = items(j);
    send_op_at(j, mode, seq, stone, 0, op);
    hear(j)
}

#[test]
fn a_joined_raise_hold_is_served_lapses_and_lets_go_in_both_modes() {
    use crate::item_actions::ItemNote;
    for mode in modes() {
        let mut j = raising_rig(&format!("wv-hold-{mode:?}"), mode, 2, None);
        let stone = raise_stone();
        assert_eq!(raise_heard(&mut j, mode, 1, stone, WorkItemOp::RaiseHold), [refused(ItemNote::SignInToHelp)], "{mode:?}: keyless");
        assert_eq!(holding(&j, 0), 0, "{mode:?}");
        j.hs.server.players[j.i].verified_pubkey = Some([0x5A; 32]);
        assert_eq!(raise_heard(&mut j, mode, 2, STONE, WorkItemOp::RaiseHold), [refused(ItemNote::NotRaising)], "{mode:?}: no Work there");
        assert_eq!(raise_heard(&mut j, mode, 3, stone, WorkItemOp::RaiseHold), [(true, 0)], "{mode:?}: held");
        assert_eq!(holding(&j, 0), 1, "{mode:?}: one hand on the stone");
        assert_eq!(holding(&j, 190), 1, "{mode:?}: inside the lease");
        assert_eq!(holding(&j, 210), 0, "{mode:?}: a silent hold lapses");
        assert_eq!(stage_step(&j), (3, 1, true), "{mode:?}: one of the two hands needed; not raised");
        assert_eq!(raise_heard(&mut j, mode, 4, stone, WorkItemOp::RaiseLetGo), [(true, 0)], "{mode:?}: let go");
        assert_eq!(holding(&j, 0), 0, "{mode:?}: released");
    }
}

/// S9-10a carry-in (Codex S9-9 major 2): the server reads its own body's feet; from beyond 12 blocks a hold is
/// refused `OutOfReach` and takes nothing, in both modes.
#[test]
fn a_joined_hold_from_beyond_twelve_blocks_is_refused_in_both_modes() {
    use crate::item_actions::ItemNote;
    for mode in modes() {
        let mut j = raising_rig(&format!("wv-far-{mode:?}"), mode, 2, Some([0x5A; 32]));
        let s = crate::test_integration::works_raise::RAISE_STONE;
        j.hs.server.players[j.i].player.pos = glam::Vec3::new(s.0 as f32 + 0.5, s.1 as f32 + 0.5, s.2 as f32 + 13.0);
        assert_eq!(raise_heard(&mut j, mode, 1, raise_stone(), WorkItemOp::RaiseHold), [refused(ItemNote::OutOfReach)], "{mode:?}: from afar");
        j.hs.server.players[j.i].player.pos = glam::Vec3::new(s.0 as f32 + 0.5, s.1 as f32, s.2 as f32 + 3.5);
        assert_eq!(holding(&j, 0), 0, "{mode:?}: walked in, nothing was kept");
        assert_eq!(raise_heard(&mut j, mode, 2, raise_stone(), WorkItemOp::RaiseHold), [(true, 0)], "{mode:?}: on site");
        assert_eq!(holding(&j, 0), 1, "{mode:?}");
    }
}

#[test]
fn a_joiner_raises_a_lighthouse_on_a_dedicated_server_by_its_hold() {
    for mode in modes() {
        let mut j = raising_rig(&format!("wv-raise-{mode:?}"), mode, 3, Some([0x5B; 32]));
        assert_eq!(raise_heard(&mut j, mode, 1, raise_stone(), WorkItemOp::RaiseHold), [(true, 0)], "{mode:?}");
        for _ in 0..40 {
            j.hs.tick();
        }
        assert!(!stage_step(&j).2, "{mode:?}: the joiner's hand and three villager hands raise it at a beat");
    }
}

/// S9 merge review (Codex major 1): eight joiners on site take holds through the keyed core the dispatcher calls and
/// then leave by the real release path. Their leases go with them: a ninth joiner on site is accepted, in both modes,
/// with the Raise still waiting (nothing left from the departed counts).
#[test]
fn eight_departed_joiners_leave_no_hold_and_a_ninth_on_site_is_accepted() {
    for mode in modes() {
        let mut j = raising_rig(&format!("wv-departed-{mode:?}"), mode, 0, Some([0x5A; 32]));
        let s = crate::test_integration::works_raise::RAISE_STONE;
        let feet = j.hs.server.players[j.i].player.pos;
        let mut extras = Vec::new();
        for n in 0..crate::works::raise::MAX_HOLDS {
            let mut rc = crate::remote_client::RemoteClient::from_transport(
                Box::new(j.hs.attach_test_remote()),
                crate::remote_client::build_join_request_guest(&format!("Helper{n}"), 0),
                None,
            );
            for _ in 0..20 {
                j.hs.tick();
                rc.poll();
                j.rc.poll();
                if rc.player_index().is_some() {
                    break;
                }
            }
            extras.push((rc.player_index().expect("the helper joined") as usize, rc));
        }
        j.hs.server.tick_counter = crate::test_integration::works_raise::T0 + 301;
        let tick = j.hs.server.tick_counter;
        for (n, (slot, _)) in extras.iter().enumerate() {
            let sp = &mut j.hs.server.players[*slot];
            sp.player.pos = feet;
            let key = [0x60 + n as u8; 32];
            sp.verified_pubkey = Some(key);
            let generation = sp.attach_gen;
            let raw = crate::works::keys::joiner(Some(key));
            assert_eq!(crate::works::raise::hold_joined(&mut j.hs.server.world, *slot, generation, s, feet, raw, tick), Ok(()), "{mode:?}: helper {n} holds");
        }
        assert_eq!(holding(&j, 0), crate::works::raise::MAX_HOLDS as u8, "{mode:?}: eight hands on the stone");
        for (slot, _) in &extras {
            j.hs.release_slot_for_test(*slot);
        }
        drop(extras);
        assert_eq!(holding(&j, 0), 0, "{mode:?}: the departed hold nothing");
        assert_eq!(raise_heard(&mut j, mode, 1, raise_stone(), WorkItemOp::RaiseHold), [(true, 0)], "{mode:?}: the ninth is accepted");
        assert_eq!(holding(&j, 0), 1, "{mode:?}: and counted");
    }
}

/// S9 merge review (Codex major 2): a joiner 11.5 blocks from a raised Lighthouse's stone on the side opposite its
/// plaque (15.5 blocks from the plaque) opens the plaque window and is given a body, in both modes; past the Raise's
/// reach of the stone (plus the server's slack) it is not.
#[test]
fn a_joiner_opposite_the_plaque_within_the_raises_reach_is_given_the_plaque() {
    for mode in modes() {
        let (mut j, plaque) = rig(&format!("wv-opposite-{mode:?}"), mode);
        for z in 24..=48 {
            for x in 36..=46 {
                j.hs.server.world.set_block(x, 79, z, crate::block::STONE);
            }
        }
        let feet = |dz: f32| glam::Vec3::new(STONE[0] as f32 + 0.5, 80.0, STONE[2] as f32 + 0.5 - dz);
        j.hs.server.players[j.i].player.pos = feet(11.5);
        assert!(j.hs.work_body_for(j.i, WorkTarget::Plaque(plaque), 1).is_some(), "{mode:?}: within 12 of the stone");
        j.hs.server.players[j.i].player.pos = feet(14.0);
        assert!(j.hs.work_body_for(j.i, WorkTarget::Plaque(plaque), 1).is_none(), "{mode:?}: beyond the reach of both");
    }
}
