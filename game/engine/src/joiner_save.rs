//! Operator-local gameplay saves, keyed only by verified npub.
//!
//! OC (v2, 2026-10-09) — a save carries the window's correction debt
//! (`container_window::CorrectionDebt`) taken from the same fold as the
//! window (`window_events::effective_window_and_debt`), and an
//! [`ObligationHistory`] saying whether that debt is the whole story. A v1
//! save (which held no debt) still loads, with empty debt and
//! `Incomplete(LegacyV1)`; the mutable writer always writes v5. The record is read by
//! dispatching on its leading version byte, never by trying one layout and
//! falling back. Spec: `docs/architecture/2026-10-09-sidecar-obligation-carrier.md`.
//!
//! v5 (Keep slice 2a, Spec 04 §4.2i) — the joiner's position and look when it
//! was saved, after everything v4 held. A v4 record reads as having none, and
//! its joiner goes back to its spawn. The field v4 and before called `run_id`
//! has always named the clock its night number counts in, which is now
//! [`crate::server::GameServer::calendar_id`].
use crate::{
    container_window::{CorrectionDebt, MAX_CARRIED_DEBT},
    item::{Item, ItemStack},
    save::SavedSlot,
    window_events::EffectiveWindow,
};
use serde::{Deserialize, Serialize};
use crate::personal_value::PersonalContext;
use crate::personal_value::LocalPersonalSave;

/// The layout the writer writes (OC). v6 (off-hand plan, slice 2): v5's
/// fields, then the off-hand.
const VERSION: u8 = 6;
/// v5: the layout before the off-hand ([`JoinerSaveV5`]), read with the
/// off-hand empty.
const VERSION_V5: u8 = 5;
/// The sidecar versions a personal snapshot or a bound record may lead with:
/// v3 to the current one. Every gate that decides "this is a record, not a
/// checkpoint seed ([`is_seed`])" reads this, so a new layout can't be
/// refused by a forgotten literal.
pub(crate) const RECORD_VERSIONS: std::ops::RangeInclusive<u8> = 3..=VERSION;
/// The leading byte of the checkpoint seed of a seat whose off-hand holds an
/// item ([`JoinerSeedOffhand`], off-hand review B2). Seeds of this kind sit
/// above 0x80, a range record versions (counting up from 1) never reach, so
/// the next record version can never be read as a seed or a seed as a record.
pub(crate) const SEED_OFFHAND: u8 = 0x82;
const _: () = assert!(VERSION < 0x80, "record versions stay below the seed range");

/// Is `bytes` an immutable checkpoint seed: v2 (every seed with an empty
/// off-hand, byte for byte what it always was) or [`SEED_OFFHAND`]? The one
/// test every seed gate reads (`bounded_decode::sidecar`,
/// `personal_adapter::read_personal` and `preflight`; all native, as the
/// handover is).
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn is_seed(bytes: &[u8]) -> bool {
    matches!(bytes.first(), Some(&VERSION_V2) | Some(&SEED_OFFHAND))
}
const VERSION_V4: u8 = 4;
const VERSION_V3: u8 = 3;
const VERSION_V2: u8 = 2;
/// The Sidecar layout (protocol v87), still read ([`JoinerSaveV1`]).
const VERSION_V1: u8 = 1;
/// The largest joiner save read (the bounds keep every write well under it).
pub(crate) const MAX_JOINER_SAVE_BYTES: u64 = 64 * 1024;

/// OC — is a joiner's carried correction debt the whole story? `Complete`:
/// every unit its window has owed since its saves began is carried (or was
/// written off by a death, accepted Mirror behaviour — so "proven zero"
/// means "no carried obligation", not "never had debt cleared").
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ObligationHistory {
    Complete,
    Incomplete(IncompleteCause),
}

/// OC — why some correction debt may be missing. Wire/disk-stable, append
/// only: LegacyV1 = 0, Overflow = 1, Unreadable = 2.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum IncompleteCause {
    /// The session began from a v1 save, which held no debt.
    LegacyV1,
    /// Some owed debt was left out, so the carried debt may be short: the
    /// live debt grew past what a carrier holds ([`MAX_CARRIED_DEBT`]
    /// entries), its units saturated at `u32::MAX`, or an owed item that
    /// cannot be carried was dropped (the join's sync leaves out an entry the
    /// wire can't carry: a tool or armour piece at durability 0 or above its
    /// maximum, or an unregistered block; see `CorrectionDebt::wire_safe`).
    Overflow,
    /// The joiner's save didn't load this run (`failed_joiner_reads`):
    /// whatever it carried is unknown. Saves stay refused for it.
    Unreadable,
}

/// OC — a session's [`ObligationHistory`] (`ServerPlayer::obligations`).
/// Fresh per attach (`Complete`); it only ever becomes `Incomplete`, and
/// keeps the first cause: a v1 save, an unreadable save, a live debt past the
/// carried bound, an owed item the wire couldn't carry. Nothing turns it back
/// to `Complete`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SessionObligations(ObligationHistory);

impl Default for SessionObligations {
    fn default() -> Self {
        SessionObligations(ObligationHistory::Complete)
    }
}

impl SessionObligations {
    pub fn get(&self) -> ObligationHistory {
        self.0
    }

    /// From here on the session can't prove its debt (`cause`), unless it
    /// already couldn't (the first cause stays).
    pub fn mark(&mut self, cause: IncompleteCause) {
        if self.0 == ObligationHistory::Complete {
            self.0 = ObligationHistory::Incomplete(cause);
        }
    }

    fn merge(&mut self, history: ObligationHistory) {
        if let ObligationHistory::Incomplete(cause) = history {
            self.mark(cause);
        }
    }
}

use crate::saved_item_slot::SavedItemSlot as Slot;

/// OC — one owed entry in a v2 save: the item in the save's own item
/// encoding ([`SavedSlot`], exact for every non-Plan item, durability
/// included), always as ONE unit, and the units owed beside it (never in the
/// slot's u8 count, which a restore clamps to the stack size).
#[derive(Clone, Serialize, Deserialize)]
struct OwedEntry {
    item: SavedSlot,
    units: u32,
}

impl OwedEntry {
    fn capture(item: &Item, units: u32) -> Self {
        let mut inv = crate::inventory::Inventory::new();
        inv.set_slot(
            0,
            Some(ItemStack {
                item: item.clone(),
                count: 1,
            }),
        );
        OwedEntry {
            item: crate::save::serialize_inventory_raw(&inv).remove(0),
            units,
        }
    }

    /// The entry back, or why the whole save is invalid: an empty slot, a
    /// Plan, or an item that isn't exactly one unit. `None` for a Work Plaque
    /// or a Ribbon (never an item, Tier 3 S9-1 recheck): the entry is dropped,
    /// never the record.
    fn restore(&self) -> Result<Option<(Item, u32)>, String> {
        if crate::works::scrub::is_never_saved(&self.item) {
            return Ok(None);
        }
        match &self.item {
            SavedSlot::Empty => return Err("an owed entry with no item".into()),
            SavedSlot::Plan { .. } => return Err("an owed Plan".into()),
            SavedSlot::Block { count, .. } | SavedSlot::Material { count, .. } if *count != 1 => {
                return Err("an owed item that isn't one unit".into());
            }
            _ => {}
        }
        let mut inv = crate::inventory::Inventory::new();
        crate::save::restore_inventory(&mut inv, std::slice::from_ref(&self.item));
        match inv.slot(0) {
            Some(s) if s.count == 1 => Ok(Some((s.item.clone(), self.units))),
            _ => Err("an owed item that doesn't restore".into()),
        }
    }
}

/// v1 (Sidecar, protocol v87) — the retained reader of the v1 layout,
/// field for field what v87 wrote, with its own version check. Never
/// written (tests make golden v1 bytes from it).
#[derive(Serialize, Deserialize)]
pub(crate) struct JoinerSaveV1 {
    version: u8,
    slots: Vec<Slot>,
    armour: [Option<crate::save::SavedArmourPiece>; 4],
    health: f32,
    hunger: u8,
    spawn: [f32; 3],
    run_id: [u8; 16],
    slept_night: Option<u32>,
}

/// A joiner save as v2 lays it out (and as a v1 save loads, upgraded): the
/// v1 fields in v1's order, then `owed` and `obligation_history`.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn capture_local(
    slot: &crate::player_slot::PlayerSlot,
) -> Result<Option<LocalPersonalSave>, String> {
    let Some(binding) = &slot.personal_binding else {
        return Ok(None);
    };
    if !binding.persists() { return Err("Guest progression cannot be saved".into()); }
    // Off-hand review B1: the record is built from the seat's own window, never
    // through a checkpoint seed, so nothing the window holds (the off-hand) is
    // lost on the way. The same fields the seed round trip gave: no calendar,
    // no night mark, no debt, a complete history.
    let window = crate::handover::live::capture::local0_window(slot);
    let mut save = JoinerSave::from_parts(&window, slot.combat.health, slot.combat.hunger, slot.spawn_pos.to_array(), [0; 16], None);
    let record = crate::progression::GameplayRecord::from_slot(binding.context(), slot)?;
    save.personal = Some(BoundPersonal::with_gameplay(binding.clone(), &record)?);
    Ok(Some(LocalPersonalSave(save.encode()?)))
}

#[cfg(target_arch = "wasm32")]
pub(crate) fn capture_local(slot: &crate::player_slot::PlayerSlot) -> Result<Option<LocalPersonalSave>, String> {
    if slot.personal_binding.is_some() { return Err("Local gameplay authority cannot be omitted from a web save".into()); }
    Ok(None)
}

/// The imported authority to which a mutable personal record belongs.
/// This binding is added after activation, never embedded in an immutable
/// checkpoint member whose digest contributes to the manifest itself.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct PersonalBinding {
    pub context: PersonalContext,
    pub manifest: [u8; 32],
    pub core: [u8; 32],
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct BoundPersonal {
    pub binding: crate::progression::GameplayBinding,
    pub bytes: Vec<u8>,
}
impl BoundPersonal {
    pub(crate) fn with_gameplay(binding: crate::progression::GameplayBinding,
        record: &crate::progression::GameplayRecord) -> Result<Self, String>
    {
        binding.validate()?;
        if binding.context() != record.context { return Err("gameplay authority context differs".into()); }
        let value = Self { binding, bytes: record.encode()? }; value.record()?; Ok(value)
    }
    pub(crate) fn fresh(binding: crate::progression::GameplayBinding) -> Result<Self, String> {
        let record = crate::progression::GameplayRecord::empty(binding.context())?;
        Self::with_gameplay(binding, &record)
    }
    pub(crate) fn record(&self) -> Result<crate::progression::GameplayRecord, String> {
        self.binding.validate()?;
        crate::progression::GameplayRecord::decode(&self.bytes, self.binding.context())
    }
    #[cfg(not(target_arch = "wasm32"))]
    pub fn new(binding: PersonalBinding, record: &crate::handover::personal::PersonalRecord) -> Result<Self, String> {
        if record.context != binding.context { return Err("invalid personal authority binding".into()); }
        Self::with_gameplay(crate::progression::GameplayBinding::Imported(binding), &record.to_gameplay())
    }
}

/// Exact delivered v3 body. Never decode it using the new binding enum.
#[derive(Serialize, Deserialize)]
struct BoundPersonalV3 { binding: PersonalBinding, bytes: Vec<u8> }
#[derive(Serialize, Deserialize)]
struct JoinerSaveV3 {
    version: u8, slots: Vec<Slot>, armour: [Option<crate::save::SavedArmourPiece>; 4],
    health: f32, hunger: u8, spawn: [f32; 3], run_id: [u8; 16], slept_night: Option<u32>,
    owed: Vec<OwedEntry>, obligation_history: ObligationHistory, personal: Option<BoundPersonalV3>,
}

#[derive(Serialize, Deserialize)]
pub(crate) struct JoinerSaveV2 {
    version: u8,
    slots: Vec<Slot>,
    armour: [Option<crate::save::SavedArmourPiece>; 4],
    pub health: f32,
    pub hunger: u8,
    pub spawn: [f32; 3],
    run_id: [u8; 16],
    slept_night: Option<u32>,
    /// v2 — the effective correction debt, in live order, at most
    /// [`MAX_CARRIED_DEBT`] entries.
    owed: Vec<OwedEntry>,
    /// v2 — whether `owed` is the whole story.
    obligation_history: ObligationHistory,
}

/// The checkpoint seed of a seat whose off-hand holds an item (off-hand review
/// B2): the v2 seed's fields in v2's order, then the off-hand. Like v2 it holds
/// no personal binding (old mutable import bindings must never be hashed into
/// the next transfer) and no pose. Written only for a non-empty off-hand, so
/// every other seed stays v2 byte for byte; read back with an empty off-hand it
/// is refused (v2 is that seed's one form).
#[derive(Serialize, Deserialize)]
pub(crate) struct JoinerSeedOffhand {
    version: u8,
    slots: Vec<Slot>,
    armour: [Option<crate::save::SavedArmourPiece>; 4],
    health: f32,
    hunger: u8,
    spawn: [f32; 3],
    run_id: [u8; 16],
    slept_night: Option<u32>,
    owed: Vec<OwedEntry>,
    obligation_history: ObligationHistory,
    offhand: Slot,
}

