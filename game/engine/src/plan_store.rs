//! Client-local, content-addressed Plan bodies. Markers never imply body transfer.
use crate::plan::PlanData;

thread_local! { static REMEMBERED: std::cell::RefCell<std::collections::HashSet<String>> = std::cell::RefCell::new(Default::default()); }
fn cache_key(marker: [u8; 32]) -> String {
    #[cfg(not(target_arch = "wasm32"))]
    {
        root()
            .join(hex::encode(marker))
            .to_string_lossy()
            .into_owned()
    }
    #[cfg(target_arch = "wasm32")]
    {
        hex::encode(marker)
    }
}
/// The Plans every client resolves without a stored body (Tier 3 S6a: with the bundled registry, the
/// shipped Plans whose awarded forms a world may keep, `plan_wash::shipped_plans`).
pub(crate) fn builtin_plans() -> [PlanData; 4] {
    [
        crate::satoshi::starter_hut_plan(),
        PlanData::debug_3x3_stone(),
        PlanData::small_hut(),
        // Spec B §5.8 — the ready-made Railway Station a Drafting Table draws.
        crate::station_plan::railway_station_plan(),
    ]
}
/// Is `plan` one of [`builtin_plans`] (the same body)?
#[cfg_attr(target_arch = "wasm32", allow(dead_code))] // asked by the native Drafting Table only
pub(crate) fn is_builtin(plan: &PlanData) -> bool {
    builtin(crate::plan::marker(plan)).is_some()
}
fn builtin(marker: [u8; 32]) -> Option<PlanData> {
    builtin_plans().into_iter().find(|p| crate::plan::marker(p) == marker)
}
fn decode(bytes: &[u8], marker: [u8; 32]) -> Option<PlanData> {
    // S11b G3b (H3) — the 16 MiB limit really kept (`bounded::decode`).
    let body: PlanData = crate::bounded::decode(bytes, 16 * 1024 * 1024, crate::bounded::Trailing::Reject).ok()?;
    (body.marker.is_none() && crate::plan::marker(&body) == marker).then_some(body)
}
pub(crate) fn remember_item(item: &crate::item::Item) {
    if let crate::item::Item::Plan(body) = item {
        remember(body);
    }
}
pub(crate) fn remember(body: &PlanData) {
    // Run 4 (run-3 review L2) — Mirror's single-body store is main's: the
    // 16 MiB ENCODED limit only, no 64 MiB residency cap (that bounds Strict
    // journal residency, `remember_checked` with a real resident count).
    if let Err(error) = remember_checked(body, 0) { log::warn!("Could not remember local Plan: {error}"); }
}

/// Native joined history may release ownership only after this returns success.
/// A failed atomic write is never cached, so the same body can be retried.
pub(crate) fn remember_checked(body: &PlanData, resident_bytes: usize) -> Result<(), String> {
    if resident_bytes > crate::action_capacity::MAX_RESIDENT_BODY_BYTES { return Err("Local Plan residency exceeds its limit".into()); }
    if body.marker.is_some() { return Ok(()); }
    let marker = crate::plan::marker(body);
    let key = cache_key(marker);
    if REMEMBERED.with(|set| set.borrow().contains(&key)) { return Ok(()); }
    let encoded = usize::try_from(bincode::serialized_size(body).map_err(|e| e.to_string())?).map_err(|_| "Local Plan encoding cannot be bounded")?;
    // C3d review L3 (coordinator decision): the 16 MiB store limit counts the
    // ENCODED size, as before C3d (`decode` limits at 16 MiB), never the
    // allocated capacity: a body that encodes within it is stored.
    if encoded > crate::action_capacity::MAX_PRIVATE_BODY_BYTES {
        return Err("Local Plan body exceeds the store limit".into());
    }
    // Run 4 (run-3 review L2) — the reservation is the encoded bytes alone,
    // so exactly main's limit holds: `encoded <= 16 MiB` is stored.
    crate::action_capacity::reserve_body(resident_bytes, encoded).map_err(|e| format!("Local Plan encoding reservation failed: {e:?}"))?;
    // Fixed output cannot grow during serialisation. No owned Plan clone and no
    // second body-sized hashing buffer enters the reservation.
    let mut bytes = vec![0; encoded].into_boxed_slice();
    bincode::serialize_into(std::io::Cursor::new(bytes.as_mut()), body).map_err(|e| e.to_string())?;
    persist(marker, &bytes)?;
    REMEMBERED.with(|set| { set.borrow_mut().insert(key); });
    Ok(())
}
pub(crate) fn resolve(marker: [u8; 32]) -> Option<PlanData> {
    builtin(marker).or_else(|| load(marker).and_then(|bytes| decode(&bytes, marker)))
}
/// Tier 3 S6b-1 (B6) — what [`ensure_stored`] did: the body's file was already there, or this call wrote it.
#[cfg(not(target_arch = "wasm32"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Stored {
    Already,
    Wrote,
}

