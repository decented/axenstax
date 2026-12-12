//! WASM world persistence — IndexedDB wrappers and local imports.
//!
//! World blobs are tar+gzip (same format as native), written to IndexedDB via
//! the small `world_store.js` helper (no encryption at rest for alpha; per-pubkey
//! keying is the only isolation). Serialisation stays on the Rust side; JS owns
//! the IDB transaction.
//!
//! Scoping is per-pubkey: the JS layer keys records by "<pubkey>:<world_name>"
//! and won't return another pubkey's entries.
//!
//! The pack/unpack logic and `dedupe_world_name` live in `crate::world_archive`.

#[cfg(target_arch = "wasm32")]
use crate::world_archive::{WebExport, pack_world};

#[cfg(target_arch = "wasm32")]
use crate::world::World;

#[cfg(target_arch = "wasm32")]
use js_sys::Uint8Array;
#[cfg(target_arch = "wasm32")]
use wasm_bindgen::prelude::*;

// ---------------------------------------------------------------------------
// JS glue — window.axenstax_* IndexedDB wrappers from world_store.js
// ---------------------------------------------------------------------------

#[cfg(target_arch = "wasm32")]
#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_name = axenstax_save_world, catch)]
    async fn js_save_world(
        pubkey: String,
        name: String,
        blob: Uint8Array,
        meta_json: String,
        base: JsValue,
    ) -> Result<JsValue, JsValue>;

    #[wasm_bindgen(js_name = axenstax_create_world, catch)]
    async fn js_create_world(
        pubkey: String,
        name: String,
        blob: Uint8Array,
        meta_json: String,
    ) -> Result<JsValue, JsValue>;

    #[wasm_bindgen(js_name = axenstax_load_world, catch)]
    async fn js_load_world(pubkey: String, name: String, with_card: bool) -> Result<JsValue, JsValue>;

    #[wasm_bindgen(js_name = axenstax_edit_world, catch)]
    async fn js_edit_world(pubkey: String, name: String, title: String, description: String, stamp: String) -> Result<JsValue, JsValue>;

    /// Exhibits (Creator Gallery) — fetch one authored exhibit image same-origin
    /// (`/exhibits/<ref>`), served by the dedicated server from the world's
    /// exhibit set. `catch` so an absent bridge / 404 surfaces as Err and the
    /// engine skips that exhibit. NOTE: callers MUST `bridge_present(...)` first —
    /// the dedicated-server page ships no /static JS, and calling an absent async
    /// bridge throws an uncaught TypeError (see `bridge_present`).
    #[wasm_bindgen(js_name = axenstax_load_exhibit_art, catch)]
    pub(crate) async fn js_load_exhibit_art(
        world: String,
        image_ref: String,
    ) -> Result<JsValue, JsValue>;

    #[wasm_bindgen(js_name = axenstax_list_worlds, catch)]
    async fn js_list_worlds(pubkey: String) -> Result<JsValue, JsValue>;

    #[wasm_bindgen(js_name = axenstax_delete_world, catch)]
    async fn js_delete_world(pubkey: String, name: String, stamp: String) -> Result<JsValue, JsValue>;

    // No raw-blob download exists (`world_store.js` removed its unused
    // `axenstax_export_world`, Tier 3 S6a review 2): the raw blob carries the
    // PoP secret and an unwashed keep. `export_world_wasm` re-packs.

    // "Take your worlds to native" — download a packed `.axeprofile` bundle.
    // `name` already carries the extension (built by `profile_filename`).
    #[wasm_bindgen(js_name = axenstax_profile_download, catch)]
    async fn js_profile_download(name: String, bytes: Uint8Array) -> Result<JsValue, JsValue>;

    // Resolves with an object { name: String, bytes: Uint8Array }, or null if cancelled.
    #[wasm_bindgen(js_name = axenstax_pick_world_file, catch)]
    async fn js_pick_world_file() -> Result<JsValue, JsValue>;

    // --- Cloud save (Stash, serverless) — window.AxeCloud bridge ---
    // The push/sync side (world upload) was removed 2026-07-09 (confirmed dead:
    // no reachable web trigger since web login retirement — see
    // docs/superpowers/specs/2026-07-09-give-aliases-and-dead-web-stash-code.md).
    // `available`/`list`/`restore` remain: they back the read-only cloud-world
    // merge in `menu.rs::poll_cloud_worlds`, which is itself inert (no signer
    // reachable) but shares list/rendering code with the live local world list.
    #[wasm_bindgen(js_name = axenstax_cloud_available)]
    fn js_cloud_available() -> bool;

    // Returns a JSON string: [{ name, blobHash, size, updated, kind }].
    #[wasm_bindgen(js_name = axenstax_cloud_list, catch)]
    async fn js_cloud_list() -> Result<JsValue, JsValue>;

    // Returns the decrypted world bytes for a blob hash.
    #[wasm_bindgen(js_name = axenstax_cloud_restore, catch)]
    async fn js_cloud_restore(blob_hash: String) -> Result<JsValue, JsValue>;

    // --- Cosmetics (Phase 2): the player's 64×64 PNG skin ---
    // Picker resolves with { name: String, bytes: Uint8Array }, or null if cancelled.
    #[wasm_bindgen(js_name = axenstax_pick_skin_file, catch)]
    async fn js_pick_skin_file() -> Result<JsValue, JsValue>;

    // Persist the raw PNG to localStorage (per-pubkey) + Stash (best-effort).
    #[wasm_bindgen(js_name = axenstax_cosmetic_save, catch)]
    async fn js_cosmetic_save(bytes: Uint8Array) -> Result<JsValue, JsValue>;

    // Load the persona's skin PNG, or null if none stored.
    #[wasm_bindgen(js_name = axenstax_cosmetic_load, catch)]
    async fn js_cosmetic_load() -> Result<JsValue, JsValue>;

    // Clear the persona's skin from both tiers.
    #[wasm_bindgen(js_name = axenstax_cosmetic_reset, catch)]
    async fn js_cosmetic_reset() -> Result<JsValue, JsValue>;

    // --- Wardrobe (Spec 40): the player's global Workshop wardrobe blob ---
    #[wasm_bindgen(js_name = axenstax_wardrobe_save, catch)]
    async fn js_wardrobe_save(bytes: Uint8Array) -> Result<JsValue, JsValue>;
    #[wasm_bindgen(js_name = axenstax_wardrobe_load, catch)]
    async fn js_wardrobe_load() -> Result<JsValue, JsValue>;
    #[wasm_bindgen(js_name = axenstax_wardrobe_reset, catch)]
    async fn js_wardrobe_reset() -> Result<JsValue, JsValue>;
    #[wasm_bindgen(js_name = axenstax_wardrobe_remember_get)]
    fn js_wardrobe_remember_get() -> bool;
    #[wasm_bindgen(js_name = axenstax_wardrobe_remember_set)]
    fn js_wardrobe_remember_set(on: bool);

    // --- Skin wardrobe (Phase 1c): the player's avatar-skin wardrobe blob.
    // Web = localStorage only (no Stash), per the web-taster minimal-data posture.
    #[wasm_bindgen(js_name = axenstax_skinwardrobe_save, catch)]
    async fn js_skinwardrobe_save(bytes: Uint8Array) -> Result<JsValue, JsValue>;
    #[wasm_bindgen(js_name = axenstax_skinwardrobe_load, catch)]
    async fn js_skinwardrobe_load() -> Result<JsValue, JsValue>;

    // --- Skin EXPORT: trigger a browser download of the PNG. `name` already
    // has the `.png` extension; `bytes` is the raw PNG (not RGBA).
    #[wasm_bindgen(js_name = axenstax_skin_download, catch)]
    async fn js_skin_download(name: String, bytes: Uint8Array) -> Result<JsValue, JsValue>;

    // --- Ghost EXPORT (Campaign G): download an `.axeghost` share file.
    #[wasm_bindgen(js_name = axenstax_ghost_download, catch)]
    async fn js_ghost_download(name: String, bytes: Uint8Array) -> Result<JsValue, JsValue>;

    // --- Ghost IMPORT (Campaign G): picker resolves with
    // { name: String, bytes: Uint8Array }, or null if cancelled.
    #[wasm_bindgen(js_name = axenstax_pick_ghost_file, catch)]
    async fn js_pick_ghost_file() -> Result<JsValue, JsValue>;

    // --- Skin IMPORT from Minecraft (web proxy). `query` is `name=<u>` or
    // `uuid=<hex>`. Returns a JS object: { uuid, name, slim, bytes } on success,
    // or { error: "<code>" } on structured failure. Any transport fault → null.
    #[wasm_bindgen(js_name = axenstax_mc_skin_fetch, catch)]
    async fn js_mc_skin_fetch(query: String) -> Result<JsValue, JsValue>;

    // "Sync Stash" batch status (cloud.js). The start/cancel side was removed
    // 2026-07-09 — no button ever called `sync_stash_start` (0 Rust callers found
    // pre-removal; `menu.rs::sync_button_label` was `#[allow(dead_code)]`, "no
    // button widget calls this yet"). `status` remains: `poll_cloud_worlds`
    // reads it every frame and degrades safely to a permanent "idle" JSON.
    #[wasm_bindgen(js_name = axenstax_sync_stash_status)]
    fn js_sync_stash_status() -> String;
}

