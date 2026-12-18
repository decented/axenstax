//! Tier 3 S11 step H3b-1 (decision 9; B §3.3) — the Drafting Table's own action: "Draw from your folio", with
//! no Builder present. H3b-2's "Open a Plan file" ends in the same tail ([`hold_admitted`]).
//!
//! A draw ([`draw_from_folio`]) costs 1 Blueprint Paper, taken through the payment and inventory steps S6a F3
//! built for a plaque copy (`plan_copy::paper_at` and `plan_copy::debit`, the engine's order for a main-hand
//! payment; nothing in a Creative world), and makes every check before anything changes: the seat may act;
//! it is signed in (only a persona keeps a folio); the entry's body is in the Plan store and is that entry's
//! design; the body passes the one admission path (`plan_file::admit`: blanked, sound, marks checked, chain
//! rebuilt, washed, not a Master); room for one more Plan; the paper; the body stored. Only then is the paper
//! taken, the Plan put in the bag, its mark's row recorded (`plan_file::record`) and the folio entry written.
//! A failure therefore debits nothing, adds nothing to the bag or the tables, and adds no folio entry.
//!
//! Native only (decision 13): the web has no folio and no file.


use std::path::Path;

use crate::item::{Item, ItemStack};
use crate::persona_store::Owner;
use crate::plan::PlanData;
use crate::plan_copy::{CopyRefusal, Seat};
use crate::plan_file::{Admitted, FileRefusal, Incoming};
use crate::plans_from_outside::{Outside, OutsideRefusal, Who};
use crate::world::World;

/// What the Table says it costs.
pub const DRAW_COSTS: &str = crate::plan_copy::COSTS_ONE_PAPER;
/// The Table's action (decision 9).
pub const DRAW_FROM_YOUR_FOLIO: &str = "Draw from your folio";
/// Said once a Plan is drawn.
pub const DRAWN: &str = "Drawn from your folio.";

/// Why a draw did not happen (decision 9). Nothing changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DrawRefusal {
    /// Dead, a Spectator, or a browser seat other than the first. Silent.
    NotNow,
    /// The seat is signed out: it keeps no folio.
    NoFolio,
    /// The entry's body is not in this computer's Plan store (or is not that entry's design).
    NotHere,
    /// The body did not pass admission (`plan_file::admit`).
    NotAdmitted(FileRefusal),
    /// No free slot for the Plan.
    NoRoom,
    /// No Blueprint Paper anywhere in the seat's window.
    NoPaper,
    /// The Plan store could not write the body.
    NotSaved,
    /// H4 (decisions 11, 12): `plans_from_outside` does not admit the seat, or the mark is refused here.
    Outside(OutsideRefusal),
}

impl DrawRefusal {
    /// What the player is told (`NotNow` is silent: the empty string).
    pub fn words(self) -> &'static str {
        match self {
            DrawRefusal::NotNow => "",
            DrawRefusal::NoFolio => "Sign in to keep a folio.",
            DrawRefusal::NotHere => "That Plan is no longer on this computer.",
            DrawRefusal::NotAdmitted(r) => r.words(),
            DrawRefusal::NoRoom => CopyRefusal::NoRoom.words(),
            DrawRefusal::NoPaper => CopyRefusal::NoPaper.words(),
            DrawRefusal::NotSaved => CopyRefusal::NotSaved.words(),
            DrawRefusal::Outside(r) => r.words(),
        }
    }
}

/// Ruling R-H3b2-4, review m2 — is the Drafting Table at `cell` still at hand for `slot`: the seat alive, the
/// table within the reach a container window uses (`container_window::container_in_reach`) and still standing.
/// The rule that closes the table's window (`GameState::sync_drafting_window`), and an opened file's check
/// before payment (`plan_file_action::open_bytes`).
pub fn table_at_hand(world: &World, slot: &crate::player_slot::PlayerSlot, cell: (i32, i32, i32)) -> bool {
    !slot.is_dead()
        && crate::container_window::container_in_reach(slot.player.eye_pos(), [cell.0, cell.1, cell.2])
        && world.get_block(cell.0, cell.1, cell.2) == crate::block::DRAFTING_TABLE
}