/// Tier 3 S6b-1 (B6, plan §5.3) — make sure `body` is on disk now, just before a joined seat's take is sent. A
/// file already there is read back and checked (it decodes, unmarked, to this marker; fix round of the B4-B9
/// review) and the folder is synced again (fix round 2: a rename whose folder sync failed earlier is never
/// trusted); only then is it `Already`. A missing or damaged one is written again (a warm cache never stands in
/// for the file), and `Wrote` says this call wrote it.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn ensure_stored(body: &PlanData) -> Result<Stored, String> {
    if body.marker.is_some() {
        return Err("A marked Plan is not stored by its body".into());
    }
    let marker = crate::plan::marker(body);
    let key = cache_key(marker);
    if load(marker).and_then(|bytes| decode(&bytes, marker)).is_some() {
        #[cfg(not(windows))]
        sync_checked_dir(&root())?;
        REMEMBERED.with(|set| { set.borrow_mut().insert(key); });
        return Ok(Stored::Already);
    }
    REMEMBERED.with(|set| { set.borrow_mut().remove(&key); });
    remember_checked(body, 0)?;
    Ok(Stored::Wrote)
}

/// The store's lock (fix round, B4-B9 review): held across "make sure of the file and mark it held" and across
/// "remove a file nobody marked held", so the two never interleave between copies of the game.
#[cfg(not(target_arch = "wasm32"))]
fn store_lock() -> Result<std::fs::File, String> {
    let dir = root();
    ensure_checked_dir(&dir)?;
    crate::file_lock::lock_exclusive(&dir.join(".lock"), 0o600, true).map_err(|e| format!("Plan-store lock: {e}"))
}

#[cfg(not(target_arch = "wasm32"))]
fn held_path(marker: [u8; 32]) -> std::path::PathBuf {
    root().join(format!("{}.held", hex::encode(marker)))
}

/// Tier 3 S6b-1 fix round (B4-B9 review) — an accepted joined copy holds `body`: under the store's lock its file is
/// made sure of (written again if it went) and marked held (an empty `<marker>.held` beside it), so no refused
/// take of the same body, in this or another copy of the game, removes it. A held mark is never taken away.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn keep_held(body: &PlanData) -> Result<(), String> {
    let _lock = store_lock()?;
    ensure_stored(body)?;
    mark_held(crate::plan::marker(body))
}

/// Write `marker`'s held mark (the caller holds the store's lock and the body file is there).
#[cfg(not(target_arch = "wasm32"))]
fn mark_held(marker: [u8; 32]) -> Result<(), String> {
    let held = held_path(marker);
    if !held.is_file() {
        crate::save::write_atomic_unique_tmp(&held, &[])?;
    }
    // Synced every time: a mark whose folder sync failed earlier is never trusted.
    #[cfg(not(windows))]
    sync_checked_dir(&root())?;
    Ok(())
}