/// A cloud world entry from the Stash manifest (decrypted client-side).
#[cfg(target_arch = "wasm32")]
#[derive(serde::Deserialize, Clone, Debug)]
pub struct CloudWorldEntry {
    pub name: String,
    #[serde(rename = "blobHash")]
    pub blob_hash: String,
    #[serde(default)]
    pub size: u64,
    #[serde(default)]
    pub updated: i64,
}

#[cfg(target_arch = "wasm32")]
fn jsval_err(e: JsValue) -> String {
    e.as_string().unwrap_or_else(|| format!("{e:?}"))
}

#[cfg(target_arch = "wasm32")]
fn store_err(e: JsValue) -> String {
    let reason = js_sys::Reflect::get(&e, &JsValue::from_str("message"))
        .ok()
        .and_then(|m| m.as_string())
        .or_else(|| e.as_string());
    log::warn!("Browser world store: {e:?}");
    match reason.as_deref() {
        Some("quota") => "Browser storage is full. Keep this tab open and free space without clearing this site's data".to_owned(),
        Some("World no longer exists.") => "This world is no longer here. Refresh your world list".to_owned(),
        Some("World changed.") => "Another tab changed this world. Check its new card before trying again.".to_owned(),
        Some("Save this world first.") => "Open and save this older world before changing its card.".to_owned(),
        Some("copies full") => "This world changed in another tab. Make room for a recovered copy before retrying".to_owned(),
        Some("Close other tabs of the game and try again.") => "Close other tabs of the game and try again".to_string(),
        _ => "The browser could not access storage. Try again".to_string(),
    }
}

/// True when the named global glue function (e.g. `window.axenstax_list_worlds`)
/// is actually present on the page.
///
/// A minimal embedder (the dedicated-server image's page was one until it became a
/// static stub with no wasm) serves the engine WITHOUT the website's `/static/*.js` bridge
/// layer. Calling an absent `catch` async bridge constructs
/// `JsFuture::from(undefined)`, whose `.then` lookup throws an uncaught
/// `TypeError: Cannot read properties of undefined (reading 'then')` and
/// hard-crashes the boot — exactly what the lobby's `list_worlds` fetch did on
/// that page (red error bar, stuck on "Starting game…"). Each wrapper
/// below consults this first and returns a storage error or a safe default
/// (cloud-off / no skin). On the full website the bridges are
/// present, so this always returns `true` and behaviour is unchanged.
#[cfg(target_arch = "wasm32")]
pub(crate) fn bridge_present(name: &str) -> bool {
    js_sys::Reflect::get(js_sys::global().as_ref(), &JsValue::from_str(name))
        .map(|v| v.is_function())
        .unwrap_or(false)
}

