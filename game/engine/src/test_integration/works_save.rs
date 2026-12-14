//! Tier 3 S9-2 — `WorldSave` field 69 (`works`): its writers, its bounds and reservation, the washes at every
//! copy that leaves the owner, and the restore order (plan §S9-2; Codex round 2 B2, B9, M1's stone line, M9 and
//! the footer-84 minor).

use super::plan_keep_save::{fresh, open_as, reopen, saved, write_saved};
use crate::block;
use crate::places::state::{Cell, PlaceKey};
use crate::plan_keep::KeepRole;
use crate::save::{self, world_dir, WorldMeta, WorldSave, WorldsRootGuard};
use crate::save_format::{encode_world_save, footer_bytes, split_save_footer, SAVE_FORMAT_VERSION};
use crate::works::save as wsave;
use crate::works::state::{self, SavedWork, SavedWorksBlob, Setter, WorkKey, MAX_WORKS_BYTES, ROW_RESERVE};
use crate::works::table::{NoRoom, Works};
use crate::works::testing;
use crate::world::World;

const Y: i32 = 80;
const STONE_AT: Cell = (8, Y, 8);
const PLACE: PlaceKey = PlaceKey::new(0, 0);

fn holds(bytes: &[u8], needle: &[u8]) -> bool {
    bytes.windows(needle.len()).any(|w| w == needle)
}

/// The npub bytes of `testing::person(n)`.
fn npub_bytes(n: u8) -> Vec<u8> {
    testing::npub(n).into_bytes()
}

/// A save copied through its own encoding (`WorldSave` is not `Clone`).
fn copy(s: &WorldSave) -> WorldSave {
    save::read_world_save(&encode_world_save(s).unwrap()).unwrap()
}

fn world_dat(name: &str) -> Vec<u8> {
    std::fs::read(world_dir(name).join("world.dat")).unwrap()
}

/// A world with a Foundation Stone at `STONE_AT` and the full Work on it, with the construction anchor its
/// `stage_anchor` names (S9-4: a restore points a `stage_anchor` with no anchor at nothing again).
fn with_full_work(w: &mut World) -> SavedWork {
    w.set_block(STONE_AT.0, STONE_AT.1, STONE_AT.2, block::WORK_STONE);
    let row = testing::full(PLACE, STONE_AT);
    // S9-8 — its Ribbon hangs, so the restore's Ribbon line keeps the row.
    for (c, _) in &row.ribbons {
        w.set_block(c.0, c.1, c.2, block::RIBBON);
    }
    let at = row.stage_anchor.expect("the full Work has a stage build");
    w.construction_anchors.insert(
        at,
        crate::plan::ConstructionAnchorData {
            plan: crate::plan::PlanData::debug_3x3_stone(),
            rotations: 0,
            anchor: at,
            placed_index: 0,
            locked_materials: vec![crate::item::ItemStack::new_block(block::STONE, 9)],
            is_creative_build: false,
            pace_divider: 1,
            pace_counter: 0,
            builder_credit: None,
        },
    );
    w.works.pick(row.clone()).expect("room for one Work");
    row
}

fn rows(w: &World) -> Vec<SavedWork> {
    w.works.iter().cloned().collect()
}

fn blob_of(works: Vec<SavedWork>) -> Option<SavedWorksBlob> {
    wsave::encode(&testing::field(works))
}

/// The field's rows in a save, decoded.
fn field_rows(s: &WorldSave) -> Vec<SavedWork> {
    s.works.as_ref().map(|b| wsave::decode(b).expect("the field reads").works).unwrap_or_default()
}

// ── Writers ─────────────────────────────────────────────────────────

/// The dedicated server's writer (`GameServer::encode_world_dat`) and its opener.
#[test]
fn field_69_round_trips_through_the_dedicated_server() {
    let _g = WorldsRootGuard::new("works-save-server");
    let mut h = fresh("w");
    let row = with_full_work(&mut h.server.world);
    h.server.try_save().unwrap();
    assert_eq!(field_rows(&saved("w")), vec![row.clone()], "written");
    assert_eq!(rows(&reopen("w").server.world), vec![row], "and read back");
    let blank = fresh("blank");
    blank.server.try_save().unwrap();
    assert_eq!(saved("blank").works, None, "a world with no Work writes None");
}

/// The folder writer (`save_world`) and the autosave (`autosave_world_with`), and their openers.
#[test]
fn field_69_round_trips_through_the_native_save_and_the_autosave() {
    let _g = WorldsRootGuard::new("works-save-native");
    let mut h = fresh("src");
    let row = with_full_work(&mut h.server.world);
    let slot = crate::player_slot::PlayerSlot::new(0, glam::Vec3::new(0.0, 90.0, 0.0), 1.0);
    save::save_world("folder", &h.server.world, std::slice::from_ref(&slot), 42, &[], &[], None, None).unwrap();
    assert_eq!(field_rows(&saved("folder")), vec![row.clone()], "the folder writer");
    let mut w = World::new();
    save::load_world("folder", &mut w).unwrap();
    assert_eq!(rows(&w), vec![row.clone()], "the folder opener");
    save::autosave_world("auto", &h.server.world, std::slice::from_ref(&slot), 42, &[], &[], None, None).unwrap();
    let mut w = World::new();
    let (auto, _) = save::load_autosave("auto", &mut w).unwrap();
    assert_eq!(field_rows(&auto), vec![row.clone()], "the autosave writer");
    assert_eq!(rows(&w), vec![row], "the autosave opener");
}

/// The web build's builder (`try_build_world_save`), through its own archive and back.
#[test]
fn field_69_round_trips_through_the_wasm_builder() {
    let mut w = World::new();
    let row = with_full_work(&mut w);
    let slot = crate::player_slot::PlayerSlot::new(0, glam::Vec3::new(0.0, 90.0, 0.0), 1.0);
    let built = save::try_build_world_save(&w, std::slice::from_ref(&slot), 42, &[], &[], None, None).unwrap();
    assert_eq!(field_rows(&built), vec![row.clone()]);
    let packed = crate::world_archive::pack_world(&WorldMeta::new("web"), &built, &w, &[]).unwrap();
    let mut back = World::new();
    let (_, s, _) = crate::world_archive::unpack_world(&packed, &mut back).unwrap();
    save::apply_world_save_state(&mut back, &s);
    assert_eq!(rows(&back), vec![row]);
}

/// `name`'s `world.dat` as the build before field 69 wrote it: the first 68 fields, under footer 84.
fn as_footer_84(name: &str) {
    let bytes = world_dat(name);
    let (body, version) = split_save_footer(&bytes);
    assert_eq!(version, Some(SAVE_FORMAT_VERSION));
    let mut body = save::body_before_works(body);
    body.extend_from_slice(&footer_bytes(84));
    std::fs::write(world_dir(name).join("world.dat"), body).unwrap();
}

/// F9 — a world from before field 69 (68 fields, footer 84) opens with no Work and writes the current footer.
#[test]
fn a_genuine_footer_84_world_opens_and_writes_back_86() {
    let _g = WorldsRootGuard::new("works-save-footer-84");
    assert_eq!(SAVE_FORMAT_VERSION, 91, "71 fields + layout revision 20");
    let mut h = fresh("w");
    h.server.world.set_block(3, Y, 3, block::COBBLESTONE);
    h.server.try_save().unwrap();
    as_footer_84("w");
    let (_, version) = split_save_footer(&world_dat("w"));
    assert_eq!(version, Some(84));
    let back = reopen("w");
    assert!(back.server.world.works.is_empty(), "no Work");
    assert_eq!(back.server.world.get_block(3, Y, 3), block::COBBLESTONE, "and the rest of the world");
    back.server.try_save().unwrap();
    assert_eq!(split_save_footer(&world_dat("w")).1, Some(91), "written back at 91");
    assert_eq!(saved("w").works, None);
}

