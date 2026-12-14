//! Tier 3 S9-2 — field 69 (`works`) at every boundary: the capture a save writes, the restore and its
//! reconcile, and one function per copy that leaves the owner's hands (plan §S9-2, Spec W §4.4 as built).
//!
//! | Boundary | Function | Persons | `Someone` | Ribbon rows | Working figures | Kept |
//! |---|---|---|---|---|---|---|
//! | Fork (both saves), export, archive import | [`wash`] | a `Person` setter becomes `Washed`; deeds, thanks and `home_as` go | goes | go | go (the socket seats too) | ids, place, incarnation, stone, stage, step, ticks, days, size, anchor, hands, filled sockets, raisings |
//! | Handover (source) | [`neutralise`] | an `Npub` stays; `Home` and a sofa seat become `Someone`; `home_as` goes | stays | stay, by key | go (the socket seats too) | all else |
//! | Checkpoint intake (receiver) | [`check_neutral`] (a field past the cap: the member's decode refuses it) | refuses a `Home`, a seat or a `home_as` | — | — | refuses any | — |
//!
//! Every intake measures the blob's declared length before a byte is copied (S9-2 fix round: the native reader
//! skips a field past the cap unread, `save::TailReader::works`; the blob's decoder refuses one,
//! `super::state::blob`), and a keeping world decodes it only under the cap ([`crate::bounded::decode`], no
//! trailing bytes), then checks it ([`super::state::validate`]). A field that fails any of it starts empty with
//! one warning at a load, and is dropped whole by a wash (fail closed). A sleeping world checks only the cap and
//! carries the rest back byte for byte ([`restore_rows`]).

use super::state::{SavedWorks, SavedWorksBlob, Setter, WorkKey, MAX_WORKS_BYTES};
use crate::plan_keep::KeepRole;
use crate::world::World;

/// A copy that leaves the owner: a fork (its `world.dat` and its autosave), an export, an archive import.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Boundary {
    Fork,
    Export,
    Import,
}

/// Is the field past [`MAX_WORKS_BYTES`] as a save holds it? Measured without decoding.
pub fn over_cap(blob: &Option<SavedWorksBlob>) -> bool {
    blob.as_ref().is_some_and(|b| b.rows.len() as u64 > MAX_WORKS_BYTES)
}

/// The field decoded and checked: under the cap, no trailing bytes, and [`super::state::validate`].
pub fn decode(blob: &SavedWorksBlob) -> Result<SavedWorks, String> {
    if blob.rows.len() as u64 > MAX_WORKS_BYTES {
        return Err("past the cap".into());
    }
    let saved: SavedWorks = crate::bounded::decode(&blob.rows, MAX_WORKS_BYTES, crate::bounded::Trailing::Reject)
        .map_err(|e| e.to_string())?;
    super::state::validate(&saved)?;
    Ok(saved)
}

/// A field as a save holds it (`None` when there is no Work and no lock waiting to spill).
pub fn encode(saved: &SavedWorks) -> Option<SavedWorksBlob> {
    (!saved.works.is_empty() || !saved.spills.is_empty()).then(|| SavedWorksBlob { rows: bincode::serialize(saved).expect("a Works field encodes") })
}

/// The Works' keep role on `world` (fix round, review major 1): the Plan keep's (`Off` on a joined client's world,
/// `Asleep` in both worlds of a two-world `--no-lend` host), and `Asleep` in any `--no-lend` process (owner call 2),
/// a standalone session whose Plan keep keeps included: no row is in play, nothing removes one, and a save writes
/// field 69 back as it loaded.
pub fn role(world: &World) -> KeepRole {
    match world.plan_keep.role() {
        KeepRole::Off => KeepRole::Off,
        _ if super::pick::asleep() => KeepRole::Asleep,
        keeps => keeps,
    }
}

/// Field 69 of a save of `world`: a keeping world writes its Works (`None` when it has none); a sleeping
/// world writes back what it loaded; a joined client's world writes none.
pub fn capture(world: &World) -> Option<SavedWorksBlob> {
    match (role(world), &world.works.carried) {
        (KeepRole::Off, _) => None,
        (KeepRole::Asleep, Some(carried)) => carried.clone(),
        _ => encode(&world.works.to_saved()),
    }
}

/// Put a save's Works back on `world`, by its keep role (plan §S9-2, M9: right after the Places, reading no
/// block). A field past the cap, that does not decode or that fails the check starts empty, with one warning.
pub fn restore_rows(world: &mut World, save: &crate::save::WorldSave) {
    world.works.clear();
    if over_cap(&save.works) {
        log::warn!("works: the saved field is past the {MAX_WORKS_BYTES}-byte cap; it starts empty");
        return;
    }
    match role(world) {
        KeepRole::Off => {}
        KeepRole::Asleep => world.works.carry(save.works.clone()),
        KeepRole::Keeps => {
            let Some(blob) = &save.works else { return };
            match decode(blob) {
                Ok(mut saved) => {
                    saved.works.iter_mut().for_each(super::keys::seat_the_setters);
                    world.works.install(saved);
                }
                Err(e) => log::warn!("works: the saved field could not be read ({e}); it starts empty"),
            }
        }
    }
}