// ---------------------------------------------------------------------------
// IndexedDB wrappers (delegate to world_store.js)
// ---------------------------------------------------------------------------

#[cfg(target_arch = "wasm32")]
fn current_store() -> Result<(), String> {
    let version = js_sys::Reflect::get(js_sys::global().as_ref(), &"axenstax_store_version".into())
        .ok().and_then(|v| v.as_f64());
    if version == Some(2.0) {
        Ok(())
    } else {
        Err("The game and its storage are different versions. Refresh the page before opening a world.".to_owned())
    }
}

#[cfg(target_arch = "wasm32")]
pub async fn save_world_wasm(
    pubkey: &str,
    name: &str,
    blob: Vec<u8>,
    meta_json: String,
    base: JsValue,
) -> Result<Receipt, String> {
    // Refuse a cached bridge from before conditional writes. It would
    // ignore the revision and overwrite a different tab's visit.
    current_store()?;
    if !bridge_present("axenstax_save_world") {
        return Err("Browser storage is unavailable. Keep this tab open and try again".into());
    }
    let u8 = Uint8Array::new_with_length(blob.len() as u32);
    u8.copy_from(&blob);
    let result = js_save_world(pubkey.to_string(), name.to_string(), u8, meta_json, base)
        .await
        .map_err(store_err)?;
    let receipt = js_sys::JSON::stringify(&result).ok().and_then(|s| s.as_string())
        .and_then(|s| serde_json::from_str::<Receipt>(&s).ok())
        .filter(|r| !r.name.is_empty() && !r.revision.is_empty())
        .ok_or("The browser could not confirm this save")?;
    Ok(receipt)
}

#[cfg(target_arch = "wasm32")]
#[derive(serde::Deserialize)]
pub(crate) struct Receipt {
    pub name: String,
    pub card: WorldCard,
    pub revision: String,
}

/// Only these lobby fields can be newer than the matching packed world.
/// Never restore game rules, a seed or a player's inventory from the card.
#[cfg(any(test, target_arch = "wasm32"))]
#[derive(Debug, Clone, serde::Deserialize)]
pub(crate) struct WorldCard {
    display_name: Option<String>,
    description: Option<String>,
    cloud_save: Option<bool>,
}

#[cfg(any(test, target_arch = "wasm32"))]
impl WorldCard {
    pub(crate) fn apply(self, meta: &mut crate::save::WorldMeta) {
        if let Some(title) = self.display_name {
            meta.display_name = title;
        }
        if let Some(description) = self.description {
            meta.description = description;
        }
        if let Some(enabled) = self.cloud_save {
            meta.cloud_save = enabled;
        }
    }
}

#[cfg(target_arch = "wasm32")]
#[derive(Debug, Clone)]
pub(crate) struct StoredWorld {
    pub blob: Vec<u8>,
    pub card: Option<WorldCard>,
    pub revision: JsValue,
    pub replace_arena: bool,
}

#[cfg(target_arch = "wasm32")]
impl StoredWorld {
    fn share(&self, path: WebExport) -> Result<Vec<u8>, String> {
        let card = self.card.as_ref();
        crate::world_archive::strip_for_web_share(
            &self.blob,
            card.and_then(|c| c.display_name.as_deref()),
            card.and_then(|c| c.description.as_deref()),
            path,
        )
    }
}

#[cfg(target_arch = "wasm32")]
pub(crate) type LocalLoad = std::rc::Rc<std::cell::RefCell<Option<Result<Option<StoredWorld>, String>>>>;

/// An absent record is fresh terrain only when the player asked to create
/// it. A newly occupied name also belongs to somebody else's visit.
#[cfg(any(test, target_arch = "wasm32"))]
pub(crate) fn expect_world<T>(world: Option<T>, listed: bool) -> Result<Option<T>, String> {
    if world.is_some() != listed {
        Err("Your saved worlds changed in another tab. Refresh the world list and try again.".to_owned())
    } else {
        Ok(world)
    }
}

/// A pre-existing import may once have been given a reserved Trial slug.
/// Do not replace unrelated, damaged or newer world data on a Reuse launch.
#[cfg(any(test, target_arch = "wasm32"))]
pub(crate) fn check_arena_replacement(blob: &[u8], title: &str) -> Result<(), String> {
    let mut world = crate::world::World::new();
    let (meta, _, _) = crate::world_archive::unpack_world_to_play(blob, &mut world)?;
    if meta.display_name != title || meta.is_workshop {
        return Err("Another world already uses this Trial's name. The saved world has been kept.".into());
    }
    Ok(())
}

#[cfg(target_arch = "wasm32")]
pub(crate) async fn load_world_wasm(pubkey: &str, name: &str) -> Result<Option<StoredWorld>, String> {
    current_store()?;
    const READ_ERROR: &str = "Could not read this world. Refresh the page and try again.";
    if !bridge_present("axenstax_load_world") {
        return Err(READ_ERROR.to_owned());
    }
    let jsval = js_load_world(pubkey.to_string(), name.to_string(), true)
        .await
        .map_err(store_err)?;
    if jsval.is_null() {
        return Ok(None);
    }
    let blob = js_sys::Reflect::get(&jsval, &"blob".into()).map_err(|_| READ_ERROR)?;
    let bytes = blob.dyn_into::<Uint8Array>().map_err(|_| READ_ERROR)?;
    let card = js_sys::Reflect::get(&jsval, &"card".into()).map_err(|_| READ_ERROR)?;
    let json = js_sys::JSON::stringify(&card).map_err(|_| READ_ERROR)?.as_string().ok_or(READ_ERROR)?;
    let card = serde_json::from_str(&json).map_err(|_| READ_ERROR)?;
    let revision = js_sys::Reflect::get(&jsval, &"revision".into()).map_err(|_| READ_ERROR)?;
    if !revision.is_instance_of::<Uint8Array>() && revision.as_string().is_none_or(|v| v.is_empty()) {
        return Err(READ_ERROR.to_owned());
    }
    Ok(Some(StoredWorld { blob: bytes.to_vec(), card: Some(card), revision, replace_arena: false }))
}

