//! Tier 3 S2 step B3 (T §6.2, §7.5) — a transformation keeps its cell's author. A rubber tap, a
//! tilling, a salting and bone meal or fertiliser on a crop change a block in its cell without
//! removing it: no new placement, so the cell keeps its placed bit and its author, and the guest
//! rule (a guest may not break another player's block in a place) does not refuse them. Only a use the
//! server's own judge agrees with (`Legal` or `Drift`) is one; any other verdict keeps today's
//! behaviour (a placed block, the joiner its author), and the guest rule then treats the edit as the
//! break it may be. Each test drives a REAL `HostedServer` through the Mirror use path of
//! `use_edits.rs` (a use tag beside its edit), and asserts the block really changed, so a refused
//! edit cannot pass for "the author was kept".

use super::{mat, Rig, ABOVE, FLOOR};
use crate::authorship::AuthorKey;
use crate::block;
use crate::crafting::{Tool, ToolMaterial, ToolType};
use crate::item::{Item, MaterialId};
use crate::places::state::Member;
use crate::use_edits::{keeps_author, UseKind, Verdict};

const PK: [u8; 32] = [0x44; 32];
const SOIL_BESIDE: [i32; 3] = [42, 79, 40];
const BESIDE: [i32; 3] = [42, 80, 40];

fn me() -> AuthorKey {
    AuthorKey::Npub(crate::hosted_server::pubkey_to_npub(&nostr::Keys::new(nostr::SecretKey::from_slice(&PK).unwrap()).public_key().to_bytes()))
}

fn planter() -> AuthorKey {
    AuthorKey::Npub("npub1theplanter".into())
}

/// A Survival dedicated server with a pace, a Place founded by seat 0 beside the joiner, and the
/// joiner (a verified guest of it) standing on the pad.
fn rig(tag: &str) -> Rig {
    let mut rig = Rig::dedicated(tag);
    rig.hs.server.set_play_mode(crate::play_mode::PlayMode::Survival);
    rig.sp().verified_pubkey = Some(nostr::Keys::new(nostr::SecretKey::from_slice(&PK).unwrap()).public_key().to_bytes());
    let w = rig.world();
    w.pace = 2;
    super::super::places::place_hearth(w, (44, 80, 40), &super::super::places::FOUNDER).expect("a Place");
    rig
}

fn make_member(rig: &mut Rig) {
    let w = rig.world();
    let key = crate::places::state::PlaceKey::new(2, 2);
    w.places.places.get_mut(&key).expect("the Place").members.insert(
        me(),
        Member { joined_seq: 1, joined_lived_day: 1, last_name: String::new() },
    );
}

/// `b` at `cell`, placed by `who` (`None`: natural).
fn put(rig: &mut Rig, cell: [i32; 3], b: block::BlockId, who: Option<&AuthorKey>) {
    match who {
        Some(who) => rig.world().place_player_block_as(cell[0], cell[1], cell[2], b, Some(who)),
        None => rig.set(cell, b),
    }
}

fn author(rig: &mut Rig, cell: [i32; 3]) -> Option<AuthorKey> {
    rig.world().author_at(cell[0], cell[1], cell[2]).cloned()
}

fn placed(rig: &mut Rig, cell: [i32; 3]) -> bool {
    rig.world().is_placed(cell[0], cell[1], cell[2])
}

/// The planter bone-meals their own crop, a member bone-meals the guest planter's crop, and a guest
/// bone-meals a member's: every time the crop advances and its planter stays its author, still placed.
#[test]
fn bone_meal_on_a_guests_crop_keeps_it_the_guests() {
    let mut rig = rig("bone-meal-author");
    rig.set(FLOOR, block::TILLED_SOIL);
    rig.give(0, mat(MaterialId::Bonemeal), 8);

    // The planter, a guest of the place, on their own crop.
    put(&mut rig, ABOVE, block::WHEAT_STAGE_0, Some(&me()));
    rig.use_at(UseKind::GrowCrop, ABOVE, block::WHEAT_STAGE_2, 0);
    assert_eq!(rig.block(ABOVE), block::WHEAT_STAGE_2, "the crop grew");
    assert_eq!(author(&mut rig, ABOVE), Some(me()), "the planter stays its author");
    assert!(placed(&mut rig, ABOVE), "and it is still a placed block");

    // A member of the place, on the guest planter's crop: the author stays the planter, not the member.
    make_member(&mut rig);
    put(&mut rig, ABOVE, block::WHEAT_STAGE_0, Some(&planter()));
    rig.use_at(UseKind::GrowCrop, ABOVE, block::WHEAT_STAGE_2, 0);
    assert_eq!(rig.block(ABOVE), block::WHEAT_STAGE_2, "the crop grew");
    assert_eq!(author(&mut rig, ABOVE), Some(planter()), "the planter, not the member");
    assert!(placed(&mut rig, ABOVE));

    // A guest on a member's (the founder's) crop: bone meal is no break, so the guest rule lets it
    // through, and the founder stays its author. The control: breaking that crop is refused.
    rig.world().places.places.get_mut(&crate::places::state::PlaceKey::new(2, 2)).unwrap().members.remove(&me());
    put(&mut rig, ABOVE, block::WHEAT_STAGE_0, Some(&AuthorKey::Local(0)));
    rig.use_at(UseKind::GrowCrop, ABOVE, block::WHEAT_STAGE_2, 0);
    assert_eq!(rig.block(ABOVE), block::WHEAT_STAGE_2, "the crop grew for a guest");
    assert_eq!(author(&mut rig, ABOVE), Some(AuthorKey::Local(0)), "the founder stays its author");
    let slot = rig.c.slot;
    let harvest = crate::protocol::BlockChange { x: ABOVE[0], y: ABOVE[1], z: ABOVE[2], new_block: block::TILLED_SOIL, meta: 0 };
    assert_eq!(
        rig.hs.validate_block_edit(slot, &harvest, crate::protocol::ItemRef::Empty.to_wire(), 0),
        Err(crate::hosted_server::EditRefusal::SomeoneElsesBuild),
        "a guest's harvest of it is refused"
    );
    assert_eq!(rig.tally().use_mismatch, 0, "every use was legal");
}

