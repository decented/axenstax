//! Tier 3 S12a step J1a — the lines (`World::gates`, `WorldSave` field 68): one working arch without a
//! Station, ordinals across reload, refresh and replacement, the scrubs of every copy another owner can hold,
//! a `--no-lend` host's Gate being off, and the field on the previous and current layouts (D4, D14, D15).

use super::plan_keep_save::{fresh, open_as, reopen, saved, write_saved};
use crate::block;
use crate::gates::{self, Cell, LineRefusal, SavedGates, SavedLine};
use crate::hosted_server::tests::send_signed_join;
use crate::hosted_server::{HostedServer, RemoteTransport};
use crate::plan_keep::KeepRole;
use crate::save::{self, world_dir, WorldMeta, WorldsRootGuard};
use crate::world::World;

const Y: i32 = 70;
/// Persona markers: distinct, so a scan tells them apart.
const ALICE: [u8; 32] = [0xA1; 32];
const BRAN: [u8; 32] = [0xA2; 32];
const CERI: [u8; 32] = [0xA3; 32];
/// A runtime-key marker: what a contact row would hold for ALICE. It must never be stored with a line.
const ALICE_RUNTIME: [u8; 32] = [0xB7; 32];

fn holds(bytes: &[u8], marker: &[u8; 32]) -> bool {
    bytes.windows(32).any(|w| w == marker)
}

/// A Gate Arch at `cell`, standing on a Track (the layout stand-in some tests use, below).
fn arch(w: &mut World, cell: Cell) {
    w.set_block(cell.0, cell.1 - 1, cell.2, crate::rail::TRACK);
    w.set_block(cell.0, cell.1, cell.2, block::GATE_ARCH);
}

/// A stand-in for D11's layout (J3a's): a Track under the arch. Only to show the working arch skips an
/// arch whose layout is not valid, and keeps its ordinal while it is not.
fn on_track(w: &World, (x, y, z): Cell) -> bool {
    w.get_block(x, y - 1, z) == crate::rail::TRACK
}

fn working(w: &World) -> Option<Cell> {
    gates::working_arch(w).map(|(c, _)| c)
}

fn line(w: &World, cell: Cell) -> Option<([u8; 32], u64)> {
    w.gates.line_at(cell).map(|l| (l.destination, l.ordinal))
}

// ── One working arch ────────────────────────────────────────────────

/// D4 (B §5.1, call 6) — a world holds one working arch on its own footing: of three arches given a line,
/// the earliest set works, whatever their cells' order; the others are dark. An arch with no line never
/// works. An arch whose layout is not valid is passed over for the next.
#[test]
fn a_world_holds_one_working_arch_without_a_station() {
    let mut w = World::new();
    let (a, b, c, bare) = ((40, Y, 0), (10, Y, 0), (-20, Y, 5), (0, Y, 30));
    for cell in [a, b, c, bare] {
        arch(&mut w, cell);
    }
    assert_eq!(gates::working_arch(&w), None, "no line, no working arch");
    assert_eq!(gates::set_line(&mut w, a, ALICE), Ok(0));
    assert_eq!(gates::set_line(&mut w, b, BRAN), Ok(1));
    assert_eq!(gates::set_line(&mut w, c, CERI), Ok(2));
    let (cell, l) = gates::working_arch(&w).expect("one arch works");
    assert_eq!((cell, l.destination, l.ordinal), (a, ALICE, 0), "the first set, not the lowest cell");
    assert_eq!(w.gates.lines().count(), 3, "the others keep their lines, dark");
    assert_eq!(line(&w, bare), None);
    // A Gate Arch is the only block a line goes on.
    assert_eq!(gates::set_line(&mut w, (5, Y, 5), ALICE), Err(LineRefusal::NotAnArch));
    // An arch whose layout is not valid is passed over: the next by ordinal works.
    w.set_block(a.0, a.1 - 1, a.2, block::AIR);
    assert_eq!(gates::working_arch_by(&w, on_track).map(|(c, _)| c), Some(b), "A's track is gone: B works");
    assert_eq!(line(&w, a), Some((ALICE, 0)), "A keeps its line and its ordinal");
}

