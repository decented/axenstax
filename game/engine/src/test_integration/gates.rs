//! Tier 3 S12a step J1a — the lines (`World::gates`, `WorldSave` field 68): one working arch without a
//! Station, ordinals across reload, refresh and replacement, the scrubs of every copy another owner can hold,
//! a `--no-lend` host's Gate being off, and the field on the previous and current layouts (D4, D14, D15).
//! Step J1b — who may set a line and to whom (D13), what each viewer is told of a line (D5, packet 83), and
//! that a piston never moves an arch (R-J1a-2).

use super::plan_keep_save::{fresh, open_as, reopen, saved, write_saved};
use crate::block;
use crate::gates::{self, Cell, LineRefusal, SavedGates, SavedLine};
use crate::hosted_server::tests::send_signed_join;
use crate::hosted_server::{HostedServer, RemoteTransport};
use crate::plan_keep::KeepRole;
use crate::save::{self, world_dir, WorldMeta, WorldsRootGuard};
use crate::sim_lend::OwnedSimParts;
use crate::world::World;

const Y: i32 = 70;
/// Persona markers: distinct, so a scan tells them apart.
const ALICE: [u8; 32] = [0xA1; 32];
const BRAN: [u8; 32] = [0xA2; 32];
const CERI: [u8; 32] = [0xA3; 32];
/// A runtime-key marker: what a contact row would hold for ALICE. It must never be stored with a line.
const ALICE_RUNTIME: [u8; 32] = [0xB7; 32];
/// A pet-name marker: what the host's book calls ALICE. It never leaves the host's machine.
const ALICE_PET: &str = "Quillon-the-pet-name-marker";

fn holds(bytes: &[u8], marker: &[u8; 32]) -> bool {
    holds_bytes(bytes, marker)
}

fn holds_bytes(bytes: &[u8], needle: &[u8]) -> bool {
    bytes.windows(needle.len()).any(|w| w == needle)
}

/// A row of the host's book.
fn row(pubkey: [u8; 32], tier: crate::comms::Tier, runtime: Option<[u8; 32]>, pet: Option<&str>) -> crate::contacts::Contact {
    crate::contacts::Contact {
        pubkey,
        display_name: pet.map(str::to_string),
        tier,
        scope: crate::contacts::Scope::Own,
        runtime_pubkey: runtime,
        added_via: crate::contacts::AddedVia::Paste,
        added_at: 1_700_000_000,
        last_joined: None,
    }
}

/// The host's book with ALICE as Kin, holding her runtime-key and pet-name markers (R-J1a-4).
fn book_with_markers() -> Vec<crate::contacts::Contact> {
    vec![row(ALICE, crate::comms::Tier::Kin, Some(ALICE_RUNTIME), Some(ALICE_PET))]
}

/// The host's own seat on a plain local world (one screen seat).
const HOST_SEAT: gates::Seat = gates::Seat { slot: 0, local_seats: 1 };

/// Set the line at `cell` to ALICE as the host's seat does, through the one setter, from the book that holds
/// her runtime key and pet name.
fn set_alice(w: &mut World, cell: Cell) -> u64 {
    crate::gates_host::set_line_from_book(w, HOST_SEAT, cell, &ALICE, &book_with_markers(), &[], &NOT_NEEDED)
        .expect("the host sets a line to a Kin contact")
}

const NOT_NEEDED: crate::online_admission::Approvals = crate::online_admission::Approvals::NotNeeded;

/// A whole arch whose keystone (the Gate Arch) is at `cell`, laid out as D11 and R-J1a-1 have it (J2's rig:
/// posts, two clear cells, the buffer of track, a 16-cell run-up along -z and its lamp), so its line can work.
fn arch(w: &mut World, cell: Cell) {
    let keystone = super::gate_join::build_arch(w, gates::buffer_of(cell));
    assert_eq!(keystone, cell);
}

/// The buffer cell of track under the arch at `keystone`: take it away and the layout is not valid.
fn buffer(keystone: Cell) -> (i32, i32, i32) {
    gates::buffer_of(keystone)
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
    let (bx, by, bz) = buffer(a);
    w.set_block(bx, by, bz, block::AIR);
    assert_eq!(working(&w), Some(b), "A's track is gone: B works");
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
    let (bx, by, bz) = buffer(low);
    w.set_block(bx, by, bz, block::AIR);
    assert_eq!(working(w), Some(high));
    w.set_block(bx, by, bz, crate::rail::TRACK);
    assert_eq!(working(w), Some(low), "back on its old turn");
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
    set_alice(&mut h.server.world, (4, Y, 4));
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
    assert!(!holds(&own, &ALICE_RUNTIME), "and no runtime key, though the row the line was set from holds one");
    assert!(!holds_bytes(&own, ALICE_PET.as_bytes()), "and no pet name");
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
    set_alice(&mut hs.server.world, (4, Y, 4));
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
                assert!(!holds_bytes(&bytes, ALICE_PET.as_bytes()), "no pet name in {name}/{rel}");
            }
        }
    }
}

/// Every file under `dir`, at any depth, with its bytes.
fn every_file(dir: &std::path::Path) -> Vec<(std::path::PathBuf, Vec<u8>)> {
    let mut out = Vec::new();
    for entry in std::fs::read_dir(dir).unwrap().flatten() {
        let path = entry.path();
        if path.is_dir() {
            out.extend(every_file(&path));
        } else {
            out.push((path.clone(), std::fs::read(&path).unwrap()));
        }
    }
    out
}