/// Exact delivered v4 body, read and upgraded ([`JoinerSave::from_v4`]).
#[derive(Serialize, Deserialize)]
struct JoinerSaveV4 {
    version: u8,
    slots: Vec<Slot>,
    armour: [Option<crate::save::SavedArmourPiece>; 4],
    health: f32,
    hunger: u8,
    spawn: [f32; 3],
    run_id: [u8; 16],
    slept_night: Option<u32>,
    owed: Vec<OwedEntry>,
    obligation_history: ObligationHistory,
    personal: Option<BoundPersonal>,
}

/// v5 — where a joiner's body was and which way it looked.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct JoinerPose {
    pub pos: [f32; 3],
    pub yaw: f32,
    pub pitch: f32,
}

impl JoinerPose {
    fn is_finite(&self) -> bool {
        self.pos.iter().all(|v| v.is_finite()) && self.yaw.is_finite() && self.pitch.is_finite()
    }

    /// Within the playable range: the same limit `/tp` clamps to. A position
    /// past it (a hand-edited file) is no saved position.
    fn in_range(&self) -> bool {
        let limit = crate::commands::builtins::tp::MAX_COORD;
        self.pos.iter().all(|v| v.abs() <= limit)
    }
}

#[derive(Serialize, Deserialize)]
pub(crate) struct JoinerSave {
    version: u8,
    slots: Vec<Slot>,
    armour: [Option<crate::save::SavedArmourPiece>; 4],
    pub health: f32,
    pub hunger: u8,
    pub spawn: [f32; 3],
    /// Which calendar `slept_night` counts in (`GameServer::calendar_id`).
    calendar_id: [u8; 16],
    slept_night: Option<u32>,
    /// v2 — the effective correction debt, in live order, at most
    /// [`MAX_CARRIED_DEBT`] entries.
    owed: Vec<OwedEntry>,
    /// v2 — whether `owed` is the whole story.
    obligation_history: ObligationHistory,
    /// One atomic record owns the mutable window and personal maps.
    pub(crate) personal: Option<BoundPersonal>,
    /// v5 — the body when it was saved. `None`: a record from before v5, a seat
    /// with no server body to keep (a local seat), or a dead body (it respawns
    /// at its spawn anyway).
    pose: Option<JoinerPose>,
    /// v6 (off-hand plan, slice 2) — the off-hand (`ServerPlayer.offhand`),
    /// appended last. A v5 or older save loads it empty.
    offhand: Slot,
}

/// v5 — the exact layout v5 wrote (v4 plus `pose`), read and upgraded with an
/// empty off-hand ([`JoinerSave::from_v5`]). Never written.
#[derive(Serialize, Deserialize)]
struct JoinerSaveV5 {
    version: u8,
    slots: Vec<Slot>,
    armour: [Option<crate::save::SavedArmourPiece>; 4],
    health: f32,
    hunger: u8,
    spawn: [f32; 3],
    calendar_id: [u8; 16],
    slept_night: Option<u32>,
    owed: Vec<OwedEntry>,
    obligation_history: ObligationHistory,
    personal: Option<BoundPersonal>,
    pose: Option<JoinerPose>,
}

impl JoinerSave {
    /// OC (A7) — a save of `window` and these vitals with NO correction
    /// debt and a `Complete` history: for a window that never had a
    /// correction debt (a host's own local slot, which is trusted). Every
    /// save is laid out by this one constructor.
    pub fn from_parts(
        window: &EffectiveWindow,
        health: f32,
        hunger: u8,
        spawn: [f32; 3],
        calendar_id: [u8; 16],
        slept_night: Option<u32>,
    ) -> Self {
        let slots = (0..36)
            .map(|i| Slot::capture(window.inv.slot(i)))
            .chain(std::iter::once(Slot::capture(window.cursor.as_ref())))
            .chain(
                window
                    .grid
                    .iter()
                    .flatten()
                    .map(|s| Slot::capture(s.as_ref())),
            )
            .collect();
        Self {
            version: VERSION,
            slots,
            armour: crate::save::serialize_armour_slots(&window.armour),
            health,
            hunger,
            spawn,
            calendar_id,
            slept_night,
            owed: Vec::new(),
            obligation_history: ObligationHistory::Complete,
            personal: None,
            pose: None,
            offhand: Slot::capture(window.offhand.as_ref()),
        }
    }

    /// Joiner `sp`'s save: its effective window and its effective correction
    /// debt from ONE fold (`window_events::effective_window_and_debt`), and
    /// its session's obligation history. A debt past [`MAX_CARRIED_DEBT`]
    /// entries keeps the first ones in live order and is written
    /// `Incomplete(Overflow)` (the session itself is marked where its live
    /// debt passes the bound, `window_events`); the save never fails over it.
    /// The live clock projects all remaining timers at this save boundary.
    /// Failure refuses the canonical write; the current source remains intact.
    pub(crate) fn capture_projected(sp: &crate::server::ServerPlayer, calendar_id: [u8; 16]) -> Result<Self, String> {
        let mut saved = Self::capture(sp, calendar_id);
        if let Some(personal) = &sp.personal {
            let record = sp.gameplay_clock.captured(&personal.record()?);
            saved.personal = Some(BoundPersonal::with_gameplay(personal.binding.clone(), &record)?);
        }
        Ok(saved)
    }
    pub fn capture(sp: &crate::server::ServerPlayer, calendar_id: [u8; 16]) -> Self {
        let fold = crate::window_events::effective_window_and_debt(sp);
        let mut save = Self::from_parts(
            &fold.window,
            sp.combat.health,
            sp.combat.hunger,
            sp.spawn_pos.to_array(),
            calendar_id,
            sp.slept_night,
        );
        // A body that isn't finite is not saved as one (the record would be
        // refused whole): it goes back to its spawn.
        save.pose = Some(JoinerPose { pos: sp.player.pos.to_array(), yaw: sp.yaw, pitch: sp.pitch })
            .filter(|pose| !sp.combat.dead && pose.is_finite());
        let (carried, dropped) = fold.debt.carried();
        let mut history = sp.obligations;
        if dropped > 0 || fold.saturated {
            history.mark(IncompleteCause::Overflow);
            log::warn!(
                "Joiner save for {}: {dropped} correction-debt entries past the {MAX_CARRIED_DEBT} a save \
                 carries left out{}; its obligations are saved incomplete",
                crate::hosted_server::verified_npub(sp.verified_pubkey)
                    .unwrap_or_else(|| sp.display_name.clone()),
                if fold.saturated {
                    " (and owed units saturated)"
                } else {
                    ""
                },
            );
        }
        save.owed = carried
            .entries()
            .iter()
            .map(|(item, n)| OwedEntry::capture(item, *n))
            .collect();
        save.obligation_history = history.get();
        save.personal = sp.personal.clone();
        save
    }

    /// OC (A9) — the bytes to write, after running the reader's own
    /// validation ([`Self::decode`]) on them: what can't be read back is
    /// never written (an older, readable save is kept instead).
    pub fn encode(&self) -> Result<Vec<u8>, String> {
        if self.personal.as_ref().is_some_and(|p| !p.binding.persists()) { return Err("Guest progression cannot be persisted".into()); }
        let bytes = bincode::serialize(self).map_err(|e| e.to_string())?;
        Self::decode(&bytes).map_err(|e| format!("a joiner save that wouldn't read back: {e}"))?;
        Ok(bytes)
    }

    /// OC — read a save: dispatch on the leading version byte, then decode
    /// that layout alone (fixint, at most [`MAX_JOINER_SAVE_BYTES`], no
    /// trailing bytes) — v1 into the retained [`JoinerSaveV1`], upgraded with
    /// empty debt and `Incomplete(LegacyV1)` — and validate the window and
    /// the owed list. Any failure invalidates the whole save.
    pub fn decode(bytes: &[u8]) -> Result<Self, String> {
        if bytes.len() as u64 > MAX_JOINER_SAVE_BYTES {
            return Err("joiner save exceeds 64 KiB".into());
        }
        // S11b G3b (H3) — the limit really kept (`bounded::decode`), the layout unchanged.
        fn decode<T: serde::de::DeserializeOwned>(bytes: &[u8]) -> Result<T, String> {
            crate::bounded::decode(bytes, MAX_JOINER_SAVE_BYTES, crate::bounded::Trailing::Reject).map_err(|e| e.to_string())
        }
        let mut saved = match bytes.first() {
            Some(&VERSION) => decode::<JoinerSave>(bytes)?,
            Some(&VERSION_V5) => {
                let old: JoinerSaveV5 = decode(bytes)?;
                Self::from_v5(old)?
            }
            Some(&VERSION_V4) => {
                let old: JoinerSaveV4 = decode(bytes)?;
                Self::from_v4(old)?
            }
            Some(&VERSION_V3) => {
                let old: JoinerSaveV3 = decode(bytes)?;
                Self::from_v3(old)?
            }
            Some(&VERSION_V2) => {
                let v2: JoinerSaveV2 = decode(bytes)?;
                Self::from_v2(v2)
            }
            Some(&SEED_OFFHAND) => {
                let seed: JoinerSeedOffhand = decode(bytes)?;
                Self::from_seed_offhand(seed)?
            }
            Some(&VERSION_V1) => {
                let v1: JoinerSaveV1 = decode(bytes)?;
                Self::from_v1(v1)?
            }
            Some(v) => return Err(format!("unsupported joiner save version {v}")),
            None => return Err("empty joiner save".into()),
        };
        saved.window()?;
        saved.debt()?;
        if let Some(personal) = &saved.personal {
            if !personal.binding.persists() { return Err("Persisted guest progression is not admissible".into()); }
            personal.record()?;
        }
        saved.drop_never_items();
        Ok(saved)
    }

    /// Tier 3 S9-2 fix round (review minor) — a Work Plaque or a Ribbon the reader drops (in a slot, the off-hand
    /// or an owed entry) is dropped from the record itself, so a record written again from it (the bootstrap of a
    /// mutable personal record from a received seed, any later save) never writes one back.
    fn drop_never_items(&mut self) {
        for slot in self.slots.iter_mut().chain(std::iter::once(&mut self.offhand)) {
            if crate::works::scrub::is_never_item_slot(slot) {
                *slot = Slot::capture(None);
            }
        }
        self.owed.retain(|e| !crate::works::scrub::is_never_saved(&e.item));
    }

    fn from_v5(old: JoinerSaveV5) -> Result<Self, String> {
        if old.version != VERSION_V5 { return Err("invalid v5 joiner save".into()); }
        Ok(Self { version: VERSION, slots: old.slots, armour: old.armour, health: old.health,
            hunger: old.hunger, spawn: old.spawn, calendar_id: old.calendar_id, slept_night: old.slept_night,
            owed: old.owed, obligation_history: old.obligation_history, personal: old.personal, pose: old.pose,
            offhand: Slot::capture(None) })
    }

    fn from_v4(old: JoinerSaveV4) -> Result<Self, String> {
        if old.version != VERSION_V4 { return Err("invalid v4 joiner save".into()); }
        Ok(Self { version: VERSION, slots: old.slots, armour: old.armour, health: old.health,
            hunger: old.hunger, spawn: old.spawn, calendar_id: old.run_id, slept_night: old.slept_night,
            owed: old.owed, obligation_history: old.obligation_history, personal: old.personal, pose: None,
            offhand: Slot::capture(None) })
    }

    fn from_v3(old: JoinerSaveV3) -> Result<Self, String> {
        if old.version != VERSION_V3 { return Err("invalid v3 joiner save".into()); }
        let personal = match old.personal {
            None => None,
            Some(value) => {
                let record = crate::progression::decode_schema1(&value.bytes, value.binding.context)?;
                Some(BoundPersonal::with_gameplay(crate::progression::GameplayBinding::Imported(value.binding), &record)?)
            }

        };
        Ok(Self { version: VERSION, slots: old.slots, armour: old.armour, health: old.health,
            hunger: old.hunger, spawn: old.spawn, calendar_id: old.run_id, slept_night: old.slept_night,
            owed: old.owed, obligation_history: old.obligation_history, personal, pose: None,
            offhand: Slot::capture(None) })
    }

    pub(crate) fn from_v1(v1: JoinerSaveV1) -> Result<Self, String> {
        if v1.version != VERSION_V1 {
            return Err("invalid v1 joiner save".into());
        }
        Ok(Self {
            version: VERSION,
            slots: v1.slots,
            armour: v1.armour,
            health: v1.health,
            hunger: v1.hunger,
            spawn: v1.spawn,
            calendar_id: v1.run_id,
            slept_night: v1.slept_night,
            owed: Vec::new(),
            obligation_history: ObligationHistory::Incomplete(IncompleteCause::LegacyV1),
            personal: None,
            pose: None,
            offhand: Slot::capture(None),
        })
    }