/// Tier 3 S6b-1 fix round (B4-B9 review), with fix round 2 — a body file a take wrote is no longer wanted (the take
/// was refused, or never went, or the file's folder sync failed before it was sent): under the store's lock it is
/// removed unless an accepted copy anywhere marked it held or a sent take anywhere still pins it. `true` when
/// nothing of it is left to do (removed, already gone, or kept); `false` when it could not be removed.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn sweep_unheld(marker: [u8; 32]) -> bool {
    let Ok(_lock) = store_lock() else { return false };
    sweep_locked(marker)
}

#[cfg(not(target_arch = "wasm32"))]
fn sweep_locked(marker: [u8; 32]) -> bool {
    if held_path(marker).is_file() || !pins_of(Some(marker)).is_empty() {
        return true;
    }
    REMEMBERED.with(|set| { set.borrow_mut().remove(&cache_key(marker)); });
    match std::fs::remove_file(root().join(hex::encode(marker))) {
        Ok(()) => true,
        Err(e) => e.kind() == std::io::ErrorKind::NotFound,
    }
}

/// Tier 3 S6b-1 fix round 2 — a take's "sent" pin, `<marker>.sent.<stamp>` beside the body: written durably before
/// the take goes, so the body it names (which the host may have charged for) is never removed while the take's
/// answer is unknown: not by a refusal of another take, not at the end of a connection or the game. It goes when
/// the take is refused (then the body may go too, if the take wrote it), when an accepted take's held mark is
/// written, or when the Plan is found in a bag ([`settle_present`]).
#[cfg(not(target_arch = "wasm32"))]
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SentPin {
    pub marker: [u8; 32],
    name: String,
}

/// At most this many "sent" pins at once (fix round 2): past it the oldest pin's body is held for good (kept,
/// never removed), so the pins stay bounded and nothing possibly paid for is lost.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) const MAX_SENT_PINS: usize = 8;

/// The pins on disk naming `marker` (all when `None`), oldest first, as `(marker, file name)`.
#[cfg(not(target_arch = "wasm32"))]
fn pins_of(marker: Option<[u8; 32]>) -> Vec<([u8; 32], String)> {
    let mut pins: Vec<(String, [u8; 32], String)> = std::fs::read_dir(root())
        .map(|d| {
            d.flatten()
                .filter_map(|e| {
                    let name = e.file_name().into_string().ok()?;
                    let (hex_marker, stamp) = name.split_once(".sent.")?;
                    let m: [u8; 32] = hex::decode(hex_marker).ok()?.try_into().ok()?;
                    let stamp = stamp.to_owned();
                    marker.is_none_or(|want| want == m).then_some((stamp, m, name))
                })
                .collect()
        })
        .unwrap_or_default();
    pins.sort();
    pins.into_iter().map(|(_, m, name)| (m, name)).collect()
}

/// Pin `body` as sent, just before its take goes: under the store's lock the body is made sure of
/// ([`ensure_stored`], folder synced) and the pin written and synced. Past [`MAX_SENT_PINS`] the oldest pin's body
/// is held for good first. What `ensure_stored` did comes back with the pin.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn pin_sent(body: &PlanData) -> Result<(SentPin, Stored), String> {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let _lock = store_lock()?;
    let stored = ensure_stored(body)?;
    let marker = crate::plan::marker(body);
    let mut pins = pins_of(None);
    while pins.len() >= MAX_SENT_PINS {
        let (oldest, name) = pins.remove(0);
        if root().join(hex::encode(oldest)).is_file() {
            mark_held(oldest)?;
        }
        remove_pin(&name)?;
    }
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let name = format!("{}.sent.{nanos:032x}-{:08x}-{n:016x}", hex::encode(marker), std::process::id());
    crate::save::write_atomic_unique_tmp(&root().join(&name), &[])?;
    // Fix round 3: the pin's sync, then the store folder's own entry in its parent, synced at every take (a store
    // whose first parent sync failed, in this run or an earlier one, is never trusted). A failure takes the pin
    // away again: its take never goes.
    #[cfg(not(windows))]
    if let Err(e) = sync_checked_dir(&root()).and_then(|()| sync_store_parent()) {
        let _ = remove_pin(&name);
        return Err(e);
    }
    Ok((SentPin { marker, name }, stored))
}