#[cfg(target_arch = "wasm32")]
pub(crate) async fn edit_world_wasm(pubkey: &str, name: &str, title: String, description: String, stamp: String) -> Result<(), String> {
    current_store()?;
    if !bridge_present("axenstax_edit_world") {
        return Err("Could not edit this world. Refresh the page and try again.".to_owned());
    }
    js_edit_world(pubkey.to_owned(), name.to_owned(), title, description, stamp)
        .await
        .map_err(store_err)?;
    Ok(())
}

#[cfg(target_arch = "wasm32")]
pub async fn list_worlds_wasm(pubkey: &str) -> Result<Vec<LocalWorldEntry>, String> {
    current_store()?;
    // A missing bridge or failed listing must never look like an empty store
    // to Restore or Save everything.
    const LIST_ERROR: &str = "Could not read your saved worlds. Try again.";
    if !bridge_present("axenstax_list_worlds") {
        return Err(LIST_ERROR.to_owned());
    }
    let jsval = js_list_worlds(pubkey.to_string())
        .await
        .map_err(|e| {
            log::warn!("World listing failed: {e:?}");
            LIST_ERROR
        })?;
    let txt = js_sys::JSON::stringify(&jsval)
        .map_err(|_| LIST_ERROR)?
        .as_string()
        .ok_or(LIST_ERROR)?;
    serde_json::from_str(&txt).map_err(|_| LIST_ERROR.to_owned())
}

#[cfg(target_arch = "wasm32")]
pub async fn delete_world_wasm(pubkey: &str, name: &str, stamp: String) -> Result<(), String> {
    current_store()?;
    if !bridge_present("axenstax_delete_world") {
        return Err("Could not delete this world. Refresh the page and try again.".to_owned());
    }
    js_delete_world(pubkey.to_string(), name.to_string(), stamp)
        .await
        .map_err(store_err)?;
    Ok(())
}

// ---------------------------------------------------------------------------
// Cloud save (Stash, serverless) — best-effort bridge to window.AxeCloud
// ---------------------------------------------------------------------------

/// Whether cloud save is usable right now (enabled + a NIP-44-capable signer).
#[cfg(target_arch = "wasm32")]
pub fn cloud_available() -> bool {
    if !bridge_present("axenstax_cloud_available") {
        return false;
    }
    js_cloud_available()
}