/// D14 (m6, fail closed) — a fork never copies a save file it cannot decode and scrub: a world whose
/// recoverable autosave does not decode (its bytes still holding ALICE's persona), with quarantined copies of
/// its save (`world.dat.corrupt-*`, one in the autosave too) and a stray `world.dat.tmp`, all holding the
/// line, forks with no file anywhere in the fork holding the persona. The undecodable autosave and every
/// other copy are left out; the fork's own `world.dat` is there, scrubbed (the positive control: the copy
/// still happened).
#[test]
fn a_fork_leaves_out_a_save_file_it_cannot_decode() {
    let _g = WorldsRootGuard::new("gates-fork-fail-closed");
    owned_world_with_a_line("w");
    let own = world_dat("w");
    assert!(holds(&own, &ALICE));
    let dir = world_dir("w");
    let mut broken = vec![0xFF_u8; 64];
    broken.extend_from_slice(&ALICE);
    broken.extend_from_slice(&[0xFF; 64]);
    assert!(save::read_world_save(&broken).is_err(), "the planted autosave does not decode");
    std::fs::create_dir_all(dir.join("autosave")).unwrap();
    std::fs::write(dir.join("autosave").join("world.dat"), &broken).unwrap();
    std::fs::write(dir.join("autosave").join("world.dat.corrupt-1700000000"), &own).unwrap();
    std::fs::write(dir.join("world.dat.corrupt-1700000000"), &own).unwrap();
    std::fs::write(dir.join("world.dat.tmp"), &own).unwrap();
    // m6 — a quarantine copy of any other file is left out too (here one holding the persona).
    std::fs::create_dir_all(dir.join("sidecars")).unwrap();
    std::fs::write(dir.join("sidecars").join("player.dat.corrupt-1700000000"), &own).unwrap();
    save::save_world_meta("w", &WorldMeta::new("w")).unwrap();

    let fork = save::fork_world("w", "W").expect("the world forks");
    let files = every_file(&world_dir(&fork));
    assert!(files.iter().any(|(p, _)| p.ends_with("world_meta.json")), "the fork was made: {files:?}");
    for (path, bytes) in &files {
        assert!(!holds(bytes, &ALICE), "no persona in the fork's {}", path.display());
    }
    assert_eq!(save::read_world_save(&world_dat(&fork)).unwrap().gates, None, "the fork's own save, scrubbed");
    assert!(!world_dir(&fork).join("autosave").join("world.dat").exists(), "the undecodable autosave is left out");
    assert!(
        files.iter().all(|(p, _)| !p.to_string_lossy().contains(".corrupt-")),
        "no quarantine copy is forked: {files:?}"
    );
    assert_eq!(std::fs::read(dir.join("autosave").join("world.dat")).unwrap(), broken, "the source is untouched");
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
    assert_eq!(version, Some(92), "the current footer (the Libraries' shelves took 91 with field 71, the Aqueduct took 90 with 70 fields, block state and Tier 3 books took 89 with field 70, 88 being the block-state lane's alone; S8b took 87 over S9-2's 86 with no field; S9-2 took 86 over S8a's 84, which took 84 over S12a's 83 with no field)");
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

// ── Who sets a line (D13, step J1b) ─────────────────────────────────

/// D13 [R1-4, R1-14] — only the host's own seat (local seat 0 of the machine that owns the world) sets or
/// clears a line, and only to one of its current Kin/Kith contacts (the book's rule: household approval
/// counts, a block beats the book). A second screen seat, a lending host's joiner, a dedicated server's
/// first joiner (slot 0 there) and its operator are refused; so is a hear-only Ken row, a stranger's visit
/// row, a blocked Kin and anyone not in the book. A joined client's world and a `--no-lend` host's have no
/// Gate. The line takes the row's persona key alone: its runtime key and pet name are in no saved byte.
#[test]
fn only_the_host_seat_sets_a_line_and_only_to_a_kin_or_kith_contact() {
    use crate::comms::Tier;
    use crate::gates::Seat;
    use crate::online_admission::Approvals;
    const DAI: [u8; 32] = [0xA4; 32];
    const EVE: [u8; 32] = [0xA5; 32];
    const FAY: [u8; 32] = [0xA6; 32];
    const GWEN: [u8; 32] = [0xA8; 32];
    let book = vec![
        row(ALICE, Tier::Kin, Some(ALICE_RUNTIME), Some(ALICE_PET)),
        row(BRAN, Tier::Kith, None, Some("Bran")),
        row(DAI, Tier::Ken, None, None),
        row(EVE, Tier::Kin, None, None),
        row(FAY, Tier::Stranger, None, None),
    ];
    let blocked = [EVE];
    let set = |w: &mut World, seat: Seat, cell: Cell, who: &[u8; 32], approvals: &Approvals| {
        crate::gates_host::set_line_from_book(w, seat, cell, who, &book, &blocked, approvals)
    };
    let mut w = World::new();
    let (cell, other) = ((0, Y, 0), (8, Y, 0));
    arch(&mut w, cell);
    arch(&mut w, other);

    let not_the_host = [
        Seat { slot: 1, local_seats: 2 },
        Seat { slot: 1, local_seats: 1 },
        Seat { slot: 0, local_seats: 0 },
        Seat { slot: 3, local_seats: 0 },
    ];
    for seat in not_the_host {
        assert_eq!(set(&mut w, seat, cell, &ALICE, &NOT_NEEDED), Err(LineRefusal::NotTheHost), "{seat:?}");
    }
    assert!(w.gates.is_empty(), "no refusal leaves a line");
    assert_eq!(set(&mut w, HOST_SEAT, cell, &ALICE, &NOT_NEEDED), Ok(0), "the host's seat, to a Kin contact");
    assert_eq!(
        set(&mut w, Seat { slot: 0, local_seats: 2 }, other, &BRAN, &NOT_NEEDED),
        Ok(1),
        "seat 0 with a second screen seat beside it, to a Kith contact"
    );
    for who in [DAI, EVE, FAY, GWEN] {
        assert_eq!(set(&mut w, HOST_SEAT, cell, &who, &NOT_NEEDED), Err(LineRefusal::NotAContact), "{:02x}", who[0]);
    }
    assert_eq!(w.gates.line_at(cell).map(|l| (l.destination, l.ordinal)), Some((ALICE, 0)), "a refused set changes nothing");
    let unapproved = Approvals::Needed { switch_on: true, approved: Vec::new() };
    assert_eq!(set(&mut w, HOST_SEAT, other, &ALICE, &unapproved), Err(LineRefusal::NotAContact), "not yet approved");
    let approved = Approvals::Needed { switch_on: true, approved: vec![ALICE] };
    assert_eq!(set(&mut w, HOST_SEAT, other, &ALICE, &approved), Ok(2), "approved by an admin");
    for seat in not_the_host {
        assert_eq!(gates::clear_line_as(&mut w, seat, cell), Err(LineRefusal::NotTheHost), "{seat:?}");
    }
    assert_eq!(gates::clear_line_as(&mut w, HOST_SEAT, cell), Ok(true), "the host's seat clears");
    let field = bincode::serialize(&gates::capture(&w)).unwrap();
    assert!(holds(&field, &ALICE), "the line names the persona");
    assert!(!holds(&field, &ALICE_RUNTIME), "and not the row's runtime key");
    assert!(!holds_bytes(&field, ALICE_PET.as_bytes()), "nor its pet name");

    for role in [KeepRole::Off, KeepRole::Asleep] {
        let mut v = World::new();
        arch(&mut v, cell);
        v.plan_keep.set_role(role);
        assert_eq!(set(&mut v, HOST_SEAT, cell, &ALICE, &NOT_NEEDED), Err(LineRefusal::NoGateHere), "{role:?}");
        assert_eq!(gates::clear_line_as(&mut v, HOST_SEAT, cell), Err(LineRefusal::NoGateHere), "{role:?}");
    }

    // A real dedicated server: its first joiner sits at slot 0 of a server with no local seat, so the seat
    // the server gives it is not the host's.
    let _g = WorldsRootGuard::new("gates-setter");
    let mut hs = HostedServer::start(0, "setter".into(), 42, 0, RemoteTransport::WebSocket { port: 0 }).unwrap();
    let client = hs.attach_test_remote_with_binding(Some([31; 32]));
    send_signed_join(&client, [66; 32], Some([31; 32]));
    hs.tick();
    assert!(hs.server.players[0].verified_pubkey.is_some(), "the first joiner holds slot 0");
    arch(&mut hs.server.world, cell);
    let seat = hs.line_seat(0);
    assert_eq!(set(&mut hs.server.world, seat, cell, &ALICE, &NOT_NEEDED), Err(LineRefusal::NotTheHost));
    assert!(hs.server.world.gates.is_empty());
}

// ── What a viewer is told (D5, step J1b) ────────────────────────────

/// A joiner over a bare channel, and every packet it has been sent since its join.
struct Viewer {
    client: crate::transport::ChannelClientTransport,
    slot: usize,
    persona: [u8; 32],
    log: Vec<Vec<u8>>,
}

fn persona_of(secret: [u8; 32]) -> [u8; 32] {
    nostr::Keys::new(nostr::SecretKey::from_slice(&secret).unwrap()).public_key().to_bytes()
}

fn viewer(hs: &mut HostedServer, host: &mut OwnedSimParts, secret: [u8; 32]) -> Viewer {
    let client = hs.attach_test_remote_with_binding(Some([31; 32]));
    send_signed_join(&client, secret, Some([31; 32]));
    let persona = persona_of(secret);
    let mut v = Viewer { client, slot: usize::MAX, persona, log: Vec::new() };
    pump(hs, host, &mut [&mut v], 1);
    v.slot = hs.server.players.iter().position(|p| p.verified_pubkey == Some(persona)).expect("joined, verified");
    v
}

/// `ticks` lent ticks of the lending host (its world lent to its server), every viewer's packets logged.
fn pump(hs: &mut HostedServer, host: &mut OwnedSimParts, viewers: &mut [&mut Viewer], ticks: u32) {
    use crate::transport::ClientTransport as _;
    for _ in 0..ticks {
        host.lend_tick(hs);
        for v in viewers.iter_mut() {
            while let Some(pkt) = v.client.try_recv_from_server() {
                v.log.push(pkt);
            }
        }
    }
}

/// The viewer's GateState packets, each with its raw bytes.
fn gate_packets(v: &Viewer) -> Vec<(crate::gates_wire::GateStatePacket, &[u8])> {
    v.log
        .iter()
        .filter_map(|pkt| match crate::protocol::deserialize_header(pkt) {
            Some((crate::protocol::PacketType::GateState, payload)) => {
                Some((crate::protocol::safe_deserialize(payload).expect("a GateState decodes"), pkt.as_slice()))
            }
            _ => None,
        })
        .collect()
}

/// What the viewer was told of the arch at `cell`, by the client's own map rule.
fn told(v: &Viewer, cell: Cell) -> (gates::Lamp, bool) {
    let mut m = crate::gates_wire::RemoteGates::default();
    for (p, _) in gate_packets(v) {
        m.receive(p);
    }
    m.at(cell)
}

/// D5 [R1-4, R2-m2] — what two viewers and a reused slot are told of the lines, in the first full snapshot
/// and in the changed-only packets after it: a lamp and a `has_line` bit per arch, never a persona, a
/// runtime key or a pet name. Each book row holds its own runtime-key and pet-name markers (R-J1a-4), and the
/// host's list arrives through the real book push (`push_book_to_hosted_world_with`; the household is given,
/// not read, so no other test's files can change it). `LitForYou` goes only to the viewer the working arch names while it is
/// a current contact: demoted, it sees `Lit`; a new persona in its slot starts from a full snapshot of its
/// own (`Lit`).
#[test]
fn no_viewer_receives_a_persona_key_or_pet_name() {
    use crate::comms::Tier;
    use crate::gates::Lamp;
    let _g = WorldsRootGuard::new("gates-viewers");
    // A lending home host: the only kind that honours a line (R-F1-2; the others tell every lamp dark).
    let (mut hs, mut host) = super::gate_join::start_lent("viewers");
    let (s1, s2, s3) = ([66; 32], [67; 32], [68; 32]);
    let (p1, p2, p3) = (persona_of(s1), persona_of(s2), persona_of(s3));
    let runtime = |n: u8| [0xC0 | n; 32];
    let pet = |n: u8| format!("pet-name-marker-{n}-Wrenfold");
    let book_row = |pk: [u8; 32], n: u8| row(pk, Tier::Kin, Some(runtime(n)), Some(&pet(n)));
    let full_book = vec![book_row(ALICE, 1), book_row(BRAN, 2), book_row(p1, 3), book_row(p2, 4), book_row(p3, 5)];
    let push = |hs: &mut HostedServer, book: &[crate::contacts::Contact]| {
        let nobody_blocked = crate::contacts::SignetBlocks::Known(Vec::new());
        crate::game_loop::push_book_to_hosted_world_with(None, Some(hs), book, &nobody_blocked, &NOT_NEEDED);
        // The host's files say what it pushed (S11b G3a: the lamps are judged on them too).
        let files = hs.line_contacts_for_test().clone();
        hs.set_line_reader_for_test(Box::new(move |_, _| files.clone()));
    };
    push(&mut hs, &full_book);
    assert!(hs.line_contacts_for_test().holds(&p1) && hs.line_contacts_for_test().holds(&ALICE));

    let mut v1 = viewer(&mut hs, &mut host, s1);
    pump(&mut hs, &mut host, &mut [&mut v1], 3);
    let first = gate_packets(&v1);
    assert!(first.first().is_some_and(|(p, _)| p.full && p.seq == 1), "the connection's first GateState is its full snapshot");
    // Two arches in the viewers' own spawn column (pushed first): the first set works, the other is dark.
    let (cx, cz) = {
        let at = hs.server.players[v1.slot].player.pos;
        ((at.x.floor() as i32).div_euclid(16), (at.z.floor() as i32).div_euclid(16))
    };
    let (lit, dark) = ((cx * 16 + 2, 120, cz * 16 + 2), (cx * 16 + 12, 120, cz * 16 + 12));
    arch(&mut host.world, lit);
    arch(&mut host.world, dark);
    gates::set_line(&mut host.world, lit, ALICE).unwrap();
    gates::set_line(&mut host.world, dark, BRAN).unwrap();
    pump(&mut hs, &mut host, &mut [&mut v1], 25);
    assert!(gate_packets(&v1).iter().any(|(p, _)| !p.full && p.arches.len() == 2), "an updated packet told V1 of both");
    assert_eq!((told(&v1, lit), told(&v1, dark)), ((Lamp::Lit, true), (Lamp::Dark, true)));

    // V2 joins after the lines: its full snapshot holds both.
    let mut v2 = viewer(&mut hs, &mut host, s2);
    pump(&mut hs, &mut host, &mut [&mut v1, &mut v2], 3);
    let snap = gate_packets(&v2);
    assert!(snap.first().is_some_and(|(p, _)| p.full && p.arches.len() == 2), "V2's snapshot holds both lines");
    assert_eq!((told(&v2, lit), told(&v2, dark)), ((Lamp::Lit, true), (Lamp::Dark, true)));

    // The line now names V1, and the old working line is cleared: V1 sees it lit for them, V2 lit.
    gates::set_line(&mut host.world, dark, p1).unwrap();
    assert_eq!(gates::clear_line(&mut host.world, lit), Ok(true));
    pump(&mut hs, &mut host, &mut [&mut v1, &mut v2], 25);
    assert_eq!(told(&v1, dark), (Lamp::LitForYou, true), "the arch names V1, a current contact");
    assert_eq!(told(&v2, dark), (Lamp::Lit, true), "and only V1");
    assert_eq!((told(&v1, lit), told(&v2, lit)), ((Lamp::Dark, false), (Lamp::Dark, false)), "a cleared line is gone");

    // V1 demoted (now Ken): no longer `LitForYou`.
    let demoted: Vec<_> = full_book
        .iter()
        .map(|c| if c.pubkey == p1 { crate::contacts::Contact { tier: Tier::Ken, ..c.clone() } } else { c.clone() })
        .collect();
    push(&mut hs, &demoted);
    pump(&mut hs, &mut host, &mut [&mut v1, &mut v2], 25);
    assert_eq!(told(&v1, dark), (Lamp::Lit, true), "a demoted contact sees the line lit, not for them");
    push(&mut hs, &full_book);
    pump(&mut hs, &mut host, &mut [&mut v1, &mut v2], 25);
    assert_eq!(told(&v1, dark), (Lamp::LitForYou, true), "and again once a contact");

    // V1 leaves; V3, another persona, takes the same slot and is told afresh, as itself.
    use crate::transport::ClientTransport as _;
    v1.client.send_to_server(&crate::protocol::serialize_packet(crate::protocol::PacketType::Disconnect, &()));
    pump(&mut hs, &mut host, &mut [&mut v1, &mut v2], 2);
    let mut v3 = viewer(&mut hs, &mut host, s3);
    assert_eq!(v3.slot, v1.slot, "the freed slot is reused");
    pump(&mut hs, &mut host, &mut [&mut v2, &mut v3], 3);
    let snap = gate_packets(&v3);
    assert!(snap.first().is_some_and(|(p, _)| p.full && p.seq == 1), "the reused slot starts from a full snapshot");
    assert_eq!(told(&v3, dark), (Lamp::Lit, true), "computed for the persona the slot holds now");
    gates::set_line(&mut host.world, dark, p3).unwrap();
    pump(&mut hs, &mut host, &mut [&mut v2, &mut v3], 25);
    assert_eq!((told(&v3, dark), told(&v2, dark)), ((Lamp::LitForYou, true), (Lamp::Lit, true)));

    // Not one byte sent to any viewer holds an absent line's persona, a runtime key or a pet name; and no
    // GateState holds any persona at all (the roster may name the players present: that is not a line).
    for v in [&v1, &v2, &v3] {
        for pkt in &v.log {
            for persona in [ALICE, BRAN] {
                assert!(!holds(pkt, &persona), "a line's persona reached a viewer");
            }
            for n in 1..=5 {
                assert!(!holds(pkt, &runtime(n)), "a runtime key reached a viewer");
                assert!(!holds_bytes(pkt, pet(n).as_bytes()), "a pet name reached a viewer");
            }
        }
        for (_, bytes) in gate_packets(v) {
            for persona in [p1, p2, p3, v.persona] {
                assert!(!holds(bytes, &persona), "a GateState carries no persona");
            }
        }
    }
    assert!(!gate_packets(&v2).is_empty() && !gate_packets(&v3).is_empty());
}

// ── Pistons (R-J1a-2, step J1b) ─────────────────────────────────────

/// R-J1a-2 — a piston never moves a Gate Arch, pushing or (sticky) pulling: the arch stays, and so does its
/// line. Stone in the same places moves (the rig's control).
#[test]
fn a_piston_does_not_move_an_arch() {
    let mut w = World::new();
    let east = 5; // the facing `piston::facing_delta` reads as +x
    let piston = |w: &mut World, at: Cell| {
        w.set_block(at.0, at.1, at.2, block::STICKY_PISTON);
        w.set_meta(at, east);
    };
    // A push.
    piston(&mut w, (0, Y, 0));
    w.set_block(1, Y, 0, block::GATE_ARCH);
    let ordinal = set_alice(&mut w, (1, Y, 0));
    crate::piston::extend(&mut w, (0, Y, 0), east);
    assert_eq!(w.get_block(1, Y, 0), block::GATE_ARCH, "the arch is not pushed");
    assert_eq!(w.get_block(2, Y, 0), block::AIR, "nothing moved on");
    assert_eq!(line(&w, (1, Y, 0)), Some((ALICE, ordinal)), "and its line stands");
    // A sticky pull: the head against the arch retracts and leaves it.
    piston(&mut w, (0, Y, 10));
    w.set_block(1, Y, 10, block::PISTON_HEAD);
    w.set_meta((1, Y, 10), east);
    w.set_block(2, Y, 10, block::GATE_ARCH);
    let ordinal = set_alice(&mut w, (2, Y, 10));
    crate::piston::retract(&mut w, (0, Y, 10), east, true);
    assert_eq!(w.get_block(2, Y, 10), block::GATE_ARCH, "the arch is not pulled");
    assert_eq!(w.get_block(1, Y, 10), block::AIR, "the head went back alone");
    assert_eq!(line(&w, (2, Y, 10)), Some((ALICE, ordinal)));
    // The control: stone is pushed and pulled.
    piston(&mut w, (0, Y, 20));
    w.set_block(1, Y, 20, block::STONE);
    crate::piston::extend(&mut w, (0, Y, 20), east);
    assert_eq!(w.get_block(2, Y, 20), block::STONE, "stone is pushed");
    crate::piston::retract(&mut w, (0, Y, 20), east, true);
    assert_eq!(w.get_block(1, Y, 20), block::STONE, "and pulled back");
}

// ── The fork scrub (S11b: S11-01, S12a-02, S12a-13; ruling R4) ───────

/// `name`'s save file `rel` with its modification time set to `at`.
fn written_at(name: &str, rel: &str, at: std::time::SystemTime) {
    std::fs::File::options().write(true).open(world_dir(name).join(rel)).unwrap().set_modified(at).unwrap();
}

/// S11b, S11-01 (rulings R3, R4) — a fork, which another persona can claim, carries no maker row (field 66
/// names who drew a design and who holds a mark, by npub) in `world.dat` or in its recoverable autosave; the
/// marks (field 67, fresh keys that name nobody) stay. The source keeps its rows.
#[test]
fn a_fork_carries_no_maker_rows() {
    let _g = WorldsRootGuard::new("gates-fork-makers");
    let dir = super::plan_tables::root("fork-makers");
    let pk = super::plan_tables::persona();
    let npub = crate::hosted_server::verified_npub(Some(pk)).unwrap();
    let mut h = fresh("w");
    let p = super::plan_tables::capture(&mut h.server.world, 0, block::STONE, &dir, crate::persona_store::Owner::Persona(pk));
    assert!(p.mark.is_some(), "a marked capture");
    h.server.try_save().unwrap();
    drop(h);
    let own = world_dat("w");
    assert!(holds_bytes(&own, npub.as_bytes()), "the owner's own save names the drawer (positive control)");
    let autosave = world_dir("w").join("autosave");
    std::fs::create_dir_all(&autosave).unwrap();
    std::fs::write(autosave.join("world.dat"), &own).unwrap();
    save::save_world_meta("w", &WorldMeta::new("w")).unwrap();
    let fork = save::fork_world("w", "W").expect("the world forks");
    for rel in ["world.dat", "autosave/world.dat"] {
        let bytes = std::fs::read(world_dir(&fork).join(rel)).unwrap_or_else(|e| panic!("the fork's {rel}: {e}"));
        assert!(!holds_bytes(&bytes, npub.as_bytes()), "no npub in the fork's {rel}");
        let s = save::read_world_save(&bytes).unwrap();
        assert_eq!(s.plan_makers, None, "no maker row in the fork's {rel}");
        assert_eq!(s.plan_marks, saved("w").plan_marks, "the marks stay in the fork's {rel}");
    }
    assert_eq!(world_dat("w"), own, "the source is untouched");
}

/// S11b, S12a-02 (ruling R4) — a save that decodes only with damage is left out of a fork: a footerless
/// `world.dat` cut inside field 68 reads with the lines defaulted to none, while its bytes still hold the
/// destination. No file of the fork holds the persona.
#[test]
fn a_fork_leaves_out_a_save_damaged_inside_the_lines() {
    let _g = WorldsRootGuard::new("gates-fork-damaged");
    let s = owned_world_with_a_line("w");
    let mut cut = bincode::serialize(&s).unwrap();
    crate::save::strip_sign_writers(&mut cut); // field 70 (Tier 3 books): an older writer had none
    cut.truncate(cut.len() - 4);
    assert!(holds(&cut, &ALICE), "the cut body still holds the destination");
    let (read, damaged) = save::read_world_save_reporting(&cut).expect("a footerless cut body still reads");
    assert!(damaged && read.gates.is_none(), "with damage, and no line");
    std::fs::write(world_dir("w").join("world.dat"), &cut).unwrap();
    // A sound autosave beside it, so the fork carries a save (one whose only save is left out fails: R18(3)).
    let autosave = world_dir("w").join("autosave");
    std::fs::create_dir_all(&autosave).unwrap();
    std::fs::write(autosave.join("world.dat"), crate::save_format::encode_world_save(&s).unwrap()).unwrap();
    save::save_world_meta("w", &WorldMeta::new("w")).unwrap();
    let fork = save::fork_world("w", "W").expect("the world forks");
    let files = every_file(&world_dir(&fork));
    assert!(files.iter().any(|(p, _)| p.ends_with("world_meta.json")), "the fork was made: {files:?}");
    for (path, bytes) in &files {
        assert!(!holds(bytes, &ALICE), "no persona in the fork's {}", path.display());
    }
    assert!(!world_dir(&fork).join("world.dat").exists(), "the damaged save is left out");
    assert!(world_dir(&fork).join("autosave/world.dat").exists(), "the sound autosave goes over, scrubbed");
}

/// S11b, ruling R18(3) (S12a-02) — a fork whose only save is left out (it decodes only with damage) fails, and
/// is rolled back as a fork that cannot be scrubbed is: no folder is left behind (it would open as a new
/// world under the fork's name), and the source is untouched.
#[test]
fn a_fork_whose_only_save_is_left_out_fails_and_leaves_no_copy() {
    let _g = WorldsRootGuard::new("gates-fork-only-save-left-out");
    let s = owned_world_with_a_line("w");
    let mut cut = bincode::serialize(&s).unwrap();
    cut.truncate(cut.len() - 4);
    std::fs::write(world_dir("w").join("world.dat"), &cut).unwrap();
    save::save_world_meta("w", &WorldMeta::new("w")).unwrap();
    let folders = || {
        let mut v: Vec<_> = std::fs::read_dir(world_dir("w").parent().unwrap())
            .unwrap()
            .map(|e| e.unwrap())
            .filter(|e| e.path().is_dir())
            .map(|e| e.file_name())
            .collect();
        v.sort();
        v
    };
    let before = folders();
    let refused = save::fork_world("w", "W");
    assert!(refused.is_err(), "a fork that carries no save fails: {refused:?}");
    assert_eq!(folders(), before, "the fork is rolled back: no folder is left");
    assert_eq!(world_dat("w"), cut, "the source is untouched");
}

/// S11b, S12a-13 (ruling R4) — a fork opens the save its source would: with an autosave older than
/// `world.dat` (a failed clear left it) the source opens `world.dat`, and so does the fork; with the autosave
/// newer, both open the autosave.
#[test]
fn a_fork_opens_the_save_its_source_would() {
    let _g = WorldsRootGuard::new("gates-fork-autosave-age");
    owned_world_with_a_line("w");
    let mut older = saved("w");
    older.player_x = 1234.0;
    let autosave = world_dir("w").join("autosave");
    std::fs::create_dir_all(&autosave).unwrap();
    std::fs::write(autosave.join("world.dat"), crate::save_format::encode_world_save(&older).unwrap()).unwrap();
    save::save_world_meta("w", &WorldMeta::new("w")).unwrap();
    let now = std::time::SystemTime::now();
    let hour = std::time::Duration::from_secs(3600);
    let opened = |name: &str| {
        let mut w = World::new();
        match crate::world_open::open_world(name, &mut w, crate::world_open::AutosavePolicy::Prefer).expect("it opens") {
            crate::world_open::OpenedWorld::Loaded { save, from, .. } => (from, save.player_x),
            crate::world_open::OpenedWorld::New => panic!("{name}: a saved world loads"),
        }
    };
    for (autosave_at, expected) in [
        (now - 2 * hour, (crate::world_open::OpenedFrom::LastSave, saved("w").player_x)),
        (now + hour, (crate::world_open::OpenedFrom::Autosave, 1234.0)),
    ] {
        written_at("w", "world.dat", now - hour);
        written_at("w", "autosave/world.dat", autosave_at);
        let fork = save::fork_world("w", "W").expect("the world forks");
        assert_eq!(opened(&fork), expected, "the fork opens what its source would");
        assert!(std::fs::remove_dir_all(world_dir(&fork)).is_ok());
    }
    written_at("w", "world.dat", now - hour);
    written_at("w", "autosave/world.dat", now - 2 * hour);
    assert_eq!(opened("w").0, crate::world_open::OpenedFrom::LastSave, "control: the source itself opens world.dat");
}

/// S11b G1, S12a-02 — a renamed backup of a save beside the world's own (`previous-save.dat`, a hand-kept
/// `backup.bak` of one, a `.dat` in a subfolder) is never copied raw into a fork: it could carry a line's
/// destination, and only the two recognised saves are decoded and scrubbed. The world's chunks and its
/// joiners' records still go over.
#[test]
fn a_fork_leaves_out_a_renamed_backup_of_a_save() {
    let _g = WorldsRootGuard::new("gates-fork-renamed-backup");
    let s = owned_world_with_a_line("w");
    let lined = crate::save_format::encode_world_save(&s).unwrap();
    assert!(holds(&lined, &ALICE), "the backup holds the destination (positive control)");
    let dir = world_dir("w");
    std::fs::write(dir.join("previous-save.dat"), &lined).unwrap();
    std::fs::write(dir.join("backup.bak"), &lined).unwrap();
    std::fs::create_dir_all(dir.join("old")).unwrap();
    std::fs::write(dir.join("old").join("save.dat"), &lined).unwrap();
    let joiner = recognised_world_files(&dir);
    save::save_world_meta("w", &WorldMeta::new("w")).unwrap();
    let fork = save::fork_world("w", "W").expect("the world forks");
    for (path, bytes) in &every_file(&world_dir(&fork)) {
        assert!(!holds(bytes, &ALICE), "no persona in the fork's {}", path.display());
    }
    let fd = world_dir(&fork);
    for rel in ["previous-save.dat", "backup.bak", "old/save.dat"] {
        assert!(!fd.join(rel).exists(), "{rel} is left out");
    }
    assert!(fd.join("world.dat").exists(), "the world's own save goes over, scrubbed");
    assert!(fd.join("chunks/0_4_0.chunk").exists(), "its chunks go over");
    assert!(fd.join("joiners").join(&joiner).exists(), "and its joiners' records");
}

/// A real chunk record, a real joiner record and a refused-marks list beside the world's save in `dir` (the
/// files a fork recognises and carries); returns the joiner record's file name.
fn recognised_world_files(dir: &std::path::Path) -> String {
    let mut chunk = crate::chunk::Chunk::new();
    chunk.set(1, 1, 1, block::STONE);
    std::fs::create_dir_all(dir.join("chunks")).unwrap();
    std::fs::write(dir.join("chunks").join("0_4_0.chunk"), crate::chunk_record::encode(&chunk, None)).unwrap();
    let mut s = crate::server::GameServer::new(1, "fork-joiner".into(), 42);
    s.players[0].server_simulated = true;
    s.players[0].verified_pubkey = Some([7; 32]);
    s.players[0].enter_world();
    let record = crate::joiner_save::JoinerSave::capture(&s.players[0], [1; 16]).encode().unwrap();
    std::fs::create_dir_all(dir.join("joiners")).unwrap();
    let joiner = format!("{}.dat", crate::hosted_server::pubkey_to_npub(&[7; 32]));
    std::fs::write(dir.join("joiners").join(&joiner), record).unwrap();
    let mark = format!("{}\n", hex::encode([0x5A; 32]));
    std::fs::write(crate::refused_marks::path(dir), format!("# a note the host wrote\n{mark}")).unwrap();
    joiner
}

/// S11b G3a, S12a-02 (fail closed) — a fork copies only the world files it recognises, each checked as what its
/// name says (a chunk record, a joiner's record, the refused-marks list); anything else is left out whatever its
/// name and whatever its footer: a damaged renamed backup of a save with no footer (`backup.bak`, cut inside its
/// body, still holding a line's destination), the same bytes as a text file, under a chunk's name and under a
/// joiner record's name. The recognised files still go over, and the refused-marks list keeps its marks only.
#[test]
fn a_fork_leaves_out_a_damaged_renamed_backup_with_no_footer() {
    let _g = WorldsRootGuard::new("gates-fork-allow-list");
    let s = owned_world_with_a_line("w");
    let mut cut = bincode::serialize(&s).unwrap();
    cut.truncate(cut.len() - 4);
    assert!(holds(&cut, &ALICE), "the damaged backup holds the destination (positive control)");
    assert_eq!(crate::save_format::split_save_footer(&cut).1, None, "and has no footer");
    let dir = world_dir("w");
    let joiner = recognised_world_files(&dir);
    std::fs::write(dir.join("backup.bak"), &cut).unwrap();
    std::fs::write(dir.join("notes.txt"), &cut).unwrap();
    std::fs::write(dir.join("chunks").join("9_4_9.chunk"), &cut).unwrap();
    std::fs::create_dir_all(dir.join("autosave").join("chunks")).unwrap();
    std::fs::write(dir.join("autosave").join("chunks").join("bak.chunk"), &cut).unwrap();
    let fake = format!("{}.dat", crate::hosted_server::pubkey_to_npub(&[8; 32]));
    std::fs::write(dir.join("joiners").join(&fake), &cut).unwrap();
    save::save_world_meta("w", &WorldMeta::new("w")).unwrap();
    let fork = save::fork_world("w", "W").expect("the world forks");
    let fd = world_dir(&fork);
    for (path, bytes) in &every_file(&fd) {
        assert!(!holds(bytes, &ALICE), "no persona in the fork's {}", path.display());
    }
    for rel in ["backup.bak", "notes.txt", "chunks/9_4_9.chunk", "autosave/chunks/bak.chunk"] {
        assert!(!fd.join(rel).exists(), "{rel} is left out");
    }
    assert!(!fd.join("joiners").join(&fake).exists(), "a joiner's name over other bytes is left out");
    assert!(fd.join("world.dat").exists(), "the world's own save goes over, scrubbed");
    assert!(fd.join("chunks/0_4_0.chunk").exists(), "its chunks go over");
    assert!(fd.join("joiners").join(&joiner).exists(), "and its joiners' records");
    let refused = std::fs::read_to_string(crate::refused_marks::path(&fd)).expect("the refused marks go over");
    assert_eq!(refused.trim(), hex::encode([0x5A; 32]), "as the marks alone");
}

/// S11b G1, S12a-13 — a fork's copy of a save takes its modification time from the same open file its bytes
/// were read from: an autosave that replaces the source's `world.dat` between the read and the time lookup
/// does not lend the older copied bytes its newer time.
#[test]
fn a_fork_copy_keeps_the_time_of_the_bytes_it_copied() {
    let _g = WorldsRootGuard::new("gates-fork-same-open");
    owned_world_with_a_line("w");
    save::save_world_meta("w", &WorldMeta::new("w")).unwrap();
    let hour = std::time::Duration::from_secs(3600);
    let then = std::time::SystemTime::now() - 2 * hour;
    written_at("w", "world.dat", then);
    let copied = world_dat("w");
    let mut newer = saved("w");
    newer.player_x = 4321.0;
    let replacement = crate::save_format::encode_world_save(&newer).unwrap();
    let source = world_dir("w").join("world.dat");
    let fork = save::with_fork_read_hook(
        Box::new(move |read: &std::path::Path| {
            if read == source.as_path() {
                save::write_atomic(read, &replacement).unwrap();
            }
        }),
        || save::fork_world("w", "W").expect("the world forks"),
    );
    let fd = world_dir(&fork).join("world.dat");
    assert_eq!(save::read_world_save(&std::fs::read(&fd).unwrap()).unwrap().player_x, save::read_world_save(&copied).unwrap().player_x, "the bytes read before the replacement");
    let at = std::fs::metadata(&fd).unwrap().modified().unwrap();
    assert_eq!(at, then, "and their own time, not the replacement's");
}