/// Tilling, salting and tapping keep the cell's author and placed bit; a natural cell stays natural,
/// which is what a Sawmill and `break_yield` read.
#[test]
fn tilling_salting_and_tapping_keep_the_cells_author() {
    let mut rig = rig("transform-author");
    rig.give(0, Item::Tool(Tool::new(ToolType::Hoe, ToolMaterial::Stone)), 1);
    rig.give(1, mat(MaterialId::Salt), 4);
    rig.give(2, mat(MaterialId::Bucket), 1);
    let others = planter();

    put(&mut rig, FLOOR, block::DIRT, Some(&others));
    rig.use_at(UseKind::Till, FLOOR, block::TILLED_SOIL, 0);
    assert_eq!(rig.block(FLOOR), block::TILLED_SOIL, "tilled");
    assert_eq!((author(&mut rig, FLOOR), placed(&mut rig, FLOOR)), (Some(others.clone()), true), "tilling keeps the author");

    rig.c.hot = 1;
    put(&mut rig, SOIL_BESIDE, block::GRASS, Some(&others));
    rig.use_at(UseKind::Salt, SOIL_BESIDE, block::SALT_PATH, 0);
    assert_eq!(rig.block(SOIL_BESIDE), block::SALT_PATH, "salted");
    assert_eq!((author(&mut rig, SOIL_BESIDE), placed(&mut rig, SOIL_BESIDE)), (Some(others.clone()), true), "salting keeps it");

    rig.c.hot = 2;
    put(&mut rig, ABOVE, block::RUBBER_LOG, Some(&others));
    rig.use_at(UseKind::TapRubber, ABOVE, block::RUBBER_LOG_TAPPED, 0);
    assert_eq!(rig.block(ABOVE), block::RUBBER_LOG_TAPPED, "tapped");
    assert_eq!((author(&mut rig, ABOVE), placed(&mut rig, ABOVE)), (Some(others), true), "tapping keeps it");

    // A natural log tapped stays natural: not marked placed, and the tapper does not become its author.
    put(&mut rig, BESIDE, block::RUBBER_LOG, None);
    assert!(!placed(&mut rig, BESIDE));
    rig.use_at(UseKind::TapRubber, BESIDE, block::RUBBER_LOG_TAPPED, 0);
    assert_eq!(rig.block(BESIDE), block::RUBBER_LOG_TAPPED, "tapped");
    assert!(!placed(&mut rig, BESIDE), "a natural log a Sawmill would fell stays natural");
    assert_eq!(author(&mut rig, BESIDE), None, "and the tapper is not its author");
    assert_eq!(rig.tally().use_mismatch, 0, "every use was legal");
}

fn free_bit(rig: &mut Rig, cell: [i32; 3]) -> bool {
    rig.world().is_free_cell(cell[0], cell[1], cell[2])
}