    pub(crate) fn from_v2(v2: JoinerSaveV2) -> Self {
        Self {
            version: VERSION,
            slots: v2.slots,
            armour: v2.armour,
            health: v2.health,
            hunger: v2.hunger,
            spawn: v2.spawn,
            calendar_id: v2.run_id,
            slept_night: v2.slept_night,
            owed: v2.owed,
            obligation_history: v2.obligation_history,
            personal: None,
            pose: None,
            offhand: Slot::capture(None),
        }
    }

    /// The seed of a seat whose off-hand holds an item ([`JoinerSeedOffhand`]).
    pub(crate) fn from_seed_offhand(seed: JoinerSeedOffhand) -> Result<Self, String> {
        if seed.version != SEED_OFFHAND {
            return Err("invalid off-hand seed".into());
        }
        // Tier 3 S9-1 recheck — a Work Plaque or a Ribbon in the off-hand (the dev build before the fix) reads
        // as empty, which is valid; any other empty off-hand in this layout is not canonical.
        if seed.offhand.restore()?.is_none() && !crate::works::scrub::is_never_item_slot(&seed.offhand) {
            return Err("an off-hand seed with an empty off-hand is not canonical (v2 is)".into());
        }
        Ok(Self {
            version: VERSION,
            slots: seed.slots,
            armour: seed.armour,
            health: seed.health,
            hunger: seed.hunger,
            spawn: seed.spawn,
            calendar_id: seed.run_id,
            slept_night: seed.slept_night,
            owed: seed.owed,
            obligation_history: seed.obligation_history,
            personal: None,
            pose: None,
            offhand: seed.offhand,
        })
    }

    /// The frozen checkpoint's window seed. An empty off-hand writes the v2
    /// seed exactly as before (so frozen checkpoints and their digests are
    /// unchanged); an off-hand holding an item writes [`JoinerSeedOffhand`]
    /// (off-hand review B2). Personal maps travel in their freshly rebound
    /// schema1 member; old mutable import bindings must never be hashed into
    /// the next transfer. A seed that would not read back to this window
    /// exactly is an error, never a silent loss.
    pub fn encode_seed(&self) -> Result<Vec<u8>, String> {
        let window = self.window()?;
        self.debt()?;
        let bytes = if window.offhand.is_none() {
            bincode::serialize(&JoinerSaveV2 {
                version: VERSION_V2,
                slots: self.slots.clone(),
                armour: self.armour,
                health: self.health,
                hunger: self.hunger,
                spawn: self.spawn,
                run_id: self.calendar_id,
                slept_night: self.slept_night,
                owed: self.owed.clone(),
                obligation_history: self.obligation_history,
            })
        } else {
            bincode::serialize(&JoinerSeedOffhand {
                version: SEED_OFFHAND,
                slots: self.slots.clone(),
                armour: self.armour,
                health: self.health,
                hunger: self.hunger,
                spawn: self.spawn,
                run_id: self.calendar_id,
                slept_night: self.slept_night,
                owed: self.owed.clone(),
                obligation_history: self.obligation_history,
                offhand: self.offhand.clone(),
            })
        }
        .map_err(|e| e.to_string())?;
        let back = Self::decode(&bytes)?;
        if back.slots != self.slots || back.armour != self.armour || back.offhand != self.offhand {
            return Err("a seed that would not carry the whole window".into());
        }
        Ok(bytes)
    }

    pub fn window(&self) -> Result<EffectiveWindow, String> {
        if self.version != VERSION
            || self.slots.len() != 46
            || !self.health.is_finite()
            || !(0.0..=20.0).contains(&self.health)
            || self.hunger > 20
            || self.spawn.iter().any(|v| !v.is_finite())
            || self.pose.is_some_and(|pose| !pose.is_finite())
        {
            return Err("invalid or unsupported joiner save".into());
        }
        for (at, piece) in self.armour.iter().enumerate() {
            if piece.is_some_and(|p| p.slot as usize != at) {
                return Err("invalid equipped armour slot".into());
            }
        }
        let mut w = EffectiveWindow {
            inv: crate::inventory::Inventory::new(),
            armour: crate::save::restore_armour_slots(&self.armour),
            offhand: self.offhand.restore()?,
            cursor: None,
            grid: Default::default(),
        };
        for (at, slot) in self.slots.iter().enumerate().take(36) {
            w.inv.set_slot(at, slot.restore()?);
        }
        w.cursor = self.slots[36].restore()?;
        for r in 0..3 {
            for c in 0..3 {
                w.grid[r][c] = self.slots[37 + r * 3 + c].restore()?;
            }
        }
        Ok(w)
    }

    /// OC — the carried correction debt, in live order; refused whole unless
    /// every entry restores and the list keeps the carried bounds
    /// (`CorrectionDebt::from_entries`: at most [`MAX_CARRIED_DEBT`]
    /// entries, at least one unit each, no Plan, no two equal items).
    pub fn debt(&self) -> Result<CorrectionDebt, String> {
        let entries = self
            .owed
            .iter()
            .map(OwedEntry::restore)
            .collect::<Result<Vec<_>, _>>()?
            .into_iter()
            .flatten()
            .collect();
        CorrectionDebt::from_entries(entries)
    }

    /// OC — the record's obligation history (C3d's Strict admission names
    /// the cause it refuses for, `strict_admission::check`).
    pub fn history(&self) -> ObligationHistory {
        self.obligation_history
    }

    /// OC — does this save prove its joiner owes nothing? Its history is
    /// `Complete` and it carries no debt. (An unreadable save has no
    /// `JoinerSave`: [`crate::server::ServerPlayer::obligations_proven_zero`]
    /// covers it.) For C3d's Strict admission and the handover's eligibility.
    pub fn obligations_proven_zero(&self) -> bool {
        self.obligation_history == ObligationHistory::Complete && self.owed.is_empty()
    }

    /// Does a record file lead with a version that can carry bound personal
    /// progress and that this build still accepts in place: the current one
    /// (v6), v5, which lacks the off-hand, or v4, which also lacks a position. v2 (the immutable
    /// checkpoint seed) and v3 are not.
    pub(crate) fn is_current_bound_version(bytes: &[u8]) -> bool {
        matches!(bytes.first(), Some(&VERSION) | Some(&VERSION_V5) | Some(&VERSION_V4))
    }

    /// A genuine v4 body of this record (the layout the last build wrote), for
    /// tests of what must still be read in place.
    #[cfg(test)]
    pub(crate) fn encode_v4_for_tests(&self) -> Vec<u8> {
        let v4 = JoinerSaveV4 {
            version: VERSION_V4,
            slots: self.slots.clone(),
            armour: self.armour,
            health: self.health,
            hunger: self.hunger,
            spawn: self.spawn,
            run_id: self.calendar_id,
            slept_night: self.slept_night,
            owed: self.owed.clone(),
            obligation_history: self.obligation_history,
            personal: self.personal.clone(),
        };
        bincode::serialize(&v4).unwrap()
    }

    /// A genuine v5 body of this record (the layout the build before the
    /// off-hand wrote), for tests of what must still be read.
    #[cfg(test)]
    pub(crate) fn encode_v5_for_tests(&self) -> Vec<u8> {
        let v5 = JoinerSaveV5 {
            version: VERSION_V5,
            slots: self.slots.clone(),
            armour: self.armour,
            health: self.health,
            hunger: self.hunger,
            spawn: self.spawn,
            calendar_id: self.calendar_id,
            slept_night: self.slept_night,
            owed: self.owed.clone(),
            obligation_history: self.obligation_history,
            personal: self.personal.clone(),
            pose: self.pose,
        };
        bincode::serialize(&v5).unwrap()
    }

    /// v5 — where the body was when this was saved, if the record says and
    /// the spot is within the playable range.
    pub(crate) fn pose(&self) -> Option<JoinerPose> {
        self.pose.filter(JoinerPose::in_range)
    }

    /// Keep slice 2b — what a restored joiner's body doesn't get from the
    /// checkpoint: its bound personal record and its obligation history. Its
    /// correction debt stays in this record until it re-attaches (the join's
    /// window sync carries it), so the slot waits, unsaved
    /// (`ServerPlayer::awaiting_reattach`).
    pub(crate) fn restore_session(&self, sp: &mut crate::server::ServerPlayer) {
        sp.personal = self.personal.clone();
        sp.obligations.merge(self.obligation_history);
        sp.awaiting_reattach = true;
    }

    /// Whether the life this record holds is over (it is restored dead, to its death screen).
    pub(crate) fn is_dead(&self) -> bool {
        self.health <= 0.0
    }

    /// Restore the vitals onto joiner `sp`'s body, and the save's obligation
    /// history onto its session (`ServerPlayer::obligations`: an incomplete
    /// save makes the session incomplete, keeping a cause already there). Its
    /// night number stands only under the calendar it was counted in.
    pub fn restore_vitals(&self, sp: &mut crate::server::ServerPlayer, calendar_id: [u8; 16]) {
        sp.combat.health = self.health;
        sp.combat.hunger = self.hunger;
        sp.combat.dead = self.is_dead();
        sp.death_handled = sp.combat.dead;
        sp.slept_night = (self.calendar_id == calendar_id)
            .then_some(self.slept_night)
            .flatten();
        sp.obligations.merge(self.obligation_history);
    }
}