/// F9 — a current `world.dat` carrying field 69 (introduced in format 86) opens in the fork's
/// tolerant reader and the handover's exact checkpoint reader.
#[test]
fn footer_86_fixture_opens_in_the_fork_reader_and_the_checkpoint_reader() {
    let mut s = save::minimal_world_save_for_tests(1);
    s.player_y = 0.0;
    s.works = blob_of(vec![testing::raised(PLACE, STONE_AT)]);
    wsave::neutralise(&mut s.works);
    let bytes = encode_world_save(&s).unwrap();
    assert_eq!(split_save_footer(&bytes).1, Some(91));
    let (fork_read, damaged) = save::read_world_save_reporting(&bytes).expect("the fork's reader opens it");
    assert!(!damaged);
    assert_eq!(fork_read.works, s.works);
    let exact = crate::handover::checkpoint::decode_world_for_tests(&bytes).expect("the exact reader opens it");
    assert_eq!(exact.works, s.works);
}

/// Equal field counts do not let an old signed member bypass the exact handover schema.
#[test]
fn footer_89_upgrades_losslessly_but_only_91_is_a_current_handover() {
    let mut s = save::minimal_world_save_for_tests(1);
    s.player_y = 0.0;
    s.works = blob_of(vec![testing::raised(PLACE, STONE_AT)]);
    wsave::neutralise(&mut s.works);
    assert_eq!(field_rows(&s).len(), 1);
    let body = bincode::serialize(&s).unwrap();
    let mut old = save::body_before_library_shelves(&body);
    old.extend_from_slice(&footer_bytes(89));
    let refused = crate::handover::checkpoint::decode_world_for_tests(&old).err().expect("old checkpoint");
    assert!(refused.contains("exact current save footer"), "{refused}");

    let (local, damaged) = save::read_world_save_reporting(&old).expect("old local world");
    assert!(!damaged);
    let current = encode_world_save(&local).unwrap();
    assert_eq!(split_save_footer(&current), (body.as_slice(), Some(91)));
    let received = crate::handover::checkpoint::decode_world_for_tests(&current).expect("current checkpoint");
    assert_eq!(field_rows(&received), field_rows(&s));
}

/// The footer-84 minor — the exact checkpoint reader admits only `SAVE_FORMAT_VERSION`: a footer-84 member is
/// refused once 86 is current, while the tolerant native reader still opens it.
#[test]
fn the_exact_checkpoint_reader_refuses_footer_84_once_86_is_current() {
    let mut s = save::minimal_world_save_for_tests(1);
    s.player_y = 0.0;
    let bytes = encode_world_save(&s).unwrap();
    let (body, _) = split_save_footer(&bytes);
    let mut old = save::body_before_works(body);
    old.extend_from_slice(&footer_bytes(84));
    assert!(save::read_world_save(&old).is_ok(), "the native reader opens footer 84");
    let refused = crate::handover::checkpoint::decode_world_for_tests(&old).err().expect("the exact reader refuses footer 84");
    assert!(refused.contains("exact current save footer"), "{refused}");
}

// ── Bounds ──────────────────────────────────────────────────────────

/// A blob one byte past the cap.
fn over_cap_blob() -> Option<SavedWorksBlob> {
    Some(SavedWorksBlob { rows: vec![0; MAX_WORKS_BYTES as usize + 1] })
}

/// F7 — a field past the cap is dropped, measured before it is decoded, at every intake: the server's
/// opener, the folder and autosave openers, an archive member (owner's own and an import) and a Keep restore's
/// load (`restore_rows`, the same function); the handover's intake refuses it (S9-2 fix round).
#[test]
fn an_over_cap_field_is_dropped_before_decode_at_every_intake() {
    let _g = WorldsRootGuard::new("works-save-over-cap");
    let mut h = fresh("w");
    with_full_work(&mut h.server.world);
    h.server.world.set_block(3, Y, 3, block::COBBLESTONE);
    h.server.try_save().unwrap();
    let mut s = saved("w");
    s.works = over_cap_blob();
    write_saved("w", &s);
    let back = reopen("w");
    assert!(back.server.world.works.is_empty(), "server open");
    assert_eq!(back.server.world.get_block(3, Y, 3), block::COBBLESTONE, "the rest of the world opens");
    let mut w = World::new();
    save::load_world("w", &mut w).unwrap();
    assert!(w.works.is_empty(), "native");
    let mut w = World::new();
    save::apply_world_save_state(&mut w, &s);
    assert!(w.works.is_empty(), "the shared restore (autosave, archive, Keep)");
    // The archive: the owner's own keeps the bytes and its load drops them; an import drops the field.
    let packed = crate::world_archive::pack_world(&WorldMeta::new("w"), &s, &World::new(), &[]).unwrap();
    let mut w = World::new();
    let (_, own, _) = crate::world_archive::unpack_world(&packed, &mut w).unwrap();
    save::apply_world_save_state(&mut w, &own);
    assert!(w.works.is_empty(), "archive member");
    let (_, imported, _) = crate::world_archive::unpack_world_for_import(&packed, &mut World::new()).unwrap();
    assert_eq!(imported.works, None, "an import drops it");
    // The handover (S9-2 fix round): a member's decode refuses a field past the cap
    // (`an_over_cap_works_length_is_measured_before_the_blob_is_copied`), and the neutral check refuses one too.
    let mut neutral = save::minimal_world_save_for_tests(1);
    neutral.player_y = 0.0;
    neutral.works = over_cap_blob();
    assert!(crate::handover::checkpoint::validate_neutral_for_tests(&neutral).is_err(), "handover intake refuses it");
}

/// A field cut short, or with a byte after it, or holding a malformed npub, starts empty; the world opens.
#[test]
fn a_truncated_trailing_or_bad_npub_field_starts_empty() {
    let _g = WorldsRootGuard::new("works-save-damaged");
    let mut h = fresh("w");
    with_full_work(&mut h.server.world);
    h.server.try_save().unwrap();
    let good = saved("w");
    let rows = good.works.clone().unwrap().rows;
    let mut bad_npub = testing::full(PLACE, STONE_AT);
    bad_npub.laid[0].0 = WorkKey::Npub(format!("npub1{}", "x".repeat(58)));
    for (what, blob) in [
        ("truncated", SavedWorksBlob { rows: rows[..rows.len() - 1].to_vec() }),
        ("trailing", SavedWorksBlob { rows: [rows.clone(), vec![0]].concat() }),
        ("a bad npub", blob_of(vec![bad_npub.clone()]).unwrap()),
    ] {
        let mut s = copy(&good);
        s.works = Some(blob);
        write_saved("w", &s);
        let back = reopen("w");
        assert!(back.server.world.works.is_empty(), "{what}: starts empty");
        assert_eq!(back.server.world.get_block(STONE_AT.0, STONE_AT.1, STONE_AT.2), block::WORK_STONE, "{what}: the world opens");
    }
    assert!(!state::is_npub(&format!("npub1{}", "x".repeat(58))));
    assert!(state::is_npub(&testing::npub(3)));
    let mut flipped = testing::npub(3).into_bytes();
    flipped[20] = if flipped[20] == b'q' { b'p' } else { b'q' };
    assert!(!state::is_npub(std::str::from_utf8(&flipped).unwrap()), "a bad checksum");
}

