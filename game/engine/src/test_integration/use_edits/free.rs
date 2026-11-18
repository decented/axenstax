//! Tier 3 S3 step C3 (T §6.2) — a Mirror joiner and a free log. The cell was placed free by the host's
//! own seat (a lending host: its world is the authority's); the joiner's client holds no free bits, so
//! it predicts the tap, and the server refuses it before anything is made or taken. Driven through the
//! real `HostedServer` Mirror use path of `use_edits.rs`.

use super::{fill_client_bag, mat, units, Rig, ABOVE};
use crate::authorship::AuthorKey;
use crate::block;
use crate::item::MaterialId;
use crate::places::free_here;
use crate::places::state::{PlaceKey, RungState, FULL};
use crate::use_edits::UseKind;

const FOUNDER: AuthorKey = AuthorKey::Local(0);

/// A lending host in Survival with a pace and a Place whose three material rungs are plentiful and
/// alive, and a free rubber log at `ABOVE` that the host's own seat placed.
fn rig_with_free_log(tag: &str) -> Rig {
    let mut rig = Rig::lent(tag);
    rig.hs.server.set_play_mode(crate::play_mode::PlayMode::Survival);
    let w = rig.world();
    w.pace = 2;
    super::super::places::place_hearth(w, (44, 80, 40), &FOUNDER).expect("a Place");
    let p = w.places.places.get_mut(&PlaceKey::new(2, 2)).expect("the Place");
    p.life_known = true;
    p.life = 1000;
    for r in 0..3 {
        p.rungs[r] = RungState { progress: FULL, plentiful: true };
    }
    // The host's seat places it: the decision first, then the writer (what `GameState` runs).
    assert!(free_here(w, (ABOVE[0], ABOVE[1], ABOVE[2]), block::RUBBER_LOG), "free here");
    w.place_player_block_as_deciding(ABOVE[0], ABOVE[1], ABOVE[2], block::RUBBER_LOG, Some(&FOUNDER), true);
    assert!(w.is_free_cell(ABOVE[0], ABOVE[1], ABOVE[2]));
    rig
}

/// The joiner taps the host's free log, with its bag open and then full: refused, told, undone from its
/// own record; the copy gets no Rubber; and the believed-unfit path (the product that did not fit the
/// full bag) spawns nothing.
#[test]
fn a_mirror_joiners_tap_on_a_free_log_is_refused_and_undone() {
    for full_bag in [false, true] {
        let mut rig = rig_with_free_log(if full_bag { "free-tap-full" } else { "free-tap" });
        rig.give(0, mat(MaterialId::Bucket), 1);
        if full_bag {
            fill_client_bag(&mut rig, 1);
        }
        rig.use_at(UseKind::TapRubber, ABOVE, block::RUBBER_LOG_TAPPED, 0);
        rig.tick();
        let who = if full_bag { "a full bag" } else { "an open bag" };
        assert_eq!(rig.block(ABOVE), block::RUBBER_LOG, "{who}: never tapped on the server");
        assert!(rig.world().tapped_rubber_logs.is_empty(), "{who}: no cooldown entry");
        assert!(rig.world().is_free_cell(ABOVE[0], ABOVE[1], ABOVE[2]), "{who}: still free");
        assert_eq!(rig.c.refused.len(), 1, "{who}: told");
        assert_eq!(rig.c.undone, 1, "{who}: undone from the client's own record");
        assert_eq!(units(&rig.c.inv, &mat(MaterialId::Rubber)), 0, "{who}: the client got no Rubber");
        assert_eq!(units(&rig.sp().inventory, &mat(MaterialId::Rubber)), 0, "{who}: nor the copy");
        assert!(rig.ground_items().is_empty(), "{who}: the believed-unfit path spawned nothing");
        let t = rig.tally();
        assert_eq!((t.use_edit_refused, t.use_mirrored, t.use_unfit_believed), (1, 0, 0), "{who}");
    }
}

/// The control: the same log placed paid is tapped and mirrored as ever, so the refusal above is the
/// free bit's and nothing else's.
#[test]
fn a_mirror_joiners_tap_on_a_paid_log_still_works_in_the_same_place() {
    let mut rig = rig_with_free_log("paid-tap");
    rig.world().clear_free_cell(ABOVE[0], ABOVE[1], ABOVE[2]);
    rig.give(0, mat(MaterialId::Bucket), 1);
    rig.use_at(UseKind::TapRubber, ABOVE, block::RUBBER_LOG_TAPPED, 0);
    assert_eq!(rig.block(ABOVE), block::RUBBER_LOG_TAPPED);
    assert!(rig.c.refused.is_empty());
}