/// D4 — when the working arch breaks, its line goes with the block and the next earliest takes over; an
/// arch put back in the same cell has no line, so the old one never comes back.
#[test]
fn the_working_arch_passes_to_the_next_when_it_breaks() {
    let mut w = World::new();
    let (a, b, c) = ((0, Y, 0), (8, Y, 0), (16, Y, 0));
    for cell in [a, b, c] {
        arch(&mut w, cell);
    }
    gates::set_line(&mut w, a, ALICE).unwrap();
    gates::set_line(&mut w, b, BRAN).unwrap();
    gates::set_line(&mut w, c, CERI).unwrap();
    assert_eq!(working(&w), Some(a));
    // Broken (to air): B works.
    w.set_block(a.0, a.1, a.2, block::AIR);
    assert_eq!(line(&w, a), None, "the line went with its arch");
    assert_eq!(working(&w), Some(b));
    // An arch put back in A's cell starts with none: B still works.
    w.set_block(a.0, a.1, a.2, block::GATE_ARCH);
    assert_eq!(line(&w, a), None, "a replaced arch does not bring the old line back");
    assert_eq!(working(&w), Some(b));
    // Written over by another block (a replacement, a `/we set`): C works.
    w.set_block(b.0, b.1, b.2, block::COBBLESTONE);
    assert_eq!(line(&w, b), None);
    assert_eq!(working(&w), Some(c));
    // The last one goes: no working arch.
    w.set_block(c.0, c.1, c.2, block::AIR);
    assert_eq!(working(&w), None);
    assert!(w.gates.is_empty());
}

/// D4 [R1-10] — ordinals: tied ordinals in a hand-made field, inserted either way round, resolve by
/// (ordinal, y, z, x); a reload keeps every ordinal and the next one, so a set after it is later than all;
/// setting the same persona again keeps the ordinal, a different persona takes a new one; clear then set
/// takes a new one; a same-cell replacement takes the line away; a track lost and put back leaves the
/// ordinal as it was.
#[test]
fn ordinals_survive_reload_refresh_and_replacement() {
    let _g = WorldsRootGuard::new("gates-ordinals");
    let (low, high, third) = ((30, Y, 0), (2, Y + 3, 0), (60, Y, 0));
    // Reversed insertion and a tie: both orders give the same working arch.
    for reversed in [false, true] {
        let mut h = fresh("w");
        for cell in [low, high, third] {
            arch(&mut h.server.world, cell);
        }
        h.server.try_save().unwrap();
        let mut rows = vec![
            SavedLine { x: low.0, y: low.1, z: low.2, destination: ALICE, ordinal: 5 },
            SavedLine { x: high.0, y: high.1, z: high.2, destination: BRAN, ordinal: 5 },
        ];
        if reversed {
            rows.reverse();
        }
        let mut s = saved("w");
        s.gates = Some(SavedGates { lines: rows, next_ordinal: 2 });
        write_saved("w", &s);
        let back = reopen("w");
        assert_eq!(working(&back.server.world), Some(low), "a tie goes to the lower y (reversed {reversed})");
        assert_eq!(back.server.world.gates.next_ordinal(), 6, "the next ordinal is lifted above every kept one");
    }
    // Reload, then set: later than everything kept.
    let mut back = reopen("w");
    let w = &mut back.server.world;
    assert_eq!(gates::set_line(w, third, CERI), Ok(6));
    // Refresh: the same persona keeps its ordinal; a different persona takes a fresh one (and loses its turn).
    assert_eq!(gates::set_line(w, low, ALICE), Ok(5), "the same persona again keeps the ordinal");
    assert_eq!(gates::set_line(w, low, CERI), Ok(7), "another persona is a new line");
    assert_eq!(working(w), Some(high), "the changed line went to the back");
    // Clear, then set again: a new ordinal.
    assert_eq!(gates::clear_line(w, high), Ok(true));
    assert_eq!(gates::clear_line(w, high), Ok(false));
    assert_eq!(line(w, high), None);
    assert_eq!(gates::set_line(w, high, BRAN), Ok(8));
    assert_eq!(working(w), Some(third));
    // Saved and opened again: every ordinal and the next one as they were.
    back.server.try_save().unwrap();
    let mut again = reopen("w");
    let w = &mut again.server.world;
    assert_eq!(line(w, third), Some((CERI, 6)));
    assert_eq!(line(w, low), Some((CERI, 7)));
    assert_eq!(line(w, high), Some((BRAN, 8)));
    assert_eq!(w.gates.next_ordinal(), 9);
    // Same-cell replacement: the line goes; a set on the new arch is a new line.
    w.set_block(third.0, third.1, third.2, block::STONE);
    w.set_block(third.0, third.1, third.2, block::GATE_ARCH);
    assert_eq!(line(w, third), None);
    assert_eq!(working(w), Some(low));
    assert_eq!(gates::set_line(w, third, CERI), Ok(9));
    // Track lost and put back: the arch is passed over meanwhile, and its ordinal stays.
    w.set_block(low.0, low.1 - 1, low.2, block::AIR);
    assert_eq!(gates::working_arch_by(w, on_track).map(|(c, _)| c), Some(high));
    w.set_block(low.0, low.1 - 1, low.2, crate::rail::TRACK);
    assert_eq!(gates::working_arch_by(w, on_track).map(|(c, _)| c), Some(low), "back on its old turn");
    assert_eq!(line(w, low), Some((CERI, 7)));
    // A load drops a line whose arch has gone (a hand-made field naming a plain cell).
    again.server.try_save().unwrap();
    let mut s = saved("w");
    s.gates.as_mut().unwrap().lines.push(SavedLine { x: 99, y: Y, z: 99, destination: ALICE, ordinal: 1 });
    write_saved("w", &s);
    let last = reopen("w");
    assert_eq!(line(&last.server.world, (99, Y, 99)), None, "no arch, no line");
    assert_eq!(last.server.world.gates.lines().count(), 3);
}