/// B9 — `ROW_RESERVE` is the encoded size of the worst non-refusable row (computed by the encoder, not by
/// hand), and no Work under way encodes past its bound.
#[test]
fn row_reserve_covers_the_worst_non_refusable_row() {
    let worst = state::worst_non_refusable_row();
    assert_eq!(ROW_RESERVE, bincode::serialized_size(&worst).unwrap(), "the constant is the encoder's");
    for w in [testing::chosen(PLACE, STONE_AT), testing::full(PLACE, STONE_AT)] {
        assert!(state::encoded(&w) <= state::bound(&w));
        let mut bound_home = w.clone();
        bound_home.rewrite_home(&testing::npub(9));
        assert!(state::encoded(&bound_home) <= state::bound(&w), "a late bind stays inside the bound");
        assert_eq!(state::bound(&bound_home), state::bound(&w), "and does not move it");
    }
}

/// F7, F11 — `validate`'s own lines, each on both sides: one row per Work of a Place's incarnation; a cell inside
/// the world's height; and the whole field's reservations within the cap, even where its bytes are small (a field
/// no legal sequence of writes can make, so a hand-made one is refused rather than grown past the cap).
#[test]
fn validate_refuses_a_twice_recorded_work_a_cell_outside_the_world_and_reservations_past_the_cap() {
    let one = testing::chosen(PLACE, STONE_AT);
    assert!(state::validate(&testing::field(vec![one.clone()])).is_ok());
    let mut later = one.clone();
    later.incarnation = 2;
    assert!(state::validate(&testing::field(vec![one.clone(), later])).is_ok(), "a later Place at the same key");
    let err = state::validate(&testing::field(vec![one.clone(), one.clone()])).unwrap_err();
    assert!(err.contains("twice"), "{err}");

    // S9-7 carry-in — the whole Work inside the world: its tallest cell (the lamp room's top, 39 above the stone) at
    // most the top layer, and its footing's anchor (one below the stone) at least layer 0.
    let top = crate::world::WORLD_HEIGHT - 1 - 39;
    for (y, ok) in [(top, true), (top + 1, false), (1, true), (0, false), (-1, false)] {
        let w = testing::chosen(PLACE, (8, y, 8));
        assert_eq!(state::validate(&testing::field(vec![w])).is_ok(), ok, "a stone at y {y}");
    }

    // Reservations: the most Works under way the cap holds, and one more.
    let fits = ((MAX_WORKS_BYTES - state::TABLE_OVERHEAD) / ROW_RESERVE) as i32;
    let rows = |n: i32| testing::field((0..n).map(|i| testing::chosen(PlaceKey::new(i, 0), (i * 16, Y, 0))).collect());
    assert!(state::validate(&rows(fits)).is_ok(), "{fits} Works under way fit");
    let over = rows(fits + 1);
    assert!(wsave::encode(&over).unwrap().rows.len() as u64 <= MAX_WORKS_BYTES / 64, "small in bytes");
    let err = state::validate(&over).unwrap_err();
    assert!(err.contains("cap"), "{err}");
}

/// A table picked full: Works chosen until a pick is refused.
/// The worst row's sockets cut to the Work's own (S9-5 fix round: a row holds no socket index past its Work's
/// definition; the reservation still counts the global eight).
fn own_sockets_only(w: &mut SavedWork) {
    let def = crate::works::def::work(w.id);
    let n = def.and_then(crate::works::sockets::keystones_def).map_or(0, |k| k.3.len());
    w.sockets.truncate(n);
    w.socket_seats.truncate(n);
    // S9-5 carry-in — a seat record lives only while the Keystones step is under way.
    if def.and_then(|d| crate::works::sockets::in_keystones(d, w)).is_none() {
        w.socket_seats.clear();
    }
}

/// The `k`th distinct garden cell of a Lighthouse at `stone` (S9-6: a planting is in the ring, once).
fn ring_cell(stone: Cell, k: usize) -> Cell {
    let lh = crate::works::def::work(crate::works::def::LIGHTHOUSE).unwrap();
    let (x, z) = crate::works::garden::ring_column(lh, stone, (k % 456) as u16).unwrap();
    (x, stone.1 + 1 + (k / 456) as i32, z)
}

fn picked_full() -> Works {
    let mut t = Works::default();
    let mut n = 0;
    while t.pick(testing::chosen(PlaceKey::new(n, 0), (n * 16, Y, 0))).is_ok() {
        n += 1;
    }
    t
}

/// B9 — a pick needs room for its row AND its reservation; a refusable append needs room for its entry in its
/// worst form; non-refusable growth never asks, because a Work under way already holds it.
#[test]
fn a_pick_or_a_refusable_append_without_room_is_refused_and_growth_is_never_asked() {
    let mut t = picked_full();
    let picked = t.len();
    assert!(picked > 1);
    assert!(t.committed_bytes() <= MAX_WORKS_BYTES);
    assert!(t.committed_bytes() + ROW_RESERVE > MAX_WORKS_BYTES, "the next pick's reservation does not fit");
    assert_eq!(t.pick(testing::chosen(PlaceKey::new(-1, 0), (-16, Y, 0))), Err(NoRoom), "a pick without room for its reserve");
    // Fill the room left with refusable appends (a planted entry each, its worst form counted) until one is
    // refused for room: the row's own cap (512) is never what refuses it, since the room left is less than one
    // reservation and 512 entries need more.
    let mut planted = 0;
    while t.append(0, |w| w.planted.push((ring_cell(w.stone, w.planted.len()), WorkKey::Home))).is_ok() {
        planted += 1;
        assert!(t.committed_bytes() <= MAX_WORKS_BYTES, "every append that lands is inside the cap");
    }
    assert!(planted < state::MAX_PLANTED, "refused for room after {planted}, not by the row's cap");
    let before = t.committed_bytes();
    assert_eq!(t.append(0, |w| w.thanks.push(state::Thanks { from: WorkKey::Home, to: WorkKey::Home, part: 0, day: 1 })), Err(NoRoom), "a thanks with no room is refused");
    assert_eq!(t.committed_bytes(), before, "a refused append changes nothing");
    // Growth on a full table: every Work's worst non-refusable growth still lands.
    for at in 0..t.len() {
        assert!(t.grow(at, |w| {
            *w = SavedWork {
                id: w.id,
                place: w.place,
                incarnation: w.incarnation,
                stone: w.stone,
                stage: 0,
                step: 0,
                laid: w.laid.clone(),
                planted: w.planted.clone(),
                grown: w.grown.clone(),
                thanks: w.thanks.clone(),
                ribbons: w.ribbons.clone(),
                finished_day: None,
                size: 0,
                ..state::worst_non_refusable_row()
            };
            own_sockets_only(w);
            // The worst row's stand-in key is only a size; a write holds real npubs (S9-2 fix round, M2).
            for k in w.keys_mut() {
                if matches!(k, WorkKey::Npub(_)) {
                    *k = testing::person(9);
                }
            }
        }), "row {at}: grows without asking");
        assert!(t.grow(at, |w| w.rewrite_home(&testing::npub(4))), "row {at}: and binds");
    }
    assert!(t.encoded_bytes() <= t.committed_bytes() && t.committed_bytes() <= MAX_WORKS_BYTES);
}