#[cfg(target_arch = "wasm32")]
thread_local! {
    /// Set when a cloud save completes (the manifest gained an entry). The lobby polls
    /// this so a Stash-on world's traffic light flips amber → green on its own, without
    /// the player needing to re-enter the lobby to refresh.
    static CLOUD_DIRTY: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Signal that the cloud manifest changed — the lobby re-fetches on the next poll.
#[cfg(target_arch = "wasm32")]
pub fn mark_cloud_dirty() {
    CLOUD_DIRTY.with(|c| c.set(true));
}

/// Consume the cloud-dirty flag (true once after a cloud save lands).
#[cfg(target_arch = "wasm32")]
pub fn take_cloud_dirty() -> bool {
    CLOUD_DIRTY.with(|c| c.replace(false))
}

/// Current "Sync Stash" status as a JSON string `{state,message,done,total}`.
/// `state` ∈ {idle, syncing, done, cancelled, error}.
#[cfg(target_arch = "wasm32")]
pub fn sync_stash_status() -> String {
    if !bridge_present("axenstax_sync_stash_status") {
        return String::new();
    }
    js_sync_stash_status()
}

/// List the persona's cloud worlds from the Stash manifest.
#[cfg(target_arch = "wasm32")]
pub async fn cloud_list_wasm() -> Result<Vec<CloudWorldEntry>, String> {
    let jsval = js_cloud_list().await.map_err(jsval_err)?;
    let txt = jsval.as_string().unwrap_or_else(|| "[]".to_string());
    serde_json::from_str(&txt).map_err(|e| format!("cloud list parse: {e}"))
}

/// Download + decrypt a cloud world blob by hash into the packed bytes the
/// normal load path (`unpack`) consumes.
#[cfg(target_arch = "wasm32")]
pub async fn cloud_restore_wasm(blob_hash: &str) -> Result<Vec<u8>, String> {
    let jsval = js_cloud_restore(blob_hash.to_string())
        .await
        .map_err(jsval_err)?;
    if jsval.is_null() || jsval.is_undefined() {
        return Err("cloud restore: empty".to_string());
    }
    let u8 = Uint8Array::new(&jsval);
    Ok(u8.to_vec())
}

// ---------------------------------------------------------------------------
// Cosmetics (Phase 2) — pick a PNG skin + persist it (localStorage + Stash)
// ---------------------------------------------------------------------------

/// Open a PNG file picker and return the raw bytes of the chosen file.
///
/// `Err("cancelled")` means the picker was dismissed — callers treat this as a
/// no-op, not an error to surface. Validation (64×64, real PNG) is the caller's
/// job; this just hands back the bytes.
#[cfg(target_arch = "wasm32")]
pub async fn pick_skin_wasm() -> Result<Vec<u8>, String> {
    let picked = js_pick_skin_file().await.map_err(jsval_err)?;
    if picked.is_null() || picked.is_undefined() {
        return Err("cancelled".to_string());
    }
    let bytes_val = js_sys::Reflect::get(&picked, &JsValue::from_str("bytes"))
        .map_err(|_| "couldn't read that file".to_string())?;
    Ok(Uint8Array::new(&bytes_val).to_vec())
}

/// Persist the player's skin PNG to both tiers (localStorage + Stash).
/// Fire-and-forget: the JS side swallows failures (cloud is best-effort, the
/// local tier already succeeded), so this never errors.
#[cfg(target_arch = "wasm32")]
pub async fn cosmetic_save_wasm(png: Vec<u8>) {
    let arr = Uint8Array::from(png.as_slice());
    let _ = js_cosmetic_save(arr).await;
}

/// Load the persona's stored skin PNG, or `None` if none is stored (or on any
/// error — a missing skin and a failed read both degrade to the default avatar).
#[cfg(target_arch = "wasm32")]
pub async fn cosmetic_load_wasm() -> Option<Vec<u8>> {
    if !bridge_present("axenstax_cosmetic_load") {
        return None;
    }
    match js_cosmetic_load().await {
        Ok(v) if !v.is_null() && !v.is_undefined() => Some(Uint8Array::new(&v).to_vec()),
        _ => None,
    }
}

/// Clear the persona's skin from both tiers. Best-effort, never errors.
#[cfg(target_arch = "wasm32")]
pub async fn cosmetic_reset_wasm() {
    let _ = js_cosmetic_reset().await;
}

/// Persist the player's global wardrobe blob to the private Stash (best-effort).
#[cfg(target_arch = "wasm32")]
pub async fn wardrobe_save_wasm(bytes: Vec<u8>) {
    let arr = Uint8Array::from(bytes.as_slice());
    let _ = js_wardrobe_save(arr).await;
}
/// Load the player's global wardrobe blob, or `None` if none stored / on error.
#[cfg(target_arch = "wasm32")]
pub async fn wardrobe_load_wasm() -> Option<Vec<u8>> {
    if !bridge_present("axenstax_wardrobe_load") {
        return None;
    }
    match js_wardrobe_load().await {
        Ok(v) if !v.is_null() && !v.is_undefined() => Some(Uint8Array::new(&v).to_vec()),
        _ => None,
    }
}

/// Persist the avatar-skin wardrobe blob to this device's localStorage
/// (per-pubkey or the `local` ns for the anonymous taster). Web is local-only
/// — no Stash (spec §10). Fire-and-forget: the JS side swallows failures.
#[cfg(target_arch = "wasm32")]
pub async fn skinwardrobe_save_wasm(bytes: Vec<u8>) {
    let arr = Uint8Array::from(bytes.as_slice());
    let _ = js_skinwardrobe_save(arr).await;
}

/// Load the avatar-skin wardrobe blob, or `None` if none stored / on error.
#[cfg(target_arch = "wasm32")]
pub async fn skinwardrobe_load_wasm() -> Option<Vec<u8>> {
    if !bridge_present("axenstax_skinwardrobe_load") {
        return None;
    }
    match js_skinwardrobe_load().await {
        Ok(v) if !v.is_null() && !v.is_undefined() => Some(Uint8Array::new(&v).to_vec()),
        _ => None,
    }
}

/// Trigger a browser download of an exported skin PNG. Fire-and-forget: drive
/// via `spawn_local`; the JS side swallows failures (export is best-effort).
#[cfg(target_arch = "wasm32")]
pub async fn skin_download_wasm(name: String, png: Vec<u8>) {
    if !bridge_present("axenstax_skin_download") {
        return;
    }
    let arr = Uint8Array::from(png.as_slice());
    let _ = js_skin_download(name, arr).await;
}

/// Campaign G — whether the ghost-download JS bridge is on this page. The
/// caller checks this BEFORE toasting success (review fix: a stale cached
/// page must produce an error toast, not a false "downloaded!").
#[cfg(target_arch = "wasm32")]
pub fn ghost_download_bridge_present() -> bool {
    bridge_present("axenstax_ghost_download")
}

/// Campaign G — trigger a browser download of an `.axeghost` share file.
/// Fire-and-forget, mirroring `skin_download_wasm`. Callers gate on
/// [`ghost_download_bridge_present`] first.
#[cfg(target_arch = "wasm32")]
pub async fn ghost_download_wasm(name: String, bytes: Vec<u8>) {
    if !bridge_present("axenstax_ghost_download") {
        return;
    }
    let arr = Uint8Array::from(bytes.as_slice());
    let _ = js_ghost_download(name, arr).await;
}

/// Campaign G — open an `.axeghost` file picker and return the chosen file's
/// bytes. `Err("cancelled")` means the picker was dismissed (a no-op, not an
/// error to surface). Parse/validation is the caller's job.
#[cfg(target_arch = "wasm32")]
pub async fn pick_ghost_wasm() -> Result<Vec<u8>, String> {
    if !bridge_present("axenstax_pick_ghost_file") {
        // Review fix: a stale cached page has no picker bridge — say so
        // instead of silently doing nothing ("cancelled" is a no-op drain).
        return Err("this page needs a refresh first (press reload)".to_string());
    }
    let picked = js_pick_ghost_file().await.map_err(jsval_err)?;
    if picked.is_null() || picked.is_undefined() {
        return Err("cancelled".to_string());
    }
    let bytes_val = js_sys::Reflect::get(&picked, &JsValue::from_str("bytes"))
        .map_err(|_| "couldn't read that file".to_string())?;
    Ok(Uint8Array::new(&bytes_val).to_vec())
}

/// Fetch a Minecraft skin via our /mc-skin proxy. `query` is `name=<u>` or
/// `uuid=<hex>`. Returns a structured outcome; any transport fault → Offline.
#[cfg(target_arch = "wasm32")]
pub async fn mc_skin_fetch_wasm(query: String) -> crate::mc_import::McImportOutcome {
    use crate::mc_import::{McImportError, McImportOutcome};
    if !bridge_present("axenstax_mc_skin_fetch") {
        return McImportOutcome::Err(McImportError::Offline);
    }
    let v = match js_mc_skin_fetch(query).await {
        Ok(v) if !v.is_null() && !v.is_undefined() => v,
        _ => return McImportOutcome::Err(McImportError::Offline),
    };
    // Structured error?
    if let Ok(err) = js_sys::Reflect::get(&v, &JsValue::from_str("error")) {
        if let Some(code) = err.as_string() {
            let e = match code.as_str() {
                "not_found" => McImportError::NotFound,
                "no_custom_skin" => McImportError::NoCustomSkin,
                "rate_limited" => McImportError::RateLimited,
                "bad_name" => McImportError::BadName,
                _ => McImportError::Offline,
            };
            return McImportOutcome::Err(e);
        }
    }
    let get_str = |k: &str| {
        js_sys::Reflect::get(&v, &JsValue::from_str(k))
            .ok()
            .and_then(|x| x.as_string())
            .unwrap_or_default()
    };
    let slim = js_sys::Reflect::get(&v, &JsValue::from_str("slim"))
        .ok()
        .and_then(|x| x.as_bool())
        .unwrap_or(false);
    let bytes = match js_sys::Reflect::get(&v, &JsValue::from_str("bytes")) {
        Ok(b) if !b.is_null() && !b.is_undefined() => Uint8Array::new(&b).to_vec(),
        _ => return McImportOutcome::Err(McImportError::Offline),
    };
    McImportOutcome::Ok {
        png: bytes,
        uuid: get_str("uuid"),
        name: get_str("name"),
        slim,
    }
}

#[cfg(target_arch = "wasm32")]
pub async fn wardrobe_reset_wasm() {
    let _ = js_wardrobe_reset().await;
}
#[cfg(target_arch = "wasm32")]
pub fn wardrobe_remember_get_wasm() -> bool {
    if !bridge_present("axenstax_wardrobe_remember_get") {
        return false;
    }
    js_wardrobe_remember_get()
}
#[cfg(target_arch = "wasm32")]
pub fn wardrobe_remember_set_wasm(on: bool) { js_wardrobe_remember_set(on); }

// ---------------------------------------------------------------------------
// Local World Backup — export to file / import from file (2026-05-27 spec)
// ---------------------------------------------------------------------------

/// Trigger a browser download of the packed world blob (`<name>.axeworld`).
/// Returns the status line to show the player: `Ok` when the download was
/// handed to the browser, `Err` with a plain reason when it was not (a world
/// that can't be shared yet, with the export funnel's refusal line, writes no
/// file at all).
#[cfg(target_arch = "wasm32")]
pub async fn export_world_wasm(pubkey: String, name: String) -> Result<String, String> {
    // The IndexedDB blob is owner persistence and carries the host-only PoP
    // secret; a download is a share, so re-pack it through the export funnel
    // (secret, owner and name tables stripped; Spec 06 §2.2, Spec "Between
    // Worlds" §1) and hand the bytes to the generic download bridge.
    let result: Result<String, String> = async {
        let blob = load_world_wasm(&pubkey, &name)
            .await?
            .ok_or_else(|| format!("world not found: {name}"))?;
        let shared = blob.share(WebExport::Lobby)?;
        let u8 = Uint8Array::new_with_length(shared.len() as u32);
        u8.copy_from(&shared);
        js_profile_download(format!("{name}.axeworld"), u8)
            .await
            .map_err(jsval_err)?;
        Ok(format!("Saved a backup of '{name}'."))
    }
    .await;
    if let Err(e) = &result {
        log::warn!("Export world failed: {e}");
    }
    result
}

// ---------------------------------------------------------------------------
// Whole-profile export — "Take your worlds to native" (roadmap)
// ---------------------------------------------------------------------------

/// Today's date as `YYYY-MM-DD`, for the profile filename. Falls back to a
/// plain label if the browser hands back something unexpected — a filename is
/// never worth failing an export over.
#[cfg(target_arch = "wasm32")]
fn today_iso() -> String {
    let iso = js_sys::Date::new_0().to_iso_string();
    let s = iso.as_string().unwrap_or_default();
    if s.len() >= 10 && s.is_char_boundary(10) {
        s[..10].to_string()
    } else {
        "profile".to_string()
    }
}

/// The update dialogue can offer the normal sanitised guest backup before
/// the lobby starts. Its bridge permits only version-one reads for this call.
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen]
pub async fn backup_before_upgrade() -> Result<String, JsValue> {
    export_profile("local".to_owned(), WebExport::UpgradeBackup)
        .await
        .map_err(JsValue::from)
}