// ── Copies another owner can hold (D14) ─────────────────────────────

fn world_dat(name: &str) -> Vec<u8> {
    std::fs::read(world_dir(name).join("world.dat")).unwrap()
}

/// A world on disk, `name`, with ALICE's line on an arch, saved by its owner.
fn owned_world_with_a_line(name: &str) -> crate::save::WorldSave {
    let mut h = fresh(name);
    arch(&mut h.server.world, (4, Y, 4));
    gates::set_line(&mut h.server.world, (4, Y, 4), ALICE).unwrap();
    h.server.try_save().unwrap();
    saved(name)
}

fn gunzip(bytes: &[u8]) -> Vec<u8> {
    use std::io::Read as _;
    let mut out = Vec::new();
    flate2::read::GzDecoder::new(bytes).read_to_end(&mut out).expect("an archive gunzips");
    out
}

/// D14 [R1-13, R2-13] — the lines name a person: the owner's own save and autosave keep the persona; an
/// export, an import from outside, a fork and its recoverable autosave, a handover's transfer copy and the
/// checkpoint member carry none, the checkpoint refuses a copy that still does, and a joiner's sidecar never
/// carries one. No save anywhere holds a runtime key.
#[test]
fn lines_are_scrubbed_from_every_copy_another_owner_can_hold() {
    let _g = WorldsRootGuard::new("gates-scrubs");
    let save = owned_world_with_a_line("w");
    let own = world_dat("w");
    assert!(holds(&own, &ALICE), "the owner's own save keeps the persona (positive control)");
    assert!(!holds(&own, &ALICE_RUNTIME), "and no runtime key");
    let meta = WorldMeta::new("w");

    // The owner's own archive (the web store, the Stash blob) keeps it too.
    let kept = crate::world_archive::pack_world(&meta, &save, &World::new(), &[]).unwrap();
    assert!(holds(&gunzip(&kept), &ALICE), "the owner's own archive keeps the line");

    // An export.
    let shared = crate::world_archive::pack_world_for_export(&meta, saved("w"), &World::new(), &[]).unwrap();
    assert!(!holds(&gunzip(&shared), &ALICE), "no persona in an exported archive");
    let (_, exported, _) = crate::world_archive::unpack_world(&shared, &mut World::new()).unwrap();
    assert_eq!(exported.gates, None);
    // A raw re-export of an archive the world was never opened for.
    let re = crate::world_archive::strip_secret_from_archive(&kept).unwrap();
    assert!(!holds(&gunzip(&re), &ALICE), "nor in a raw re-export");

    // An import from outside, of a hand-made archive that carries a line.
    let (_, incoming, _) = crate::world_archive::unpack_world_for_import(&kept, &mut World::new()).unwrap();
    assert_eq!(incoming.gates, None, "an import brings no line");

    // A fork and its recoverable autosave.
    let autosave = world_dir("w").join("autosave");
    std::fs::create_dir_all(&autosave).unwrap();
    std::fs::write(autosave.join("world.dat"), &own).unwrap();
    save::save_world_meta("w", &meta).unwrap();
    let fork = save::fork_world("w", "W").expect("the world forks");
    let forked = world_dat(&fork);
    let forked_auto = std::fs::read(world_dir(&fork).join("autosave").join("world.dat")).unwrap();
    assert!(!holds(&forked, &ALICE) && !holds(&forked_auto, &ALICE), "the fork and its autosave carry no line");
    assert_eq!(save::read_world_save(&forked).unwrap().gates, None);
    assert_eq!(save::read_world_save(&forked_auto).unwrap().gates, None, "the recoverable autosave reads, without it");
    assert_eq!(world_dat("w"), own, "the source is untouched");

    // A handover's transfer copy, and the checkpoint boundary.
    let mut copy = saved("w");
    crate::handover::live::eligibility::neutralise(&mut copy, "npub1source").expect("the copy is made");
    assert_eq!(copy.gates, None, "the transfer copy is cleared");
    let check = |gates: Option<SavedGates>| {
        let mut neutral = crate::save::minimal_world_save_for_tests(1);
        neutral.player_y = 0.0;
        neutral.gates = gates;
        crate::handover::checkpoint::validate_neutral_for_tests(&neutral)
    };
    assert_eq!(check(None), Ok(()));
    assert_eq!(check(save.gates.clone()), Err("Invalid(\"a line names a person\")".to_string()), "a populated field is refused");
    crate::handover::checkpoint::tests::a_checkpoint_member_carries_no_line(save.gates.clone().unwrap(), ALICE);

    // A joiner's sidecar, on a server whose world holds the line.
    let mut hs = HostedServer::start(0, "sidecar".into(), 42, 0, RemoteTransport::WebSocket { port: 0 }).unwrap();
    arch(&mut hs.server.world, (4, Y, 4));
    gates::set_line(&mut hs.server.world, (4, Y, 4), ALICE).unwrap();
    let client = hs.attach_test_remote_with_binding(Some([31; 32]));
    send_signed_join(&client, [66; 32], Some([31; 32]));
    hs.tick();
    let i = hs.server.players.len() - 1;
    let pk = hs.server.players[i].verified_pubkey.expect("the join was accepted");
    hs.server.save_joiner(i).unwrap();
    let sidecar = std::fs::read(hs.server.joiner_path(pk)).expect("the sidecar is written");
    assert!(!holds(&sidecar, &ALICE), "a sidecar never carries a line");
    hs.server.try_save().unwrap();
    assert!(holds(&world_dat("sidecar"), &ALICE), "while the server's own save does");
    drop(client);
    for name in ["w", fork.as_str(), "sidecar"] {
        for rel in ["world.dat", "autosave/world.dat"] {
            if let Ok(bytes) = std::fs::read(world_dir(name).join(rel)) {
                assert!(!holds(&bytes, &ALICE_RUNTIME), "no runtime key in {name}/{rel}");
            }
        }
    }
}