impl crate::server::ServerPlayer {
    /// OC — does this joiner provably owe no correction debt? Its session's
    /// history is `Complete` (no v1 save, no unreadable save, no overflow)
    /// and its effective debt (the waiting events folded in) is empty. For
    /// C3d's Strict admission and the handover's eligibility.
    #[allow(dead_code)] // consumed by C3d (Strict admission) and the handover (eligibility)
    pub fn obligations_proven_zero(&self) -> bool {
        !self.awaiting_reattach
            && self.obligations.get() == ObligationHistory::Complete
            && crate::window_events::effective_window_and_debt(self)
                .debt
                .is_empty()
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl crate::server::GameServer {
    pub(crate) fn joiner_path(&self, pk: [u8; 32]) -> std::path::PathBuf {
        crate::save::world_dir(&self.world_name)
            .join("joiners")
            .join(format!("{}.dat", crate::hosted_server::pubkey_to_npub(&pk)))
    }
    pub(crate) fn load_joiner(&mut self, i: usize) -> Option<JoinerSave> {
        let pk = self.players.get(i)?.verified_pubkey?;
        // The load settled any stage; this is for one a failed publish left since.
        if let Err(error) = self.settle_joiner_stage() {
            log::warn!("Joiner records staged for a save can't be settled: {error}");
            self.failed_joiner_reads.insert(pk);
            self.players[i].personal_read_failed = true;
            self.players[i].obligations.mark(IncompleteCause::Unreadable);
            return None;
        }
        self.read_joiner(i, true)
    }

    /// [`Self::load_joiner`], reading the record as it lies, settling no stage and
    /// making a frozen seed's record in memory only: a Keep restore's read, which
    /// writes nothing.
    pub(crate) fn load_joiner_unsettled(&mut self, i: usize) -> Option<JoinerSave> {
        self.read_joiner(i, false)
    }

    fn read_joiner(&mut self, i: usize, may_write: bool) -> Option<JoinerSave> {
        let pk = self.players.get(i)?.verified_pubkey?;
        let path = self.joiner_path(pk);
        match crate::handover::live::personal_adapter::proof(&crate::save::world_dir(&self.world_name)) {
            Ok(Some(proof)) if proof.has_participant(pk) => {
                if let Err(error) = proof.confirm_authority_durable(&crate::save::world_dir(&self.world_name)) {
                    log::warn!("Personal authority is not durable: {error}");
                    self.failed_joiner_reads.insert(pk);
                    self.players[i].personal_read_failed = true;
                    self.players[i].obligations.mark(IncompleteCause::Unreadable);
                    return None;
                }
                let world = crate::save::world_dir(&self.world_name);
                let read = if may_write {
                    crate::handover::live::personal_adapter::load_or_bootstrap(&world, pk, &proof)
                } else {
                    crate::handover::live::personal_adapter::load_or_bootstrap_unwritten(&world, pk, &proof)
                };
                match read {
                    Ok(saved) => return saved,
                    Err(error) => {
                        log::warn!("Personal restore for {} refused: {error}", crate::hosted_server::pubkey_to_npub(&pk));
                        self.failed_joiner_reads.insert(pk);
                        self.players[i].personal_read_failed = true;
                        self.players[i].obligations.mark(IncompleteCause::Unreadable);
                        return None;
                    }
                }
            }
            Err(error) => {
                log::warn!("Personal authority refused: {error}");
                self.failed_joiner_reads.insert(pk);
                self.players[i].personal_read_failed = true;
                return None;
            }
            _ => ()
        }
        let read = std::fs::File::open(&path);
        let saved = if matches!(&read, Err(e) if e.kind() == std::io::ErrorKind::NotFound) {
            None
        } else {
            let mut current_v3 = false;
            let result = read
                .map_err(|e| e.to_string())
                .and_then(|mut file| {
                    let mut leading = [0];
                    current_v3 = std::io::Read::read(&mut file, &mut leading).map_err(|e| e.to_string())? == 1 && matches!(leading[0], 3..=VERSION);
                    std::io::Seek::rewind(&mut file).map_err(|e| e.to_string())?;
                    crate::save::read_bounded(file, MAX_JOINER_SAVE_BYTES)
                })
                .and_then(|bytes| JoinerSave::decode(&bytes));
            match result {
                Ok(saved) if saved.personal.is_none() => Some(saved),
                Ok(saved) if saved.personal.as_ref().is_some_and(|personal| matches!(personal.binding,
                    crate::progression::GameplayBinding::WorldLocal { scope, player: crate::progression::WorldPlayer::Npub(key) }
                        if Some(scope) == self.world.quest_scope && key == pk)) => Some(saved),
                Ok(_) => {
                    log::warn!("Bound personal record has no matching imported authority");
                    self.failed_joiner_reads.insert(pk);
                    self.players[i].personal_read_failed = true;
                    None
                },
                Err(e) => {
                    log::warn!("Joiner save {} was not loaded: {e}", path.display());
                    self.failed_joiner_reads.insert(pk);
                    // An unreadable current record could hold a bound personal
                    // authority. Missing proof must not turn it into a kit.
                    if current_v3 { self.players[i].personal_read_failed = true; }
                    None
                }
            }
        };
        // OC (A1) — a joiner whose save didn't load this run can't prove
        // what it owed: its session starts `Incomplete(Unreadable)`.
        if self.failed_joiner_reads.contains(&pk) {
            self.players[i]
                .obligations
                .mark(IncompleteCause::Unreadable);
        }
        saved
    }
    /// What a save of slot `i` would write now. `None`: nothing, for a guest, a
    /// local slot or a joiner not back in the world. `Err`: it must not be saved.
    fn joiner_record(&self, i: usize) -> Result<Option<([u8; 32], JoinerSave)>, String> {
        let Some(pk) = self.joiner_slot(i)? else {
            return Ok(None);
        };
        // M-1: never written into a retired world (or a refused one).
        crate::save::refuse_write_over_newer_save(&crate::save::world_dir(&self.world_name))?;
        Ok(Some((pk, self.joiner_capture(i)?)))
    }

    /// The persona of slot `i` if a save of it is due: `None` for a guest, a local slot or
    /// a joiner not back in the world, `Err` if it must not be saved. Reads no file.
    pub(crate) fn joiner_slot(&self, i: usize) -> Result<Option<[u8; 32]>, String> {
        let Some(sp) = self
            .players
            .get(i)
            .filter(|sp| sp.server_simulated && sp.is_in_world() && !sp.awaiting_reattach)
        else {
            return Ok(None);
        };
        let Some(pk) = sp.verified_pubkey else {
            return Ok(None);
        };
        if sp.personal_read_failed || self.failed_joiner_reads.contains(&pk) {
            return Err(format!(
                "Preserving unreadable joiner save {}",
                self.joiner_path(pk).display()
            ));
        }
        Ok(Some(pk))
    }

    /// What slot `i` (which [`Self::joiner_slot`] named) would write: its capture. Reads no file.
    fn joiner_capture(&self, i: usize) -> Result<JoinerSave, String> {
        JoinerSave::capture_projected(&self.players[i], self.calendar_id)
    }

    /// Every connected joiner's record as a save would stage it, from memory: the same
    /// bytes as [`Self::joiner_rows`], without the checks of the disk it makes first (a
    /// retired world, the `handover/` guard, the record's directory). The authority's
    /// record set uses it.
    pub(crate) fn joiner_rows_in_memory(&self) -> Result<Vec<crate::joiner_stage::Row>, String> {
        let mut rows = Vec::new();
        for (i, _) in self.players.iter().enumerate().filter(|(_, sp)| sp.connected) {
            if let Some(pk) = self.joiner_slot(i)? {
                let bytes = crate::handover::live::personal_adapter::encode_record(pk, &self.joiner_capture(i)?)?;
                rows.push(crate::joiner_stage::Row { name: Self::joiner_file_name(&pk), bytes });
            }
        }
        Ok(rows)
    }

    fn joiner_file_name(pk: &[u8; 32]) -> String {
        format!("{}.dat", crate::hosted_server::pubkey_to_npub(pk))
    }
    /// Write slot `i`'s record now, outside any world save (a joiner leaving; see
    /// Spec 02 §8.2.1 for what that leaves open). A stage a failed publish left
    /// goes first, so its older record can't land on this one later.
    pub(crate) fn save_joiner(&self, i: usize) -> Result<(), String> {
        let Some((pk, saved)) = self.joiner_record(i)? else {
            return Ok(());
        };
        self.settle_joiner_stage()?;
        let bytes = saved.encode()?;
        crate::handover::live::personal_adapter::write(&crate::save::world_dir(&self.world_name), pk, &saved)?;
        self.stored_records.note_joiner(&self.joiner_path(pk), &bytes);
        self.players[i].lock_unsaved.set(false);
        Ok(())
    }
    /// Every connected joiner's record for a world save to stage, and why any
    /// can't be saved.
    pub(crate) fn joiner_rows(&self) -> (Vec<crate::joiner_stage::Row>, Vec<String>) {
        let (rows, refused) = self.joiner_rows_by_seat();
        (rows.into_iter().map(|(_, row)| row).collect(), refused.into_iter().map(|(_, why)| why).collect())
    }
    /// [`Self::joiner_rows`], each row and refusal with its seat.
    fn joiner_rows_by_seat(&self) -> (Vec<(usize, crate::joiner_stage::Row)>, Vec<(usize, String)>) {
        let world = crate::save::world_dir(&self.world_name);
        let mut rows = Vec::new();
        let mut refused = Vec::new();
        for (i, _) in self.players.iter().enumerate().filter(|(_, sp)| sp.connected) {
            let row = self.joiner_record(i).and_then(|record| {
                record
                    .map(|(pk, saved)| {
                        let bytes = crate::handover::live::personal_adapter::checked_record(&world, pk, &saved)?;
                        Ok(crate::joiner_stage::Row { name: Self::joiner_file_name(&pk), bytes })
                    })
                    .transpose()
            });
            match row {
                Ok(Some(row)) => rows.push((i, row)),
                Ok(None) => {}
                Err(why) => refused.push((i, why)),
            }
        }
        (rows, refused)
    }
    /// Finish or drop any stage beside this world's sidecars, telling the
    /// checkpoint's records what lands.
    pub(crate) fn settle_joiner_stage(&self) -> Result<(), String> {
        crate::joiner_stage::settle(
            &crate::save::world_dir(&self.world_name),
            crate::joiner_stage::Commit::Either,
            &mut |path, bytes| self.stored_records.note_joiner(path, bytes),
        )
    }
    /// A host's save, whose commit is inside `save`: stage the joiners' records
    /// for it, then publish them. A host's world saves past one joiner's refused
    /// record, which stands as it is on disk and is reported in the `Err`; a
    /// stage that can't be written stops the save before its commit.
    ///
    /// `preflight` runs first, before anything on disk changes: the save guard
    /// (`save::check_world_save_size`, Spec 02 §8.4), so a world too big to save
    /// never settles a pending stage.
    pub(crate) fn save_with_joiners(
        &self,
        preflight: impl FnOnce() -> Result<(), String>,
        save: impl FnOnce(&mut crate::save::BeforeCommit<'_>) -> Result<(), String>,
    ) -> Result<(), String> {
        preflight()?;
        self.settle_joiner_stage()?;
        let world = crate::save::world_dir(&self.world_name);
        let (rows, refused) = self.joiner_rows_by_seat();
        // Tier 3 S6b-2 (§R.2 b) — a seat whose build lock is not yet in any published record and whose record
        // cannot be captured now stops the save before its commit: committing the anchor past the old, undebited
        // record on disk would duplicate the lock on a restart. The world stays at its last save.
        if let Some((i, why)) = refused.iter().find(|(i, _)| self.players[*i].lock_unsaved.get()) {
            log::error!("joined build: slot {i}'s record cannot be saved after its build's debit; the save stops: {why}");
            return Err(format!("A joiner's record after a build could not be saved: {why}"));
        }
        let seats: Vec<usize> = rows.iter().map(|(i, _)| *i).collect();
        let rows: Vec<_> = rows.into_iter().map(|(_, row)| row).collect();
        let committed = save(&mut |encoded| {
            if rows.is_empty() { Ok(()) } else { crate::joiner_stage::stage(&world, &rows, encoded) }
        });
        let published = self.settle_joiner_stage();
        committed.and(published)?;
        for i in seats {
            self.players[i].lock_unsaved.set(false);
        }
        let refused: Vec<String> = refused.into_iter().map(|(_, why)| why).collect();
        if refused.is_empty() { Ok(()) } else { Err(refused.join("; ")) }
    }
    /// Write every connected joiner's record now, outside any commit. The game
    /// saves through [`Self::try_save`] and [`Self::save_with_joiners`]; a test
    /// that only wants the records on disk comes here.
    #[cfg(test)]
    pub(crate) fn save_joiners(&self) -> Result<(), String> {
        let errors: Vec<_> = self
            .players
            .iter()
            .enumerate()
            .filter(|(_, sp)| sp.connected)
            .filter_map(|(i, _)| self.save_joiner(i).err())
            .collect();
        if errors.is_empty() {
            Ok(())
        } else {
            Err(errors.join("; "))
        }
    }
}
#[cfg(target_arch = "wasm32")]
impl crate::server::GameServer {
    pub(crate) fn load_joiner(&mut self, _: usize) -> Option<JoinerSave> {
        None
    }
    pub(crate) fn save_joiner(&self, _: usize) -> Result<(), String> {
        Ok(())
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;
    fn server() -> crate::server::GameServer {
        let mut s = crate::server::GameServer::new(1, "sidecar".into(), 42);
        let sp = &mut s.players[0];
        sp.server_simulated = true;
        sp.verified_pubkey = Some([1; 32]);
        sp.enter_world();
        s
    }
    /// CP6 review M-1: one retirement record beside a world refuses every
    /// opener and writer through the `save_refusal_in` choke point (and the
    /// direct load guards), and nothing in the folder changes.
    #[test]
    fn handover_retired_world_is_refused_by_every_open_and_save_path() {
        let _g = crate::save::WorldsRootGuard::new("retired-paths");
        let s = server();
        let dir = crate::save::world_dir("sidecar");
        let meta = crate::save::WorldMeta::new("sidecar");
        crate::save::save_world_meta("sidecar", &meta).unwrap();
        let store = crate::handover::live::authority::store(&dir).unwrap();
        store.persist(crate::handover::durable::MarkerKind::Retired, [4; 16], b"a retirement record").unwrap();
        let snapshot = |d: &std::path::Path| {
            let mut v: Vec<(std::path::PathBuf, Vec<u8>)> = Vec::new();
            let mut stack = vec![d.to_path_buf()];
            while let Some(p) = stack.pop() {
                for e in std::fs::read_dir(&p).unwrap() {
                    let e = e.unwrap().path();
                    if e.is_dir() {
                        stack.push(e);
                    } else {
                        v.push((e.clone(), std::fs::read(&e).unwrap()));
                    }
                }
            }
            v.sort();
            v
        };
        let before = snapshot(&dir);
        let slot = crate::player_slot::PlayerSlot::new(0, glam::Vec3::new(0.0, 70.0, 0.0), 1.0);
        let w = crate::world::World::new();
        let save = crate::save::minimal_world_save_for_tests(1);
        let paths: Vec<(&str, Result<(), String>)> = vec![
            ("lobby/open, online host, dedicated server", crate::save::world_open_refusal("sidecar").map_or(Ok(()), Err)),
            ("load", crate::save::load_world("sidecar", &mut crate::world::World::new()).map(|_| ())),
            ("load autosave", crate::save::load_autosave("sidecar", &mut crate::world::World::new()).map(|_| ())),
            ("meta", crate::save::save_world_meta("sidecar", &meta)),
            ("world folder", crate::save::write_world_folder("sidecar", &meta, &save, &w)),
            ("save", crate::save::save_world("sidecar", &w, std::slice::from_ref(&slot), 1, &[], &[], None, None)),
            ("autosave", crate::save::autosave_world("sidecar", &w, std::slice::from_ref(&slot), 1, &[], &[], None, None)),
            ("server save", s.try_save()),
            ("joiner save", s.save_joiner(0)),
        ];
        for (path, r) in paths {
            let e = r.err().unwrap_or_else(|| panic!("{path}: a retired world was not refused"));
            assert!(e.contains(crate::handover::live::copy::AUTHORITY_UNREADABLE) || e.contains(crate::handover::live::copy::RETIRED), "{path}: {e}");
        }
        assert_eq!(snapshot(&dir), before, "a refused path wrote into the retired world");
    }
    /// Which leading bytes a local seat may take a bound record under: v6,
    /// v5 and v4. The v2 checkpoint seed and v3 stay refused.
    #[test]
    fn only_v4_v5_and_v6_records_are_current_bound_versions() {
        let s = server();
        let v6 = JoinerSave::capture(&s.players[0], [1; 16]).encode().unwrap();
        assert!(JoinerSave::is_current_bound_version(&v6));
        assert!(JoinerSave::is_current_bound_version(&JoinerSave::capture(&s.players[0], [1; 16]).encode_v5_for_tests()));
        assert!(JoinerSave::is_current_bound_version(&JoinerSave::capture(&s.players[0], [1; 16]).encode_v4_for_tests()));
        for other in [0u8, 1, 2, 3, 7] {
            assert!(!JoinerSave::is_current_bound_version(&[other]), "v{other}");
        }
        assert!(!JoinerSave::is_current_bound_version(&[]));
        JoinerSave::decode(&JoinerSave::capture(&s.players[0], [1; 16]).encode_v4_for_tests()).expect("the v4 body reads");
    }

    /// v101 (off-hand plan, slice 2) — the sidecar (v6) round-trips the
    /// off-hand, and a v5 sidecar, which has none, still loads: with the
    /// off-hand empty and everything else as it was.
    #[test]
    fn the_sidecar_round_trips_the_off_hand_and_a_v5_sidecar_loads_it_empty() {
        let mut s = server();
        let torch = ItemStack::new_block(crate::block::TORCH, 5);
        s.players[0].offhand = Some(torch.clone());
        s.players[0].inventory.set_slot(0, Some(ItemStack::new_block(crate::block::STONE, 7)));
        s.players[0].combat.hunger = 9;
        let saved = JoinerSave::capture(&s.players[0], [1; 16]);
        let bytes = saved.encode().unwrap();
        assert_eq!(bytes[0], 6, "the writer writes v6");
        let back = JoinerSave::decode(&bytes).unwrap().window().unwrap();
        assert_eq!(back.offhand, Some(torch), "the off-hand comes back");
        assert_eq!(back.inv.slot(0), Some(&ItemStack::new_block(crate::block::STONE, 7)));
        // The v5 body of the same record.
        let old = saved.encode_v5_for_tests();
        assert_eq!(old[0], 5);
        let loaded = JoinerSave::decode(&old).expect("a v5 sidecar still loads");
        let window = loaded.window().unwrap();
        assert_eq!(window.offhand, None, "no off-hand in a v5 record");
        assert_eq!(window.inv.slot(0), Some(&ItemStack::new_block(crate::block::STONE, 7)), "the rest is as it was");
        assert_eq!(loaded.hunger, 9);
        assert_eq!(loaded.encode().unwrap()[0], 6, "and is written as v6 from then on");
        // v4 and older upgrade with the off-hand empty too.
        assert_eq!(JoinerSave::decode(&saved.encode_v4_for_tests()).unwrap().window().unwrap().offhand, None);
        // A v6 body cut short (a v5 body under a v6 label) is refused, not misread.
        let mut forged = old.clone();
        forged[0] = 6;
        assert!(JoinerSave::decode(&forged).is_err(), "a v5 layout labelled v6 is refused");
    }

    /// A record keeps a body's position only while that body is alive and the
    /// position is a real one: a dead body respawns at its spawn, and a
    /// non-finite one would have the record refused whole.
    #[test]
    fn capture_keeps_the_pose_of_a_living_finite_body_only() {
        let mut s = server();
        s.players[0].player.pos = glam::Vec3::new(10.5, 70.0, -3.5);
        s.players[0].yaw = 0.5;
        let pose = JoinerSave::capture(&s.players[0], [1; 16]).pose().expect("a living body keeps its pose");
        assert_eq!((pose.pos, pose.yaw), ([10.5, 70.0, -3.5], 0.5));

        s.players[0].combat.dead = true;
        assert_eq!(JoinerSave::capture(&s.players[0], [1; 16]).pose(), None, "a dead body respawns at its spawn");
        s.players[0].combat.dead = false;

        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let mut moved = s.players[0].player.pos;
            moved.y = bad;
            s.players[0].player.pos = moved;
            let record = JoinerSave::capture(&s.players[0], [1; 16]);
            assert_eq!(record.pose(), None, "{bad}");
            JoinerSave::decode(&record.encode().expect("the record itself is still written")).expect("and read");
        }
        s.players[0].player.pos = glam::Vec3::new(1.0, 70.0, 1.0);
        s.players[0].yaw = f32::NAN;
        assert_eq!(JoinerSave::capture(&s.players[0], [1; 16]).pose(), None, "a look that isn't finite");
    }

    /// A position nowhere near the playable range (a hand-edited file) counts
    /// as no saved position, and the record still loads.
    #[test]
    fn a_pose_beyond_the_playable_range_is_no_saved_position() {
        let s = server();
        let mut save = JoinerSave::capture(&s.players[0], [1; 16]);
        let limit = crate::commands::builtins::tp::MAX_COORD;
        for (pos, kept) in [
            ([limit, 70.0, -limit], true),
            ([limit + 1.0, 70.0, 0.0], false),
            ([0.0, 70.0, -limit - 1.0], false),
            ([0.0, f32::MAX, 0.0], false),
            ([1e9, 70.0, 0.0], false),
        ] {
            save.pose = Some(JoinerPose { pos, yaw: 0.0, pitch: 0.0 });
            let back = JoinerSave::decode(&save.encode().unwrap()).expect("the record loads either way");
            assert_eq!(back.pose().is_some(), kept, "{pos:?}");
        }
    }

    #[test]
    fn sidecar_round_trips_whole_effective_window_and_run_scoped_night() {
        let _g = crate::save::WorldsRootGuard::new("sidecar-full");
        let mut s = server();
        let sp = &mut s.players[0];
        sp.inventory
            .set_slot(7, Some(ItemStack::new_block(crate::block::STONE, 3)));
        sp.cursor = Some(ItemStack::new_block(crate::block::DIRT, 4));
        sp.craft_grid[2][2] = Some(ItemStack::new_material(crate::item::MaterialId::Diamond, 2));
        sp.armour[3] = Some(crate::armour::ArmourItem::new(
            crate::armour::ArmourSlot::Boots,
            crate::armour::ArmourMaterial::Iron,
        ));
        let mut plan = crate::plan::PlanData::debug_3x3_stone();
        plan.name = "Captured locally".into();
        let marker = crate::plan::marker(&plan);
        sp.inventory.set_slot(
            9,
            Some(ItemStack {
                item: Item::Plan(plan),
                count: 1,
            }),
        );
        sp.combat.health = 7.0;
        sp.combat.hunger = 9;
        sp.spawn_pos = glam::Vec3::new(4.5, 70.0, 9.5);
        sp.slept_night = Some(3);
        crate::window_events::queue(
            sp,
            crate::window_events::WindowEvent::Grant(ItemStack::new_block(crate::block::DIRT, 2)),
            0,
        );
        let expected =
            crate::inventory_sync::packet(&crate::window_events::effective_window(sp), &Default::default(), 1);
        s.save_joiner(0).unwrap();
        let path = s.joiner_path([1; 32]);
        assert!(
            path.file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with("npub1")
        );
        let saved = s.load_joiner(0).unwrap();
        assert_eq!(
            crate::inventory_sync::packet(&saved.window().unwrap(), &Default::default(), 1),
            expected
        );
        let restored_window = saved.window().unwrap();
        let Item::Plan(p) = &restored_window.inv.slot(9).unwrap().item else {
            panic!("Plan lost")
        };
        assert_eq!(p.marker, Some(marker));
        assert!(p.cells.is_empty());
        s.players[0].enter_world();
        saved.restore_vitals(&mut s.players[0], s.run_id);
        assert_eq!(
            (
                s.players[0].combat.health,
                s.players[0].combat.hunger,
                s.players[0].slept_night
            ),
            (7.0, 9, Some(3))
        );
        let mut restarted = server();
        let old_run = s.run_id;
        assert_ne!(restarted.run_id, old_run);
        let saved = restarted.load_joiner(0).unwrap();
        saved.restore_vitals(&mut restarted.players[0], restarted.run_id);
        assert_eq!(restarted.players[0].slept_night, None);
        assert_eq!(
            crate::inventory_sync::packet(&saved.window().unwrap(), &Default::default(), 1),
            expected
        );
    }
    #[test]
    fn sidecar_guests_never_write_and_bad_files_survive_later_saves() {
        let _g = crate::save::WorldsRootGuard::new("sidecar-bad");
        let mut s = server();
        s.players[0].verified_pubkey = None;
        s.save_joiner(0).unwrap();
        assert!(!crate::save::world_dir("sidecar").exists());
        s.players[0].verified_pubkey = Some([1; 32]);
        let path = s.joiner_path([1; 32]);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        for bytes in [
            vec![255],
            b"corrupt old data".to_vec(),
            vec![0; 64 * 1024 + 1],
        ] {
            std::fs::write(&path, &bytes).unwrap();
            assert!(s.load_joiner(0).is_none());
            assert!(s.save_joiners().is_err());
            assert_eq!(std::fs::read(&path).unwrap(), bytes);
        }
    }
    #[test]
    fn sidecar_dead_window_stays_dead_and_dedicated_save_has_fresh_local_player() {
        let _g = crate::save::WorldsRootGuard::new("sidecar-no-p0");
        let mut s = server();
        s.players[0].combat.health = 0.0;
        s.players[0].combat.dead = true;
        s.players[0]
            .inventory
            .set_slot(0, Some(ItemStack::new_block(crate::block::STONE, 9)));
        s.try_save().unwrap();
        let (world, _) =
            crate::save::load_world("sidecar", &mut crate::world::World::new()).unwrap();
        assert!(world.players.is_empty());
        assert!(world.inventory.is_empty());
        assert_eq!(world.player_health, 20.0);
        let saved = s.load_joiner(0).unwrap();
        s.players[0].enter_world();
        saved.restore_vitals(&mut s.players[0], s.run_id);
        assert!(s.players[0].combat.dead);
        assert!(s.players[0].death_handled);
    }
}

/// OC (2026-10-09) — the obligation carrier: a joiner save carries the
/// window's correction debt (v2) and its obligation history.
#[cfg(all(test, not(target_arch = "wasm32")))]
mod oc_tests {
    use super::*;
    use crate::container_window::ItemDelta;
    use crate::server::ServerPlayer;
    use crate::window_events::{self, WindowEvent};

    const STONE: u16 = crate::block::STONE;

    fn server() -> crate::server::GameServer {
        let mut s = crate::server::GameServer::new(1, "oc".into(), 42);
        let sp = &mut s.players[0];
        sp.server_simulated = true;
        sp.verified_pubkey = Some([1; 32]);
        sp.enter_world();
        s
    }

    fn stone() -> Item {
        Item::Block(STONE)
    }

    fn take(item: &Item, n: u8) -> ItemDelta {
        ItemDelta { take: vec![(0, ItemStack { item: item.clone(), count: n })], give: vec![] }
    }

    fn give(item: &Item, n: u8) -> ItemDelta {
        ItemDelta { take: vec![], give: vec![ItemStack { item: item.clone(), count: n }] }
    }

    fn correction(delta: ItemDelta) -> WindowEvent {
        WindowEvent::Correction(Box::new(crate::window_ops::Correction {
            client: delta.clone(),
            own: Some(delta),
            view: crate::window_ops::ViewEvent::Sets { sets: Vec::new(), furnace: None },
        }))
    }

    /// A short take on the server copy's live ledger — NOT one of the apply
    /// sites that mark a session (`window_events::apply_own_now`, the
    /// numbered path): only a capture sees what it does.
    fn owe(sp: &mut ServerPlayer, item: &Item, n: u8) {
        sp.window_events.debt.apply(&mut sp.inventory, &mut sp.craft_grid, &mut sp.cursor, &mut sp.armour, &mut None, &take(item, n));
    }

    /// Every tool and armour piece kind, by the wire's own decode.
    fn every_tool_and_armour() -> Vec<Item> {
        let mut out = Vec::new();
        for a in 0..=255u8 {
            for b in 0..=255u8 {
                let tool = crate::protocol::WireItem::Tool { tool_type: a, material: b, durability: 1 };
                out.extend(crate::inventory::item_from_wire_full(&tool));
                let piece = crate::protocol::WireItem::Armour { slot: a, material: b, durability: 1 };
                out.extend(crate::inventory::item_from_wire_full(&piece));
            }
        }
        out
    }

    /// `n` pairwise-unequal items of the largest non-Plan encodings (tools
    /// and armour at every durability).
    fn large_items(n: usize) -> Vec<Item> {
        let mut out = Vec::new();
        for kind in every_tool_and_armour() {
            let max = match &kind {
                Item::Tool(t) => crate::crafting::Tool::new(t.tool_type, t.material).durability,
                Item::Armour(a) => crate::armour::max_durability(a.slot, a.material),
                _ => unreachable!(),
            };
            for d in 1..=max {
                let mut item = kind.clone();
                match &mut item {
                    Item::Tool(t) => t.durability = d,
                    Item::Armour(a) => a.durability = d,
                    _ => unreachable!(),
                }
                out.push(item);
                if out.len() == n {
                    return out;
                }
            }
        }
        panic!("fewer than {n} distinct tools and armour pieces");
    }

    fn every_item() -> Vec<Item> {
        let reg = crate::block::BlockRegistry::new();
        // Every block that is an item: not a Work Plaque or a Ribbon (Tier 3 S9-1, `works::never_an_item`).
        let mut out: Vec<Item> = (1..reg.len() as u16).filter(|id| !crate::works::never_an_item(*id)).map(Item::Block).collect();
        out.extend((0..=u16::MAX).filter_map(|v| crate::item::MaterialId::try_from(v).ok()).map(Item::Material));
        for kind in every_tool_and_armour() {
            let max = match &kind {
                Item::Tool(t) => crate::crafting::Tool::new(t.tool_type, t.material).durability,
                Item::Armour(a) => crate::armour::max_durability(a.slot, a.material),
                _ => unreachable!(),
            };
            for d in [1, max / 2, max] {
                let mut item = kind.clone();
                match &mut item {
                    Item::Tool(t) => t.durability = d.max(1),
                    Item::Armour(a) => a.durability = d.max(1),
                    _ => unreachable!(),
                }
                out.push(item);
            }
        }
        out
    }

    fn v1_of(save: JoinerSave) -> JoinerSaveV1 {
        JoinerSaveV1 {
            version: 1,
            slots: save.slots,
            armour: save.armour,
            health: save.health,
            hunger: save.hunger,
            spawn: save.spawn,
            run_id: save.calendar_id,
            slept_night: save.slept_night,
        }
    }

    fn write_record(s: &crate::server::GameServer, bytes: &[u8]) -> std::path::PathBuf {
        let path = s.joiner_path([1; 32]);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, bytes).unwrap();
        path
    }

    /// Brief: raw debt 1 plus a waiting correction give 1 → saved debt
    /// empty, slot empty, no double charge.
    #[test]
    fn oc_capture_takes_the_debt_from_the_windows_own_fold() {
        let mut s = server();
        let run_id = s.run_id;
        let sp = &mut s.players[0];
        owe(sp, &stone(), 1);
        assert_eq!(sp.window_events.debt.owed(&stone()), 1);
        let n = window_events::queue(sp, correction(give(&stone(), 1)), 0);
        let saved = JoinerSave::capture(sp, run_id);
        let w = saved.window().unwrap();
        assert!(w.inv.slots_iter().all(|s| s.is_none()), "the waiting give pays the debt: nothing lands");
        assert!(saved.debt().unwrap().is_empty(), "the give that paid the debt is in the fold: owed again would be a double charge");
        window_events::apply_through(sp, n, 0);
        assert!(sp.window_events.debt.is_empty() && sp.inventory.slots_iter().all(|s| s.is_none()));
    }

    /// v1 bytes (from the retained v1 type; the layout itself is pinned by
    /// literal bytes in `oc_v1_literal_bytes_pin_the_layout`) load as
    /// `Incomplete(LegacyV1)` with today's window and empty debt; a Mirror
    /// session begun from them still writes `Incomplete(LegacyV1)` (v2).
    #[test]
    fn oc_v1_golden_bytes_load_legacy_and_stay_legacy_after_a_session() {
        let _g = crate::save::WorldsRootGuard::new("oc-v1");
        let mut s = server();
        let run_id = s.run_id;
        let sp = &mut s.players[0];
        sp.inventory.set_slot(3, Some(ItemStack::new_block(STONE, 5)));
        sp.cursor = Some(ItemStack::new_block(crate::block::DIRT, 2));
        sp.combat.health = 11.0;
        sp.combat.hunger = 7;
        owe(sp, &stone(), 2);
        let expected = crate::inventory_sync::packet(&window_events::effective_window(sp), &Default::default(), 1);
        let golden = bincode::serialize(&v1_of(JoinerSave::capture(sp, run_id))).unwrap();
        assert_eq!(golden[0], 1, "a v1 record's first byte is its version");
        let path = write_record(&s, &golden);
        let saved = s.load_joiner(0);
        assert!(saved.is_some(), "v1 golden bytes must load (by the v1 layout)");
        let saved = saved.unwrap();
        assert_eq!(saved.history(), ObligationHistory::Incomplete(IncompleteCause::LegacyV1));
        assert!(saved.debt().unwrap().is_empty(), "a v1 record carries no debt (today's behaviour)");
        assert_eq!(crate::inventory_sync::packet(&saved.window().unwrap(), &Default::default(), 1), expected);
        assert!(!saved.obligations_proven_zero());
        // The session it begins, then a Mirror session's debt, paid and owed.
        let mut next = server();
        let saved = next.load_joiner(0).unwrap();
        next.players[0].enter_world();
        saved.restore_vitals(&mut next.players[0], next.run_id);
        assert_eq!(next.players[0].obligations.get(), ObligationHistory::Incomplete(IncompleteCause::LegacyV1));
        window_events::apply_own_now(&mut next.players[0], &take(&stone(), 1), 0);
        window_events::apply_own_now(&mut next.players[0], &give(&stone(), 1), 0);
        assert!(next.players[0].window_events.debt.is_empty());
        next.save_joiner(0).unwrap();
        let bytes = std::fs::read(&path).unwrap();
        assert_eq!(bytes[0], 6, "the mutable writer writes v6; legacy readers have separate fixtures");
        let resaved = JoinerSave::decode(&bytes).unwrap();
        assert_eq!(resaved.history(), ObligationHistory::Incomplete(IncompleteCause::LegacyV1), "Incomplete is sticky");
        assert!(!next.players[0].obligations_proven_zero());
    }

    /// The v1 layout, pinned by literal bytes (not by the retained type
    /// agreeing with itself): a fixed all-empty fixture whose bincode fixint
    /// encoding was written out by hand from the v87 struct
    /// (`git show 1dc5725e:game/engine/src/joiner_save.rs`: `version: u8`,
    /// `slots: Vec<Slot>`, `armour: [Option<SavedArmourPiece>; 4]`,
    /// `health: f32`, `hunger: u8`, `spawn: [f32; 3]`, `run_id: [u8; 16]`,
    /// `slept_night: Option<u32>`). A later change to `Slot` / `SavedSlot` /
    /// the field order breaks one of the two assertions.
    #[test]
    fn oc_v1_literal_bytes_pin_the_layout() {
        const V1_GOLDEN: [u8; 415] = [
            // version
            0x01,
            // slots: Vec len = 46 (u64)
            0x2e, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
            // 46 slots, each Slot::Saved (u32 0) then SavedSlot::Empty (u32 0)
            0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
            0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
            0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
            0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
            0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
            0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
            0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
            0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
            0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
            0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
            0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
            0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
            0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
            0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
            0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
            0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
            0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
            0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
            0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
            0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
            0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
            0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
            0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
            0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
            0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
            0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
            0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
            0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
            0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
            0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
            0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
            0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
            0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
            0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
            0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
            0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
            0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
            0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
            0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
            0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
            0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
            0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
            0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
            0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
            0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
            0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
            // armour: [None; 4] (no length prefix, one tag byte each)
            0x00, 0x00, 0x00, 0x00,
            // health 17.5f32 = 0x418c0000, hunger 13
            0x00, 0x00, 0x8c, 0x41, 0x0d,
            // spawn [10.5, 80.0, -20.5] = 0x41280000, 0x42a00000, 0xc1a40000
            0x00, 0x00, 0x28, 0x41, 0x00, 0x00, 0xa0, 0x42, 0x00, 0x00, 0xa4, 0xc1,
            // run_id, then slept_night None
            0xa0, 0xa1, 0xa2, 0xa3, 0xa4, 0xa5, 0xa6, 0xa7, 0xa8, 0xa9, 0xaa, 0xab, 0xac, 0xad, 0xae, 0xaf,
            0x00,
        ];

        fn fixture() -> JoinerSaveV1 {
            JoinerSaveV1 {
                version: 1,
                slots: (0..46).map(|_| Slot::Saved(SavedSlot::Empty)).collect(),
                armour: [None; 4],
                health: 17.5,
                hunger: 13,
                spawn: [10.5, 80.0, -20.5],
                run_id: std::array::from_fn(|i| 0xa0 + i as u8),
                slept_night: None,
            }
        }
        assert_eq!(bincode::serialize(&fixture()).unwrap(), V1_GOLDEN, "the retained v1 type still writes v87's bytes");
        // The version-dispatching loader reads the literal bytes as v1.
        let loaded = JoinerSave::decode(&V1_GOLDEN).expect("v87's bytes load");
        assert_eq!(loaded.history(), ObligationHistory::Incomplete(IncompleteCause::LegacyV1));
        assert_eq!((loaded.health, loaded.hunger, loaded.spawn), (17.5, 13, [10.5, 80.0, -20.5]));
        assert_eq!(loaded.calendar_id, std::array::from_fn::<u8, 16, _>(|i| 0xa0 + i as u8));
        assert_eq!(loaded.slept_night, None);
        assert!(loaded.debt().unwrap().is_empty());
        assert!(loaded.window().unwrap().inv.slots_iter().all(|s| s.is_none()));
        assert!(!loaded.obligations_proven_zero());
    }

    /// Bounds: each violation makes the WHOLE record unreadable — never
    /// truncated — so it takes the unreadable path (file preserved, saves
    /// refused, session `Incomplete(Unreadable)`).
    #[test]
    fn oc_owed_bounds_make_the_whole_record_unreadable() {
        let _g = crate::save::WorldsRootGuard::new("oc-bounds");
        let cases: Vec<(&str, Vec<OwedEntry>)> = vec![
            ("257 entries", large_items(257).iter().map(|i| OwedEntry::capture(i, 1)).collect()),
            (
                "a Plan",
                vec![OwedEntry { item: SavedSlot::Plan { data: crate::plan::PlanData::debug_3x3_stone() }, units: 1 }],
            ),
            ("0 units", vec![OwedEntry::capture(&stone(), 0)]),
            ("two equal items", vec![OwedEntry::capture(&stone(), 1), OwedEntry::capture(&stone(), 2)]),
            ("an empty item", vec![OwedEntry { item: SavedSlot::Empty, units: 1 }]),
            ("units in the count", vec![OwedEntry { item: SavedSlot::Block { block_id: STONE, count: 2 }, units: 1 }]),
        ];
        for (why, owed) in cases {
            let mut s = server();
            let mut save = JoinerSave::capture(&s.players[0], s.run_id);
            save.owed = owed;
            let bytes = bincode::serialize(&save).unwrap();
            assert!(JoinerSave::decode(&bytes).is_err(), "{why}: refused by the reader");
            let path = write_record(&s, &bytes);
            assert!(s.load_joiner(0).is_none(), "{why}: never loaded");
            assert_eq!(
                s.players[0].obligations.get(),
                ObligationHistory::Incomplete(IncompleteCause::Unreadable),
                "{why}"
            );
            assert!(!s.players[0].obligations_proven_zero(), "{why}");
            assert!(s.save_joiners().is_err(), "{why}: saves refused");
            assert_eq!(std::fs::read(&path).unwrap(), bytes, "{why}: file bytes unchanged");
        }
        // At the cap exactly, it loads.
        let mut s = server();
        let mut save = JoinerSave::capture(&s.players[0], s.run_id);
        save.owed = large_items(256).iter().map(|i| OwedEntry::capture(i, 3)).collect();
        write_record(&s, &bincode::serialize(&save).unwrap());
        assert_eq!(s.load_joiner(0).unwrap().debt().unwrap().entries().len(), 256);
    }

    /// A capture whose fold holds more than 256 entries writes the first 256
    /// in live order and `Incomplete(Overflow)`; the save never fails over it.
    #[test]
    fn oc_capture_past_the_cap_keeps_the_first_256_and_writes_overflow() {
        let _g = crate::save::WorldsRootGuard::new("oc-overflow");
        let mut s = server();
        for item in large_items(300) {
            owe(&mut s.players[0], &item, 1);
        }
        assert_eq!(s.players[0].window_events.debt.entries().len(), 300);
        assert_eq!(s.players[0].obligations.get(), ObligationHistory::Complete, "no apply site saw it");
        s.save_joiner(0).expect("an overflowing debt never fails the save");
        let saved = s.load_joiner(0).expect("and the save reads back");
        assert_eq!(
            saved.history(),
            ObligationHistory::Incomplete(IncompleteCause::Overflow),
            "a capture past the cap must write Overflow"
        );
        let debt = saved.debt().unwrap();
        assert_eq!(debt.entries(), &s.players[0].window_events.debt.entries()[..256], "the first 256, in live order");
    }

    /// A2 — the session is marked where its live ledger passes the cap (both
    /// real server-copy apply sites), and stays marked once paid down.
    #[test]
    fn oc_a_live_debt_past_the_cap_marks_the_session_for_good() {
        let _g = crate::save::WorldsRootGuard::new("oc-sticky");
        let items = large_items(257);
        let many = ItemDelta {
            take: items.iter().map(|i| (0, ItemStack { item: i.clone(), count: 1 })).collect(),
            give: vec![],
        };
        // `apply_own_now`.
        let mut s = server();
        window_events::apply_own_now(&mut s.players[0], &many, 0);
        assert_eq!(s.players[0].obligations.get(), ObligationHistory::Incomplete(IncompleteCause::Overflow));
        let back = ItemDelta { take: vec![], give: items.iter().map(|i| ItemStack { item: i.clone(), count: 1 }).collect() };
        window_events::apply_own_now(&mut s.players[0], &back, 0);
        assert!(s.players[0].window_events.debt.is_empty(), "paid back in full");
        s.save_joiner(0).unwrap();
        assert_eq!(
            s.load_joiner(0).unwrap().history(),
            ObligationHistory::Incomplete(IncompleteCause::Overflow),
            "sticky: a later capture under the cap still writes Overflow"
        );
        assert!(!s.players[0].obligations_proven_zero());
        // The numbered path (`apply_through`).
        let mut s = server();
        let n = window_events::queue(&mut s.players[0], correction(many), 0);
        assert_eq!(s.players[0].obligations.get(), ObligationHistory::Complete);
        window_events::apply_through(&mut s.players[0], n, 0);
        assert_eq!(s.players[0].obligations.get(), ObligationHistory::Incomplete(IncompleteCause::Overflow));
        // A3 — the first cause stays.
        let mut legacy = SessionObligations::default();
        legacy.mark(IncompleteCause::LegacyV1);
        legacy.mark(IncompleteCause::Overflow);
        assert_eq!(legacy.get(), ObligationHistory::Incomplete(IncompleteCause::LegacyV1));
    }

    /// A4 — owed units past `u32::MAX` saturate (the shared rule, so both
    /// copies alike) and the server marks the session `Overflow`.
    #[test]
    fn oc_owed_units_saturate_and_the_server_marks_overflow() {
        let mut s = server();
        let sp = &mut s.players[0];
        sp.window_events.debt = CorrectionDebt::from_entries(vec![(stone(), u32::MAX - 1)]).unwrap();
        window_events::apply_own_now(sp, &take(&stone(), 5), 0);
        assert_eq!(sp.window_events.debt.owed(&stone()), u32::MAX);
        assert_eq!(sp.obligations.get(), ObligationHistory::Incomplete(IncompleteCause::Overflow));
        let mut client = CorrectionDebt::from_entries(vec![(stone(), u32::MAX - 1)]).unwrap();
        let (mut inv, mut grid, mut cursor, mut armour) =
            (crate::inventory::Inventory::new(), Default::default(), None, [None; 4]);
        let applied = client.apply(&mut inv, &mut grid, &mut cursor, &mut armour, &mut None, &take(&stone(), 5));
        assert!(applied.saturated);
        assert_eq!(client, sp.window_events.debt, "the same rule on both copies");
    }

    /// The predicate C3d and the handover consume.
    #[test]
    fn oc_obligations_proven_zero_truth_table() {
        let _g = crate::save::WorldsRootGuard::new("oc-truth");
        let join = |saved: &JoinerSave| {
            let mut s = server();
            s.players[0].enter_world();
            saved.restore_vitals(&mut s.players[0], s.run_id);
            let n = window_events::queue(
                &mut s.players[0],
                WindowEvent::Replace { window: Box::new(saved.window().unwrap()), debt: saved.debt().unwrap(), station: crate::window::Station::Player },
                0,
            );
            window_events::apply_through(&mut s.players[0], n, 0);
            s
        };
        // No record.
        let mut s = server();
        assert!(s.load_joiner(0).is_none());
        assert!(s.players[0].obligations_proven_zero(), "no record");
        // Fresh v2.
        s.save_joiner(0).unwrap();
        let fresh = s.load_joiner(0).unwrap();
        assert!(fresh.obligations_proven_zero(), "fresh v2");
        assert!(join(&fresh).players[0].obligations_proven_zero(), "fresh v2 session");
        // v2 with owed.
        owe(&mut s.players[0], &stone(), 1);
        s.save_joiner(0).unwrap();
        let owing = s.load_joiner(0).unwrap();
        assert_eq!(owing.history(), ObligationHistory::Complete);
        assert!(!owing.obligations_proven_zero(), "v2 with owed");
        assert!(!join(&owing).players[0].obligations_proven_zero(), "v2 with owed: session");
        // v1.
        let v1 = bincode::serialize(&v1_of(JoinerSave::capture(&server().players[0], s.run_id))).unwrap();
        let path = write_record(&s, &v1);
        let legacy = s.load_joiner(0).unwrap();
        assert!(!legacy.obligations_proven_zero(), "v1");
        assert!(!join(&legacy).players[0].obligations_proven_zero(), "v1 session");
        // Overflow.
        let mut big = server();
        for item in large_items(257) {
            owe(&mut big.players[0], &item, 1);
        }
        big.save_joiner(0).unwrap();
        let over = big.load_joiner(0).unwrap();
        assert!(!over.obligations_proven_zero(), "overflow");
        assert!(!join(&over).players[0].obligations_proven_zero(), "overflow session");
        // Unreadable.
        std::fs::write(&path, b"not a joiner save").unwrap();
        let mut bad = server();
        assert!(bad.load_joiner(0).is_none());
        assert!(!bad.players[0].obligations_proven_zero(), "unreadable");
    }

    /// A7 — a save from parts carries no debt and a `Complete` history.
    #[test]
    fn oc_from_parts_writes_no_debt_and_a_complete_history() {
        let mut w = EffectiveWindow {
            inv: crate::inventory::Inventory::new(),
            armour: [None; 4],
            cursor: Some(ItemStack::new_block(crate::block::DIRT, 4)),
            grid: Default::default(), offhand: None,
        };
        w.inv.set_slot(0, Some(ItemStack::new_block(STONE, 3)));
        w.armour[3] = Some(crate::armour::ArmourItem::new(
            crate::armour::ArmourSlot::Boots,
            crate::armour::ArmourMaterial::Iron,
        ));
        let save = JoinerSave::from_parts(&w, 12.0, 5, [1.0, 70.0, 2.0], [9; 16], Some(4));
        let back = JoinerSave::decode(&save.encode().unwrap()).unwrap();
        assert_eq!(
            crate::inventory_sync::packet(&back.window().unwrap(), &Default::default(), 1),
            crate::inventory_sync::packet(&w, &Default::default(), 1)
        );
        assert!(back.debt().unwrap().is_empty());
        assert_eq!(back.history(), ObligationHistory::Complete);
        assert!(back.obligations_proven_zero());
        assert_eq!((back.health, back.hunger, back.spawn), (12.0, 5, [1.0, 70.0, 2.0]));
    }

    /// Tier 3 S9-1 recheck (Codex, Major) — a record from the dev build before the never-item fix: a Work Plaque
    /// in an off-hand seed's off-hand (stone in its bag), and a Ribbon among a save's owed entries. The saved
    /// formats drop the never item and keep the record: the off-hand comes back empty (valid), the bag keeps its
    /// stone, and the debt keeps its other entries. (The wire's decoder still refuses either id outright.)
    #[test]
    fn oc_a_never_item_in_an_off_hand_seed_or_an_owed_entry_is_dropped_not_the_record() {
        let mut w = EffectiveWindow {
            inv: crate::inventory::Inventory::new(),
            armour: [None; 4],
            cursor: None,
            grid: Default::default(),
            offhand: Some(ItemStack::new_block(STONE, 1)),
        };
        w.inv.set_slot(0, Some(ItemStack::new_block(STONE, 3)));
        let mut save = JoinerSave::from_parts(&w, 20.0, 20, [0.0; 3], [0; 16], None);
        let mut seed: JoinerSeedOffhand = bincode::deserialize(&save.encode_seed().unwrap()).unwrap();
        seed.offhand = Slot::Saved(SavedSlot::Block { block_id: crate::block::WORK_PLAQUE, count: 1 });
        let back = JoinerSave::decode(&bincode::serialize(&seed).unwrap()).expect("the seed still reads");
        let window = back.window().unwrap();
        assert!(window.offhand.is_none(), "the Plaque is gone and the off-hand is empty");
        assert_eq!(window.inv.slot(0).map(|s| s.count), Some(3), "the bag keeps its stone");
        save.owed = vec![
            OwedEntry::capture(&Item::Block(STONE), 2),
            OwedEntry { item: SavedSlot::Block { block_id: crate::block::RIBBON, count: 1 }, units: 5 },
        ];
        let bytes = bincode::serialize(&save).unwrap();
        let back = JoinerSave::decode(&bytes).expect("the record still reads");
        assert_eq!(back.debt().unwrap().entries(), &[(Item::Block(STONE), 2)], "the Ribbon's entry is dropped");
    }

    /// Tier 3 S9-2 fix round (review minor) — what the reader drops stays dropped when the record is written
    /// again (the bootstrap of a mutable personal record from a received seed writes `encode()`'s bytes,
    /// `personal_adapter::encode_record`): a Plaque in the off-hand or the bag of a seed, and a Ribbon's owed
    /// entry in a current record, are not in the bytes written back.
    #[test]
    fn oc_a_never_item_dropped_on_read_is_not_written_back() {
        use crate::works::scrub::{is_never_item_slot, is_never_saved};
        let mut w = EffectiveWindow {
            inv: crate::inventory::Inventory::new(),
            armour: [None; 4],
            cursor: None,
            grid: Default::default(),
            offhand: Some(ItemStack::new_block(STONE, 1)),
        };
        w.inv.set_slot(0, Some(ItemStack::new_block(STONE, 3)));
        w.inv.set_slot(1, Some(ItemStack::new_block(STONE, 2)));
        let save = JoinerSave::from_parts(&w, 20.0, 20, [0.0; 3], [0; 16], None);
        let plaque = || Slot::Saved(SavedSlot::Block { block_id: crate::block::WORK_PLAQUE, count: 1 });
        let mut seed: JoinerSeedOffhand = bincode::deserialize(&save.encode_seed().unwrap()).unwrap();
        seed.offhand = plaque();
        seed.slots[1] = plaque();
        let back = JoinerSave::decode(&bincode::serialize(&seed).unwrap()).expect("the seed reads");
        let raw: JoinerSave = bincode::deserialize(&back.encode().expect("the record writes")).unwrap();
        assert!(!is_never_item_slot(&raw.offhand), "the off-hand's Plaque is not written back");
        assert!(!raw.slots.iter().any(is_never_item_slot), "nor the bag's");
        assert_eq!(raw.window().unwrap().inv.slot(0).map(|s| s.count), Some(3), "the stone stays");
        let mut record = JoinerSave::from_parts(&w, 20.0, 20, [0.0; 3], [0; 16], None);
        record.owed = vec![
            OwedEntry::capture(&Item::Block(STONE), 2),
            OwedEntry { item: SavedSlot::Block { block_id: crate::block::RIBBON, count: 1 }, units: 5 },
        ];
        let back = JoinerSave::decode(&bincode::serialize(&record).unwrap()).expect("the record reads");
        let raw: JoinerSave = bincode::deserialize(&back.encode().unwrap()).unwrap();
        assert!(!raw.owed.iter().any(|e| is_never_saved(&e.item)), "the Ribbon's entry is not written back");
        assert_eq!(raw.debt().unwrap().entries(), &[(Item::Block(STONE), 2)]);
    }

    /// A9 — what the reader would refuse is never written; the older save
    /// stays.
    #[test]
    fn oc_a_save_that_would_not_read_back_is_never_written() {
        let _g = crate::save::WorldsRootGuard::new("oc-encode");
        let mut s = server();
        s.save_joiner(0).unwrap();
        let before = std::fs::read(s.joiner_path([1; 32])).unwrap();
        s.players[0].combat.health = f32::NAN;
        assert!(s.save_joiner(0).is_err());
        assert_eq!(std::fs::read(s.joiner_path([1; 32])).unwrap(), before);
    }

    /// Item 6 / A5 — every non-Plan item kind round-trips exactly through the
    /// save's owed encoding and through the wire's (to the client's decode on
    /// the same registry), units beside it, never in a count.
    #[test]
    fn oc_owed_items_round_trip_exactly_across_kinds() {
        let reg = crate::block::BlockRegistry::new();
        let items = every_item();
        assert!(items.iter().any(|i| matches!(i, Item::Tool(_))) && items.iter().any(|i| matches!(i, Item::Armour(_))));
        for item in &items {
            let units = 70_000;
            let entry = OwedEntry::capture(item, units);
            let entry: OwedEntry = bincode::deserialize(&bincode::serialize(&entry).unwrap()).unwrap();
            assert_eq!(entry.restore().unwrap(), Some((item.clone(), units)), "{item:?} on disk");
            let debt = CorrectionDebt::from_entries(vec![(item.clone(), units)]).unwrap();
            assert_eq!(debt.wire_safe(&reg).1, 0, "{item:?} is sent");
            assert_eq!(CorrectionDebt::from_wire(&debt.to_wire(), &reg).unwrap(), debt, "{item:?} on the wire");
        }
        // A whole carried list keeps its order both ways.
        let debt = CorrectionDebt::from_entries(large_items(256).into_iter().rev().zip(1..).collect()).unwrap();
        assert_eq!(CorrectionDebt::from_wire(&debt.to_wire(), &reg).unwrap(), debt);
        let mut save = JoinerSave::from_parts(&window_events::effective_window(&server().players[0]), 20.0, 20, [0.0; 3], [0; 16], None);
        save.owed = debt.entries().iter().map(|(i, n)| OwedEntry::capture(i, *n)).collect();
        assert_eq!(JoinerSave::decode(&save.encode().unwrap()).unwrap().debt().unwrap(), debt);
        // What the client couldn't decode back is never sent.
        let mut broken = crate::crafting::Tool::new(crate::crafting::ToolType::Pickaxe, crate::crafting::ToolMaterial::Iron);
        broken.durability = 0;
        let odd = CorrectionDebt::from_entries(vec![(Item::Tool(broken), 1), (stone(), 2)]).unwrap();
        let (sent, left_out) = odd.wire_safe(&reg);
        assert_eq!((sent.entries(), left_out), (&[(stone(), 2)][..], 1));
    }

    /// Worst cases at the cap fit the 64 KiB file cap and the ordinary
    /// packet cap: every window slot a Plan (the largest slot encoding) and
    /// 256 owed tools and armour (the largest non-Plan encodings).
    #[test]
    fn oc_worst_case_save_and_sync_fit_their_caps() {
        let plan = |i: u8| ItemStack {
            item: Item::Plan(crate::plan::PlanData::marker_placeholder([i; 32], true)),
            count: 1,
        };
        let mut w = EffectiveWindow {
            inv: crate::inventory::Inventory::new(),
            armour: [None; 4],
            cursor: Some(plan(200)),
            grid: Default::default(), offhand: None,
        };
        for at in 0..36 {
            w.inv.set_slot(at, Some(plan(at as u8)));
        }
        for (k, cell) in w.grid.iter_mut().flatten().enumerate() {
            *cell = Some(plan(100 + k as u8));
        }
        for (at, slot) in [
            crate::armour::ArmourSlot::Helmet,
            crate::armour::ArmourSlot::Chestplate,
            crate::armour::ArmourSlot::Leggings,
            crate::armour::ArmourSlot::Boots,
        ]
        .into_iter()
        .enumerate()
        {
            w.armour[at] = Some(crate::armour::ArmourItem::new(slot, crate::armour::ArmourMaterial::Diamond));
        }
        let debt = CorrectionDebt::from_entries(large_items(256).into_iter().map(|i| (i, u32::MAX)).collect()).unwrap();
        let mut save = JoinerSave::from_parts(&w, 20.0, 20, [f32::MAX; 3], [255; 16], Some(u32::MAX));
        save.pose = Some(JoinerPose { pos: [f32::MAX; 3], yaw: f32::MAX, pitch: f32::MAX });
        save.owed = debt.entries().iter().map(|(i, n)| OwedEntry::capture(i, *n)).collect();
        save.obligation_history = ObligationHistory::Incomplete(IncompleteCause::Unreadable);
        let bytes = save.encode().unwrap();
        eprintln!("OC worst-case joiner save at the cap: {} bytes (cap {MAX_JOINER_SAVE_BYTES})", bytes.len());
        assert!(bytes.len() as u64 <= MAX_JOINER_SAVE_BYTES);
        let pkt = crate::protocol::serialize_packet(
            crate::protocol::PacketType::InventorySync,
            &crate::inventory_sync::packet(&w, &debt, u32::MAX),
        );
        eprintln!(
            "OC worst-case InventorySync at the cap: {} bytes (cap {})",
            pkt.len(),
            crate::protocol::MAX_WIRE_PACKET_LEN
        );
        assert!(pkt.len() <= crate::protocol::MAX_WIRE_PACKET_LEN);
        let back: crate::protocol::InventorySyncPacket = crate::protocol::safe_deserialize(&pkt[1..]).unwrap();
        assert_eq!(back.owed.len(), 256);
    }
}

/// Genuine delivered v3 envelope and schema1 body for historical save fixtures.
#[cfg(test)]
pub(crate) fn encode_delivered_v3(save: &JoinerSave) -> Result<Vec<u8>, String> {
    let personal = save.personal.as_ref().map(|value| {
        let binding = value.binding.imported().ok_or("v3 only carried Imported authority")?.clone();
        let record = value.record()?;
        let old = crate::handover::personal::PersonalRecord::from_gameplay(binding.context, &record)
            .map_err(|e| e.to_string())?;
        Ok::<_, String>(BoundPersonalV3 { binding, bytes: old.encode_schema1().map_err(|e| e.to_string())? })
    }).transpose()?;
    bincode::serialize(&JoinerSaveV3 { version: 3, slots: save.slots.clone(), armour: save.armour,
        health: save.health, hunger: save.hunger, spawn: save.spawn, run_id: save.calendar_id,
        slept_night: save.slept_night, owed: save.owed.clone(), obligation_history: save.obligation_history, personal })
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod quest_codec_tests {
    use super::*;
    fn imported() -> JoinerSave {
        let mut window = EffectiveWindow { inv: crate::inventory::Inventory::new(), armour: [None; 4], cursor: None, grid: Default::default(), offhand: None };
        window.inv.set_slot(7, Some(ItemStack::new_block(crate::block::GLASS, 9)));
        let mut save = JoinerSave::from_parts(&window, 13.0, 17, [2.0, 7.0, -3.0], [8; 16], Some(123));
        save.owed.push(OwedEntry::capture(&Item::Block(crate::block::GLASS), 7));
        save.obligation_history = ObligationHistory::Incomplete(IncompleteCause::Overflow);
        let context = PersonalContext { participant: [7; 32], lineage: [3; 16], generation: 41, transfer: [9; 16] };
        let record = crate::handover::personal::PersonalRecord::from_maps(context,
            [(&(2, -8), &23)], [(&crate::mob::MobType::Pig, &19)], [(&17, &456)],
            Some(crate::progression::LocalRestore { pos: [1.0, 2.0, 3.0], yaw: 0.3, pitch: -0.2, hotbar: 6, locks: 1 << 9 })).unwrap();
        save.personal = Some(BoundPersonal::new(PersonalBinding { context, manifest: [4; 32], core: [5; 32] }, &record).unwrap());
        save
    }
    #[test]
    fn d2c3_delivered_v3_preserves_full_personal_window_debt_and_history() {
        let original = imported();
        let bytes = encode_delivered_v3(&original).unwrap();
        assert_eq!(bytes[0], 3);
        let back = JoinerSave::decode(&bytes).unwrap();
        assert_eq!(back.version, 6);
        assert_eq!(bincode::serialize(&back.slots).unwrap(), bincode::serialize(&original.slots).unwrap());
        assert_eq!(bincode::serialize(&back.owed).unwrap(), bincode::serialize(&original.owed).unwrap());
        assert_eq!(back.obligation_history, original.obligation_history);
        let actual = back.personal.as_ref().unwrap().record().unwrap();
        assert_eq!(actual, original.personal.as_ref().unwrap().record().unwrap());
        assert_eq!(actual.tracking, crate::progression::KillTracking::LegacySnapshot);
        assert!(actual.quests.is_empty());
        let mut tailed = bytes.clone(); tailed.push(0);
        assert!(JoinerSave::decode(&tailed).is_err());
        let mut corrupt = bytes; corrupt.truncate(corrupt.len() - 1);
        assert!(JoinerSave::decode(&corrupt).is_err());
    }
    #[test]
    fn d2c3_genuine_v1_v2_dispatch_retains_obligation_provenance() {
        let mut save = imported(); save.personal = None;
        let seed = save.encode_seed().unwrap(); assert_eq!(seed[0], 2);
        let v2 = JoinerSave::decode(&seed).unwrap();
        assert_eq!(v2.obligation_history, save.obligation_history);
        assert_eq!(bincode::serialize(&v2.owed).unwrap(), bincode::serialize(&save.owed).unwrap());
        let v1 = JoinerSaveV1 { version: 1, slots: save.slots.clone(), armour: save.armour,
            health: save.health, hunger: save.hunger, spawn: save.spawn, run_id: save.calendar_id, slept_night: save.slept_night };
        let back = JoinerSave::decode(&bincode::serialize(&v1).unwrap()).unwrap();
        assert_eq!(back.obligation_history, ObligationHistory::Incomplete(IncompleteCause::LegacyV1));
        assert!(back.owed.is_empty());
        assert_eq!(bincode::serialize(&back.slots).unwrap(), bincode::serialize(&save.slots).unwrap());
    }
    #[test]
    fn d2c3_guest_record_is_runtime_only_and_cannot_enter_any_canonical_file() {
        let binding = crate::progression::GameplayBinding::Guest { session: [9; 16], generation: 13 };
        let personal = BoundPersonal::fresh(binding).unwrap();
        personal.record().unwrap();
        let mut save = imported(); save.personal = Some(personal);
        assert!(save.encode().is_err());
        assert!(JoinerSave::decode(&bincode::serialize(&save).unwrap()).is_err());
    }
    #[test]
    fn d2c3_selected_wrapped_v3_footer55_migrates_only_after_exact_body_validation() {
        let personal = imported();
        let wrapped = encode_delivered_v3(&personal).unwrap();
        let mut selected = crate::save::minimal_world_save_for_tests(31);
        selected.local_personal = Some(LocalPersonalSave(wrapped.clone()));
        selected.rig_clips = vec![crate::anim_set::AnimClip::Bounce];
        assert!(selected.quest_world.is_none());
        let mut body = bincode::serialize(&selected).unwrap();
        // A real footer-55 writer stopped at 53 fields (`local_personal`): none of
        // `quest_world`, `worldgen_version`, `authority_clock`, `block_authors`, `region_use`, `plan_builds`, `plot_succession`, `site_boards`, `weather_clear_until`, `player_offhands`, `places`, `plan_keep`, `plan_makers`, `plan_marks`, `gates` or `works` (one `None` byte each) or `sign_writers` (an 8-byte empty length) was written.
        let appended = bincode::serialize(&((&selected.quest_world, &selected.worldgen_version, &selected.authority_clock, &selected.block_authors, &selected.region_use, &selected.plan_builds, &selected.plot_succession, &selected.site_boards, &selected.weather_clear_until, &selected.player_offhands, &selected.places, &selected.plan_keep, &selected.plan_makers, &selected.plan_marks, &selected.gates, &selected.works), &selected.sign_writers)).unwrap(); assert_eq!(appended, [0; 24]);
        assert!(body.ends_with(&appended)); body.truncate(body.len() - appended.len());
        body.extend_from_slice(&55u32.to_le_bytes()); body.extend_from_slice(&crate::save_format::SAVE_FOOTER_MAGIC);
        let (old, partial) = crate::save::read_world_save_reporting(&body).unwrap();
        assert!(!partial); assert!(old.quest_world.is_none());
        assert_eq!(old.rig_clips, selected.rig_clips);
        assert_eq!(old.local_personal.as_ref().unwrap().0, wrapped);
        let migrated = JoinerSave::decode(&old.local_personal.unwrap().0).unwrap();
        assert_eq!(migrated.personal.unwrap().record().unwrap(), personal.personal.unwrap().record().unwrap());
        // A current body cannot disguise a missing selected-authority suffix.
        let mut broken = body[..body.len() - crate::save_format::SAVE_FOOTER_LEN].to_vec(); broken.pop();
        broken.extend_from_slice(&55u32.to_le_bytes()); broken.extend_from_slice(&crate::save_format::SAVE_FOOTER_MAGIC);
        assert!(crate::save::read_world_save_reporting(&broken).is_err());
    }
}