/// Tier 3 S3 (C5b, T §6.2) — a joiner's tap changes a log in its cell without removing it, so the cell
/// keeps all three provenance bits it had: its author, its placed bit and its free bit. A natural log
/// stays natural (no author, not placed, not free: a Sawmill still fells it); another player's placed log
/// stays theirs and paid; a free log is not tapped at all (a free log yields no Rubber) and keeps its bit.
#[test]
fn a_joiners_tap_keeps_the_logs_author_and_natural_bit() {
    let mut rig = rig("tap-bits");
    rig.give(0, mat(MaterialId::Bucket), 1);
    let others = planter();

    // A natural log: tapped, and nothing about it changes but the block.
    put(&mut rig, BESIDE, block::RUBBER_LOG, None);
    assert_eq!((author(&mut rig, BESIDE), placed(&mut rig, BESIDE), free_bit(&mut rig, BESIDE)), (None, false, false), "before");
    rig.use_at(UseKind::TapRubber, BESIDE, block::RUBBER_LOG_TAPPED, 0);
    assert_eq!(rig.block(BESIDE), block::RUBBER_LOG_TAPPED, "tapped");
    assert_eq!(
        (author(&mut rig, BESIDE), placed(&mut rig, BESIDE), free_bit(&mut rig, BESIDE)),
        (None, false, false),
        "a natural log stays natural: no author, not placed, not free, whoever tapped it"
    );

    // Another player's paid log: tapped, it stays theirs, placed and paid.
    put(&mut rig, ABOVE, block::RUBBER_LOG, Some(&others));
    assert_eq!((author(&mut rig, ABOVE), placed(&mut rig, ABOVE), free_bit(&mut rig, ABOVE)), (Some(others.clone()), true, false), "before");
    rig.use_at(UseKind::TapRubber, ABOVE, block::RUBBER_LOG_TAPPED, 0);
    assert_eq!(rig.block(ABOVE), block::RUBBER_LOG_TAPPED, "tapped");
    assert_eq!(
        (author(&mut rig, ABOVE), placed(&mut rig, ABOVE), free_bit(&mut rig, ABOVE)),
        (Some(others.clone()), true, false),
        "the planter stays its author, it stays placed and it does not turn free"
    );

    // A free log: refused (no Rubber from a free cell), so the block, its author and both bits stand.
    let free_cell = [ABOVE[0], ABOVE[1], ABOVE[2] + 1];
    put(&mut rig, free_cell, block::RUBBER_LOG, Some(&others));
    rig.world().set_free_cell(free_cell[0], free_cell[1], free_cell[2]);
    rig.use_at(UseKind::TapRubber, free_cell, block::RUBBER_LOG_TAPPED, 0);
    assert_eq!(rig.block(free_cell), block::RUBBER_LOG, "a free log is not tapped");
    assert_eq!(
        (author(&mut rig, free_cell), placed(&mut rig, free_cell), free_bit(&mut rig, free_cell)),
        (Some(others), true, true),
        "and it keeps its author, its placed bit and its free bit"
    );
}

/// Tier 3 S3 (C5b, T §6.2) — a use judged `Impossible` is not a transformation. A tap tag on AIR that
/// "turns into" a tapped log lands as an ordinary placement: a placed block, the joiner its author, and
/// (the free bit's own half of the rule) NOT free: it was no claimed free placement and cost nothing the
/// server could have waived. `an_impossible_verdict_keeps_todays_placed_and_authored_block` covers the
/// placed and author halves among its other cases; this is the thin case that also asserts the bit.
#[test]
fn a_tap_tag_on_air_lands_as_a_placed_block() {
    let mut rig = rig("tap-on-air");
    rig.give(0, mat(MaterialId::Bucket), 1);
    rig.set(BESIDE, block::AIR);
    rig.use_at(UseKind::TapRubber, BESIDE, block::RUBBER_LOG_TAPPED, 0);
    assert_eq!(rig.block(BESIDE), block::RUBBER_LOG_TAPPED, "log-only: applied");
    assert!(placed(&mut rig, BESIDE), "a placed block, not a natural log a Sawmill would fell");
    assert_eq!(author(&mut rig, BESIDE), Some(me()), "the joiner its author");
    assert!(!free_bit(&mut rig, BESIDE), "and not free: a tag is no claim");
}

/// A verdict other than `Legal` or `Drift` keeps today's behaviour: the edit still lands (it is
/// log-only), as a placed block the joiner authored. Bone meal "from" a Salt in hand is `Impossible`
/// (the rule never makes it); a tap tag on air is no transformation either. A `Drift` (bone meal that
/// takes a seedling three stages: an outcome the rule makes, from a world the client saw) IS one.
#[test]
fn an_impossible_verdict_keeps_todays_placed_and_authored_block() {
    let mut rig = rig("impossible-author");
    rig.set(FLOOR, block::TILLED_SOIL);
    rig.give(0, mat(MaterialId::Bonemeal), 8);
    rig.give(1, mat(MaterialId::Salt), 4);
    rig.give(2, mat(MaterialId::Bucket), 1);

    // Drift: a natural seedling taken straight to full growth with real bone meal stays natural.
    put(&mut rig, ABOVE, block::WHEAT_STAGE_0, None);
    rig.use_at(UseKind::GrowCrop, ABOVE, block::WHEAT_STAGE_3, 0);
    assert_eq!(rig.block(ABOVE), block::WHEAT_STAGE_3, "log-only: applied");
    assert_eq!(rig.tally().use_mismatch, 1, "tallied as a drift mismatch");
    assert!(!placed(&mut rig, ABOVE), "a drift is still a transformation: the cell stays natural");
    assert_eq!(author(&mut rig, ABOVE), None);

    // Impossible: the same claim made with a Salt in hand. Applied all the same, as a placed block
    // the joiner authored (a modified client's tag never turns a cell into a natural one).
    rig.c.hot = 1;
    put(&mut rig, ABOVE, block::WHEAT_STAGE_0, None);
    rig.use_at(UseKind::GrowCrop, ABOVE, block::WHEAT_STAGE_3, 0);
    assert_eq!(rig.block(ABOVE), block::WHEAT_STAGE_3, "log-only: applied");
    assert_eq!(rig.tally().use_mismatch, 2);
    assert!(placed(&mut rig, ABOVE), "today's behaviour: a placed block");
    assert_eq!(author(&mut rig, ABOVE), Some(me()), "the joiner its author");

    // A tap tag on air that "turns into" a tapped log: placed and authored, never a natural log.
    rig.c.hot = 2;
    rig.set(BESIDE, block::AIR);
    rig.use_at(UseKind::TapRubber, BESIDE, block::RUBBER_LOG_TAPPED, 0);
    assert_eq!(rig.block(BESIDE), block::RUBBER_LOG_TAPPED, "log-only: applied");
    assert!(placed(&mut rig, BESIDE), "a placed block, not a natural log a Sawmill would fell");
    assert_eq!(author(&mut rig, BESIDE), Some(me()));

    // And the guest rule treats such an edit as the break it may be: over the founder's crop it is refused.
    put(&mut rig, ABOVE, block::WHEAT_STAGE_0, Some(&AuthorKey::Local(0)));
    rig.c.hot = 1;
    rig.use_at(UseKind::GrowCrop, ABOVE, block::WHEAT_STAGE_3, 0);
    assert_eq!(rig.block(ABOVE), block::WHEAT_STAGE_0, "refused: the founder's crop stands");
    assert_eq!(author(&mut rig, ABOVE), Some(AuthorKey::Local(0)));
}