/// F7, B9 — the largest field the real writers can make: Works picked until refused, every refusable row of
/// every Work appended to its cap as far as the reservation lets (keys `Home`, their worst growth), every
/// non-refusable part grown to its worst, then each home credit bound. The field stays under the cap, and the
/// `world.dat` holding it decodes inside the handover's budget.
#[test]
fn the_largest_legal_field_fits_the_cap_and_the_handover_budget() {
    let mut t = picked_full();
    for at in 0..t.len() {
        let c = (at as i32, Y, 0);
        let fill = [
            (state::MAX_LAID_KEYS, 0usize),
            (state::MAX_PLANTED, 1),
            (state::MAX_GROWN, 2),
            (state::MAX_THANKS, 3),
            (state::MAX_RIBBONS, 4),
        ];
        for (cap, kind) in fill {
            for i in 0..cap {
                let ok = t.append(at, |w| match kind {
                    0 => w.laid.push((if i == 0 { WorkKey::Home } else { testing::person((i % 200) as u8) }, (0..i32::from(state::LAID_CAP)).map(|j| (i as i32, Y, j)).collect())),
                    1 => w.planted.push((ring_cell(w.stone, w.planted.len()), WorkKey::Home)),
                    2 => w.grown.push((i as u16, 1, Y as i16, Some(WorkKey::Home))),
                    3 => w.thanks.push(state::Thanks { from: WorkKey::Home, to: WorkKey::Home, part: 0, day: 1 }),
                    _ => w.ribbons.push((c, WorkKey::Home)),
                });
                if ok.is_err() {
                    break;
                }
            }
        }
        assert!(t.grow(at, |w| {
            let keep = w.clone();
            *w = SavedWork {
                laid: keep.laid,
                planted: keep.planted,
                grown: keep.grown,
                thanks: keep.thanks,
                ribbons: keep.ribbons,
                finished_day: None,
                size: 0,
                id: keep.id,
                place: keep.place,
                incarnation: keep.incarnation,
                stone: keep.stone,
                stage: 0,
                step: 0,
                ..state::worst_non_refusable_row()
            };
            own_sockets_only(w);
            w.home_as = None;
            w.stage_starter = Some(WorkKey::Home);
            w.deeds.iter_mut().for_each(|d| d.2 = WorkKey::Home);
            w.sockets.iter_mut().for_each(|s| s.1 = Setter::Person(WorkKey::Home));
        }));
        assert!(t.grow(at, |w| w.rewrite_home(&testing::npub(250))), "the bind always lands");
    }
    let field = wsave::encode(&t.to_saved()).unwrap();
    assert!(field.rows.len() as u64 <= MAX_WORKS_BYTES, "{} bytes", field.rows.len());
    assert_eq!(field.rows.len() as u64, t.encoded_bytes(), "the cached size is the encoder's");
    wsave::decode(&field).expect("the largest field reads back");
    let mut s = save::minimal_world_save_for_tests(1);
    s.player_y = 0.0;
    s.works = Some(field);
    wsave::neutralise(&mut s.works);
    let bytes = encode_world_save(&s).unwrap();
    crate::handover::checkpoint::decode_world_for_tests(&bytes).expect("inside the handover's budget");
}

/// A deterministic generator (xorshift), so the sequences are the same every run.
struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n.max(1)
    }
}

/// One random write by the real writers; the invariant is asserted by the caller.
fn random_write(t: &mut Works, r: &mut Rng) {
    let key = |r: &mut Rng| match r.below(4) {
        0 => WorkKey::Home,
        1 => WorkKey::Someone,
        2 => WorkKey::Seat(r.below(7) as u8 + 1),
        _ => testing::person(r.below(250) as u8 + 1),
    };
    if t.is_empty() || r.below(12) == 0 {
        let n = r.next() as i32;
        let _ = t.pick(testing::chosen(PlaceKey::new(n, n >> 8), (n & 0xfff, Y, 0)));
        return;
    }
    let at = r.below(t.len() as u64) as usize;
    let under_way = t.get(at).unwrap().under_way();
    let many = r.below(64) as usize + 1;
    match r.below(13) {
        0 => { let _ = t.append(at, |w| w.laid.extend((0..many).map(|j| (WorkKey::Home, vec![(j as i32, Y, 1)])))); }
        1 => {
            let k = key(r);
            let _ = t.append(at, |w| {
                let (n0, s) = (w.planted.len(), w.stone);
                w.planted.extend((0..many).map(|j| (ring_cell(s, n0 + j), k.clone())))
            });
        }
        2 => { let _ = t.append(at, |w| w.grown.extend((0..many).map(|i| (i as u16, 1, Y as i16, Some(WorkKey::Home))))); }
        3 => {
            let (from, to) = (key(r), key(r));
            let _ = t.append(at, |w| w.thanks.push(state::Thanks { from, to, part: 1, day: 2 }));
        }
        4 => {
            let k = key(r);
            let _ = t.append(at, |w| w.ribbons.push(((1, Y, 1), k)));
        }
        5 if under_way => {
            let k = key(r);
            t.grow(at, |w| {
                if w.sockets.len() < state::MAX_SOCKET_ROWS {
                    let i = w.sockets.len() as u8;
                    w.sockets.push((i, Setter::Person(k)));
                }
            });
        }
        6 if under_way => {
            let k = key(r);
            t.grow(at, |w| {
                for _ in 0..many.min(state::MAX_DEEDS - w.deeds.len()) {
                    w.deeds.push((1, 0, k.clone()));
                }
            });
        }
        7 if under_way => {
            let k = key(r);
            t.grow(at, |w| {
                w.stage_anchor = Some((1, Y, 1));
                w.stage_starter = Some(k);
            });
        }
        8 => {
            let n = r.below(250) as u8 + 1;
            t.grow(at, |w| {
                if w.home_as.is_none() {
                    w.rewrite_home(&testing::npub(n));
                }
            });
        }
        9 if under_way => {
            t.grow(at, |w| {
                if w.raisings.len() < state::MAX_RAISINGS {
                    w.raisings.push((5, 1));
                }
                w.finished_day = Some(5);
                w.size = 1;
            });
        }
        10 => {
            t.remove(at);
        }
        11 => {
            let _ = t.append(at, |w| {
                w.ribbons.pop();
                w.planted.truncate(w.planted.len() / 2);
            });
        }
        _ => {
            let _ = t.append(at, |w| w.laid.clear());
        }
    }
}

/// B9 — 10,000 seeded sequences of writes, from an empty table, from a table picked full, and from one whose
/// rows are mostly filled: after every write the cached size is the encoder's, and the encoded field plus every
/// unspent reservation is within the cap. So no legal sequence makes a field the next load drops.
#[test]
fn no_write_sequence_takes_field_69_past_its_cap() {
    let full = picked_full();
    let mut filled = picked_full();
    for at in 0..filled.len() / 2 {
        while filled.append(at, |w| {
            let (n0, s) = (w.planted.len(), w.stone);
            w.planted.extend((0..64).map(|j| (ring_cell(s, n0 + j), WorkKey::Home)))
        }).is_ok() {}
    }
    for seed in 0..10_000u64 {
        let mut r = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
        let mut t = match seed % 3 {
            0 => Works::default(),
            1 => full.clone(),
            _ => filled.clone(),
        };
        for _ in 0..24 {
            random_write(&mut t, &mut r);
            // S9-4 fix round: a Work removed with its stage lock queued, as the cancel does (the spill always fits
            // the room the row gave back), and the sweep taking the queue.
            match r.below(10) {
                // Only a Work under way has a stage build (a start needs its Build step), so only such a row's
                // removal queues a lock.
                0 if !t.is_empty() && t.get(r.below(t.len() as u64) as usize).is_some_and(|w| w.under_way()) => {
                    let at = (0..t.len()).find(|&i| t.get(i).is_some_and(|w| w.under_way())).unwrap();
                    t.remove(at);
                    let kinds = r.below(state::MAX_SPILL_KINDS as u64) as u16 + 1;
                    // As much of each kind as a stage lock can hold in all (fix round 2: `MAX_SPILL_COUNT`).
                    let each = (state::MAX_SPILL_COUNT / u32::from(kinds)).min(255) as u8;
                    let lock: Vec<crate::item::ItemStack> = (0..kinds).map(|b| crate::item::ItemStack::new_block(b, each)).collect();
                    assert!(t.queue_spill((at as i32, Y, 0), &lock), "seed {seed}: a spill fits the room its row left");
                }
                1 => {
                    t.take_spills();
                }
                _ => {}
            }
            let encoded = wsave::encode(&t.to_saved()).map_or(0, |b| b.rows.len() as u64);
            assert_eq!(encoded.max(state::TABLE_OVERHEAD), t.encoded_bytes(), "seed {seed}: the cached size is the encoder's");
            assert!(t.encoded_bytes() <= t.committed_bytes(), "seed {seed}");
            assert!(t.committed_bytes() <= MAX_WORKS_BYTES, "seed {seed}: past the cap");
            let bounds: u64 = t.iter().map(state::bound).sum::<u64>() + t.spills().iter().map(state::spill_encoded).sum::<u64>() + state::TABLE_OVERHEAD;
            assert_eq!(bounds, t.committed_bytes(), "seed {seed}: the reservation is the rows' bounds and the spills");
        }
        if let Some(b) = wsave::encode(&t.to_saved()) {
            wsave::decode(&b).unwrap_or_else(|e| panic!("seed {seed}: the field the writers made does not load: {e}"));
        }
    }
}