// ── A `--no-lend` host ──────────────────────────────────────────────

/// D13 [R2-N1, R2-14] — a two-world `--no-lend` host (a BRIDGE) has no Gate: its worlds sleep, so no line is
/// honoured (no working arch: the lamp is dark), none can be set or cleared, a break retires nothing, and
/// the field is saved back exactly as it was loaded. The same world opened awake has its working arch.
#[test]
fn a_no_lend_host_has_no_gate() {
    let _g = WorldsRootGuard::new("gates-no-lend");
    owned_world_with_a_line("w");
    let field = saved("w").gates;
    assert!(field.is_some());
    assert_eq!(working(&reopen("w").server.world), Some((4, Y, 4)), "awake, the line works");
    // A world loaded awake whose role then becomes asleep (a hosted `--no-lend` server attached after the
    // load, `GameState::fix_keep_role`): its lines are in memory, and none is honoured or set.
    let mut flipped = reopen("w");
    flipped.server.world.plan_keep.set_role(KeepRole::Asleep);
    assert_eq!(gates::working_arch(&flipped.server.world), None, "a world gone to sleep honours no line");
    arch(&mut flipped.server.world, (12, Y, 4));
    assert_eq!(gates::set_line(&mut flipped.server.world, (12, Y, 4), BRAN), Err(LineRefusal::NoGateHere));
    drop(flipped);

    // The real `--no-lend` host: an owning server with a local seat sleeps.
    let hs = HostedServer::start(1, "w".into(), 42, 0, RemoteTransport::WebSocket { port: 0 }).unwrap();
    assert_eq!(hs.server.world.plan_keep.role(), KeepRole::Asleep);
    assert_eq!(gates::working_arch(&hs.server.world), None, "no line honoured on the server's copy");
    assert!(hs.server.world.gates.is_empty(), "and none held to honour");
    hs.server.try_save().unwrap();
    assert_eq!(saved("w").gates, field, "saved back as it was");
    drop(hs);

    // A sleeping world: nothing set, cleared or retired, nothing honoured.
    let mut asleep = open_as("w", KeepRole::Asleep);
    let w = &mut asleep.server.world;
    assert_eq!(gates::working_arch(w), None);
    arch(w, (12, Y, 4));
    assert_eq!(gates::set_line(w, (12, Y, 4), BRAN), Err(LineRefusal::NoGateHere));
    assert_eq!(gates::clear_line(w, (4, Y, 4)), Err(LineRefusal::NoGateHere));
    w.set_block(4, Y, 4, block::AIR);
    asleep.server.try_save().unwrap();
    assert_eq!(saved("w").gates, field, "the carried field, byte for byte");
    // A joined client's world holds none, and writes none.
    let joined = open_as("w", KeepRole::Off);
    assert!(joined.server.world.gates.is_empty());
    assert_eq!(gates::capture(&joined.server.world), None);
}