/// `UseKind::transforms_in_place` is exactly the four kinds, and `keeps_author` needs a verdict that
/// agrees AND a cell the kind works on (review of B3): tested over every kind and every verdict, so a
/// new kind has to choose.
#[test]
fn transforms_in_place_is_exactly_tap_till_salt_and_grow_crop() {
    let mut transforming = Vec::new();
    for kind in UseKind::ALL {
        if kind.transforms_in_place() {
            transforming.push(kind);
        }
        // An input and its output for the kind (any for a kind that transforms nothing).
        let (old, new) = match kind {
            UseKind::Till => (block::DIRT, block::TILLED_SOIL),
            UseKind::Salt => (block::GRASS, block::SALT_PATH),
            UseKind::TapRubber => (block::RUBBER_LOG, block::RUBBER_LOG_TAPPED),
            UseKind::GrowCrop => (block::WHEAT_STAGE_0, block::WHEAT_STAGE_1),
            _ => (block::AIR, block::STONE),
        };
        for verdict in [Verdict::Legal, Verdict::Drift, Verdict::Impossible, Verdict::Unexplained] {
            let expected = kind.transforms_in_place() && matches!(verdict, Verdict::Legal | Verdict::Drift);
            assert_eq!(keeps_author(kind, verdict, old, new), expected, "{kind:?} judged {verdict:?}");
            // A cell the kind does not work on, or an output it does not make, is never a transformation.
            assert!(!keeps_author(kind, verdict, block::STONE, new), "{kind:?} over stone");
            assert!(!keeps_author(kind, verdict, old, block::STONE), "{kind:?} into stone");
        }
    }
    assert_eq!(transforming, vec![UseKind::GrowCrop, UseKind::Salt, UseKind::TapRubber, UseKind::Till]);
}