// ── Washes ──────────────────────────────────────────────────────────

/// The kept parts of a washed row: no person, no figure; the Lighthouse, its progress and its filled sockets.
fn assert_washed(w: &SavedWork, original: &SavedWork) {
    assert!(w.keys().is_empty(), "no key left: {w:?}");
    assert_eq!((w.id, w.place, w.incarnation, w.stone, w.stage, w.step), (original.id, original.place, original.incarnation, original.stone, original.stage, original.step));
    assert_eq!((w.started_day, w.finished_day, w.size, w.stage_anchor, &w.raisings), (original.started_day, original.finished_day, original.size, original.stage_anchor, &original.raisings));
    assert_eq!(w.sockets.len(), original.sockets.len(), "every filled socket stays filled");
    assert!(w.sockets.iter().all(|(_, s)| matches!(s, Setter::Hand | Setter::Washed)));
}

/// The source of a fork: a world holding the full Work, saved, with an autosave beside it.
fn fork_source(name: &str) -> SavedWork {
    let mut h = fresh(name);
    let row = with_full_work(&mut h.server.world);
    h.server.try_save().unwrap();
    let own = world_dat(name);
    std::fs::create_dir_all(world_dir(name).join("autosave")).unwrap();
    std::fs::write(world_dir(name).join("autosave").join("world.dat"), &own).unwrap();
    save::save_world_meta(name, &WorldMeta::new(name)).unwrap();
    row
}

fn forked_files(fork: &str) -> [Vec<u8>; 2] {
    [world_dat(fork), std::fs::read(world_dir(fork).join("autosave").join("world.dat")).unwrap()]
}

/// B2, owner call 5 — a fork washes field 69 in `world.dat` and in the recoverable autosave alike; neither holds
/// a person's npub, and the source keeps them.
#[test]
fn a_fork_washes_field_69_in_world_dat_and_in_the_autosave() {
    let _g = WorldsRootGuard::new("works-save-fork");
    let row = fork_source("w");
    let own = world_dat("w");
    assert!(holds(&own, &npub_bytes(1)), "the source holds the person (positive control)");
    let fork = save::fork_world("w", "W").unwrap();
    for bytes in forked_files(&fork) {
        assert!(!holds(&bytes, &npub_bytes(1)) && !holds(&bytes, &npub_bytes(2)), "no person in the fork");
        let rows = field_rows(&save::read_world_save(&bytes).unwrap());
        assert_eq!(rows.len(), 1);
        assert_washed(&rows[0], &row);
    }
    assert_eq!(world_dat("w"), own, "the source is untouched");
    let opened = reopen(&fork);
    assert_eq!(opened.server.world.works.len(), 1, "the washed Work under way continues (call 5)");
}

/// B2 — a save holding only field 69 (no line, no maker row: the case the old byte-copy branch let through)
/// is re-encoded and washed.
#[test]
fn a_fork_of_a_save_holding_only_field_69_is_re_encoded_and_washed() {
    let _g = WorldsRootGuard::new("works-save-fork-only-69");
    fork_source("w");
    let s = saved("w");
    assert_eq!((s.gates.is_none(), s.plan_makers.is_none()), (true, true), "only field 69 names a person");
    let fork = save::fork_world("w", "W").unwrap();
    for bytes in forked_files(&fork) {
        assert!(!holds(&bytes, &npub_bytes(1)), "washed");
    }
}

/// B2 — there is no byte-copy path: a footer-84 source with nothing to scrub is still decoded and written again
/// (both files come out at the current footer), so no field can ride across unwashed.
#[test]
fn a_fork_has_no_byte_copy_path() {
    let _g = WorldsRootGuard::new("works-save-fork-no-copy");
    let mut h = fresh("w");
    h.server.world.set_block(3, Y, 3, block::COBBLESTONE);
    h.server.try_save().unwrap();
    as_footer_84("w");
    std::fs::create_dir_all(world_dir("w").join("autosave")).unwrap();
    std::fs::write(world_dir("w").join("autosave").join("world.dat"), world_dat("w")).unwrap();
    save::save_world_meta("w", &WorldMeta::new("w")).unwrap();
    let fork = save::fork_world("w", "W").unwrap();
    for bytes in forked_files(&fork) {
        assert_eq!(split_save_footer(&bytes).1, Some(91), "re-encoded, never copied");
    }
}

/// B2 — an autosave written between the fork's read of `world.dat` and its read of the autosave (a writer
/// racing the fork) is washed too: each file is washed from the bytes the fork read.
#[test]
fn a_fork_racing_an_autosave_still_washes_the_newer_file() {
    let _g = WorldsRootGuard::new("works-save-fork-race");
    let mut h = fresh("w");
    h.server.world.set_block(3, Y, 3, block::COBBLESTONE);
    h.server.try_save().unwrap();
    std::fs::create_dir_all(world_dir("w").join("autosave")).unwrap();
    std::fs::write(world_dir("w").join("autosave").join("world.dat"), world_dat("w")).unwrap();
    save::save_world_meta("w", &WorldMeta::new("w")).unwrap();
    let mut newer = saved("w");
    newer.works = blob_of(vec![testing::full(PLACE, STONE_AT)]);
    let replacement = encode_world_save(&newer).unwrap();
    let source = world_dir("w").join("world.dat");
    let auto = world_dir("w").join("autosave").join("world.dat");
    let fork = save::with_fork_read_hook(
        Box::new(move |read: &std::path::Path| {
            if read == source.as_path() {
                save::write_atomic(&auto, &replacement).unwrap();
            }
        }),
        || save::fork_world("w", "W").unwrap(),
    );
    let [_, forked_auto] = forked_files(&fork);
    assert!(!holds(&forked_auto, &npub_bytes(1)), "the newer autosave is washed");
    assert_eq!(field_rows(&save::read_world_save(&forked_auto).unwrap()).len(), 1, "and its Work carried");
}

/// Fail closed — a field 69 that does not decode is dropped whole from a fork (the save itself is carried).
#[test]
fn an_undecodable_field_69_is_left_out_of_a_fork() {
    let _g = WorldsRootGuard::new("works-save-fork-undecodable");
    fork_source("w");
    let mut s = saved("w");
    let mut rows = s.works.clone().unwrap().rows;
    rows.push(0);
    s.works = Some(SavedWorksBlob { rows });
    write_saved("w", &s);
    let fork = save::fork_world("w", "W").unwrap();
    let back = save::read_world_save(&world_dat(&fork)).unwrap();
    assert_eq!(back.works, None, "the field is dropped whole");
    assert!(!holds(&world_dat(&fork), &npub_bytes(1)));
}

