//! Places in a save (Tier 3 spec §11.2): `WorldSave` field 64, `places`.
//!
//! The pure layout and its row validation live in `places::saved`; this is the
//! glue to `World`: what a save captures and when the field is present, what a
//! restore puts back (the Shelf day baselines onto Commons Shelf cells only),
//! and the two identity rules, world export and a handover's transfer copy.
//! An invalid row is a warned drop, never a refusal.

use crate::authorship::AuthorKey;
use crate::block;
use crate::places::saved::{SavedPlaces, SavedShelfDay};
use crate::places::state::Places;
use crate::save::WorldSave;
use crate::shelf::{DayMark, FILL_MAX};
use crate::world::World;

/// The saved form of `world`'s Places state whether or not a save would write
/// it: the table at its pace with every Commons Shelf's day baseline joined in
/// (`World::shelf_days` is where the shelf rule keeps them), sorted by cell. The
/// keg lighters are written only where the pace is not 0 (T §7.5, §11.2).
pub fn saved_form(world: &World) -> SavedPlaces {
    let mut saved = world.places.to_saved(world.pace);
    let mut days: Vec<SavedShelfDay> = world
        .shelf_days
        .iter()
        .map(|(&cell, m)| SavedShelfDay { cell, day: m.day, start_fill: m.start_fill })
        .collect();
    days.sort_unstable_by_key(|d| d.cell);
    saved.shelf_days = days;
    if world.pace == 0 {
        saved.lighters.clear();
    }
    saved
}

/// Field 64 of a save of `world` (T §11.2, "Present when it matters"): `Some`
/// whenever the pace is not 0 (it carries the pace, even with no Place yet) and
/// whenever `places`, `machines` or `crews` holds a row, whatever the pace. `shelf_days`
/// alone never makes it present: in a world with no carrier the baselines stay
/// runtime only, as built.
pub fn capture(world: &World) -> Option<SavedPlaces> {
    let saved = saved_form(world);
    (saved.pace != 0 || !saved.places.is_empty() || !saved.machines.is_empty() || !saved.crews.is_empty())
        .then_some(saved)
}

/// Put a save's Places state back on `world`, after its chunks are in. A save
/// with no field leaves the table empty. The world's pace is the meta's, never
/// this field's (the field's copy only rebuilds a torn meta, `save::recovered_meta`).
/// A Shelf baseline is restored only onto a cell that holds a Commons Shelf, with a
/// fill a Shelf can have; any other row is dropped with a warning.
pub fn restore(world: &mut World, save: &WorldSave) {
    world.places = Places::default();
    world.bloomery_feed.clear();
    if let Some(mut saved) = save.places.clone() {
        // Tier 3 S7 (T §8, §11.2) — a crew row stays only beside its own Survival, non-commission anchor
        // (restored before this), once; the table never sees a dropped row. One bounded warning.
        let dropped = crate::places::crews::filter_restored(&mut saved.crews, &world.construction_anchors);
        crate::places::crews::warn(&dropped);
        let (mut places, _pace) = Places::from_saved(saved);
        for (cell, day) in std::mem::take(&mut places.shelf_days) {
            if day.start_fill > FILL_MAX || world.get_block(cell.0, cell.1, cell.2) != block::COMMONS_SHELF {
                log::warn!("places: dropped a shelf baseline at {cell:?}: no Commons Shelf stands there");
                continue;
            }
            world.shelf_days.insert(cell, DayMark { day: day.day, start_fill: day.start_fill });
        }
        world.places = places;
    }
    // Interrupted saves (T §11.2): every saved chunk file has been read before a record is applied
    // (native load, autosave, a server's or a Keep's open, the archive unpack the web build uses), so
    // a Hearth the record names that a later chunk write broke is gone: its Place is Removed on the
    // record's lived day (a village's `hearth` becomes `None`), and a keg-lighter row whose keg does
    // not burn is dropped. A cell whose chunk column is not in memory has no chunk file, so it
    // regenerates from worldgen, which places neither: it counts as missing here (the ordinary
    // Places step's sweep keeps its unloaded-column guard). After a whole save both find nothing.
    crate::places_phase::sweep_hearths(world, crate::places_phase::SweepScope::AfterRestore);
    crate::places_phase::sweep_lighters(world, crate::places_phase::SweepScope::AfterRestore);
    // Tier 3 S3 (T §5.6, §11.2): the Works records, in the same restore, after chunks and devices are
    // in, and even for a save with no places field (a Works block with no record gets a fresh one).
    // Tier 3 S8a: with the counter the world carries on from (0 when the save has no valid clock), so a
    // Gas Works charge stamped ahead of it is cleared.
    crate::places::works::restore(world, save.clock().map_or(0, |clock| clock.tick_counter));
}