#[cfg(not(target_arch = "wasm32"))]
fn remove_pin(name: &str) -> Result<(), String> {
    match std::fs::remove_file(root().join(name)) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(format!("Plan-store pin: {e}")),
    }
}

/// Take `pin` away (its take was refused or never went, or its body is held now); with `sweep`, the body goes
/// too unless something else keeps it ([`sweep_unheld`]'s rule). `false` if the pin could not be removed.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn unpin(pin: &SentPin, sweep: bool) -> bool {
    let Ok(_lock) = store_lock() else { return false };
    if remove_pin(&pin.name).is_err() {
        return false;
    }
    !sweep || sweep_locked(pin.marker)
}

/// A Plan naming `marker` was found in this seat's bag (an inventory sync resolved it from the store): any take
/// of it left pinned as sent was paid for, so its body is held for good and its pins go.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn settle_present(marker: [u8; 32]) {
    if pins_of(Some(marker)).is_empty() {
        return;
    }
    let Ok(_lock) = store_lock() else { return };
    if !root().join(hex::encode(marker)).is_file() || mark_held(marker).is_err() {
        return;
    }
    for (_, name) in pins_of(Some(marker)) {
        let _ = remove_pin(&name);
    }
}

/// Is `marker`'s body marked held?
#[cfg(all(test, not(target_arch = "wasm32")))]
pub(crate) fn is_held(marker: [u8; 32]) -> bool {
    held_path(marker).is_file()
}

/// How many "sent" pins name `marker` (all markers when `None`).
#[cfg(all(test, not(target_arch = "wasm32")))]
pub(crate) fn sent_pins(marker: Option<[u8; 32]>) -> usize {
    let prefix = marker.map(|m| format!("{}.sent.", hex::encode(m)));
    std::fs::read_dir(root())
        .map(|d| {
            d.flatten()
                .filter(|e| {
                    let name = e.file_name().to_string_lossy().into_owned();
                    name.contains(".sent.") && prefix.as_ref().is_none_or(|p| name.starts_with(p))
                })
                .count()
        })
        .unwrap_or(0)
}

/// Is the body file for `marker` on disk now (a file of that name, checked or not)?
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn file_present(marker: [u8; 32]) -> bool {
    root().join(hex::encode(marker)).is_file()
}

/// Is the body file for `marker` on disk (tests)?
#[cfg(all(test, not(target_arch = "wasm32")))]
pub(crate) fn on_disk(marker: [u8; 32]) -> bool {
    root().join(hex::encode(marker)).is_file()
}

#[cfg(not(target_arch = "wasm32"))]
fn root() -> std::path::PathBuf {
    #[cfg(test)]
    {
        use std::hash::{Hash, Hasher};
        let mut hash = std::collections::hash_map::DefaultHasher::new();
        crate::save::worlds_root().hash(&mut hash);
        std::env::temp_dir().join(format!(
            "sidecar-plan-tests-{}-{:x}",
            std::process::id(),
            hash.finish()
        ))
    }
    #[cfg(not(test))]
    {
        crate::data_dir::data_root().join("plan_store")
    }
}
/// The Plan store's folder, for a test that injects a failed write (`fsync::tests::fail_directory_on_match`).
#[cfg(all(test, not(target_arch = "wasm32")))]
pub(crate) fn root_for_test() -> std::path::PathBuf {
    root()
}
#[cfg(not(target_arch = "wasm32"))]
fn persist(marker: [u8; 32], bytes: &[u8]) -> Result<(), String> {
    let dir = root();
    ensure_checked_dir(&dir)?;
    // Run 5 — Windows (UNCOMPILED on the development host, which can't
    // build a Windows target): the file is fsynced and renamed, with no
    // directory sync (a directory handle can't be flushed without
    // `GENERIC_WRITE`; NTFS journals the rename).
    // S11b, S11-13 — a temp name of this writer's own, removed when the write fails: a failed write leaves no
    // `<marker>….tmp`, and two processes storing one body never share a temp.
    #[cfg(windows)]
    { crate::save::write_atomic_unique_tmp(&dir.join(hex::encode(marker)), bytes) }
    #[cfg(not(windows))]
    {
        crate::save::write_atomic_unique_tmp(&dir.join(hex::encode(marker)), bytes)?;
        sync_checked_dir(&dir)
    }
}