/// Review of B3 — a `Drift` verdict only says the kind could explain the new block from some world,
/// so it must not exempt an edit from the guest rule on its own: a tag has to ride a cell the kind
/// works on. A Mirror guest sending `STONE -> SALT_PATH` with a Salt tag over the founder's stone, a
/// tap tag over it, a crop accelerator that changes the species or replaces a non-crop: each is judged
/// an ordinary edit and refused (the founder's block stands, its author kept). The genuine
/// transformations of the same cells, by the same guest, still go through.
#[test]
fn a_tag_over_a_block_its_kind_does_not_work_on_is_no_transformation() {
    let mut rig = rig("drift-no-exemption");
    rig.set(FLOOR, block::TILLED_SOIL);
    rig.give(0, mat(MaterialId::Salt), 8);
    rig.give(1, mat(MaterialId::Bonemeal), 8);
    rig.give(2, mat(MaterialId::Bucket), 1);
    rig.give(3, Item::Tool(Tool::new(ToolType::Hoe, ToolMaterial::Stone)), 1);
    let founder = AuthorKey::Local(0);

    // Salt over the founder's stone.
    put(&mut rig, ABOVE, block::STONE, Some(&founder));
    rig.use_at(UseKind::Salt, ABOVE, block::SALT_PATH, 0);
    assert_eq!(rig.block(ABOVE), block::STONE, "salt over a member's stone is refused");
    assert_eq!(author(&mut rig, ABOVE), Some(founder.clone()));

    // A tap over the founder's stone, and a tilling of it.
    rig.c.hot = 2;
    rig.use_at(UseKind::TapRubber, ABOVE, block::RUBBER_LOG_TAPPED, 0);
    assert_eq!(rig.block(ABOVE), block::STONE, "a tap tag over stone is refused");
    rig.c.hot = 3;
    rig.use_at(UseKind::Till, ABOVE, block::TILLED_SOIL, 0);
    assert_eq!(rig.block(ABOVE), block::STONE, "a tilling tag over stone is refused");

    // Bone meal that changes the founder's crop species, and bone meal over a non-crop.
    rig.c.hot = 1;
    put(&mut rig, ABOVE, block::WHEAT_STAGE_0, Some(&founder));
    rig.use_at(UseKind::GrowCrop, ABOVE, block::CARROT_STAGE_1, 0);
    assert_eq!(rig.block(ABOVE), block::WHEAT_STAGE_0, "a different species is refused");
    put(&mut rig, ABOVE, block::STONE, Some(&founder));
    rig.use_at(UseKind::GrowCrop, ABOVE, block::WHEAT_STAGE_1, 0);
    assert_eq!(rig.block(ABOVE), block::STONE, "bone meal over a non-crop is refused");
    assert_eq!(author(&mut rig, ABOVE), Some(founder.clone()), "the founder stays the author of every refused cell");

    // The control: the genuine salting of the founder's grass, and a stage on the same crop, go through.
    rig.c.hot = 0;
    put(&mut rig, SOIL_BESIDE, block::GRASS, Some(&founder));
    rig.use_at(UseKind::Salt, SOIL_BESIDE, block::SALT_PATH, 0);
    assert_eq!(rig.block(SOIL_BESIDE), block::SALT_PATH, "a real salting is no break");
    rig.c.hot = 1;
    put(&mut rig, ABOVE, block::WHEAT_STAGE_0, Some(&founder));
    rig.use_at(UseKind::GrowCrop, ABOVE, block::WHEAT_STAGE_1, 0);
    assert_eq!(rig.block(ABOVE), block::WHEAT_STAGE_1, "a real stage on the same crop is no break");
    assert_eq!(author(&mut rig, ABOVE), Some(founder), "and the founder stays its author");
}

/// Tier 3 S2 (T §7.2) — bone meal, tilling, salting and tapping a guest's cell are transformations:
/// they call neither `note_cleared` nor `note_author`, whoever makes them. A member's use leaves the
/// guest's seen-set membership as it was and marks nothing kept.
#[test]
fn a_transformation_of_a_guests_cell_keeps_its_seen_set_membership_and_earns_no_kept_credit() {
    use crate::places::standing::{note_author, DeedKind};
    let mut rig = rig("transform-seen");
    make_member(&mut rig);
    rig.set(FLOOR, block::TILLED_SOIL);
    rig.give(0, mat(MaterialId::Bonemeal), 8);
    rig.give(1, mat(MaterialId::Salt), 4);
    rig.give(2, Item::Tool(Tool::new(ToolType::Hoe, ToolMaterial::Stone)), 1);
    rig.give(3, mat(MaterialId::Bucket), 1);
    let guest = planter();
    let state = |rig: &mut Rig, cell: [i32; 3], kind: DeedKind| {
        let row = rig.world().places.places[&crate::places::state::PlaceKey::new(2, 2)].pending.get(&planter()).cloned();
        row.map(|r| (r.seen.contains(kind, (cell[0], cell[1], cell[2])), r.seen.is_kept(kind, (cell[0], cell[1], cell[2]))))
    };
    let seen = |rig: &mut Rig, cell: [i32; 3], b: block::BlockId, kind: DeedKind| {
        put(rig, cell, b, Some(&guest));
        note_author(rig.world(), (cell[0], cell[1], cell[2]), &guest, "Pia", false);
        assert_eq!(state(rig, cell, kind), Some((true, false)), "seen before the use");
    };

    // Bone meal on the guest's crop.
    seen(&mut rig, ABOVE, block::WHEAT_STAGE_0, DeedKind::Tended);
    rig.use_at(UseKind::GrowCrop, ABOVE, block::WHEAT_STAGE_2, 0);
    assert_eq!(rig.block(ABOVE), block::WHEAT_STAGE_2, "the crop grew");
    assert_eq!(state(&mut rig, ABOVE, DeedKind::Tended), Some((true, false)), "bone meal: still seen, not kept");

    // Tilling.
    rig.c.hot = 2;
    seen(&mut rig, FLOOR, block::DIRT, DeedKind::Built);
    rig.use_at(UseKind::Till, FLOOR, block::TILLED_SOIL, 0);
    assert_eq!(rig.block(FLOOR), block::TILLED_SOIL, "tilled");
    assert_eq!(state(&mut rig, FLOOR, DeedKind::Built), Some((true, false)), "tilling: still seen, not kept");

    // Salting.
    rig.c.hot = 1;
    seen(&mut rig, SOIL_BESIDE, block::GRASS, DeedKind::Built);
    rig.use_at(UseKind::Salt, SOIL_BESIDE, block::SALT_PATH, 0);
    assert_eq!(rig.block(SOIL_BESIDE), block::SALT_PATH, "salted");
    assert_eq!(state(&mut rig, SOIL_BESIDE, DeedKind::Built), Some((true, false)), "salting: still seen, not kept");

    // Tapping.
    rig.c.hot = 3;
    seen(&mut rig, BESIDE, block::RUBBER_LOG, DeedKind::Built);
    rig.use_at(UseKind::TapRubber, BESIDE, block::RUBBER_LOG_TAPPED, 0);
    assert_eq!(rig.block(BESIDE), block::RUBBER_LOG_TAPPED, "tapped");
    assert_eq!(state(&mut rig, BESIDE, DeedKind::Built), Some((true, false)), "tapping: still seen, not kept");
    assert_eq!(rig.tally().use_mismatch, 0, "every use was legal");
}