/// Gather EVERYTHING this browser profile holds — every saved world plus the
/// Trials records — into one `.axeprofile` bundle and download it.
///
/// Web saves are local-only by design, so this is how a player carries their
/// work to the desktop app: one file, one click, no account and no upload. The
/// worlds go in as the exact `.axeworld` bytes the per-world export already
/// produces (see `crate::profile_bundle`), so nothing is re-encoded.
///
/// Returns the status line to show. A profile with no worlds still exports
/// (the Trials records are worth carrying on their own) and the message says so.
#[cfg(target_arch = "wasm32")]
pub async fn export_profile_wasm(pubkey: String) -> Result<String, String> {
    export_profile(pubkey, WebExport::Lobby).await
}

#[cfg(target_arch = "wasm32")]
async fn export_profile(pubkey: String, path: WebExport) -> Result<String, String> {
    use crate::profile_bundle::{pack, profile_filename, Entry, EntryKind};

    if !bridge_present("axenstax_profile_download") {
        // A stale cached page has no download bridge — say what to do rather
        // than silently producing nothing.
        return Err("This page needs a refresh first (press reload).".to_string());
    }

    let listed = list_worlds_wasm(&pubkey).await?;
    let mut entries: Vec<Entry> = Vec::with_capacity(listed.len() + 1);
    let mut skipped = 0usize;
    for e in &listed {
        match load_world_wasm(&pubkey, &e.name).await {
            // A bundle is a file that can be shared: strip the PoP secret
            // (Spec 06 §2.2); the native import gives the world a fresh one.
            Ok(Some(blob)) => match blob.share(path) {
                Ok(bytes) => entries.push(Entry {
                    kind: EntryKind::World,
                    name: e.name.clone(),
                    bytes,
                }),
                // The export funnel's refusal (a Plan names who drew it) and a size refusal (the
                // world is over the archive limit) are the world's own: the same plain line, and no
                // bundle is written at all, so the download bridge is never called with a backup that
                // leaves a world out. Any other failure skips the world and says so.
                Err(err) => match crate::world_archive::profile_repack_failure(&e.name, &err) {
                    Err(refusal) => {
                        log::warn!("Profile export refused for world '{}': {err}", e.name);
                        return Err(refusal);
                    }
                    Ok(()) => {
                        skipped += 1;
                        log::warn!("Profile export: couldn't re-pack world '{}': {err}", e.name);
                    }
                },
            },
            // Losing the storage bridge or a record between listing and
            // loading must never produce an apparently complete download.
            Ok(None) => return Err("The world list changed. Refresh it before exporting again.".to_owned()),
            Err(why) => return Err(why),
        }
    }
    path.check_skipped(skipped)?;
    let worlds = entries.len();

    // The Trials store always travels, even when empty — the desktop side
    // merges it, and an empty merge is a no-op.
    entries.push(Entry {
        kind: EntryKind::Trials,
        name: "trials".to_string(),
        bytes: crate::trials::TrialBests::load().to_json().into_bytes(),
    });

    let packed = pack(&entries);
    let arr = Uint8Array::from(packed.as_slice());
    js_profile_download(profile_filename(&today_iso()), arr)
        .await
        .map_err(jsval_err)?;

    let mut msg = match worlds {
        0 => "No worlds saved here yet — exported your Trials records only. In the desktop app, open Your worlds → Import ▾ → \"Bring in your worlds from the web game…\".".to_string(),
        1 => "Exported 1 world + your Trials records. In the desktop app, open Your worlds → Import ▾ → \"Bring in your worlds from the web game…\".".to_string(),
        n => format!("Exported {n} worlds + your Trials records. In the desktop app, open Your worlds → Import ▾ → \"Bring in your worlds from the web game…\"."),
    };
    if skipped > 0 {
        msg.push_str(&format!(" ({skipped} world(s) couldn't be read.)"));
    }
    Ok(msg)
}