/// The store folder's parent, synced (fix round 3): the folder's own entry is durable.
#[cfg(all(not(target_arch = "wasm32"), not(windows)))]
fn sync_store_parent() -> Result<(), String> {
    let dir = root();
    let parent = dir.parent().filter(|p| !p.as_os_str().is_empty()).ok_or("Plan-store directory has no parent")?;
    sync_checked_dir(parent)
}

/// Folders this process created whose parent sync has not yet succeeded (fix round 3): each is synced again at the
/// next [`ensure_checked_dir`] that reaches it, never trusted because it exists.
#[cfg(all(not(target_arch = "wasm32"), not(windows)))]
static OWED_PARENT_SYNC: std::sync::Mutex<Vec<std::path::PathBuf>> = std::sync::Mutex::new(Vec::new());

#[cfg(not(target_arch = "wasm32"))]
fn ensure_checked_dir(dir: &std::path::Path) -> Result<(), String> {
    if !dir.is_dir() {
        let parent = dir.parent().filter(|p| !p.as_os_str().is_empty()).ok_or("Plan-store directory has no parent")?;
        ensure_checked_dir(parent)?;
        match std::fs::create_dir(dir) {
            Ok(()) => {
                #[cfg(not(windows))]
                OWED_PARENT_SYNC.lock().unwrap_or_else(|e| e.into_inner()).push(dir.to_path_buf());
            },
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists && dir.is_dir() => {},
            Err(error) => return Err(error.to_string()),
        }
    }
    // Every owed folder at or above `dir` has its parent synced now; one that fails stays owed.
    #[cfg(not(windows))]
    {
        let mut owed = OWED_PARENT_SYNC.lock().unwrap_or_else(|e| e.into_inner());
        let mut i = 0;
        while i < owed.len() {
            if dir.starts_with(&owed[i]) {
                let parent = owed[i].parent().filter(|p| !p.as_os_str().is_empty()).ok_or("Plan-store directory has no parent")?;
                sync_checked_dir(parent)?;
                owed.remove(i);
            } else {
                i += 1;
            }
        }
    }
    Ok(())
}

/// Checked directory durability is deliberately narrower than shared save's
/// best-effort sync. Unsupported native filesystems/platforms return failure;
/// joined history keeps its owned body and pauses instead of claiming success.
#[cfg(all(not(target_arch = "wasm32"), not(windows)))]
fn sync_checked_dir(dir: &std::path::Path) -> Result<(), String> {
    crate::fsync::sync_dir(dir).map_err(|e| format!("Plan-store directory was not durably synced: {e}"))
}

#[cfg(not(target_arch = "wasm32"))]
fn load(marker: [u8; 32]) -> Option<Vec<u8>> {
    std::fs::File::open(root().join(hex::encode(marker)))
        .ok()
        .and_then(|file| crate::save::read_bounded(file, 16 * 1024 * 1024).ok())
}