/// Decision 9 — `seat`, whose stores are `owner` under `root`, draws the folio entry `entry` at a Drafting
/// Table: the entry's body from the Plan store, through the one admission path, then [`hold_admitted`] (which
/// asks `outside`). The draw entry point. Returns the Plan as held.
pub fn draw_from_folio(
    world: &mut World,
    seat: Seat<'_>,
    entry: &crate::folio::FolioEntry,
    outside: &Outside,
    root: &Path,
    owner: Owner,
) -> Result<PlanData, DrawRefusal> {
    if !seat.may_take() {
        return Err(DrawRefusal::NotNow);
    }
    if !matches!(owner, Owner::Persona(_)) {
        return Err(DrawRefusal::NoFolio);
    }
    let body = crate::plan_store::resolve(entry.marker).ok_or(DrawRefusal::NotHere)?;
    if crate::plan_wash::design_hash(&body) != entry.design_hash {
        return Err(DrawRefusal::NotHere);
    }
    // T3, T4, T5 — the folio's body and mark set are never trusted: the same path a file takes.
    let admitted = crate::plan_file::admit(Incoming { plan: body, mark: entry.mark, ancestors: entry.ancestors.clone() })
        .map_err(DrawRefusal::NotAdmitted)?;
    hold_admitted(world, seat, admitted, outside, root, owner)
}

/// Said once a ready-made Plan is drawn.
pub const DRAWN_READY_MADE: &str = "Drawn. Hold it and Place it where you want to build.";

/// Spec B §5.8 — `seat` draws one of the Plans the engine ships (`station_plan::ready_made`) at a Drafting
/// Table: 1 Blueprint Paper (nothing in a Creative world), taken only once there is room for it. No sign-in, no
/// folio and no Plan file: the Plan is a built-in one every client resolves without a stored body
/// (`plan_store::builtin_plans`), so nothing is written to disk and it is not a Plan from outside this world.
/// A refusal changes nothing.
pub fn draw_ready_made(seat: Seat<'_>, plan: &PlanData) -> Result<(), DrawRefusal> {
    if !seat.may_take() {
        return Err(DrawRefusal::NotNow);
    }
    debug_assert!(crate::plan_store::is_builtin(plan), "only a built-in Plan is ready-made");
    let slot = seat.slot;
    if slot.inventory.free_slot_count() == 0 {
        return Err(DrawRefusal::NoRoom);
    }
    if !seat.mode.is_creative() {
        let at = crate::plan_copy::paper_at(slot).ok_or(DrawRefusal::NoPaper)?;
        crate::plan_copy::debit(slot, at);
    }
    let left = slot.inventory.add_item(ItemStack { item: Item::Plan(Box::new(plan.clone())), count: 1 });
    debug_assert!(left.is_none(), "room was judged before payment");
    Ok(())
}

/// Decision 9 — the tail every Drafting Table action ends in, for a Plan already admitted (a folio draw, or
/// H3b-2's opened file): room, paper and a checked store write, then the debit, the bag, the mark's row
/// (`plan_file::record`) and the folio entry for `owner`. Nothing changes unless every check passes.
///
/// The gates (ruling R-H3b2-1, two separate ones): "Bring Plans in" is asked before an opened file reaches here
/// (`plan_file_action::open_bytes`), and never of a folio draw. Here, first, before room, paper or the store:
/// `outside` (H4) — `plans_from_outside` for this local seat (decision 11) and the refused marks as they are
/// now (decision 12), on the marks that passed admission (its own and every carried ancestor's) and, where the
/// held Plan will be bound to this world's row for its mark, that row's ancestors (S11b, S11-08).
pub fn hold_admitted(
    world: &mut World,
    seat: Seat<'_>,
    admitted: Admitted,
    outside: &Outside,
    root: &Path,
    owner: Owner,
) -> Result<PlanData, DrawRefusal> {
    if !seat.may_take() {
        return Err(DrawRefusal::NotNow);
    }
    let row = crate::plan_file::row_ancestors(world, &admitted);
    outside.check(Who::local(seat.index), &admitted, row).map_err(DrawRefusal::Outside)?;
    let slot = seat.slot;
    if slot.inventory.free_slot_count() == 0 {
        return Err(DrawRefusal::NoRoom);
    }
    let paper = if seat.mode.is_creative() {
        None
    } else {
        Some(crate::plan_copy::paper_at(slot).ok_or(DrawRefusal::NoPaper)?)
    };
    // The body stored is the one that will be held: the mark kept only where `record` will keep it.
    let held = crate::plan_file::held_plan(world, &admitted);
    if let Err(error) = crate::plan_store::remember_checked(&held, 0) {
        log::warn!("Could not store a drawn Plan: {error}");
        return Err(DrawRefusal::NotSaved);
    }
    if let Some(at) = paper {
        crate::plan_copy::debit(slot, at);
    }
    let recorded = crate::plan_file::record(world, admitted);
    debug_assert_eq!(recorded, held, "the Plan recorded is the Plan stored");
    let left = slot.inventory.add_item(ItemStack { item: Item::Plan(Box::new(held.clone())), count: 1 });
    debug_assert!(left.is_none(), "room was judged before payment");
    crate::folio::record(root, owner, crate::folio::entry_for(&held, held.mark, &world.plan_tables));
    Ok(held)
}