/// Pick a `.axeworld` file, validate it's a real Axe'n'Stax world, and save it
/// under `pubkey`. On a name collision the world is imported as a copy (never
/// overwrites). Returns the final stored world name.
///
/// `Err("cancelled")` means the picker was dismissed — callers treat this as a
/// no-op, not an error to surface.
#[cfg(target_arch = "wasm32")]
pub async fn import_world_wasm(pubkey: String) -> Result<String, String> {
    current_store()?;
    // An old cached page must never fall back to an ordinary (replacing) save.
    if !["axenstax_pick_world_file", "axenstax_list_worlds", "axenstax_create_world"]
        .iter().all(|name| bridge_present(name))
    {
        return Err("Refresh this page before restoring a world.".into());
    }
    let picked = js_pick_world_file().await.map_err(jsval_err)?;
    if picked.is_null() || picked.is_undefined() {
        return Err("cancelled".to_string());
    }

    // Extract { name, bytes } from the picker result.
    let name: String = js_sys::Reflect::get(&picked, &JsValue::from_str("name"))
        .ok()
        .and_then(|v| v.as_string())
        .ok_or_else(|| "bad file: missing name".to_string())?;
    let bytes_val = js_sys::Reflect::get(&picked, &JsValue::from_str("bytes"))
        .map_err(|_| "bad file: missing bytes".to_string())?;
    let bytes = Uint8Array::new(&bytes_val).to_vec();

    // Validate it unpacks to a real world + read its meta. A throwaway World
    // absorbs the chunks; we only need the meta for the stored record.
    // An imported file never keeps the exporter's PoP secret: unpack with a
    // fresh one and re-pack, so the stored blob (the web load path reads the
    // meta from it) carries the new secret (Spec 06 §2.2).
    let mut scratch = World::new();
    let (mut meta, save, images) = crate::world_archive::unpack_world_for_import(&bytes, &mut scratch)
        .map_err(|_| "That's not an Axe'n'Stax world.".to_string())?;
    drop(bytes);
    let original = meta.display_name.clone();
    let name = ordinary_world_key(&name);
    let existing = list_worlds_wasm(&pubkey).await
        .map(|rows| rows.into_iter().map(|row| row.name).collect());
    create_import(&name, existing, async |candidate| {
        // The card and the loaded archive must identify the same copy.
        // Start from the original title on each retry so suffixes never stack.
        meta.display_name = imported_title(&original, &name, &candidate);
        let meta_json = serde_json::to_string(&meta)
            .map_err(|e| format!("serialise meta: {e}"))?;
        let bytes = pack_world(&meta, &save, &scratch, &images)?;
        let u8 = Uint8Array::from(bytes.as_slice());
        drop(bytes);
        let added = js_create_world(pubkey.clone(), candidate, u8, meta_json)
            .await
            .map_err(store_err)?;
        added.as_bool().ok_or_else(|| "The browser did not confirm the import.".to_string())
    }).await
}

#[cfg(any(test, target_arch = "wasm32"))]
pub(crate) fn ordinary_world_key(requested: &str) -> String {
    let key = crate::save::off_arena_folder(requested.to_owned());
    if key.trim().is_empty() || matches!(key.as_str(), "." | "..") {
        "world".to_owned()
    } else if crate::save::is_reserved_folder(&key) {
        format!("world_{key}")
    } else {
        key
    }
}

#[cfg(any(test, target_arch = "wasm32"))]
fn imported_title(title: &str, basename: &str, candidate: &str) -> String {
    let base = if title.trim().is_empty() { basename } else { title };
    let suffix = candidate.strip_prefix(basename).unwrap_or_default();
    format!("{base}{suffix}")
}