/// Fix the rows against the blocks, once, at the end of a restore and against the final layout (plan §S9-2,
/// M9; `save::apply_world_save_state`, or the Keep restore after it prunes the unbound sections). One line per
/// step (M1): S9-2's is the stone — a row whose stone cell holds no Foundation Stone is dropped. Every row
/// left gets a fresh `rev`.
///
/// S9-4's lines (`works::build::reconcile`): a `stage_anchor` with no construction anchor becomes `None`, and a
/// construction anchor at a dropped Work's anchor is cancelled and its lock spilled there. The Build cell index is
/// rebuilt (`works::build::reindex`), whatever the field held.
///
/// S9-5's line (`works::sockets::reconcile`): in a Work's Keystones step, a Set socket whose resident cell holds no
/// Keystone loses its setter.
///
/// S9-7's line (`works::raise::rebuild_halos`, through the reindex): the halo index is rebuilt from the raised
/// Works of standing Places, and every hold is dropped.
///
/// S9-6's line (`works::garden::reconcile`, `invalidate_all`): a planted entry whose resident cell holds no sapling
/// and no crop is dropped, and every counted garden column is unverified until the works beat re-reads it.
pub fn reconcile(world: &mut World) {
    // S9-7 — holds are runtime: a restore comes back with step and `hands_ready` and no holds.
    world.works_holds.clear();
    if world.works.is_empty() {
        super::build::reindex(world);
        return;
    }
    let blocks: Vec<bool> = world.works.iter().map(|w| world.get_block(w.stone.0, w.stone.1, w.stone.2) == crate::block::WORK_STONE).collect();
    let anchors: Vec<Option<crate::places::state::Cell>> = world.works.iter().map(|w| w.stage_anchor).collect();
    let gone: Vec<crate::places::state::Cell> = blocks.iter().zip(&anchors).filter(|(stands, _)| !**stands).filter_map(|(_, a)| *a).collect();
    let mut stands = blocks.into_iter();
    let dropped = world.works.retain(|_| stands.next().unwrap_or(false));
    if dropped > 0 {
        log::info!("works: {dropped} Work(s) whose Foundation Stone is gone were dropped at load");
    }
    super::build::reconcile(world, &gone);
    super::sockets::reconcile(world);
    super::garden::reconcile(world);
    // S9-8 — a Ribbon row whose cell (its chunk loaded) holds no Ribbon is dropped.
    super::plaque::reconcile(world);
    world.works.refresh_revs();
    super::build::reindex(world);
    super::build::prune_laid(world);
    super::garden::invalidate_all(world);
}

/// The fork, export and import wash (owner calls 4, 5): the Lighthouse stays, no person does. A field that
/// does not decode, or is past the cap, goes whole.
pub fn wash(blob: &mut Option<SavedWorksBlob>, boundary: Boundary) {
    let Some(b) = blob.as_ref() else { return };
    let mut saved = match decode(b) {
        Ok(saved) => saved,
        Err(e) => {
            log::warn!("works: a field that could not be read was dropped at the {boundary:?} boundary ({e})");
            *blob = None;
            return;
        }
    };
    for w in &mut saved.works {
        for (_, s) in &mut w.sockets {
            if matches!(s, Setter::Person(_)) {
                *s = Setter::Washed;
            }
        }
        w.home_as = None;
        w.stage_starter = None;
        w.stage_starter_proven = false;
        w.socket_seats.clear();
        w.laid.clear();
        w.planted.clear();
        w.grown.clear();
        w.deeds.clear();
        w.thanks.clear();
        w.ribbons.clear();
    }
    *blob = encode(&saved);
}

/// The handover's source copy (beside `plan_tables::neutralise`): an `Npub` is a verified persona and
/// travels with the world; the home credit and the sofa seats are this machine's and become `Someone`, who is all
/// of them at once, so of several thanks they left the first goes with the world (`SavedWork::one_thanks_each`;
/// the copy would otherwise not read). `home_as` and the working figures stay behind. A field that does not decode
/// goes whole.
pub fn neutralise(blob: &mut Option<SavedWorksBlob>) {
    let Some(b) = blob.as_ref() else { return };
    let Ok(mut saved) = decode(b) else {
        log::warn!("works: a field that could not be read was dropped from the handover copy");
        *blob = None;
        return;
    };
    for w in &mut saved.works {
        w.home_as = None;
        w.stage_starter = None;
        w.stage_starter_proven = false;
        w.socket_seats.clear();
        w.laid.clear();
        w.planted.clear();
        w.grown.clear();
        for k in w.keys_mut() {
            if matches!(k, WorkKey::Home | WorkKey::Seat(_)) {
                *k = WorkKey::Someone;
            }
        }
        w.one_thanks_each();
    }
    *blob = encode(&saved);
}

/// The receiver's check (`handover::checkpoint::validate_neutral`): a copy that
/// still holds the home credit, a sofa seat, a `home_as` or a working figure was never neutralised, and is refused. A field
/// that does not decode (one past the cap included) is refused too.
pub fn check_neutral(blob: &Option<SavedWorksBlob>) -> Result<(), &'static str> {
    let Some(b) = blob else { return Ok(()) };
    let saved = decode(b).map_err(|_| "a Works field that does not read")?;
    for w in &saved.works {
        if w.home_as.is_some() || w.keys().into_iter().any(|k| matches!(k, WorkKey::Home | WorkKey::Seat(_))) {
            return Err("a Work names the home credit");
        }
        if w.stage_starter.is_some() || w.stage_starter_proven || !w.socket_seats.is_empty() || !w.laid.is_empty() || !w.planted.is_empty() || !w.grown.is_empty() {
            return Err("a Work carries a working figure");
        }
    }
    Ok(())
}