// ─── Tier 3 S2 (T §7.2, review of B4a): only a paid placement or a planting earns ───────────────────────

/// The guest joiner's pending row in the Place beside it, if it has one.
fn deed_row(rig: &mut Rig) -> Option<crate::places::state::Pending> {
    rig.world().places.places[&crate::places::state::PlaceKey::new(2, 2)].pending.get(&me()).cloned()
}

fn seen_as(rig: &mut Rig, cell: [i32; 3], kind: crate::places::standing::DeedKind) -> bool {
    deed_row(rig).is_some_and(|r| r.seen.contains(kind, (cell[0], cell[1], cell[2])))
}

/// A plain placement as the client sends it: one block taken from the selected slot, then the edit and the
/// hand it was made with (no use tag).
fn place_at(rig: &mut Rig, cell: [i32; 3], b: block::BlockId) {
    let hot = rig.c.hot;
    if rig.c.inv.hotbar_slot(hot).is_some() {
        assert_eq!(rig.c.inv.take_placeable_from_hotbar(hot), Some(b), "the arm takes one");
    }
    let (slot, (kind, id)) = rig.hand_now();
    let edit = crate::protocol::BlockChange { x: cell[0], y: cell[1], z: cell[2], new_block: b, meta: 0 };
    rig.send_input(vec![edit], vec![(slot as u8, kind, id, crate::hands::Hand::Main)], vec![]);
    rig.tick();
}

/// A Mirror guest's deed hook runs only from the settlement's own decision. Writes that place no paid block
/// and plant nothing land and are authored as ever, but make no row and fill no seen set: bone meal that
/// grows tall grass, a bucket emptied, a placement the server's copy of the hand did not pay for, a crop
/// written with no tag. A paid placement and a tagged sowing do (the seen set reads Built and Tended).
#[test]
fn a_mirror_guests_paid_placement_and_tagged_sowing_earn_and_nothing_else_does() {
    use crate::places::standing::DeedKind;
    let mut rig = rig("deed-paid");
    let (stone_at, floor2) = ([40, 80, 40], [40, 79, 40]);
    rig.set(floor2, block::STONE);

    // Bone meal on grass: tall grass grows, no row.
    rig.set(FLOOR, block::GRASS);
    rig.give(0, mat(MaterialId::Bonemeal), 4);
    rig.use_at(UseKind::GrowGrass, ABOVE, block::TALL_GRASS, 0);
    assert_eq!(rig.block(ABOVE), block::TALL_GRASS, "the tall grass grew");
    assert_eq!(author(&mut rig, ABOVE), Some(me()), "authored as today");
    assert!(deed_row(&mut rig).is_none(), "bone meal on grass makes no row");

    // An emptied bucket: water lands, no row.
    rig.give(1, mat(MaterialId::WaterBucket), 1);
    rig.c.hot = 1;
    rig.use_at(UseKind::BucketEmpty, BESIDE, block::WATER, 0);
    assert_eq!(rig.block(BESIDE), block::WATER, "the water landed");
    assert!(deed_row(&mut rig).is_none(), "an emptied bucket makes no row");

    // A placement the server's copy of the hand did not pay for (the hand holds nothing there): it lands.
    rig.c.hot = 2;
    place_at(&mut rig, stone_at, block::STONE);
    assert_eq!(rig.block(stone_at), block::STONE, "the unpaid placement lands");
    assert_eq!(author(&mut rig, stone_at), Some(me()), "authored as today");
    assert!(deed_row(&mut rig).is_none(), "but paid for nothing: no row");

    // A crop written with no tag at all: no row either.
    rig.set(FLOOR, block::TILLED_SOIL);
    rig.set(ABOVE, block::AIR);
    rig.c.hot = 2;
    place_at(&mut rig, ABOVE, block::WHEAT_STAGE_0);
    assert_eq!(rig.block(ABOVE), block::WHEAT_STAGE_0, "the untagged crop lands");
    assert!(deed_row(&mut rig).is_none(), "an untagged write plants nothing: no row");

    // A paid placement: the copy's hand held stones and the check took one.
    rig.set(stone_at, block::AIR);
    rig.give(3, Item::Block(block::STONE), 4);
    rig.c.hot = 3;
    place_at(&mut rig, stone_at, block::STONE);
    assert_eq!(rig.tally().matched, 1, "the placement check took an item");
    assert_eq!(rig.block(stone_at), block::STONE);
    assert!(seen_as(&mut rig, stone_at, DeedKind::Built), "a paid placement makes its row and is seen");

    // A tagged sowing the copy paid a seed for.
    rig.set(ABOVE, block::AIR);
    rig.give(4, mat(MaterialId::WheatSeeds), 2);
    rig.c.hot = 4;
    rig.use_at(UseKind::Sow, ABOVE, block::WHEAT_STAGE_0, 0);
    assert_eq!(rig.block(ABOVE), block::WHEAT_STAGE_0, "sown");
    assert!(seen_as(&mut rig, ABOVE, DeedKind::Tended), "a tagged sowing is seen as Tended");
    assert!(!seen_as(&mut rig, BESIDE, DeedKind::Built) && !seen_as(&mut rig, ABOVE, DeedKind::Built), "and nothing else was");
}