/// Another tab can take any candidate between the listing and the write.
/// Only a confirmed collision moves to another name.
#[cfg(any(test, target_arch = "wasm32"))]
async fn create_import(
    name: &str,
    listed: Result<Vec<String>, String>,
    mut add: impl AsyncFnMut(String) -> Result<bool, String>,
) -> Result<String, String> {
    let mut existing = listed?;
    for _ in 0..16 {
        let candidate = crate::world_archive::dedupe_world_name(name, &existing);
        if add(candidate.clone()).await? {
            return Ok(candidate);
        }
        existing.push(candidate);
    }
    Err("Another tab is importing the same world. Try again.".into())
}

/// Shape returned by `list_worlds_wasm` (mirrors the JSON emitted by world_store.js).
/// wasm32-only consumer (menu.rs's local-worlds fetch), invisible to a native
/// `cargo clippy` run.
#[derive(Clone, Debug, serde::Deserialize)]
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub struct LocalWorldEntry {
    pub name: String,
    pub stamp: String,
    pub size: u64,
    pub last_saved: i64,
    pub game_mode: String,
    pub display_name: String,
    pub description: String,
    #[serde(default = "default_difficulty")]
    pub difficulty: String,
    /// Per-world Stash opt-in, surfaced by world_store.js `list()`. Absent in
    /// legacy payloads → defaults to false (privacy-first).
    #[serde(default)]
    pub cloud_save: bool,
}

#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
fn default_difficulty() -> String {
    "normal".to_string()
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;
    use std::collections::{BTreeMap, btree_map::Entry};

    #[test]
    fn reuse_refuses_corrupt_or_unrelated_worlds_and_does_not_replace_a_workshop() {
        let mut meta = crate::save::WorldMeta::new("A Crossing");
        let save = crate::save::minimal_world_save_for_tests(42);
        let world = crate::world::World::new();
        let original = crate::world_archive::pack_world(&meta, &save, &world, &[]).unwrap();
        assert!(check_arena_replacement(&original, "A Crossing").is_ok());
        assert!(check_arena_replacement(&original, "A Canal").is_err());
        assert!(check_arena_replacement(&original[..6], "A Crossing").is_err());
        meta.mark_workshop();
        let workshop = crate::world_archive::pack_world(&meta, &save, &world, &[]).unwrap();
        assert!(check_arena_replacement(&workshop, &meta.display_name).is_err());
    }

    #[test]
    fn browser_import_keys_cannot_be_mistaken_for_an_arena_or_workshop() {
        for key in ["exp-path", "EXP-Path", "the_workshop", "THE_WORKSHOP", "con.txt", "aux", "lpt9", ""] {
            let storage = ordinary_world_key(key);
            assert!(!storage.is_empty() && !crate::save::is_reserved_folder(&storage), "{key}");
            assert_eq!(imported_title("A path", &storage, &storage), "A path");
        }
        assert_eq!(ordinary_world_key("Millrace (imported 2)"), "Millrace (imported 2)");
    }

    #[test]
    fn starting_fresh_and_opening_a_saved_card_cannot_silently_trade_places() {
        assert_eq!(expect_world(None::<u8>, false).unwrap(), None);
        assert_eq!(expect_world(Some(5), true).unwrap(), Some(5));
        assert!(expect_world(None::<u8>, true).is_err());
        assert!(expect_world(Some(5), false).is_err());
    }

    #[test]
    fn a_rename_updates_the_label_without_replacing_world_rules_or_progress() {
        let mut meta = crate::save::WorldMeta::new("Original");
        meta.commands_enabled = false;
        meta.version = 17;
        meta.seed = 1566;
        let card: WorldCard = serde_json::from_str(
            r#"{"display_name":"New name","description":"Two bridges","cloud_save":false,"commands_enabled":true,"version":0,"seed":42}"#
        ).unwrap();
        card.apply(&mut meta);
        assert_eq!(meta.display_name, "New name");
        assert_eq!(meta.description, "Two bridges");
        assert!(!meta.commands_enabled && !meta.cloud_save);
        assert_eq!((meta.version, meta.seed), (17, 1566));
    }

    #[test]
    fn an_import_never_writes_after_a_failed_listing_or_retries_an_abort() {
        let mut attempts = 0;
        for (listed, why) in [(Err("list".into()), "list"), (Ok(vec![]), "quota")] {
            let result = pollster::block_on(create_import("valley", listed, async |_| {
                attempts += 1;
                Err("quota".into())
            }));
            assert_eq!(result.unwrap_err(), why);
        }
        assert_eq!(attempts, 1);
    }

    #[test]
    fn the_chosen_suffix_survives_a_reload_in_the_world_title() {
        assert_eq!(imported_title("My Valley", "valley", "valley"), "My Valley");
        assert_eq!(imported_title("My Valley", "valley", "valley (imported)"), "My Valley (imported)");
        assert_eq!(imported_title("My Valley", "valley", "valley (imported 2)"), "My Valley (imported 2)");
        assert_eq!(imported_title("", "valley", "valley (imported)"), "valley (imported)");
    }

    #[test]
    fn two_tabs_with_the_same_listing_keep_the_original_and_both_imports() {
        let mut saved = BTreeMap::from([("valley".to_string(), 0)]);
        let stale = saved.keys().cloned().collect::<Vec<_>>();
        for (bytes, name) in [(1, "valley (imported)"), (2, "valley (imported 2)")] {
            let result = pollster::block_on(create_import("valley", Ok(stale.clone()), async |key| {
                if let Entry::Vacant(slot) = saved.entry(key) {
                    slot.insert(bytes);
                    Ok(true)
                } else {
                    Ok(false)
                }
            }));
            assert_eq!(result.unwrap(), name);
            assert_eq!(saved[name], bytes);
        }
        assert_eq!(saved["valley"], 0);
        assert_eq!(saved["valley (imported)"], 1);
    }
}