/// Owner call 4 — an export keeps the Lighthouse with no person, and removes the Ribbon blocks (and their
/// meta); the owner's own archive (the web save) keeps both.
#[test]
fn an_exported_world_keeps_the_lighthouse_drops_the_persons_and_removes_ribbon_blocks() {
    let mut w = World::new();
    let row = with_full_work(&mut w);
    let ribbon = (STONE_AT.0 + 2, STONE_AT.1 + 1, STONE_AT.2);
    w.set_block(ribbon.0, ribbon.1, ribbon.2, block::RIBBON);
    w.set_block(ribbon.0 + 1, ribbon.1, ribbon.2, block::COBBLESTONE);
    let slot = crate::player_slot::PlayerSlot::new(0, glam::Vec3::new(0.0, 90.0, 0.0), 1.0);
    let mut built = save::try_build_world_save(&w, std::slice::from_ref(&slot), 42, &[], &[], None, None).unwrap();
    built.block_meta.push((ribbon.0, ribbon.1, ribbon.2, 3));
    let meta = WorldMeta::new("x");
    // The owner's own archive (the web store).
    let own = crate::world_archive::pack_world(&meta, &built, &w, &[]).unwrap();
    let mut back = World::new();
    let (_, s, _) = crate::world_archive::unpack_world(&own, &mut back).unwrap();
    assert_eq!(back.get_block(ribbon.0, ribbon.1, ribbon.2), block::RIBBON, "the web save keeps the Ribbon block");
    assert_eq!(field_rows(&s), vec![row.clone()], "and every person");
    // The export.
    let mut built = save::try_build_world_save(&w, std::slice::from_ref(&slot), 42, &[], &[], None, None).unwrap();
    built.block_meta.push((ribbon.0, ribbon.1, ribbon.2, 3));
    let shared = crate::world_archive::pack_world_for_export(&meta, built, &w, &[]).unwrap();
    let mut back = World::new();
    let (_, s, _) = crate::world_archive::unpack_world(&shared, &mut back).unwrap();
    assert_eq!(back.get_block(ribbon.0, ribbon.1, ribbon.2), block::AIR, "the Ribbon block is removed");
    assert!(!s.block_meta.iter().any(|m| (m.0, m.1, m.2) == ribbon), "with its meta");
    assert_eq!(back.get_block(ribbon.0 + 1, ribbon.1, ribbon.2), block::COBBLESTONE, "the rest stays");
    assert_eq!(back.get_block(STONE_AT.0, STONE_AT.1, STONE_AT.2), block::WORK_STONE, "the Lighthouse stays");
    let rows = field_rows(&s);
    assert_eq!(rows.len(), 1);
    assert_washed(&rows[0], &row);
}

/// An archive arriving from outside carries no person into field 69 (a hand-made file's keys would otherwise
/// become this world's credit); Ribbon blocks stay ("A ribbon.").
#[test]
fn an_imported_archive_carries_no_person_into_field_69() {
    let mut w = World::new();
    let row = with_full_work(&mut w);
    let slot = crate::player_slot::PlayerSlot::new(0, glam::Vec3::new(0.0, 90.0, 0.0), 1.0);
    let built = save::try_build_world_save(&w, std::slice::from_ref(&slot), 42, &[], &[], None, None).unwrap();
    let own = crate::world_archive::pack_world(&WorldMeta::new("x"), &built, &w, &[]).unwrap();
    let (_, s, _) = crate::world_archive::unpack_world_for_import(&own, &mut World::new()).unwrap();
    let rows = field_rows(&s);
    assert_eq!(rows.len(), 1);
    assert_washed(&rows[0], &row);
}

/// The handover's source copy: npubs travel with the world; the home credit becomes `Someone`; `home_as` and
/// the working figures stay behind. The receiver refuses a copy that still holds a `Home`, a `home_as` or a
/// figure, and admits the neutralised one.
#[test]
fn a_handover_keeps_npubs_makes_home_someone_and_the_receiver_refuses_what_it_did_not() {
    let mut full = testing::full(PLACE, STONE_AT);
    full.home_as = None;
    let mut s = save::minimal_world_save_for_tests(1);
    s.player_y = 0.0;
    s.works = blob_of(vec![full.clone()]);
    let check = |works: Option<SavedWorksBlob>| {
        let mut n = save::minimal_world_save_for_tests(1);
        n.player_y = 0.0;
        n.works = works;
        crate::handover::checkpoint::validate_neutral_for_tests(&n)
    };
    assert!(check(s.works.clone()).is_err(), "a Home key and the working figures are refused");
    let mut bound = full.clone();
    bound.rewrite_home(&testing::npub(7));
    bound.stage_starter = None;
    bound.laid.clear();
    bound.planted.clear();
    bound.grown.clear();
    assert!(check(blob_of(vec![bound])).is_err(), "a home_as is refused");
    let mut copy = copy(&s);
    crate::handover::live::eligibility::neutralise(&mut copy, "npub1source").expect("the copy is made");
    let rows = field_rows(&copy);
    let w = &rows[0];
    assert!(w.home_as.is_none() && w.stage_starter.is_none() && w.laid.is_empty() && w.planted.is_empty() && w.grown.is_empty());
    assert!(!w.keys().iter().any(|k| matches!(k, WorkKey::Home | WorkKey::Seat(_))), "no Home and no sofa seat left");
    assert!(w.keys().contains(&&WorkKey::Someone), "it became Someone");
    assert!(w.keys().contains(&&testing::person(1)), "npubs stay");
    assert_eq!(w.ribbons, full.ribbons, "Ribbons stay, by key");
    assert_eq!(check(copy.works.clone()), Ok(()), "the receiver admits the neutral copy");
}

// ── Restore ─────────────────────────────────────────────────────────

/// M1 (the stone line) — a row whose Foundation Stone is gone is dropped at the end of every restore: the
/// server's opener, the folder opener, the autosave opener and an archive's load.
#[test]
fn restore_drops_a_work_whose_stone_is_gone() {
    let _g = WorldsRootGuard::new("works-save-reconcile");
    let mut h = fresh("w");
    with_full_work(&mut h.server.world);
    let other = testing::chosen(PlaceKey::new(4, 4), (70, Y, 70));
    h.server.world.works.pick(other).unwrap();
    h.server.try_save().unwrap();
    assert_eq!(field_rows(&saved("w")).len(), 2, "both rows are saved");
    let back = reopen("w");
    assert_eq!(rows(&back.server.world).len(), 1, "server open: the stoneless row is dropped");
    assert_eq!(rows(&back.server.world)[0].stone, STONE_AT);
    let mut w = World::new();
    save::load_world("w", &mut w).unwrap();
    assert_eq!(rows(&w).len(), 1, "native");
    let s = saved("w");
    let mut w = World::new();
    save::apply_world_save_state(&mut w, &s);
    assert!(w.works.is_empty(), "with no chunk loaded neither stone stands");
}