/// World export (T §11.2, "Identity"): every founder `None`, and the members,
/// the pending rows and the keg lighters emptied. The turn state, incarnations,
/// baselines, machine records and `crews` name nobody and stay.
pub fn scrub_for_export(places: &mut Option<SavedPlaces>) {
    let Some(saved) = places else { return };
    for place in &mut saved.places {
        place.founder = None;
        place.members.clear();
        place.pending.clear();
    }
    saved.lighters.clear();
}

/// What a handover's transfer copy cannot carry: a split-screen seat's key.
#[derive(Debug, PartialEq, Eq)]
pub struct SplitScreenSeat;

fn map_seat(key: &mut AuthorKey, source_npub: &str) -> Result<(), SplitScreenSeat> {
    match key {
        AuthorKey::Local(0) => *key = AuthorKey::Npub(source_npub.to_string()),
        AuthorKey::Local(_) => return Err(SplitScreenSeat),
        AuthorKey::Npub(_) => {}
    }
    Ok(())
}

/// A handover's transfer copy (T §11.2): the founder, member, pending and lighter
/// keys of the source's seat 0 become the source's npub, as
/// `SavedAuthorship::neutralise` does; a key of any other seat (split-screen) is
/// refused, as there is no proven identity to carry it. Rows are put back in
/// canonical order, a row made equal to another by the mapping kept once (the
/// earlier joiner's).
pub fn neutralise(places: &mut Option<SavedPlaces>, source_npub: &str) -> Result<(), SplitScreenSeat> {
    let Some(saved) = places else { return Ok(()) };
    for place in &mut saved.places {
        if let Some(founder) = &mut place.founder {
            map_seat(founder, source_npub)?;
        }
        for m in &mut place.members {
            map_seat(&mut m.key, source_npub)?;
        }
        for q in &mut place.pending {
            map_seat(&mut q.key, source_npub)?;
        }
        place.members.sort_by(|a, b| (&a.key, a.joined_lived_day).cmp(&(&b.key, b.joined_lived_day)));
        place.members.dedup_by(|b, a| a.key == b.key);
        place.pending.sort_by(|a, b| a.key.cmp(&b.key));
        place.pending.dedup_by(|b, a| a.key == b.key);
    }
    for l in &mut saved.lighters {
        map_seat(&mut l.key, source_npub)?;
    }
    Ok(())
}

/// Does any row of the field name a seat on the machine that wrote it (an `AuthorKey::Local`)?
/// A handover's transfer copy that still does was never mapped to the source's npub, and
/// the recipient's import refuses it (`handover::checkpoint::validate_neutral`).
pub fn names_a_seat(places: &Option<SavedPlaces>) -> bool {
    let Some(saved) = places else { return false };
    let local = |k: &AuthorKey| matches!(k, AuthorKey::Local(_));
    saved.lighters.iter().any(|l| local(&l.key))
        || saved.places.iter().any(|p| {
            p.founder.as_ref().is_some_and(local)
                || p.members.iter().any(|m| local(&m.key))
                || p.pending.iter().any(|q| local(&q.key))
        })
}