#[cfg(target_arch = "wasm32")]
#[wasm_bindgen::prelude::wasm_bindgen]
extern "C" {
    #[wasm_bindgen::prelude::wasm_bindgen(js_name = axenstax_plan_remember, catch)]
    fn js_remember(marker: String, bytes: js_sys::Uint8Array) -> Result<(), wasm_bindgen::JsValue>;
    #[wasm_bindgen::prelude::wasm_bindgen(js_name = axenstax_plan_resolve, catch)]
    fn js_resolve(marker: String) -> Result<wasm_bindgen::JsValue, wasm_bindgen::JsValue>;
}
#[cfg(target_arch = "wasm32")]
fn persist(marker: [u8; 32], bytes: &[u8]) -> Result<(), String> {
    js_remember(
        hex::encode(marker),
        js_sys::Uint8Array::from(bytes),
    )
    .map_err(|e| format!("{e:?}"))
}
#[cfg(target_arch = "wasm32")]
fn load(marker: [u8; 32]) -> Option<Vec<u8>> {
    let value = js_resolve(hex::encode(marker)).ok()?;
    (!value.is_null() && !value.is_undefined()).then(|| js_sys::Uint8Array::new(&value).to_vec())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// S11b, S11-13 — a failed body write leaves no temp file in the store: the rename onto `<marker>` fails (a
    /// folder stands there), nothing named `<marker>…tmp` is left beside it, what stood there is as it was,
    /// and the body is not remembered as stored.
    #[cfg(unix)]
    #[test]
    fn a_failed_plan_body_write_leaves_no_temp_file() {
        let _g = crate::save::WorldsRootGuard::new("s11b-plan-store-tmp");
        let mut body = PlanData::debug_3x3_stone();
        body.name = "A body whose write fails".into();
        let marker = crate::plan::marker(&body);
        let name = hex::encode(marker);
        let in_the_way = root().join(&name).join("kept");
        std::fs::create_dir_all(&in_the_way).unwrap();
        assert!(remember_checked(&body, 0).is_err(), "the rename onto a folder fails");
        let left: Vec<String> = std::fs::read_dir(root())
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n.starts_with(&name) && n.ends_with(".tmp"))
            .collect();
        assert!(left.is_empty(), "no temp file is left: {left:?}");
        assert!(in_the_way.is_dir(), "what stood there is as it was");
        assert!(!REMEMBERED.with(|set| set.borrow().contains(&cache_key(marker))), "not remembered as stored");
    }
    /// Fix round 3 (recheck blocker) — a folder this code created whose parent sync failed stays owed: the next
    /// call syncs that parent again (failing while the sync fails) instead of trusting that the folder exists; once
    /// it succeeds nothing more is owed.
    #[cfg(unix)]
    #[test]
    fn a_created_folders_failed_parent_sync_is_owed_until_it_succeeds() {
        let base = std::env::temp_dir().join(format!("plan-store-owed-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).unwrap();
        let mid = base.join("a");
        let dir = mid.join("b");
        let fault = crate::fsync::tests::fail_directory_on_match(&mid, 1);
        assert!(ensure_checked_dir(&dir).is_err(), "b's parent sync failed");
        assert!(dir.is_dir());
        assert!(ensure_checked_dir(&dir).is_err(), "still owed: tried again, never skipped");
        drop(fault);
        assert!(ensure_checked_dir(&dir).is_ok());
        let _fault = crate::fsync::tests::fail_directory_on_match(&mid, 1);
        assert!(ensure_checked_dir(&dir).is_ok(), "nothing owed once it succeeded");
        let _ = std::fs::remove_dir_all(&base);
    }

    // Unix (Android included) only: Windows has no directory sync to fail.
    #[cfg(unix)]
    #[test]
    fn c3d_post_rename_sync_failure_keeps_actual_held_body_and_remains_retryable() {
        let _g = crate::save::WorldsRootGuard::new("c3d-plans-sync-failure");
        let mut body = PlanData::debug_3x3_stone();
        body.name = "Held body survives checked directory sync failure".into();
        let marker = crate::plan::marker(&body);
        let mut inv = crate::inventory::Inventory::new_client();
        std::fs::create_dir_all(root()).unwrap();
        // A client inventory remembers a Plan body as it is set
        // (`remember_plans`): inject the failure first, so that store is
        // the failing one too and nothing is cached before the retain.
        let failure = crate::fsync::tests::fail_directory_on_match(&root(), 1);
        inv.set_slot(0, Some(crate::item::ItemStack { item: crate::item::Item::Plan(Box::new(body)), count: 1 }));
        let failed = crate::window_prediction::retain_private_window(&inv, &None, &None, &Default::default());
        assert!(failure.failures() >= 2, "automatic remembering and checked retention both reached the shared directory helper");
        assert!(failed.unwrap_err().starts_with("Plan-store directory was not durably synced:"));
        assert!(root().join(hex::encode(marker)).is_file(), "failure is after rename, not an absent-file shortcut");
        assert!(!REMEMBERED.with(|set| set.borrow().contains(&cache_key(marker))));
        let crate::item::Item::Plan(held) = &inv.slot(0).unwrap().item else { panic!("body ownership lost") };
        assert!(!held.cells.is_empty());
        assert_eq!(crate::plan::marker(held), marker);
        drop(failure);
        crate::window_prediction::retain_private_window(&inv, &None, &None, &Default::default()).unwrap();
        assert!(REMEMBERED.with(|set| set.borrow().contains(&cache_key(marker))));
        assert_eq!(resolve(marker).unwrap().cells, held.cells);
    }

    /// C3d review L3 — the 16 MiB store limit counts the ENCODED size, as
    /// before C3d: a body whose allocation is over 16 MiB but whose
    /// encoding is small is stored (its marker resolves after a rejoin).
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn c3d_store_limit_counts_encoded_size_not_allocated_capacity() {
        let _g = crate::save::WorldsRootGuard::new("c3d-plans-encoded-limit");
        let mut body = PlanData::debug_3x3_stone();
        body.name = "Large allocation, small encoding".into();
        let element = std::mem::size_of_val(&body.cells[0]);
        body.cells.reserve_exact(crate::action_capacity::MAX_PRIVATE_BODY_BYTES / element + 1);
        assert!(crate::body_residency::allocated_body_bytes(&body).unwrap() > crate::action_capacity::MAX_PRIVATE_BODY_BYTES);
        let marker = crate::plan::marker(&body);
        remember_checked(&body, crate::body_residency::allocated_body_bytes(&body).unwrap()).expect("an encoding within 16 MiB is stored");
        assert_eq!(resolve(marker).unwrap().cells, body.cells);
    }

    /// Run 4 (run-3 review L2) — Mirror's store is main's exactly: a body
    /// whose ENCODING is exactly 16 MiB is stored and resolves (no 16-byte
    /// box in the reservation, no residency cap on the single-body store).
    #[test]
    fn c3d_mirror_store_accepts_a_body_encoded_at_exactly_the_limit() {
        let _g = crate::save::WorldsRootGuard::new("c3d-plans-exact-limit");
        let mut body = PlanData::debug_3x3_stone();
        body.name = String::new();
        let base = usize::try_from(bincode::serialized_size(&body).unwrap()).unwrap();
        body.name = "x".repeat(crate::action_capacity::MAX_PRIVATE_BODY_BYTES - base);
        assert_eq!(usize::try_from(bincode::serialized_size(&body).unwrap()).unwrap(), crate::action_capacity::MAX_PRIVATE_BODY_BYTES);
        let marker = crate::plan::marker(&body);
        remember(&body);
        assert!(REMEMBERED.with(|set| set.borrow().contains(&cache_key(marker))), "stored and cached");
        assert_eq!(resolve(marker).map(|b| b.name.len()), Some(body.name.len()), "and it resolves");
        body.name.push('x');
        let over = crate::plan::marker(&body);
        remember(&body);
        assert!(resolve(over).is_none(), "one byte over is not stored");
    }

    /// Run 11 (run-4 review LOW-5) — pins "no residency cap on Mirror":
    /// Mirror's `remember` stores a body whose allocation alone is past the
    /// 64 MiB residency cap while its encoding is small. Passing the
    /// allocated bytes as resident (instead of 0) would refuse it.
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn c3d_mirror_store_has_no_residency_cap() {
        let _g = crate::save::WorldsRootGuard::new("c3d-plans-no-residency-cap");
        let mut body = PlanData::debug_3x3_stone();
        body.name = "Past the residency cap in allocation, small in encoding".into();
        let element = std::mem::size_of_val(&body.cells[0]);
        body.cells.reserve_exact(crate::action_capacity::MAX_RESIDENT_BODY_BYTES / element + 1);
        assert!(crate::body_residency::allocated_body_bytes(&body).unwrap() > crate::action_capacity::MAX_RESIDENT_BODY_BYTES);
        let marker = crate::plan::marker(&body);
        remember(&body);
        assert!(REMEMBERED.with(|set| set.borrow().contains(&cache_key(marker))), "Mirror stored it: no residency cap");
        assert_eq!(resolve(marker).map(|b| b.cells), Some(body.cells.clone()), "and it resolves");
    }

    #[test]
    fn c3d_encoding_scratch_is_reserved_before_store_allocation_or_write() {
        let _g = crate::save::WorldsRootGuard::new("c3d-plans-scratch");
        let mut body = PlanData::debug_3x3_stone();
        body.name = "Scratch reservation refuses before write".into();
        let marker = crate::plan::marker(&body);
        let encoded = usize::try_from(bincode::serialized_size(&body).unwrap()).unwrap();
        let resident = crate::action_capacity::MAX_RESIDENT_BODY_BYTES - encoded + 1;
        assert!(remember_checked(&body, resident).is_err());
        assert!(!REMEMBERED.with(|set| set.borrow().contains(&cache_key(marker))));
        assert!(!root().join(hex::encode(marker)).exists());
        assert!(!body.cells.is_empty());
    }

    #[test]
    fn sidecar_plan_store_retries_after_failed_atomic_write() {
        let _g = crate::save::WorldsRootGuard::new("sidecar-plans-retry");
        let mut body = PlanData::debug_3x3_stone();
        body.name = "Retry this genuine body".into();
        let marker = crate::plan::marker(&body);
        std::fs::write(root(), b"blocks directory creation").unwrap();
        remember(&body);
        assert!(resolve(marker).is_none());
        std::fs::remove_file(root()).unwrap();
        remember(&body);
        assert_eq!(resolve(marker).unwrap().cells, body.cells);
    }
    /// S11b G3b (H3) — a stored body past the store's 16 MiB limit is refused at decode, even well formed (the
    /// slice decode with the same limit decoded it); within the limit the same Plan decodes.
    #[test]
    fn a_stored_body_past_the_store_limit_is_refused_at_decode() {
        let mut body = PlanData::small_hut();
        let fits = bincode::serialize(&body).unwrap();
        assert_eq!(decode(&fits, crate::plan::marker(&body)), Some(body.clone()), "within the limit");
        body.name = "x".repeat(16 * 1024 * 1024);
        let past = bincode::serialize(&body).unwrap();
        assert!(decode(&past, crate::plan::marker(&body)).is_none(), "past the limit");
    }

    #[test]
    fn sidecar_plan_store_keeps_spent_body_and_rejects_stub_or_wrong_hash() {
        let _g = crate::save::WorldsRootGuard::new("sidecar-plans");
        let mut body = PlanData::debug_3x3_stone();
        body.name = "A local captured Plan".into();
        let marker = crate::plan::marker(&body);
        let mut window = crate::inventory::Inventory::new_client();
        window.add_item(crate::item::ItemStack {
            item: crate::item::Item::Plan(Box::new(body.clone())),
            count: 1,
        });
        // Immediately spend it before any frame/tick scan could remember it.
        window.set_slot(0, None);
        remember(&PlanData::marker_placeholder(marker, true));
        assert_eq!(resolve(marker).unwrap().cells, body.cells);
        assert!(resolve([42; 32]).is_none());
        assert!(decode(&bincode::serialize(&body).unwrap(), [42; 32]).is_none());
        std::fs::write(root().join(hex::encode(marker)), b"broken").unwrap();
        assert!(resolve(marker).is_none());
    }
}