/// A door's two halves as the game sends them (the bottom a plain placement that pays for the door, the top a
/// `DoorUpper` use that costs nothing): both are authored and seen, so the pair counts as two blocks.
#[test]
fn a_mirror_guests_paid_door_authors_and_sees_both_halves() {
    use crate::places::standing::DeedKind;
    let mut rig = rig("deed-door");
    rig.give(0, Item::Block(block::OAK_DOOR), 2);
    let top = [ABOVE[0], ABOVE[1] + 1, ABOVE[2]];
    assert_eq!(rig.c.inv.take_placeable_from_hotbar(0), Some(block::OAK_DOOR));
    let (slot, (kind, id)) = rig.hand_now();
    let bottom = crate::protocol::BlockChange { x: ABOVE[0], y: ABOVE[1], z: ABOVE[2], new_block: block::OAK_DOOR, meta: 0 };
    let upper = crate::protocol::BlockChange { x: top[0], y: top[1], z: top[2], new_block: block::OAK_DOOR, meta: crate::use_edits::door_top_meta(0) };
    let tag = crate::use_edits::tag(UseKind::DoorUpper, top, 0, crate::hands::Hand::Main, None);
    let hand = (slot as u8, kind, id, crate::hands::Hand::Main);
    rig.send_input(vec![bottom, upper], vec![hand, hand], vec![tag]);
    rig.tick();
    for cell in [ABOVE, top] {
        assert_eq!(rig.block(cell), block::OAK_DOOR, "{cell:?} landed");
        assert_eq!(author(&mut rig, cell), Some(me()), "{cell:?} is the guest's");
        assert!(seen_as(&mut rig, cell, DeedKind::Built), "{cell:?} is seen");
    }
}

/// A door's top half costs nothing itself, so it earns only through its bottom half's payment (T §7.2, review of the
/// B4 fix steps). Control one: the bottom is placed from a slot the server's copy holds nothing in (the client has the
/// door, the copy does not): both halves land and are authored, and neither is seen. Control two: a top half over
/// another player's lone door bottom lands and is authored, and is not seen.
#[test]
fn a_door_top_half_earns_only_through_a_paid_bottom() {
    use crate::places::standing::DeedKind;
    let top = [ABOVE[0], ABOVE[1] + 1, ABOVE[2]];
    let upper = crate::protocol::BlockChange { x: top[0], y: top[1], z: top[2], new_block: block::OAK_DOOR, meta: crate::use_edits::door_top_meta(0) };
    let tag = crate::use_edits::tag(UseKind::DoorUpper, top, 0, crate::hands::Hand::Main, None);

    // The unpaid bottom: the door is in the client's bag only.
    let mut rig = rig("deed-door-unpaid");
    rig.c.inv.set_slot(0, Some(crate::item::ItemStack { item: Item::Block(block::OAK_DOOR), count: 2 }));
    assert_eq!(rig.c.inv.take_placeable_from_hotbar(0), Some(block::OAK_DOOR));
    let (slot, (kind, id)) = rig.hand_now();
    let bottom = crate::protocol::BlockChange { x: ABOVE[0], y: ABOVE[1], z: ABOVE[2], new_block: block::OAK_DOOR, meta: 0 };
    let hand = (slot as u8, kind, id, crate::hands::Hand::Main);
    rig.send_input(vec![bottom, upper.clone()], vec![hand, hand], vec![tag.clone()]);
    rig.tick();
    for cell in [ABOVE, top] {
        assert_eq!(rig.block(cell), block::OAK_DOOR, "{cell:?} landed");
        assert_eq!(author(&mut rig, cell), Some(me()), "{cell:?} is authored as today");
        assert!(!seen_as(&mut rig, cell, DeedKind::Built), "{cell:?} is not seen: the bottom paid nothing");
    }
    assert!(deed_row(&mut rig).is_none(), "an unpaid door makes no row");
    assert_eq!(rig.tally().matched, 0, "the copy's slot paid nothing");

    // Another player's lone bottom: the guest's top half over it.
    let mut rig = rig_with_door_bottom("deed-door-others");
    let (slot, (kind, id)) = rig.hand_now();
    rig.send_input(vec![upper], vec![(slot as u8, kind, id, crate::hands::Hand::Main)], vec![tag]);
    rig.tick();
    assert_eq!(rig.block(top), block::OAK_DOOR, "the top half landed");
    assert_eq!(author(&mut rig, top), Some(me()), "authored as today");
    assert!(!seen_as(&mut rig, top, DeedKind::Built), "but earns nothing over someone else's bottom");
    assert!(deed_row(&mut rig).is_none(), "and makes no row");
}