// ── The field on both layouts (D15) ─────────────────────────────────

/// D15 [R1-12] — the field reads on the previous layout (footer 81, 67 fields: no line) and the current
/// one (populated), a truncated field is refused, and the save, folder and autosave writers and openers
/// all carry it. A world that never had a line writes `None`.
#[test]
fn the_gates_field_reads_on_both_layouts() {
    let _g = WorldsRootGuard::new("gates-layouts");
    let mut blank = fresh("blank");
    blank.server.try_save().unwrap();
    assert_eq!(saved("blank").gates, None, "no line ever: None");
    assert_eq!(*world_dat("blank").split_last_chunk::<12>().unwrap().0.last().unwrap(), 0, "one None byte");

    let save = owned_world_with_a_line("w");
    let want = save.gates.clone().expect("populated");
    assert_eq!(want, SavedGates { lines: vec![SavedLine { x: 4, y: Y, z: 4, destination: ALICE, ordinal: 0 }], next_ordinal: 1 });
    assert_eq!(line(&reopen("w").server.world, (4, Y, 4)), Some((ALICE, 0)), "the current layout");

    // The previous layout: footer 81, the first 67 fields.
    let bytes = world_dat("w");
    let (body, version) = crate::save_format::split_save_footer(&bytes);
    assert_eq!(version, Some(83));
    let mut old = save::body_before_gates(body);
    old.extend_from_slice(&crate::save_format::footer_bytes(81));
    let (back, damaged) = save::read_world_save_reporting(&old).expect("a footer-81 save loads");
    assert!(!damaged);
    assert_eq!(back.gates, None, "the absent field reads as no line");

    // A truncated field: the body cut inside the field, under this build's footer.
    let mut cut = body[..body.len() - 3].to_vec();
    cut.extend_from_slice(&crate::save_format::footer_bytes(83));
    assert!(save::read_world_save(&cut).is_err(), "a truncated field is refused");

    // The folder writer and the autosave, and their openers.
    let h = reopen("w");
    let slot = crate::player_slot::PlayerSlot::new(0, glam::Vec3::new(0.0, 80.0, 0.0), 1.0);
    save::save_world("folder", &h.server.world, std::slice::from_ref(&slot), 42, &[], &[], None, None).unwrap();
    assert_eq!(saved("folder").gates.as_ref(), Some(&want), "the folder writer");
    let mut w = World::new();
    save::load_world("folder", &mut w).unwrap();
    assert_eq!(line(&w, (4, Y, 4)), Some((ALICE, 0)), "the folder opener");
    save::autosave_world("auto", &h.server.world, std::slice::from_ref(&slot), 42, &[], &[], None, None).unwrap();
    let mut w = World::new();
    let (auto, _) = save::load_autosave("auto", &mut w).unwrap();
    assert_eq!(auto.gates.as_ref(), Some(&want), "the autosave writer");
    assert_eq!(line(&w, (4, Y, 4)), Some((ALICE, 0)), "the autosave opener");
    assert_eq!(w.gates.next_ordinal(), 1);
}

/// D4 — the live digest covers the lines: it changes when only a line's destination or the next ordinal
/// changes.
#[test]
fn the_live_digest_covers_the_lines() {
    let _g = WorldsRootGuard::new("gates-digest");
    let mut s = crate::server::GameServer::new(0, "digest".into(), 42);
    arch(&mut s.world, (4, Y, 4));
    let with_arch = s.sim_digest();
    assert_eq!(with_arch, s.sim_digest());
    gates::set_line(&mut s.world, (4, Y, 4), ALICE).unwrap();
    let with_line = s.sim_digest();
    assert_ne!(with_arch, with_line, "a line is state");
    gates::set_line(&mut s.world, (4, Y, 4), BRAN).unwrap();
    assert_ne!(with_line, s.sim_digest(), "and so is whom it names");
}