/// M9 — the Keep authority restore reconciles the Works once, after it has pruned the sections its checkpoint
/// does not bind: a Foundation Stone that lies only in a stale chunk file (an earlier life of a section the run
/// held live and empty) holds no Work, while a Work whose stone stands in a bound section is kept.
#[test]
fn the_keep_restore_reconciles_the_works_against_the_pruned_layout() {
    use super::authority_checkpoint::{fixture, restore, settle};
    use super::twin_run::run_to;
    let _root = WorldsRootGuard::new("works-save-keep-restore");
    let mut a = fixture("works-keep", 0);
    run_to(&mut a, 20);
    let (cx, cz) = *a.server.loaded_columns.iter().min().expect("a column is held");
    let held = (-1..=crate::world::MAX_CHUNK_Y).find(|cy| a.server.world.get_chunk(cx, *cy, cz).is_some_and(|c| !c.is_empty()));
    let held = held.expect("a section with blocks");
    // A free section where the whole Work fits the world's height (a row reaching outside it is not a field this build
    // keeps).
    let free = (0..crate::world::WORLD_HEIGHT / 16)
        .rev()
        .find(|cy| !a.server.world.has_chunk(cx, *cy, cz) && crate::works::def::fits_world(crate::works::def::LIGHTHOUSE, (0, cy * 16 + 1, 0)))
        .expect("a free section");
    a.server.world.insert_chunk(cx, free, cz, crate::chunk::Chunk::new());
    let standing = (cx * 16 + 2, held * 16 + 2, cz * 16 + 2);
    a.server.world.set_block(standing.0, standing.1, standing.2, block::WORK_STONE);
    let gone = (cx * 16 + 1, free * 16 + 1, cz * 16 + 1);
    a.server.world.works.pick(testing::chosen(PLACE, standing)).unwrap();
    a.server.world.works.pick(testing::chosen(PlaceKey::new(9, 9), gone)).unwrap();
    settle(&mut a);
    a.server.persist_authority().expect("persists");
    let persisted = save::read_world_save(&std::fs::read(world_dir("works-keep").join("world.dat")).unwrap()).unwrap();
    assert_eq!(field_rows(&persisted).len(), 2, "the persist writes both rows");
    let mut stale = crate::chunk::Chunk::new();
    stale.set(1, 1, 1, block::WORK_STONE);
    let file = world_dir("works-keep").join("chunks").join(format!("{cx}_{free}_{cz}.chunk"));
    std::fs::write(&file, crate::chunk_record::encode(&stale, None)).expect("writes the stale file");
    let bytes = a.server.checkpoint().expect("checkpoints");
    let b = restore(&a, &bytes).expect("a good root restores with a stale file under a live empty section");
    assert_eq!(b.world.get_block(gone.0, gone.1, gone.2), block::AIR, "the stale stone is gone");
    let stones: Vec<Cell> = rows(&b.world).iter().map(|w| w.stone).collect();
    assert_eq!(stones, vec![standing], "the stale stone's Work is dropped, the standing one kept");
    assert!(!b.world.defer_works_reconcile, "the deferral ends with the restore");
}

/// The incarnation — a Work row of an earlier Place is never found for a later Place at the same key.
#[test]
fn a_work_row_never_binds_to_a_later_place_at_the_same_key() {
    let mut t = Works::default();
    let at = t.pick(testing::chosen(PLACE, STONE_AT)).unwrap();
    assert_eq!(t.find(PLACE, 1, crate::works::def::LIGHTHOUSE), Some(at));
    assert_eq!(t.find(PLACE, 2, crate::works::def::LIGHTHOUSE), None, "a later incarnation is another Place");
}

/// A sleeping world (a `--no-lend` host) writes field 69 back as it loaded it; a joined client's writes none.
#[test]
fn a_sleeping_world_writes_field_69_back_and_a_joined_one_writes_none() {
    let _g = WorldsRootGuard::new("works-save-roles");
    let mut h = fresh("w");
    with_full_work(&mut h.server.world);
    h.server.try_save().unwrap();
    let field = saved("w").works;
    let asleep = open_as("w", KeepRole::Asleep);
    assert!(asleep.server.world.works.is_empty(), "nothing in play");
    asleep.server.try_save().unwrap();
    assert_eq!(saved("w").works, field, "carried back byte for byte");
    let mut joined = open_as("w", KeepRole::Off);
    assert_eq!(wsave::capture(&joined.server.world), None);
    // Even a row in its table (none is ever put there) is not a joined world's to write.
    joined.server.world.works.pick(testing::chosen(PLACE, STONE_AT)).unwrap();
    assert_eq!(wsave::capture(&joined.server.world), None, "a joined world writes no Works");
}

/// The live digest covers field 69.
#[test]
fn the_live_digest_covers_field_69() {
    let mut s = crate::server::GameServer::new(0, "works-digest".into(), 42);
    s.world.set_block(STONE_AT.0, STONE_AT.1, STONE_AT.2, block::WORK_STONE);
    let before = s.sim_digest();
    let at = s.world.works.pick(testing::chosen(PLACE, STONE_AT)).unwrap();
    let picked = s.sim_digest();
    assert_ne!(before, picked, "a Work is state");
    s.world.works.grow(at, |w| w.step = 1);
    assert_ne!(picked, s.sim_digest(), "and so is its step");
}

/// No saved field carries a number about a person: the row is destructured whole (a field added later fails to
/// compile here until it is classified), and the only identity anywhere in it is a `WorkKey`.
#[test]
fn no_saved_field_carries_a_number_about_a_person() {
    let w = testing::full(PLACE, STONE_AT);
    let SavedWork {
        // Ids, cells, ticks, days, stage and step, a size, hand counts: about the Work, never a person.
        id: _, place: _, incarnation: _, stone: _, stage: _, step: _, step_started_tick: _, started_day: _,
        finished_day: _, size: _, stage_anchor: _, last_hand_day: _, hands_ready: _, hands_used_keystones: _,
        hands_used_raise: _, raisings: _,
        // A flag about how the stage build's starter signed in (S9-4 fix round 2): yes or no, no number.
        stage_starter_proven: _,
        // Socket indexes with the local seat that set a Person Keystone there (S9-5 fix round): which seat, never a
        // count; this machine's own, dropped at every boundary and at the step's end, never shown or sent.
        socket_seats: _,
        // Keys only, or keys with a part, a day, a socket index, a cell or a ring index.
        home_as: _, stage_starter: _, sockets: _, deeds: _, thanks: _, ribbons: _, planted: _, grown: _,
        // Keys with the cells they laid (S9-4 fix round: no count any more), at most `LAID_CAP` each, a working
        // figure dropped at every boundary.
        laid,
    } = &w;
    assert!(laid.iter().all(|(_, cells)| cells.len() <= usize::from(state::LAID_CAP)));
    // The waiting spills: a cell and block counts, no person.
    let state::SavedWorks { works: _, spills } = &testing::field(vec![w.clone()]);
    for state::SavedSpill { anchor: _, lock: _ } in spills {}
}

// ── S9-2 fix round (reviews/s9-2-diff-codex.md) ─────────────────────

/// The room a table has left.
fn room(t: &Works) -> u64 {
    MAX_WORKS_BYTES - t.committed_bytes()
}

/// Review M1 — the finish releases what a raised Work no longer needs, never the room its home credit's bind
/// takes (a non-refusable write: the first verified local action on the Work). One Work raised with its home
/// credit unbound, 50 Works under way, and the room left filled with `Home` planting records and smaller
/// entries: the bind still lands, and the field still reads.
#[test]
fn a_raised_work_keeps_room_to_bind_its_home_credit() {
    let mut t = Works::default();
    let raised = t.pick(testing::full(PLACE, STONE_AT)).expect("room for the first Work");
    assert!(t.get(raised).unwrap().home_as.is_none(), "the home credit is unbound");
    // The transition under test: the Work is raised, and its bound becomes the finished one.
    assert!(t.grow(raised, |w| {
        w.stage = 2;
        w.step = 0;
        w.finished_day = Some(9);
        w.size = 1;
        w.raisings = vec![(9, 1)];
        w.socket_seats.clear();
    }));
    for i in 1..=50 {
        t.pick(testing::chosen(PlaceKey::new(i, 0), (i * 16, Y, 0))).unwrap_or_else(|_| panic!("room for Work {i}"));
    }
    assert_eq!(t.len(), 51);
    // The room left, filled: `Home` planting records on a Work under way, then entries of five bytes.
    let mut planted = 0;
    while t.append(1, |w| w.planted.push((ring_cell(w.stone, w.planted.len()), WorkKey::Home))).is_ok() {
        planted += 1;
    }
    // (About 150: 51 rows' reservations come first; the S9-5 fix round's socket seats took 24 bytes a row.)
    assert!(planted >= 140, "{planted} planting records");
    'fill: for at in 1..t.len() {
        // (A `laid` entry is counted as full from its first cell since the S9-4 fix round, so the small entries
        // are grown rows with no planter: six bytes each.)
        while t.get(at).unwrap().grown.len() < state::MAX_GROWN {
            if t.append(at, |w| w.grown.push((w.grown.len() as u16, 1, Y as i16, None))).is_err() {
                break 'fill;
            }
        }
    }
    assert!(room(&t) < 75, "{} bytes left: less than an npub's binding", room(&t));
    assert!(t.grow(raised, |w| w.rewrite_home(&testing::npub(7))), "the raised Work's home credit binds");
    assert_eq!(t.get(raised).unwrap().home_as, Some(testing::person(7)));
    assert!(t.encoded_bytes() <= t.committed_bytes() && t.committed_bytes() <= MAX_WORKS_BYTES);
    wsave::decode(&wsave::encode(&t.to_saved()).unwrap()).expect("and the field reads");
}