fn rig_with_door_bottom(tag: &str) -> Rig {
    let mut rig = rig(tag);
    put(&mut rig, ABOVE, block::OAK_DOOR, Some(&planter()));
    rig
}

/// Review of C3f — the free rule for a door's top half reads the cell below only for an explained
/// `DoorUpper`. A Mirror `HangPrint` (any other write) in the cell above a free plank is no door top:
/// it is not stamped free: it carries no free bit (which is what makes `break_yield` give nothing) and it
/// earns its deed row as a paid hang does (a free placement makes none). The break itself is not driven: a
/// hung print returns its Plan through the print's own path, not `break_yield`, so the bit and the deed are
/// what the guard decides. It fails if the kind guard is removed.
#[test]
fn a_mirror_hung_print_above_a_free_plank_is_not_a_door_top_and_is_not_stamped_free() {
    use crate::places::standing::DeedKind;
    let mut rig = rig("deed-hang-free-below");
    // A plank the host's seat placed free sits under the print's cell.
    rig.world().place_player_block_as_deciding(FLOOR[0], FLOOR[1], FLOOR[2], block::OAK_PLANKS, None, true);
    assert!(rig.world().is_free_cell(FLOOR[0], FLOOR[1], FLOOR[2]), "control: the plank below is free");
    rig.set([ABOVE[0] + 1, ABOVE[1], ABOVE[2]], block::STONE);
    let plan = super::developed_plan("Hung");
    rig.c.inv.set_slot(0, Some(crate::item::ItemStack { item: Item::Plan(Box::new(plan.clone())), count: 1 }));
    rig.sp().inventory.set_slot(0, Some(crate::item::ItemStack { item: super::placeholder_of(&plan), count: 1 }));
    rig.use_at(UseKind::HangPrint, ABOVE, block::CYANOTYPE_PRINT, 0);
    assert_eq!(rig.block(ABOVE), block::CYANOTYPE_PRINT, "the print is hung");
    assert_eq!(rig.tally().use_mirrored, 1, "as a mirrored use, never refused");
    assert!(!rig.world().is_free_cell(ABOVE[0], ABOVE[1], ABOVE[2]), "it takes no free bit from the plank below");
    assert!(seen_as(&mut rig, ABOVE, DeedKind::Built), "and its deed is made as normal");
}

/// [D] (S3, review of C3b, 2026-11-18): the free rule for a door's top half needs the tag to be EXPLAINED as a door top
/// (`explained()`), not only the kind. An ORDINARY placement of a stone that carries a `DoorUpper` tag, in the cell
/// above a free plank, is a use the judge cannot explain: it is classified as an ordinary edit, so it is paid
/// (the placement check takes the stone from the copy's hand) and it takes no free bit from the plank below.
/// It fails if the `explained()` condition is removed (the stone would be stamped free and cost nothing).
#[test]
fn an_unexplained_door_upper_tag_on_an_ordinary_placement_above_a_free_plank_is_paid() {
    let mut rig = rig("deed-door-unexplained");
    rig.world().place_player_block_as_deciding(FLOOR[0], FLOOR[1], FLOOR[2], block::OAK_PLANKS, None, true);
    assert!(rig.world().is_free_cell(FLOOR[0], FLOOR[1], FLOOR[2]), "control: the plank below is free");
    rig.give(0, Item::Block(block::STONE), 2);
    assert_eq!(rig.c.inv.take_placeable_from_hotbar(0), Some(block::STONE));
    let (slot, (kind, id)) = rig.hand_now();
    let stone = crate::protocol::BlockChange { x: ABOVE[0], y: ABOVE[1], z: ABOVE[2], new_block: block::STONE, meta: 0 };
    let tag = crate::use_edits::tag(UseKind::DoorUpper, ABOVE, 0, crate::hands::Hand::Main, None);
    rig.send_input(vec![stone], vec![(slot as u8, kind, id, crate::hands::Hand::Main)], vec![tag]);
    rig.tick();
    assert_eq!(rig.block(ABOVE), block::STONE, "the stone landed");
    assert!(!rig.world().is_free_cell(ABOVE[0], ABOVE[1], ABOVE[2]), "it takes no free bit from the plank below");
    assert_eq!(rig.tally().matched, 1, "the placement check took its stone: it was paid");
    // [D] (S3, review of C3c, 2026-11-19) item 14: and it took it from the SERVER's copy of the hand: the stack
    // there fell from two stones to one (a tally with no decrement would still read `Matched`).
    let held = rig.sp().inventory.slot(0).cloned().expect("the server still holds a stone");
    assert_eq!((held.item, held.count), (Item::Block(block::STONE), 1), "the server's held stack fell from two stones to one");
}
