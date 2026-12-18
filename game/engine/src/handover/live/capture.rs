//! The source's own frozen local seat 0, captured into its own records. ONE
//! function builds the sidecar so the obligation-carrier rebase can swap it
//! for `JoinerSave::from_parts` of that version (a local trusted seat has no
//! correction-debt machinery: its record is complete with nothing owed).
//! The seed encoder is pure. Before capture the source protects its own
//! private Plan files, even if the handover is subsequently cancelled.
use super::eligibility::Refusal;
use crate::handover::personal::{PersonalRecord, RecordContext};
use crate::player_slot::PlayerSlot;

/// A joiner seat's record for a handover, as the source captures it: its night
/// mark counted in the server's calendar, which travels with the world (the
/// recipient restores the same id). One function for both capture sites, so the
/// id can't drift between them.
pub(crate) fn seat_record(server: &crate::server::GameServer, slot: usize) -> crate::joiner_save::JoinerSave {
    crate::joiner_save::JoinerSave::capture(&server.players[slot], server.calendar_id)
}

/// The seat's window + vitals in exactly the sidecar encoding a joiner's
/// record uses. Pure: nothing on this machine changes at capture.
pub fn local0_sidecar(slot: &PlayerSlot, calendar_id: [u8; 16]) -> Result<Vec<u8>, Refusal> {
    let window = local0_window(slot);
    let save = crate::joiner_save::JoinerSave::from_parts(
        &window,
        slot.combat.health,
        slot.combat.hunger,
        slot.spawn_pos.to_array(),
        calendar_id,
        None,
    );
    save.encode_seed().map_err(|_| Refusal("Your inventory couldn't be recorded for the handover."))
}

/// The seat's world-local progression and owner-only local restore.
pub fn local0_progress(slot: &PlayerSlot, context: RecordContext) -> Result<Vec<u8>, Refusal> {
    let record = crate::progression::GameplayRecord::from_slot(
        crate::progression::GameplayContext::Imported(context), slot,
    ).map_err(|_| Refusal("Your progression could not be captured without loss."))?;
    PersonalRecord::from_gameplay(context, &record)
        .and_then(|record| record.encode())
        .map_err(|_| Refusal("Your village or hunting progress is too large or malformed to move. Nothing was changed."))
}

/// A recipient whose progression is proven default for this session.
pub fn default_progress(context: RecordContext) -> Vec<u8> {
    PersonalRecord::from_maps(context, [], [], [], None)
        .and_then(|r| r.encode())
        .expect("an empty record always encodes")
}

/// The seat's window: the 36 slots, armour, off-hand, cursor and grid. The
/// one source of both its handover seed and its `local_personal` record
/// (`joiner_save::capture_local`).
pub(crate) fn local0_window(slot: &PlayerSlot) -> crate::window_events::EffectiveWindow {
    crate::window_events::EffectiveWindow {
        inv: slot.inventory.clone(),
        armour: slot.armour_slots,
        offhand: slot.offhand.clone(),
        cursor: slot.crafting_ui.cursor_item.clone(),
        grid: slot.crafting_ui.grid.clone(),
    }
}

/// Only bodies actually held here. A marker is another player's reference
/// or a missing local file. Never turn one into a claim on a private body.
pub(super) fn local0_plan_items(slot: &PlayerSlot) -> Vec<&crate::plan::PlanData> {
    slot.inventory.slots_iter().flatten()
        .chain(slot.offhand.iter())
        .chain(slot.crafting_ui.cursor_item.iter())
        .chain(slot.crafting_ui.grid.iter().flatten().flatten())
        .filter_map(|stack| match &stack.item {
            crate::item::Item::Plan(body) if body.marker.is_none() => Some(&**body),
            _ => None,
        })
        .collect()
}

/// The retained world will have only markers. Check the files on disk
/// even after a successful earlier write, and protect them against a
/// concurrent refused take's clean-up. Never send a body to the successor.
pub(crate) fn hold_local0_plans(slot: &PlayerSlot) -> Result<(), Refusal> {
    let plans = local0_plan_items(slot);
    if plans.is_empty() {
        return Ok(());
    }
    // Bundled designs resolve without a file. A second copy in the same
    // frozen window needs no second disk read, decode or directory sync.
    let builtins = crate::plan_store::builtin_plans().each_ref().map(crate::plan::marker);
    let mut covered = std::collections::BTreeSet::from(builtins);
    for body in plans {
        if covered.insert(crate::plan::marker(body)) {
            crate::plan_store::keep_held(body).map_err(|_| Refusal(
                "Your Plans couldn't be kept on this device. Check storage space and permissions, then try handing over again.",
            ))?;
        }
    }
    Ok(())
}

/// Remember the private Plan bodies before every ordinary local personal
/// save (`GameState::preflight_personal_local`).
pub fn remember_local0_plans(slot: &PlayerSlot) -> Result<(), String> {
    for body in local0_plan_items(slot) {
        let resident = crate::body_residency::allocated_body_bytes(body)
            .map_err(|_| "Plan body allocation overflow")?;
        crate::plan_store::remember_checked(body, resident)?;
    }
    Ok(())
}