/// Review M2 — the table's writes refuse what the reader would discard (one rule, `state::check_row`, read by
/// both): the same Work twice in one Place's incarnation, an unknown Work, a key that is not an npub (short,
/// long, or with a bad checksum: the reservation assumes 63 bytes), a cell outside the world, and a write that
/// moves a row onto another Work's identity. Nothing refused changes the table, and what it holds always reads.
#[test]
fn the_table_refuses_a_write_the_reader_would_discard() {
    let mut t = Works::default();
    let first = t.pick(testing::chosen(PLACE, STONE_AT)).unwrap();
    assert!(t.pick(testing::chosen(PLACE, (40, Y, 40))).is_err(), "the same Work twice in one incarnation");
    let mut later = testing::chosen(PLACE, (40, Y, 40));
    later.incarnation = 2;
    let later = t.pick(later).expect("a later Place at the same key");
    let mut unknown = testing::chosen(PlaceKey::new(5, 0), (80, Y, 0));
    unknown.id = 200;
    assert!(t.pick(unknown).is_err(), "an unknown Work");
    let mut outside = testing::chosen(PlaceKey::new(6, 0), (96, Y, 0));
    outside.stone.1 = crate::world::WORLD_HEIGHT;
    assert!(t.pick(outside).is_err(), "a stone outside the world");
    let before = t.to_saved();
    let mut flipped = testing::npub(3).into_bytes();
    flipped[20] = if flipped[20] == b'q' { b'p' } else { b'q' };
    for bad in [format!("npub1{}", "q".repeat(10)), format!("npub1{}", "q".repeat(4_000)), String::from_utf8(flipped).unwrap()] {
        let key = WorkKey::Npub(bad.clone());
        let k = key.clone();
        assert!(!t.grow(first, |w| w.sockets.push((0, Setter::Person(k)))), "a setter {}", bad.len());
        let k = key.clone();
        assert!(!t.grow(first, |w| w.deeds.push((0, 0, k))), "a deed {}", bad.len());
        let k = key.clone();
        assert!(t.append(first, |w| w.ribbons.push(((1, Y, 1), k))).is_err(), "a Ribbon {}", bad.len());
        let bad = bad.clone();
        assert!(!t.grow(first, |w| w.rewrite_home(&bad)), "a home credit {}", bad.len());
    }
    assert!(!t.grow(later, |w| w.incarnation = 1), "onto the first Work's identity");
    assert!(!t.grow(first, |w| w.stage_anchor = Some((0, -1, 0))), "an anchor outside the world");
    assert!(!t.grow(first, |w| w.deeds.push((state::MAX_DEED_KIND + 1, 0, WorkKey::Home))), "an unknown deed");
    assert_eq!(t.to_saved(), before, "nothing refused changed the table");
    wsave::decode(&wsave::encode(&t.to_saved()).unwrap()).expect("what the table holds reads back");
}

/// A raised Work of the smallest kind: no person, no figure.
fn compact_raised(i: i32) -> SavedWork {
    let mut w = testing::chosen(PlaceKey::new(i, i >> 10), ((i & 1023) * 16, Y, (i >> 10) * 16));
    w.stage = 2;
    w.finished_day = Some(9);
    w.size = 1;
    w.raisings = vec![(9, 1)];
    w
}

/// Review minor (plan v2's row cap) — a field holds at most 1,024 Works, whatever its size in bytes: 1,024
/// compact raised Lighthouses read and 1,025 do not, and the table admits the 1,024th pick and refuses the next.
#[test]
fn a_field_holds_at_most_1024_works() {
    let rows = |n: i32| testing::field((0..n).map(compact_raised).collect());
    assert!(state::validate(&rows(1_024)).is_ok(), "1,024 Works");
    let over = rows(1_025);
    assert!(wsave::encode(&over).unwrap().rows.len() as u64 <= MAX_WORKS_BYTES / 2, "small in bytes");
    let err = state::validate(&over).unwrap_err();
    assert!(err.contains("1024"), "{err}");
    let mut t = Works::default();
    for i in 0..1_024 {
        t.pick(compact_raised(i)).unwrap_or_else(|_| panic!("pick {i}"));
    }
    assert!(t.pick(compact_raised(1_024)).is_err(), "the 1,025th pick");
    assert!(room(&t) > MAX_WORKS_BYTES / 2, "refused for the count, not the bytes");
}

/// Review M3 — an over-cap length is measured before the blob is copied, at every intake that reads one: the
/// native reader (its exact-body check included: the world still opens, without the field), an archive member
/// (the owner's own and an import) and the handover's exact checkpoint reader (which refuses the member: a
/// source never sends one, its `neutralise` drops a field it cannot read). An 8 MiB blob: a copy of it shows.
#[test]
fn an_over_cap_works_length_is_measured_before_the_blob_is_copied() {
    use crate::works::state::blob::take_largest_copy;
    let mut s = save::minimal_world_save_for_tests(1);
    s.player_y = 0.0;
    s.works = Some(SavedWorksBlob { rows: vec![7; 8 * 1024 * 1024] });
    let bytes = encode_world_save(&s).unwrap();
    take_largest_copy();
    let (read, damaged) = save::read_world_save_reporting(&bytes).expect("the world opens");
    assert!(!damaged, "not a damaged save");
    assert_eq!(read.works, None, "the field is dropped as it is read");
    assert_eq!(read.player_y, 0.0);
    assert!(take_largest_copy() as u64 <= MAX_WORKS_BYTES, "the native reader copied no blob past the cap");
    let packed = crate::world_archive::pack_world(&WorldMeta::new("w"), &s, &World::new(), &[]).unwrap();
    take_largest_copy();
    let (_, own, _) = crate::world_archive::unpack_world(&packed, &mut World::new()).unwrap();
    assert_eq!(own.works, None, "the owner's archive");
    let (_, imported, _) = crate::world_archive::unpack_world_for_import(&packed, &mut World::new()).unwrap();
    assert_eq!(imported.works, None, "an import");
    assert!(take_largest_copy() as u64 <= MAX_WORKS_BYTES, "the archive readers copied no blob past the cap");
    assert!(crate::handover::checkpoint::decode_world_for_tests(&bytes).is_err(), "the checkpoint reader refuses it");
    assert!(take_largest_copy() as u64 <= MAX_WORKS_BYTES, "without copying it");
    // A field within the cap still reads everywhere.
    s.works = blob_of(vec![testing::chosen(PLACE, STONE_AT)]);
    let bytes = encode_world_save(&s).unwrap();
    assert_eq!(save::read_world_save(&bytes).unwrap().works, s.works);
    wsave::neutralise(&mut s.works);
    let bytes = encode_world_save(&s).unwrap();
    assert_eq!(crate::handover::checkpoint::decode_world_for_tests(&bytes).unwrap().works, s.works);
}
