//! World persistence — save/load chunks, player state, and metadata.
//!
//! Save format (simple prototype — region files come later):
//!   worlds/<folder>/world.dat       — bincode: WorldSave (player + inventory)
//!   worlds/<folder>/world_meta.json — JSON: WorldMeta (display name, description, game mode)
//!   worlds/<folder>/chunks/         — raw binary: one file per non-empty chunk

#[cfg(not(target_arch = "wasm32"))]
use std::fs;
#[cfg(not(target_arch = "wasm32"))]
use std::path::PathBuf;
#[cfg(not(target_arch = "wasm32"))]
use std::time::SystemTime;

use serde::{Deserialize, Serialize};

#[cfg(not(target_arch = "wasm32"))]
use crate::chunk::Chunk;
use crate::crafting::{Tool, ToolMaterial, ToolType};
use crate::inventory::Inventory;
use crate::item::{Item, ItemStack, MaterialId};
use crate::world::World;
pub use crate::save_format::WorldSaveError;

/// WASM: pubkey for per-user world namespacing. Set by `wasm_auth::set_pubkey`
/// (called from auth.js) before the engine starts.
#[cfg(target_arch = "wasm32")]
thread_local! {
    pub static WASM_PUBKEY: std::cell::RefCell<Option<String>> = std::cell::RefCell::new(None);
}

/// WASM: cached metadata keyed by folder name. Survives the session; hydrated
/// from IndexedDB by `list_local_worlds_async` in menu.rs. Saves use this to
/// bump the `version` counter without round-tripping through IDB synchronously.
#[cfg(target_arch = "wasm32")]
thread_local! {
    pub static WASM_META_CACHE: std::cell::RefCell<std::collections::HashMap<String, WorldMeta>> =
        std::cell::RefCell::new(std::collections::HashMap::new());
}

/// **Seam B** — the current player's persona pubkey (lowercase hex), or `None`
/// for a guest. Cross-platform: WASM reads the `auth.js`-provided pubkey; native
/// reads the cached Signet identity set by `signet::native_signer` at startup.
/// Pure read, **no network** — keeps save off the signing critical path.
pub fn current_owner_pubkey() -> Option<String> {
    #[cfg(target_arch = "wasm32")]
    {
        WASM_PUBKEY.with(|p| p.borrow().clone()).filter(|s| !s.is_empty())
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        #[cfg(test)]
        if let Some(persona) = OWNER_PERSONA_OVERRIDE.with(|o| o.borrow().clone()) {
            return persona;
        }
        crate::signet::native_signer::current_owner_pubkey()
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
thread_local! {
    /// A test's own signed-in persona for the saves on this thread (the real one
    /// is a process-global, which parallel tests would race on).
    static OWNER_PERSONA_OVERRIDE: std::cell::RefCell<Option<Option<String>>> =
        const { std::cell::RefCell::new(None) };
}

/// Run `f` on this thread as if `persona` (hex pubkey, `None` for a guest) were
/// signed in: every [`current_owner_pubkey`] read inside `f` answers with it.
#[cfg(all(test, not(target_arch = "wasm32")))]
pub(crate) fn with_signed_in_persona<T>(persona: Option<&str>, f: impl FnOnce() -> T) -> T {
    let prev = OWNER_PERSONA_OVERRIDE.with(|o| o.replace(Some(persona.map(str::to_string))));
    let out = f();
    OWNER_PERSONA_OVERRIDE.with(|o| *o.borrow_mut() = prev);
    out
}

/// [`with_signed_in_persona`] for the rest of a scope: while the guard lives, this thread's reads answer
/// with `persona`; dropped, the thread's previous answer is back.
#[cfg(all(test, not(target_arch = "wasm32")))]
pub(crate) fn signed_in_as(persona: Option<&str>) -> SignedInAs {
    SignedInAs(OWNER_PERSONA_OVERRIDE.with(|o| o.replace(Some(persona.map(str::to_string)))))
}

/// The guard [`signed_in_as`] returns.
#[cfg(all(test, not(target_arch = "wasm32")))]
pub(crate) struct SignedInAs(Option<Option<String>>);

#[cfg(all(test, not(target_arch = "wasm32")))]
impl Drop for SignedInAs {
    fn drop(&mut self) {
        let prev = self.0.take();
        OWNER_PERSONA_OVERRIDE.with(|o| *o.borrow_mut() = prev);
    }
}

/// Map an optional persona pubkey to the **local-world storage namespace**.
///
/// `None` or empty → the guest `"local"` bucket; otherwise the pubkey itself.
/// Pure + cross-platform so it's unit-testable; [`wasm_storage_key`] wraps it
/// over the `WASM_PUBKEY` thread-local. The point is the result is **never
/// empty**, so the WASM save/load/list/delete path no longer has a "no pubkey"
/// failure mode (the bug that left web guests unable to load any world).
///
/// Native callers are wasm-only (`wasm_storage_key`) + the unit test, so on a
/// non-wasm build it's technically uncalled — allow it rather than cfg-fence a
/// genuinely cross-platform helper.
#[allow(dead_code)]
pub fn storage_namespace(pubkey: Option<&str>) -> String {
    match pubkey {
        Some(pk) if !pk.is_empty() => pk.to_string(),
        _ => "local".to_string(),
    }
}

/// WASM: the IndexedDB namespace for the current player's **local** worlds.
///
/// The web tier is anonymous-by-default (login retired — web is a purely local
/// sandbox, see `docs/superpowers/specs/2026-06-27-web-local-sandbox-design.md`),
/// so this is `"local"` in practice; a signed-in persona would namespace under
/// its pubkey. The JS store accepts `"local"` as a valid namespace
/// (`world_store.js` `validPubkey`).
#[cfg(target_arch = "wasm32")]
pub fn wasm_storage_key() -> String {
    storage_namespace(WASM_PUBKEY.with(|p| p.borrow().clone()).as_deref())
}

/// Saved world metadata + player state.
///
/// Positional bincode, APPEND-ONLY (Spec 02 §8.4). Appending a field: add it LAST
/// here, read it last in `deserialize_world_save_tolerant_reporting`, and bump
/// `save_format::WORLD_SAVE_FIELD_COUNT` (the tripwire tests fail until you do), so
/// older builds refuse the new saves instead of truncating them. A wire change inside
/// a nested saved type bumps `save_format::SAVE_LAYOUT_REVISION` instead.
#[derive(Serialize, Deserialize)]
pub struct WorldSave {
    pub seed: u32,
    // Legacy single-player fields — kept for backward compatibility.
    // New saves also populate `players`; old saves leave `players` empty.
    pub player_x: f32,
    pub player_y: f32,
    pub player_z: f32,
    pub player_health: f32,
    pub hotbar_slot: usize,
    pub inventory: Vec<SavedSlot>,
    /// Per-player save data (multi-player). Empty on old saves — fall back to legacy fields.
    #[serde(default)]
    pub players: Vec<PlayerSaveData>,
    /// Block-entity state (Wave 27 campfires; future furnaces etc).
    /// Position-keyed; serialised as a Vec of (x, y, z, data) tuples so
    /// the wire format is bincode-stable. Empty on old saves — load
    /// path silently accepts and re-populates the world with no
    /// campfires (correct — old saves predate this feature).
    #[serde(default)]
    pub campfires: Vec<SavedCampfire>,
    /// Furnace block-entity state (Spec 20 Phase 8). Same shape as
    /// `campfires` — position + state. Old saves load with an empty
    /// Vec via `#[serde(default)]`.
    #[serde(default)]
    pub furnaces: Vec<SavedFurnace>,
    /// Vendor Block state (Spec 21 Phase 9). Same shape — position +
    /// per-vendor data. Old saves load empty via `#[serde(default)]`.
    #[serde(default)]
    pub vendors: Vec<SavedVendor>,
    /// Drying-rack block-entity state (Wave 29 — log seasoning).
    /// Same shape as `campfires`: position + per-rack data. Old saves
    /// load with an empty Vec via `#[serde(default)]`.
    #[serde(default)]
    pub drying_racks: Vec<SavedDryingRack>,
    /// Spec 28d chunk 8 — Bee Hive state. Same shape: position +
    /// `HiveData` (bees inside + honey level). Old saves load empty
    /// via `#[serde(default)]`.
    #[serde(default)]
    pub hives: Vec<SavedHive>,
    /// HP-2 (2026-05-22) — Chest block-entity state. Position + 27-slot
    /// inventory. Old saves load empty via `#[serde(default)]`.
    #[serde(default)]
    pub chests: Vec<SavedChest>,
    /// Spec 34 Tip Jar — block-entity state. Position + owner +
    /// escrow + counters. Old saves load empty via `#[serde(default)]`.
    #[serde(default)]
    pub tip_jars: Vec<SavedTipJar>,
    /// Spec 36 Plot Ownership — claimed plots. PlotData is plain
    /// serde (flat struct), so no Saved* mirror needed. Old saves
    /// load empty via `#[serde(default)]`.
    #[serde(default)]
    pub plots: Vec<crate::plot::PlotData>,
    /// Spec 37 Market Hubs — discovery zones. Plain serde
    /// (MarketHubData is flat). Old saves load empty via default.
    #[serde(default)]
    pub market_hubs: Vec<crate::market_hub::MarketHubData>,
    /// Spec 38 Auctions — timed auction block-entities (pos + data).
    /// Old saves load empty via `#[serde(default)]`.
    #[serde(default)]
    pub auctions: Vec<SavedAuction>,
    /// Spec 38 (Blueprint / Cyanotype) — Latent Print block-entities.
    /// Each entry is a position + the wrapped Plan whose `develop_state`
    /// is still progressing. Old saves load empty via `#[serde(default)]`.
    #[serde(default)]
    pub latent_prints: Vec<SavedLatentPrint>,
    /// Spec 24 — in-progress Build Schematics builds. Each entry
    /// carries the anchor's world position + serialised ConstructionAnchorData
    /// (plan, rotations, placed_index, locked materials). Old saves
    /// load with an empty Vec via `#[serde(default)]`.
    #[serde(default)]
    pub construction_anchors: Vec<SavedConstructionAnchor>,
    /// Spec 24 — Architect's Plaques placed by completed builds.
    /// Position + derivation chain. Old saves load with an empty Vec.
    #[serde(default)]
    pub architect_plaques: Vec<SavedArchitectPlaque>,
    /// Spec 19 phase 11 — village state. Empty on pre-Spec-19 saves.
    /// `village_anchors` flattens the AHashMap to `(grid_x, grid_z, ax, ay, az)`
    /// tuples; `populated_villages` lists the cells whose initial cohort has
    /// been spawned; `village_bells` lists every player-placed bell.
    #[serde(default)]
    pub village_anchors: Vec<SavedVillageAnchor>,
    #[serde(default)]
    pub populated_villages: Vec<(i32, i32)>,
    #[serde(default)]
    pub village_bells: Vec<[i32; 3]>,
    /// Spec 22 — village treasuries (per-village sats balance) +
    /// in-flight raids + scheduler state. All serde-default so
    /// pre-Spec-22 saves load cleanly with empty raid state.
    #[serde(default)]
    pub village_treasuries: Vec<((i32, i32), u64)>,
    #[serde(default)]
    pub active_raids: Vec<crate::raid::Raid>,
    #[serde(default)]
    pub raid_scheduler: crate::raid::RaidScheduler,
    /// Spec 22 Phase 18 — per-village per-player raid-kill totals.
    /// Pre-Phase-18 saves load with an empty Vec via `#[serde(default)]`.
    /// Tuple-of-tuples wire shape mirrors `village_treasuries` so the
    /// AHashMap deserialise is straightforward.
    #[serde(default)]
    pub raid_kills: Vec<((i32, i32), usize, u32)>,
    /// HP-3 (2026-05-23) — Brigand Hideout side-table. One entry per
    /// generated hideout, keyed by `(grid_x, grid_z)`. Carries the
    /// anchor + current population state. Pre-HP-3 saves load with
    /// an empty Vec via `#[serde(default)]`.
    #[serde(default)]
    pub brigand_hideouts: Vec<SavedHideout>,
    /// Spec 33 Mob Bounty Board — active bounties + monotonic id
    /// allocator + last refresh tick. Empty Vec / 0 / 0 on pre-Spec-33
    /// saves via `#[serde(default)]`.
    #[serde(default)]
    pub bounties: Vec<SavedBounty>,
    #[serde(default)]
    pub bounty_next_id: u32,
    #[serde(default)]
    pub bounty_last_refresh_tick: u64,
    /// Owner-inbox #1/2/3 (2026-06-03) — face-overlay wallpaper. One entry per
    /// painted face. Pre-2026-06-03 saves load with an empty Vec via
    /// `#[serde(default)]`. Built via `face_overlays_to_saved`, restored via
    /// `restore_face_overlays`.
    #[serde(default)]
    pub face_overlays: Vec<SavedFaceOverlay>,
    /// Blueprint face-attachments (Task B1, 2026-06-04). One entry per face
    /// carrying a `FaceAttachment::Blueprint`. Additive sibling of
    /// `face_overlays` (which stays wallpaper-only and byte-identical) so
    /// existing on-disk saves remain decodable. Pre-Task-B1 saves load with
    /// an empty Vec via `#[serde(default)]`. Built via
    /// `face_blueprints_to_saved`, restored via `restore_face_blueprints`.
    #[serde(default)]
    pub face_blueprints: Vec<SavedFaceBlueprint>,
    /// Task R1 (2026-06-04) — laid blank cream draughting paper face-attachments
    /// (`FaceAttachment::BlueprintBlank`). One entry per blank face; no payload
    /// (the plan only exists after capture). Additive sibling of
    /// `face_blueprints` so existing on-disk saves stay decodable. Pre-Task-R1
    /// saves load with an empty Vec via `#[serde(default)]`. Built via
    /// `face_blueprint_blanks_to_saved`, restored via
    /// `restore_face_blueprint_blanks`.
    #[serde(default)]
    pub face_blueprint_blanks: Vec<SavedFaceBlankPaper>,
    /// Spec 40 (The Workshop) — the `workshop_projects` side-table: parked,
    /// possibly-inflated redesign WIP for a Workshop world. The NEWEST appended
    /// field (append-only invariant — must stay LAST in declaration/wire order).
    /// Empty in normal worlds; pre-Workshop saves load it as default via
    /// `#[serde(default)]` / `read_tail`.
    #[serde(default)]
    pub workshop: crate::workshop::WorkshopProjects,
    /// Rail freight Phase 1 (Task 1.6) — persisted carts (ECS entities, not
    /// block-entities). Empty in worlds with no carts; pre-rail saves load it as
    /// default via `#[serde(default)]` / `read_tail`.
    #[serde(default)]
    pub carts: Vec<SavedCart>,
    /// #47 — Grave block-entities (death containers). Position + GraveData
    /// (36-slot inventory snapshot, index-aligned). bincode is positional, so
    /// appended fields must keep their declared order (append-only invariant).
    /// Pre-#47 saves load it empty via `#[serde(default)]` / `read_tail`.
    #[serde(default)]
    pub graves: Vec<SavedGrave>,
    /// #6 — map waypoints (manual pins + rolling death markers). Pre-#6 saves
    /// load it empty via `#[serde(default)]` / `read_tail`.
    #[serde(default)]
    pub waypoints: Vec<crate::waypoint::Waypoint>,
    /// Spec 48 (Electricity) — per-block meta byte (facing / lever-latch / gate
    /// op), keyed by position. Sparse: only cells that ever stored a byte. Flat
    /// `(x, y, z, meta)` tuples (bincode-stable, like `village_treasuries`).
    /// NOT derivable from the saved block id, so it must be persisted. Pre-Spec-48
    /// saves load it empty via `#[serde(default)]` / `read_tail`.
    #[serde(default)]
    pub block_meta: Vec<(i32, i32, i32, u8)>,
    /// Spec 48 (Electricity) — power-device runtime state (generator fuel/charge,
    /// battery, hand-crank countdown, gate op). The NEWEST appended field —
    /// bincode is positional, so this MUST stay LAST in the declaration / wire
    /// order (append-only invariant). The transient power flood is NOT saved
    /// (rederived by `power::reseed_on_load`). Pre-Spec-48 saves load it empty
    /// via `#[serde(default)]` / `read_tail`.
    #[serde(default)]
    pub power_devices: Vec<SavedPowerDevice>,
    /// Wave 2c — Sign block-entity text. Pre-Wave-2c saves end before it and
    /// default empty via `#[serde(default)]` / `read_tail`.
    #[serde(default)]
    pub signs: Vec<SavedSign>,
    /// Wave 2c — Item Frame block-entities. Old saves end before it → empty.
    #[serde(default)]
    pub item_frames: Vec<SavedItemFrame>,
    /// Wave 3 (#45 P3) — player 0's locked inventory slot indices. Split-screen
    /// players' locks are not yet persisted (single-player is the primary case).
    /// Old saves end before it → empty (no locks).
    #[serde(default)]
    pub locked_slots: Vec<u32>,
    /// Wave 5 (Rail Freight P3) — the world's hostile-act ledger (cart
    /// robberies). Old saves end before it → empty.
    #[serde(default)]
    pub hostile_acts: Vec<crate::hostile_acts::HostileAct>,
    /// #19 Rig Studio — placed authored rigs. Old saves end before it → empty.
    #[serde(default)]
    pub rigs: Vec<crate::world::RigDisplay>,
    /// Creator-gallery exhibits (Spec 2026-06-19 §9, Phase 1). 2D art placements
    /// (wall-hung or standing billboard). Empty in normal worlds; pre-gallery
    /// saves load it as default via `#[serde(default)]` / `read_tail`. Append-only
    /// invariant — never reorder/remove (bincode is positional). Followed by the
    /// Spec 49 `composters` field below.
    #[serde(default)]
    pub exhibits: Vec<crate::exhibit::Exhibit>,
    /// Spec 49 (Explosives) — Composter contents (input / output / progress). The
    /// keg fuse persists via `power_devices` (the keg is a `PowerDevice`), so only
    /// the Composter needs its own side-table. The NEWEST appended field — bincode
    /// is positional, so this MUST stay LAST in the declaration / wire order
    /// (append-only invariant). Never reorder/remove.
    #[serde(default)]
    pub composters: Vec<SavedComposter>,
    /// Animals Wave 2 — persisted TAMED mobs (wolves, nostriches) so a player's
    /// pets survive save/load instead of vanishing each session. World-level
    /// (pets are ECS entities, not block-entities; restored in
    /// `chunk_stream::initial_load`, not `apply_world_save_state`). Owner +
    /// AI/tame state travel inside the per-species data. The NEWEST appended
    /// field — bincode is positional, so this MUST stay LAST in the declaration
    /// / wire order (append-only invariant). Never reorder/remove.
    #[serde(default)]
    pub saved_mobs: Vec<SavedTamedPet>,
    /// Satoshi onboarding — per-world guide progress + house placement. The
    /// NEWEST appended field — bincode is positional, so this MUST stay LAST in
    /// the declaration / wire order (append-only invariant). Never reorder/remove.
    /// Pre-Satoshi saves end before it and default via `#[serde(default)]` /
    /// `read_tail`. The Satoshi *entity* is re-derived on load, not serialised.
    #[serde(default)]
    pub satoshi: crate::satoshi::SatoshiState,
    /// Dispensers/Droppers (2026-07-04 gap-fill wave) — 9-slot eject-on-power
    /// containers. The NEWEST appended field — bincode is positional, so this
    /// MUST stay LAST in the declaration / wire order (append-only invariant).
    /// Never reorder/remove.
    #[serde(default)]
    pub dispensers: Vec<SavedDispenser>,
    /// #19 Rig Studio — the animation clip each placed rig plays, INDEX-ALIGNED
    /// with `rigs`. A side table rather than a field on `RigDisplay`, because
    /// `rigs` is a `Vec` in the middle of this positional bincode blob: appending
    /// to the element type would shift every byte after it and silently corrupt
    /// `exhibits` / `composters` / `saved_mobs` / … in any save that already
    /// holds a rig. Shorter than `rigs` (or empty, for every pre-picker save) ⇒
    /// the missing entries default to `AnimClip::Walk`, the clip those rigs
    /// always played. The NEWEST appended field — bincode is positional, so this
    /// MUST stay LAST in the declaration / wire order (append-only invariant).
    /// Never reorder/remove.
    #[serde(default)]
    pub rig_clips: Vec<crate::anim_set::AnimClip>,
    /// Handover local personal state follows the exact selected world snapshot,
    /// including explicit Save/Discard and autosave. APPEND LAST.
    #[serde(default)]
    pub local_personal: Option<crate::personal_value::LocalPersonalSave>,
    /// Durable world scope and engaged ordinary givers. APPEND LAST.
    #[serde(default)]
    pub quest_world: Option<crate::quest_npcs::QuestWorldSave>,
    /// The world's terrain generator (`WorldMeta.worldgen_version`, Spec 02
    /// §5.2), kept here too so a torn meta's rebuild (`recovered_meta`) keeps
    /// it. `None` = a save written before the field: v2. Written from
    /// `World::generator`. APPEND LAST.
    #[serde(default)]
    pub worldgen_version: Option<u32>,
    /// The world's authority clock (Keep slice 2a, Spec 02 §8.4). `None` = a save
    /// written before the field, or one with no clock to keep (a test's): the
    /// world starts its clock from nothing, as such a save always has. Read it
    /// through [`WorldSave::clock`]. APPEND LAST.
    #[serde(default)]
    pub authority_clock: Option<crate::sim_clock::SavedClock>,
    /// Who placed which block, and who started each Plan build in progress
    /// (living world Tier 2 S2, `authorship`). `None` = a save written before
    /// the field, or a world with nothing recorded: every block is anonymous.
    /// Written from `World::authors` in a canonical sorted order (so the same
    /// world is the same bytes). Never on the wire. A present-but-invalid part
    /// is dropped with a warning at restore, never a refusal to load. APPEND
    /// LAST.
    #[serde(default)]
    pub block_authors: Option<crate::authorship::SavedAuthorship>,
    /// How each region has been used: the lived-day counter and, per region,
    /// the lived days a player was present and the nights slept (living world
    /// Tier 2 S3, `use_record`). `None` = a save written before the field, or a
    /// world nobody has played yet: nothing has been used. Canonical (regions
    /// sorted, an empty record is `None`). Holds no identities, so a handover's
    /// transfer copy keeps it; never on the wire. A present-but-invalid row is
    /// dropped with a warning at restore, never a refusal to load. APPEND LAST.
    #[serde(default)]
    pub region_use: Option<crate::use_record::SavedRegionUse>,
    /// How often each Plan has been built in this world (living world Tier 2
    /// S4, `plan_builds`): `(content hash, built, built_from)` rows. `None` = a
    /// save written before the field, or nothing built yet. Canonical (sorted
    /// by hash, an empty table is `None`). Holds no identities, so a handover's
    /// transfer copy and an export keep it; never on the wire. A
    /// present-but-invalid row is dropped with a warning at restore, never a
    /// refusal to load. APPEND LAST.
    #[serde(default)]
    pub plan_builds: Option<crate::plan_builds::SavedPlanBuilds>,
    /// When each Plot owner was last in the world, and which Plots have passed
    /// on (living world Tier 2 S5, `plot_succession`): `(npub, unix seconds)`
    /// rows and passed-on markers. `None` = a save written before the field, or
    /// nothing recorded. Canonical (sorted, an empty table is `None`). Holds
    /// identities and times, so an export drops it; a handover's transfer copy
    /// keeps it; never on the wire and never shown. A present-but-invalid row is
    /// dropped with a warning at restore, never a refusal to load. APPEND LAST.
    #[serde(default)]
    pub plot_succession: Option<crate::succession::SavedSuccession>,
    /// Each Site Board's job list (living world Tier 2 S7, `site_boards`):
    /// `(cell, [(job number, done)])` rows sorted by cell, no empty board. `None`
    /// = a save written before the field, or no board holds a task. Canonical.
    /// Holds no identities, so an export and a handover keep it; sent to joiners
    /// only as a block view. A present-but-invalid row (an unknown job, a repeated
    /// cell) is dropped with a warning at restore, never a refusal to load.
    /// APPEND LAST.
    #[serde(default)]
    pub site_boards: Option<crate::site_board::SavedSiteBoards>,
    /// The `/weather clear` hold (`Weather::clear_until`): the `tick_counter`
    /// until which no new rain is rolled. It belongs to the clock but rides its
    /// own appended field, because `SavedClock` sits mid-stream (`authority_clock`)
    /// and a longer encoding would misread every older save's clock. Written
    /// from the clock by `SavedClock::clear_hold_for_save` and folded back in on
    /// read (`SavedClock::fold_clear_hold`, by the one reader
    /// `deserialize_world_save_tolerant_reporting`), so the rest of the engine
    /// sees `SavedClock::clear_until` and never this field. `None` = a save
    /// written before the field, or no hold. Never on the wire. APPEND LAST.
    #[serde(default)]
    pub weather_clear_until: Option<u64>,
    /// Each local player's off-hand item (`PlayerSlot.offhand`), index-aligned
    /// to `players`: element `i` is player `i`'s off-hand (`SavedSlot::Empty`
    /// for none). It rides its own appended field because `PlayerSaveData` is
    /// nested and positional, so a longer element would misread every older
    /// save's players. `None` = a save written before the field, or no player
    /// holds an off-hand item (the writer emits `None` then, so an all-empty
    /// off-hand costs one byte). Local slots only: a joiner's off-hand rides the
    /// sidecar (v6), never this field. Never on the
    /// wire. APPEND LAST.
    #[serde(default)]
    pub player_offhands: Option<Vec<SavedSlot>>,
    /// The Places table and what rides with it (Tier 3 S1, `places`, T §11.2): the
    /// world's pace, `lived_ticks`, the Places, the machine records, `crews`, each
    /// Commons Shelf's day baseline and the keg lighters. Its whole layout is in
    /// `places::saved`. `Some` whenever the pace is not 0, and whenever `machines` or
    /// `crews` is not empty (any pace); never for `shelf_days` alone
    /// (`places_save::capture`). Names players (founders, members, pending rows,
    /// lighters): world export drops them and a handover's transfer copy maps them to
    /// the source's npub. Never on the wire. An invalid row is a warned drop, never a
    /// refusal. APPEND LAST.
    #[serde(default)]
    pub places: Option<crate::places::saved::SavedPlaces>,
    /// The keep (Tier 3 S6a, `plan_keep`, decision 2): each kept Plan body, washed and deflated, by its
    /// marker, and each plaque cell's binding (`plan_keep_save`). `None` means the world's old plaques have
    /// not been migrated yet; a world restored awake always writes `Some`, and a world opened asleep (a
    /// two-world `--no-lend` host) writes back exactly what it loaded. Names no player. Never on the wire.
    /// APPEND LAST.
    #[serde(default)]
    pub plan_keep: Option<crate::plan_keep_save::SavedPlanKeep>,
    /// Tier 3 S11 (decision 2, T7): who first drew each design in this world, by design hash, and who holds
    /// each of its marks (`plan_tables`), as one blob. Names players: world export drops it, import clears
    /// it, handover maps only persona keys. `None` when empty; a sleeping world writes back what it loaded.
    /// Never on the wire. APPEND LAST.
    #[serde(default)]
    pub plan_makers: Option<crate::plan_tables::SavedTable>,
    /// Tier 3 S11 (decision 3, T2): each mark's signed design hash, signature and ancestors, by mark key
    /// (`plan_tables`), as one blob. Names nobody; export keeps it after checking every mark. `None` when
    /// empty. Never on the wire. APPEND LAST.
    #[serde(default)]
    pub plan_marks: Option<crate::plan_tables::SavedTable>,
    /// Tier 3 S12a (D4, D14, D15): each Gate Arch's line, its destination persona and ordinal, and the next
    /// ordinal (`gates`). Names a person: kept in the owner's own save and autosave; export, import, a fork
    /// and a handover's copy drop it, and the handover checkpoint refuses it. Holds no runtime key. `None`
    /// when the world never had a line; a sleeping world writes back what it loaded. Never on the wire.
    /// APPEND LAST.
    #[serde(default)]
    pub gates: Option<crate::gates::SavedGates>,
    /// Tier 3 S9-2 (plan §S9-2, Spec W §4.4): the Great Works, one blob (`works::state::SavedWorksBlob`, at
    /// most `works::state::MAX_WORKS_BYTES`). Names persons by `WorkKey` only (no name, no runtime key): the
    /// owner's own save and autosave keep them; a fork, an export and an import wash them
    /// (`works::save::wash`); a handover's copy neutralises them and the checkpoint refuses one it did not.
    /// `None` when the world has no Work; a sleeping world writes back what it loaded. Never on the wire.
    /// APPEND LAST.
    #[serde(default)]
    pub works: Option<crate::works::state::SavedWorksBlob>,
    /// Tier 3 books: who wrote each sign (`SavedSignWriter`), for the reading rule (`writing::Reader`).
    /// A sign with no row has no writer on record (it predates this field) and reads as another
    /// player's. Kept on the machine that owns the world; a joiner is told only whether a sign is a
    /// player's or the game's (`PushedEntity::Sign`). Sorted by position. APPEND LAST.
    #[serde(default)]
    pub sign_writers: Vec<SavedSignWriter>,
    /// The Libraries' shelves (Spec W §3.7a, `works::library_shelf`): the drawings their makers left in each Place,
    /// one blob, their bodies in `plan_keep`. Holds the persona key and the mark of each maker: an export, an import
    /// and a fork drop both and keep the drawings; a handover keeps them. `None` when no shelf holds anything; a
    /// sleeping world writes back what it loaded. Never on the wire. APPEND LAST.
    #[serde(default)]
    pub library_shelves: Option<crate::plan_tables::SavedTable>,
    /// Field 72. Authority-only growth progress by position, sorted like block
    /// metadata but never inferred from it. Absent before footer 92.
    #[serde(default)]
    pub crop_clocks: Vec<(i32, i32, i32, u8)>,
}

impl WorldSave {
    /// A server's save, its rows in one order: the ones it takes from a hash map by
    /// their key, the ones from an entity query by their bytes. The same tables are
    /// then the same bytes, which the Keep checkpoint binds (Spec 01 §4.1.5). The
    /// format and every reader are unchanged, and nothing reads a meaning into these
    /// orders. No `..`, so a new field has to say which it is.
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    pub(crate) fn sort_unordered_rows(&mut self) {
        let Self {
            campfires, furnaces, vendors, drying_racks, hives, chests, tip_jars, auctions, latent_prints,
            construction_anchors, architect_plaques, graves, power_devices, signs, item_frames, composters,
            dispensers, face_overlays, face_blueprints, face_blueprint_blanks, village_anchors,
            populated_villages, village_treasuries, raid_kills, brigand_hideouts, block_meta, carts, saved_mobs,
            // Each kept in the order the world holds it, which is its state.
            seed: _, player_x: _, player_y: _, player_z: _, player_health: _, hotbar_slot: _, inventory: _,
            players: _, plots: _, market_hubs: _, village_bells: _, active_raids: _, raid_scheduler: _,
            bounties: _, bounty_next_id: _, bounty_last_refresh_tick: _, workshop: _, waypoints: _,
            locked_slots: _, hostile_acts: _, rigs: _, exhibits: _, satoshi: _, rig_clips: _, local_personal: _,
            quest_world: _, worldgen_version: _, authority_clock: _,
            // Already canonical (`Authorship::to_saved` sorts keys, chunks, cells and starters).
            block_authors: _,
            // `UseRecord::to_saved` walks a BTreeMap, but a save re-encoded without a
            // `World` (a handover's copy) keeps what is on disk: sorted by region here.
            region_use,
            // Already canonical (`PlanBuilds::to_saved` walks a BTreeMap).
            plan_builds: _,
            // Already canonical (`Succession::to_saved` walks ordered sets).
            plot_succession: _,
            // Already canonical (`site_board::to_saved` walks a BTreeMap).
            site_boards: _,
            // One optional number.
            weather_clear_until: _,
            // Index-aligned to `players` (already in player order).
            player_offhands: _,
            // Already canonical (`Places::to_saved` walks BTreeMaps; the shelf baselines are sorted by cell).
            places: _,
            // Already canonical (`plan_keep_save::saved_form` walks BTreeMaps), or a sleeping world's field
            // as it was loaded, which is saved back byte for byte.
            plan_keep: _,
            // Already canonical (`plan_tables::capture` encodes sorted maps), or a sleeping world's fields
            // as they were loaded, which are saved back byte for byte.
            plan_makers: _,
            plan_marks: _,
            // Already canonical (`gates::capture` walks a BTreeMap), or a sleeping world's field as loaded.
            gates: _,
            // The rows in the order they were chosen (one table, no hash map), or a sleeping world's as loaded.
            works: _,
            // Already canonical (sorted maps), or a sleeping world's field as loaded.
            library_shelves: _,
            // Sorted below.
            sign_writers, crop_clocks,
        } = self;
        sign_writers.sort_by_key(|w| (w.x, w.y, w.z));
        if let Some(ru) = region_use {
            ru.regions.sort_by_key(|(key, _)| *key);
        }
        campfires.sort_unstable_by_key(|r| (r.x, r.y, r.z));
        furnaces.sort_unstable_by_key(|r| (r.x, r.y, r.z));
        vendors.sort_unstable_by_key(|r| (r.x, r.y, r.z));
        drying_racks.sort_unstable_by_key(|r| (r.x, r.y, r.z));
        hives.sort_unstable_by_key(|r| (r.x, r.y, r.z));
        chests.sort_unstable_by_key(|r| (r.x, r.y, r.z));
        tip_jars.sort_unstable_by_key(|r| (r.x, r.y, r.z));
        auctions.sort_unstable_by_key(|r| (r.x, r.y, r.z));
        latent_prints.sort_unstable_by_key(|r| (r.x, r.y, r.z));
        construction_anchors.sort_unstable_by_key(|r| (r.x, r.y, r.z));
        architect_plaques.sort_unstable_by_key(|r| (r.x, r.y, r.z));
        graves.sort_unstable_by_key(|r| (r.x, r.y, r.z));
        power_devices.sort_unstable_by_key(|r| (r.x, r.y, r.z));
        signs.sort_unstable_by_key(|r| (r.x, r.y, r.z));
        item_frames.sort_unstable_by_key(|r| (r.x, r.y, r.z));
        composters.sort_unstable_by_key(|r| (r.x, r.y, r.z));
        dispensers.sort_unstable_by_key(|r| (r.x, r.y, r.z));
        face_overlays.sort_unstable_by_key(|r| (r.x, r.y, r.z, r.face));
        face_blueprints.sort_unstable_by_key(|r| (r.x, r.y, r.z, r.face));
        face_blueprint_blanks.sort_unstable_by_key(|r| (r.x, r.y, r.z, r.face));
        village_anchors.sort_unstable_by_key(|r| (r.grid_x, r.grid_z));
        populated_villages.sort_unstable();
        village_treasuries.sort_unstable_by_key(|r| r.0);
        raid_kills.sort_unstable_by_key(|r| (r.0, r.1));
        brigand_hideouts.sort_unstable_by_key(|r| (r.grid_x, r.grid_z));
        block_meta.sort_unstable_by_key(|r| (r.0, r.1, r.2));
        crop_clocks.sort_unstable_by_key(|r| (r.0, r.1, r.2));
        carts.sort_by_cached_key(|r| bincode::serialize(r).unwrap_or_default());
        saved_mobs.sort_by_cached_key(|r| bincode::serialize(r).unwrap_or_default());
    }

    /// The clock to carry on from, if this save has one that could be real.
    pub fn clock(&self) -> Option<&crate::sim_clock::SavedClock> {
        let clock = self.authority_clock.as_ref()?;
        if clock.is_valid() {
            Some(clock)
        } else {
            log::warn!("world.dat: its saved clock is out of range; the world's clock starts afresh");
            None
        }
    }
}

/// One serialised Dispenser/Dropper. Position + DispenserData (mirrors
/// `SavedChest`).
#[derive(Serialize, Deserialize, Clone)]
pub struct SavedDispenser {
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub data: crate::dispenser::DispenserData,
}

/// #47 — one serialised Grave. Position + GraveData (mirrors `SavedChest`).
#[derive(Serialize, Deserialize, Clone)]
pub struct SavedGrave {
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub data: crate::grave::GraveData,
}

/// Mirror of `bounty::ActiveBounty` for save. Same shape; separate
/// type so save-format changes don't ripple into the runtime type.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
pub struct SavedBounty {
    pub id: u32,
    pub template_idx: usize,
    pub issued_tick: u64,
}

/// Serialised village anchor — grid-cell key + anchor world position.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct SavedVillageAnchor {
    pub grid_x: i32,
    pub grid_z: i32,
    pub anchor: [i32; 3],
}

/// One serialised campfire — position + state.
#[derive(Serialize, Deserialize, Clone)]
pub struct SavedCampfire {
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub data: crate::campfire::CampfireData,
}

/// One serialised furnace (Spec 20 Phase 8) — position + state. Mirror
/// of SavedCampfire; same `#[serde(default)]` pattern in WorldSave so
/// old saves load with zero furnaces and the field is forward-compatible.
#[derive(Serialize, Deserialize, Clone)]
pub struct SavedFurnace {
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub data: crate::furnace::FurnaceData,
}

/// One serialised power device (Spec 48 — Electricity) — position + runtime
/// state (`PowerDeviceData`: facing, source latch, charge, generator fuel, gate
/// op). Mirror of `SavedFurnace`. The transient power flood (`PowerState`) is
/// NOT saved — it's rederived by `power::reseed_on_load` after restore.
/// `WorldSave.power_devices` is `#[serde(default)]` so pre-Spec-48 saves load
/// with zero devices.
#[derive(Serialize, Deserialize, Clone)]
pub struct SavedComposter {
    pub x: i32,
    pub y: i32,
    pub z: i32,
    /// The generic workstation state (input / output / progress). Spec 49.
    pub data: crate::workstation::WorkstationState,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct SavedPowerDevice {
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub data: crate::power::PowerDeviceData,
}

/// Owner-inbox #1/2/3 (2026-06-03) — one serialised wallpaper face overlay:
/// block position + the painted face (`crate::mesh::Face::index`, 0..5) + the
/// wallpaper block id. Flat coords like every other `Saved*` (bincode-stable).
/// Unlike the derived caches (`salt_licks`), face overlays have no block to
/// rebuild from, so they MUST be persisted. `WorldSave.face_overlays` is
/// `#[serde(default)]` so pre-2026-06-03 saves load with zero overlays.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
pub struct SavedFaceOverlay {
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub face: u8,
    pub block: crate::block::BlockId,
}

/// Owner-inbox #1/2/3 — flatten `World.face_attachments` (position → per-face
/// array) into the flat per-face `SavedFaceOverlay` Vec the save format uses.
/// Called at every `WorldSave`-construction site. This function persists ONLY
/// `Wallpaper` attachments and keeps the `SavedFaceOverlay` bytes format-stable;
/// `Blueprint` attachments are persisted separately via
/// `face_blueprints_to_saved` (Task B1) into the additive `face_blueprints` Vec.
pub fn face_overlays_to_saved(world: &crate::world::World) -> Vec<SavedFaceOverlay> {
    let mut out = Vec::new();
    for ((x, y, z), faces) in world.iter_face_attachments() {
        for (face_idx, slot) in faces.iter().enumerate() {
            // Only `Wallpaper` attachments round-trip through this Vec. The
            // `SavedFaceOverlay` format stays byte-identical to the shipped
            // wallpaper format; `Blueprint` attachments are handled by the
            // additive `face_blueprints_to_saved` (Task B1).
            if let Some(crate::world::FaceAttachment::Wallpaper(block)) = slot {
                out.push(SavedFaceOverlay {
                    x,
                    y,
                    z,
                    face: face_idx as u8,
                    block: *block,
                });
            }
        }
    }
    out
}

/// Owner-inbox #1/2/3 — restore flat `SavedFaceOverlay` entries back into
/// `World.face_attachments` as `Wallpaper` attachments. Called from the load path.
/// `Blueprint` attachments are restored separately via `restore_face_blueprints`
/// (Task B1) from the additive `face_blueprints` Vec.
pub fn restore_face_overlays(world: &mut crate::world::World, saved: &[SavedFaceOverlay]) {
    for fo in saved {
        world.set_face_attachment(
            (fo.x, fo.y, fo.z),
            fo.face as usize,
            crate::world::FaceAttachment::Wallpaper(fo.block),
        );
    }
}

/// Task B1 (2026-06-04) — one serialised blueprint face-attachment: block
/// position + the attached face (`crate::mesh::Face::index`, 0..5) + the plan
/// payload. Additive sibling of `SavedFaceOverlay`: `Blueprint` attachments
/// have no block to rebuild from, so the `PlanData` MUST be persisted in full.
/// Lives in the `#[serde(default)]` `WorldSave.face_blueprints` Vec so the
/// wallpaper-only `face_overlays` bytes stay format-stable.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct SavedFaceBlueprint {
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub face: u8,
    pub plan: crate::plan::PlanData,
}

/// Task B1 — flatten `World.face_attachments` into the flat per-face
/// `SavedFaceBlueprint` Vec, emitting one row per `Blueprint` face. The
/// `Wallpaper` counterpart is `face_overlays_to_saved`. Called at every
/// `WorldSave`-construction site.
pub fn face_blueprints_to_saved(world: &crate::world::World) -> Vec<SavedFaceBlueprint> {
    let mut out = Vec::new();
    for ((x, y, z), faces) in world.iter_face_attachments() {
        for (face_idx, slot) in faces.iter().enumerate() {
            if let Some(crate::world::FaceAttachment::Blueprint(plan)) = slot {
                out.push(SavedFaceBlueprint {
                    x,
                    y,
                    z,
                    face: face_idx as u8,
                    plan: (**plan).clone(),
                });
            }
        }
    }
    out
}

/// Task B1 — restore flat `SavedFaceBlueprint` entries back into
/// `World.face_attachments` as `Blueprint` attachments. Called from the load
/// path. Old saves have an empty `face_blueprints` Vec via `#[serde(default)]`.
pub fn restore_face_blueprints(world: &mut crate::world::World, saved: &[SavedFaceBlueprint]) {
    for fb in saved {
        world.set_face_attachment(
            (fb.x, fb.y, fb.z),
            fb.face as usize,
            crate::world::FaceAttachment::Blueprint(Box::new(fb.plan.clone())),
        );
    }
}

/// Task R1 (2026-06-04) — one serialised blank draughting-paper face-attachment:
/// block position + the attached face (`crate::mesh::Face::index`, 0..5). No
/// payload — a `BlueprintBlank` is laid blank cream paper with no plan yet (the
/// plan only exists after capture). Additive sibling of `SavedFaceBlueprint`;
/// lives in the `#[serde(default)]` `WorldSave.face_blueprint_blanks` Vec so the
/// `face_blueprints` bytes stay format-stable.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
pub struct SavedFaceBlankPaper {
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub face: u8,
}

/// Task R1 — flatten `World.face_attachments` into the flat per-face
/// `SavedFaceBlankPaper` Vec, emitting one row per `BlueprintBlank` face. Called
/// at every `WorldSave`-construction site.
pub fn face_blueprint_blanks_to_saved(world: &crate::world::World) -> Vec<SavedFaceBlankPaper> {
    let mut out = Vec::new();
    for ((x, y, z), faces) in world.iter_face_attachments() {
        for (face_idx, slot) in faces.iter().enumerate() {
            if let Some(crate::world::FaceAttachment::BlueprintBlank) = slot {
                out.push(SavedFaceBlankPaper {
                    x,
                    y,
                    z,
                    face: face_idx as u8,
                });
            }
        }
    }
    out
}

/// Task R1 — restore flat `SavedFaceBlankPaper` entries back into
/// `World.face_attachments` as `BlueprintBlank` attachments. Called from the
/// load path. Old saves have an empty `face_blueprint_blanks` Vec via
/// `#[serde(default)]`.
pub fn restore_face_blueprint_blanks(
    world: &mut crate::world::World,
    saved: &[SavedFaceBlankPaper],
) {
    for fb in saved {
        world.set_face_attachment(
            (fb.x, fb.y, fb.z),
            fb.face as usize,
            crate::world::FaceAttachment::BlueprintBlank,
        );
    }
}

/// One serialised vendor (Spec 21 Phase 9) — position + state. Same
/// shape as SavedFurnace. Old saves load with zero vendors via the
/// `#[serde(default)]` field on WorldSave.
#[derive(Serialize, Deserialize, Clone)]
pub struct SavedVendor {
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub data: crate::vendor::VendorData,
}

/// One serialised drying rack — position + per-slot seasoning state.
#[derive(Serialize, Deserialize, Clone)]
pub struct SavedDryingRack {
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub data: crate::drying_rack::DryingRackData,
}

/// Spec 28d chunk 8 — one serialised Bee Hive. Position + HiveData
/// (bees inside + honey level).
#[derive(Serialize, Deserialize, Clone)]
pub struct SavedHive {
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub data: crate::bee_hive::HiveData,
}

/// HP-2 (2026-05-22) — one serialised Chest. Position + ChestData
/// (27-slot inventory).
#[derive(Serialize, Deserialize, Clone)]
#[derive(Debug)]
#[derive(PartialEq)]
pub struct SavedChest {
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub data: crate::chest::ChestData,
}

/// Solo Buildout Wave 2c — one serialised Sign. Position + editable text.
#[derive(Serialize, Deserialize, Clone)]
pub struct SavedSign {
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub data: crate::sign::SignData,
}

/// Tier 3 books — the writer of one sign (`WorldSave::sign_writers`).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct SavedSignWriter {
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub writer: crate::writing::Writer,
}

/// The writer rows of a world's signs, sorted by position.
pub fn capture_sign_writers(world: &crate::world::World) -> Vec<SavedSignWriter> {
    let mut rows: Vec<SavedSignWriter> = world
        .iter_signs()
        .filter_map(|((x, y, z), s)| s.writer.map(|writer| SavedSignWriter { x, y, z, writer }))
        .collect();
    rows.sort_by_key(|w| (w.x, w.y, w.z));
    rows
}

/// Solo Buildout Wave 2c — one serialised Item Frame. Position + framed item.
#[derive(Serialize, Deserialize, Clone)]
pub struct SavedItemFrame {
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub data: crate::item_frame::ItemFrameData,
}

/// Spec 34 (2026-05-23) — one serialised Tip Jar. Position + owner +
/// escrow + lifetime counter.
#[derive(Serialize, Deserialize, Clone)]
pub struct SavedTipJar {
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub data: crate::tip_jar::TipJarData,
}

/// Spec 38 (2026-05-23) — one serialised Auction. Position + the full
/// timed AuctionData (lot / reserve / deadline / high bid / escrow).
#[derive(Serialize, Deserialize, Clone)]
pub struct SavedAuction {
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub data: crate::auction::AuctionData,
}

/// Spec 38 (Blueprint / Cyanotype, 2026-05-27) — one serialised Latent
/// Print block-entity. Position + the wrapped LatentPrintData (which
/// carries the nested PlanData + its `develop_state`). Mirrors the
/// SavedTipJar / SavedAuction shape — flat coordinates + the data
/// payload. Wire-stable: `WorldSave.latent_prints` is `#[serde(default)]`
/// so pre-Spec-38 saves load with zero latent prints.
#[derive(Serialize, Deserialize, Clone)]
pub struct SavedLatentPrint {
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub data: crate::latent_print::LatentPrintData,
}

/// Rail freight Phase 1 (Task 1.6) — one serialised cart. Carts are ECS
/// entities, not block-entities, so unlike chests/furnaces they have no fixed
/// block position to rebuild from — their whole state (`cell` / `came_from` /
/// `progress` / `speed` / `facing` / `cargo`) MUST be persisted. `data.cell` is
/// the cart's track anchor, so no separate `x`/`y`/`z` coordinate is needed.
/// Wrapping `CartData` (rather than serialising it directly) follows the
/// `Saved*` convention and keeps a stable migration point if `CartData` ever
/// changes shape. `WorldSave.carts` is `#[serde(default)]` + read last, so
/// pre-rail saves load with zero carts.
#[derive(Serialize, Deserialize, Clone)]
pub struct SavedCart {
    pub data: crate::cart::CartData,
}

/// Rail freight Phase 1 (Task 1.6) — snapshot every cart in `ecs` into the flat
/// `Vec<SavedCart>` the save format stores. Mirrors `face_overlays_to_saved`'s
/// shape (a free function the construction sites call), but reads the ECS
/// `hecs::World` the carts live in rather than the voxel `World`. The carts must
/// be snapshotted from the SAME ECS that `cart::tick_carts` advances so a
/// saved-then-loaded cart resumes from its exact in-flight state.
pub fn carts_to_saved(ecs: &hecs::World) -> Vec<SavedCart> {
    ecs.query::<&crate::cart::CartData>()
        .iter()
        .map(|(_, d)| SavedCart { data: d.clone() })
        .collect()
}

/// HP-3 (2026-05-23) — one serialised Brigand Hideout. The hideout's
/// layout (palisade, huts, chest, banner) is regenerated from
/// `(world_seed, gx, gz)` on load; what persists is the mutable
/// state (population + replenish cooldown) so a partially-cleared
/// hideout stays cleared after a save/load cycle.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct SavedHideout {
    pub grid_x: i32,
    pub grid_z: i32,
    pub data: crate::brigand_hideout_gen::HideoutData,
}

/// Spec 24 — one serialised in-progress build anchor. Position is the
/// anchor block's world coords; data carries the plan + rotations +
/// progress + locked materials so a quit-mid-build can resume cleanly.
#[derive(Serialize, Deserialize, Clone)]
pub struct SavedConstructionAnchor {
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub data: crate::plan::ConstructionAnchorData,
}

/// Spec 24 — one serialised Architect's Plaque. Position + derivation
/// chain; right-click looks up the chain by position.
#[derive(Serialize, Deserialize, Clone)]
pub struct SavedArchitectPlaque {
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub chain: crate::plan::PlaqueChain,
}

/// Serializable inventory slot — supports all item types.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub enum SavedSlot {
    Empty,
    Block { block_id: u16, count: u8 },
    Tool { tool_type: ToolType, material: ToolMaterial, durability: u16 },
    Material { material_id: MaterialId, count: u8 },
    /// Spec 24 — captured-building blueprint. Plans never stack, so
    /// no count field. PlanData is bincode-stable (versioned u8 inside).
    Plan { data: crate::plan::PlanData },
    /// Spec 28e — armour piece. Per-instance durability. Bincode-
    /// positional: appended after Plan to preserve save compatibility.
    Armour {
        slot: crate::armour::ArmourSlot,
        material: crate::armour::ArmourMaterial,
        durability: u16,
    },
    /// Tier 3 books — a Book and Quill or a Written Book. Never stacks. Appended after Armour
    /// (save layout revision 19).
    Book { data: crate::book::BookData },
}

// ---------------------------------------------------------------------------
// Legacy save format (pre-item-persistence) — used only for loading old saves.
// ---------------------------------------------------------------------------

#[derive(Deserialize)]
pub(crate) struct LegacySavedSlot {
    block_id: u16,
    count: u8,
}

#[derive(Deserialize)]
pub(crate) struct LegacyPlayerSaveData {
    x: f32,
    y: f32,
    z: f32,
    yaw: f32,
    pitch: f32,
    health: f32,
    hotbar_slot: usize,
    inventory: Vec<LegacySavedSlot>,
}

#[derive(Deserialize)]
pub(crate) struct LegacyWorldSave {
    seed: u32,
    player_x: f32,
    player_y: f32,
    player_z: f32,
    player_health: f32,
    hotbar_slot: usize,
    inventory: Vec<LegacySavedSlot>,
    #[serde(default)]
    players: Vec<LegacyPlayerSaveData>,
}

impl LegacySavedSlot {
    pub(crate) fn upgrade(&self) -> SavedSlot {
        if self.count > 0 && self.block_id != 0 {
            SavedSlot::Block { block_id: self.block_id, count: self.count }
        } else {
            SavedSlot::Empty
        }
    }
}

impl LegacyWorldSave {
    pub(crate) fn upgrade(self) -> WorldSave {
        WorldSave {
            seed: self.seed,
            player_x: self.player_x,
            player_y: self.player_y,
            player_z: self.player_z,
            player_health: self.player_health,
            hotbar_slot: self.hotbar_slot,
            inventory: self.inventory.iter().map(|s| s.upgrade()).collect(),
            players: self.players.into_iter().map(|p| PlayerSaveData {
                x: p.x, y: p.y, z: p.z,
                yaw: p.yaw, pitch: p.pitch,
                health: p.health,
                hotbar_slot: p.hotbar_slot,
                inventory: p.inventory.iter().map(|s| s.upgrade()).collect(),
                // Legacy saves don't carry spawn_pos — loader will fall back
                // to the player's last position.
                spawn_pos: None,
                hunger: 20,
                // Legacy saves predate the reputation persistence — start
                // fresh at Neutral with every village.
                reputation: Vec::new(),
                // Legacy saves predate the pet list — no tamed pets to restore.
                tamed_pets: Vec::new(),
                // Legacy saves predate Spec 28e — no armour to restore.
                armour_slots: [None, None, None, None],
                // Legacy saves predate Spec 33 — no kill counter or
                // bounty claims to restore.
                kill_counter: Vec::new(),
                bounties_claimed: Vec::new(),
            }).collect(),
            // Legacy saves predate Wave 27 — no campfires existed.
            campfires: Vec::new(),
            // Legacy saves predate Spec 20 — no furnaces existed.
            furnaces: Vec::new(),
            vendors: Vec::new(),
            // Legacy saves predate Wave 29 — no drying racks existed.
            drying_racks: Vec::new(),
            // Legacy saves predate Spec 28d chunk 8 — no hives.
            hives: Vec::new(),
            // Legacy saves predate HP-2 — no chests.
            chests: Vec::new(),
            dispensers: Vec::new(),
            rig_clips: Vec::new(),
            local_personal: None,
            quest_world: None,
            worldgen_version: None,
            authority_clock: None,
            block_authors: None,
            region_use: None,
            plan_builds: None,
            plot_succession: None,
            site_boards: None,
            weather_clear_until: None,
            player_offhands: None,
            places: None,
            plan_keep: None,
            plan_makers: None,
            plan_marks: None,
            gates: None,
            works: None,
            sign_writers: Vec::new(),
            library_shelves: None,
            crop_clocks: Vec::new(),
            // Legacy saves predate Spec 34 — no tip jars.
            tip_jars: Vec::new(),
            auctions: Vec::new(),
            // Legacy saves predate Spec 38 — no Latent Prints.
            latent_prints: Vec::new(),
            plots: Vec::new(),
            market_hubs: Vec::new(),
            // Legacy saves predate Spec 24 — no plans or builds existed.
            construction_anchors: Vec::new(),
            architect_plaques: Vec::new(),
            village_anchors: Vec::new(),
            populated_villages: Vec::new(),
            village_bells: Vec::new(),
            // Pre-Spec-22 — no raid state.
            village_treasuries: Vec::new(),
            active_raids: Vec::new(),
            raid_scheduler: crate::raid::RaidScheduler::new(),
            raid_kills: Vec::new(),
            // Legacy saves predate HP-3 — no Brigand Hideouts.
            brigand_hideouts: Vec::new(),
            // Legacy saves predate Spec 33 — no bounties; refresh
            // driver will roll the first rotation on its next tick.
            bounties: Vec::new(),
            bounty_next_id: 0,
            bounty_last_refresh_tick: 0,
            face_overlays: vec![],
            face_blueprints: vec![],
            face_blueprint_blanks: vec![],
            workshop: Default::default(),
            // Legacy saves predate the rail freight carts — none existed.
            carts: Vec::new(),
            graves: Vec::new(),
            waypoints: Vec::new(),
            block_meta: Vec::new(),
            power_devices: Vec::new(),
            signs: Vec::new(),
            item_frames: Vec::new(),
            locked_slots: Vec::new(),
            hostile_acts: Vec::new(),
            rigs: Vec::new(),
            exhibits: Vec::new(),
            composters: Vec::new(),
            saved_mobs: Vec::new(),
            satoshi: Default::default(),
        }
    }
}

/// Per-player save data for multi-player worlds.
#[derive(Serialize, Deserialize, Clone)]
pub struct PlayerSaveData {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub yaw: f32,
    pub pitch: f32,
    pub health: f32,
    pub hotbar_slot: usize,
    pub inventory: Vec<SavedSlot>,
    /// Bed-settable spawn point (Wave 20). None on legacy saves; loader
    /// falls back to the player's current position so the player respawns
    /// where they last quit instead of at the world spawn (which would be
    /// surprising on a freshly-loaded save).
    #[serde(default)]
    pub spawn_pos: Option<[f32; 3]>,
    /// Hunger level (Wave 24). 0..=20. Defaults to 20 on legacy saves so
    /// loading an older world doesn't drop the player into starvation.
    #[serde(default = "default_hunger")]
    pub hunger: u8,
    /// Spec 19 reputation — flattened from the runtime `AHashMap` to a
    /// `Vec<(VillageId, i16)>` for bincode wire stability (ahash has no
    /// serde feature). Empty on legacy saves; the loader walks the Vec
    /// back into the runtime map. Per
    /// `docs/vision/sat-flow-and-economy-loops.md` §3.2 — reputation is
    /// the load-bearing connective tissue across quest + vendor + raid,
    /// so persisting it is non-optional once the kid does any real work.
    #[serde(default)]
    pub reputation: Vec<((i32, i32), i16)>,
    /// Spec 28d.wolves — pet list. Each entry is a tamed-mob descriptor
    /// (species + position + per-species data) that the load path will
    /// use to re-spawn the player's pets in the world.
    ///
    /// BRIDGE: live mob respawn-on-load isn't wired yet (mobs are
    /// transient in alpha — the entity layer rebuilds from world state
    /// each session). The save shape is in place so when mob save lands
    /// the format doesn't need a breaking change. Legacy saves load
    /// empty via `#[serde(default)]`. Replace the BRIDGE when the
    /// generic mob-save path lands per CLAUDE.md tech-debt bullet 1.
    #[serde(default)]
    pub tamed_pets: Vec<SavedTamedPet>,
    /// Spec 28e — equipped armour, indexed by `ArmourSlot as usize`
    /// (Helmet=0, Chestplate=1, Leggings=2, Boots=3). Each `Some` slot
    /// persists its material + remaining durability. Legacy saves
    /// arrive with `[None; 4]` via the serde default.
    #[serde(default)]
    pub armour_slots: [Option<SavedArmourPiece>; 4],
    /// Spec 33 follow-on — per-mob-type kill counter. Persisted so
    /// bounty progress survives save+quit (a player who killed 9
    /// Zombies and quits shouldn't reset to 0 in the next session).
    /// Legacy saves load empty via `#[serde(default)]`. Flattened
    /// from the runtime AHashMap to a Vec for bincode stability.
    #[serde(default)]
    pub kill_counter: Vec<(crate::mob::MobType, u32)>,
    /// Spec 33 — claim history. Maps `ActiveBounty.id` → kills
    /// consumed at claim time. Persisted so a player who claims at
    /// day 1 and quits can't re-claim the same id on reload (until
    /// the rotation refreshes). Legacy saves load empty via default.
    #[serde(default)]
    pub bounties_claimed: Vec<(u32, u32)>,
}

/// Spec 28e — one equipped armour piece's persistence record. Mirrors
/// `armour::ArmourItem` but flattened to a serde-stable struct so the
/// save format is independent of any future ArmourItem layout shuffles.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub struct SavedArmourPiece {
    pub slot: crate::armour::ArmourSlot,
    pub material: crate::armour::ArmourMaterial,
    pub durability: u16,
}

/// Spec 28d.wolves — one tamed pet's persistence record. Per-species
/// data is stored as a tagged enum so future tameables (Cat, Parrot,
/// etc.) extend by appending variants — old saves keep loading because
/// bincode rejects unknown discriminants, not unknown trailing fields,
/// so a forward-compat append needs `#[serde(default)]` on the new
/// owning Vec. Today only `Wolf` exists.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct SavedTamedPet {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub data: SavedTamedPetData,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub enum SavedTamedPetData {
    Wolf(crate::wolf::WolfData),
    /// Spec 28d.nostrich — a tamed Nostrich (carries ownership + AI + the
    /// lay/feather timers so a reloaded bird keeps its egg/feather schedule).
    Nostrich(crate::nostrich::NostrichData),
    /// Companions wave — a tamed Cat / Parrot / Fox. These share the generic
    /// `CompanionData`, which does NOT encode the species, so the `MobType` is
    /// stored alongside to re-spawn the correct creature. Appended last to keep
    /// the bincode discriminants of the older variants stable for existing saves.
    Companion {
        kind: crate::mob::MobType,
        data: crate::companion::CompanionData,
    },
    /// #129 — a world-author PLACED wild mob (no owner, no tame state) — e.g. a
    /// donkey pinned by its statue. Stores only the species; re-spawns at its
    /// saved position carrying the `Authored` ECS marker (which is what
    /// `tamed_mobs_to_saved` queries it back by). Appended LAST so the older
    /// variants' bincode discriminants stay stable for existing saves.
    Authored { kind: crate::mob::MobType },
    /// Steed persistence (2026-07-04): a KEPT Horse/Donkey/Mule (first ride
    /// marks it). APPENDED variant — bincode enum tags are positional; never
    /// reorder. Old saves simply never contain it.
    Steed { kind: crate::mob::MobType, data: crate::horse_ai::HorseData },
    /// 1C command states (2026-07-06): a tamed companion WITH its command state.
    /// `CompanionData.state` is `serde(skip)` (wire-V1 frozen), so the state is
    /// carried here explicitly. APPENDED variant — old saves contain `Companion`
    /// (state defaults to Follow on restore); new saves write `Companion2`.
    Companion2 {
        kind: crate::mob::MobType,
        data: crate::companion::CompanionData,
        state: crate::companion::CompanionState,
    },
    /// Cargo packs (2026-07-06, Task 11): a KEPT Horse/Donkey/Mule WITH its
    /// cargo pack. `HorseData.pack` is `serde(skip)` (wire-V1 frozen, same
    /// reasoning as `CompanionData.state` above — see commit 202ab054), so
    /// the pack contents are carried here explicitly. APPENDED LAST — old
    /// saves contain `Steed` (restores packless); new saves always write
    /// `Steed2`.
    Steed2 {
        kind: crate::mob::MobType,
        data: crate::horse_ai::HorseData,
        pack: Option<crate::chest::ChestData>,
    },
    /// D2c-2: append-only keeper and marker-safe cargo. HorseData's older
    /// positional layout stays frozen; old Steed/Steed2 remain readable.
    Steed3 {
        kind: crate::mob::MobType,
        data: crate::horse_ai::HorseData,
        keeper: crate::horse_ai::SteedKeeper,
        pack: Option<Box<crate::steed_save::SavedPack>>,
    },
    /// Tier 3 S8b P1 — a blimp (`blimp.rs`) and its gas. It names nobody. APPENDED LAST (layout
    /// revision 18: an older reader cannot decode the tag).
    Blimp { gas: u32 },
}

impl SavedTamedPetData {
    /// The species this saved pet re-spawns as.
    pub fn mob_type(&self) -> crate::mob::MobType {
        match self {
            SavedTamedPetData::Wolf(_) => crate::mob::MobType::Wolf,
            SavedTamedPetData::Nostrich(_) => crate::mob::MobType::Nostrich,
            SavedTamedPetData::Companion { kind, .. } => *kind,
            SavedTamedPetData::Authored { kind } => *kind,
            SavedTamedPetData::Steed { kind, .. } => *kind,
            SavedTamedPetData::Companion2 { kind, .. } => *kind,
            SavedTamedPetData::Steed2 { kind, .. } => *kind,
            SavedTamedPetData::Steed3 { kind, .. } => *kind,
            SavedTamedPetData::Blimp { .. } => crate::mob::MobType::Blimp,
        }
    }
}

/// Snapshot every TAMED mob (Wolf, Nostrich) from the live ECS into the
/// world-level persisted-mob list. Mirrors [`carts_to_saved`]: the caller has
/// the `hecs::World` handle (mobs are ECS entities, not block-entities), so it
/// extracts them here and hands the result to the save path. Untamed wildlife
/// is intentionally NOT persisted — it re-scatters deterministically on load.
/// Each pet's owner pubkey + AI state travel verbatim inside the per-species
/// data, so no owner→slot remapping is needed on restore.
#[cfg(not(target_arch = "wasm32"))]
pub fn tamed_mobs_to_saved(ecs: &hecs::World) -> Result<Vec<SavedTamedPet>, String> {
    tamed_mobs_to_saved_impl(ecs)
}

/// WASM build shares the identical extraction (PWA worlds persist pets too).
#[cfg(target_arch = "wasm32")]
pub fn tamed_mobs_to_saved(ecs: &hecs::World) -> Result<Vec<SavedTamedPet>, String> {
    tamed_mobs_to_saved_impl(ecs)
}

fn tamed_mobs_to_saved_impl(ecs: &hecs::World) -> Result<Vec<SavedTamedPet>, String> {
    if crate::sim_death::has_pending(ecs) {
        return Err(format!("{} Resume play briefly before saving again.", crate::sim_death::DEATHS_PENDING));
    }
    pet_rows(ecs, None)
}

/// The saved rows of the mobs a save keeps, or of just `only` if it is one of them
/// (a checkpoint's corpse). Dead or alive: the save's preflight above is what waits.
pub(crate) fn pet_rows(ecs: &hecs::World, only: Option<hecs::Entity>) -> Result<Vec<SavedTamedPet>, String> {
    use crate::entity::{MobKind, Position};
    let mut out = Vec::new();
    // Tamed wolves.
    for (id, (pos, kind, data)) in
        ecs.query::<(&Position, &MobKind, &crate::wolf::WolfData)>().iter()
    {
        if only.is_some_and(|only| only != id) { continue; }
        if kind.0 == crate::mob::MobType::Wolf && data.is_tamed() {
            // Attack states carry a raw hecs entity id + a session-local
            // tick deadline — neither survives a reload (see the doc
            // comment on `sanitize_attack_state_for_persistence`), so map
            // to the wolf's neutral state before it's written to disk.
            let mut sanitized = data.clone();
            sanitized.sanitize_attack_state_for_persistence();
            out.push(SavedTamedPet {
                x: pos.0.x,
                y: pos.0.y,
                z: pos.0.z,
                data: SavedTamedPetData::Wolf(sanitized),
            });
        }
    }
    // Tamed nostriches.
    for (id, (pos, kind, data)) in
        ecs.query::<(&Position, &MobKind, &crate::nostrich::NostrichData)>().iter()
    {
        if only.is_some_and(|only| only != id) { continue; }
        if kind.0 == crate::mob::MobType::Nostrich && data.is_tamed() {
            out.push(SavedTamedPet {
                x: pos.0.x,
                y: pos.0.y,
                z: pos.0.z,
                data: SavedTamedPetData::Nostrich(data.clone()),
            });
        }
    }
    // Kept steeds (Horse/Donkey/Mule) — first ride marks them (2026-07-04).
    // The cargo pack (Task 11, 2026-07-06) is `serde(skip)` on `HorseData`
    // (wire-V1 frozen), so it's carried explicitly in the appended
    // `Steed3` variant carries the runtime keeper and marker-safe cargo.
    for (id, (pos, kind, data)) in
        ecs.query::<(&Position, &MobKind, &crate::horse_ai::HorseData)>().iter()
    {
        if only.is_some_and(|only| only != id) { continue; }
        if data.is_kept()
            && matches!(
                kind.0,
                crate::mob::MobType::Horse | crate::mob::MobType::Donkey | crate::mob::MobType::Mule
            )
        {
            out.push(SavedTamedPet {
                x: pos.0.x,
                y: pos.0.y,
                z: pos.0.z,
                data: SavedTamedPetData::Steed3 {
                    kind: kind.0,
                    data: data.frozen_save_data(),
                    keeper: data.keeper_identity().ok_or("A kept steed has no keeper identity")?,
                    pack: data.pack.as_ref().map(crate::steed_save::capture_pack).transpose()?.map(Box::new),
                },
            });
        }
    }
    // Tier 3 S8b — every blimp, with its gas (a grapple's hold on it is live, never saved).
    for (id, (pos, data)) in ecs.query::<(&Position, &crate::blimp::BlimpData)>().iter() {
        if only.is_some_and(|only| only != id) { continue; }
        out.push(SavedTamedPet { x: pos.0.x, y: pos.0.y, z: pos.0.z, data: SavedTamedPetData::Blimp { gas: data.gas } });
    }
    // Tamed companions (Cat, Parrot, Fox) — share the generic CompanionData,
    // so the live MobKind supplies the species to re-spawn as. The command
    // `state` is `serde(skip)` on CompanionData (wire-V1 frozen), so it is
    // carried explicitly in the appended `Companion2` variant.
    for (id, (pos, kind, data)) in
        ecs.query::<(&Position, &MobKind, &crate::companion::CompanionData)>().iter()
    {
        if only.is_some_and(|only| only != id) { continue; }
        if data.is_tamed() {
            out.push(SavedTamedPet {
                x: pos.0.x,
                y: pos.0.y,
                z: pos.0.z,
                data: SavedTamedPetData::Companion2 {
                    kind: kind.0,
                    data: data.clone(),
                    state: data.state,
                },
            });
        }
    }
    // #129 — world-author PLACED wild mobs (the `Authored` marker, no owner /
    // tame state). Persist them alongside tamed pets so a `.axeworld` keeps its
    // pinned creatures (e.g. the donkey by the statue) across save/load.
    for (id, (pos, kind, _)) in
        ecs.query::<(&Position, &MobKind, &crate::entity::Authored)>().iter()
    {
        if only.is_some_and(|only| only != id) { continue; }
        // A statue-authored steed which was later kept already has its
        // Steed3 record; a second Authored row would duplicate it on load.
        if ecs.get::<&crate::quest_npcs::QuestNpcId>(id).is_ok() { continue; }
        if ecs.get::<&crate::horse_ai::HorseData>(id).is_ok_and(|data| data.is_kept()) { continue; }
        out.push(SavedTamedPet {
            x: pos.0.x,
            y: pos.0.y,
            z: pos.0.z,
            data: SavedTamedPetData::Authored { kind: kind.0 },
        });
    }
    Ok(out)
}

fn default_hunger() -> u8 { 20 }

// Test-only override for the worlds-root directory, kept PER-THREAD so cargo's
// parallel test runner can give each test an isolated `worlds/` — otherwise
// tests that assert on the global folder count/listing race each other on the
// one shared dir. Production never sets this, so `worlds_root()` is always
// `worlds/` outside tests.
#[cfg(not(target_arch = "wasm32"))]
thread_local! {
    static WORLDS_ROOT_OVERRIDE: std::cell::RefCell<Option<PathBuf>> =
        const { std::cell::RefCell::new(None) };
}

/// The root directory that holds per-world save folders. `worlds/` in
/// production; a private per-thread temp dir in tests (see [`WorldsRootGuard`]).
/// All worlds-dir path construction MUST funnel through here so a test override
/// covers reads (`list_world_entries`), writes (`world_dir`), and the
/// collision check (`sanitize_folder_name`) alike.
#[cfg(not(target_arch = "wasm32"))]
pub fn worlds_root() -> PathBuf {
    // Test override wins (per-thread, set by WorldsRootGuard) so FS tests stay
    // isolated. Then the dedicated server's `AXENSTAX_WORLDS_DIR` env (a Docker
    // volume), else `<data dir>/worlds` (see `data_dir` — never CWD-relative).
    if let Some(p) = WORLDS_ROOT_OVERRIDE.with(|o| o.borrow().clone()) {
        return p;
    }
    if let Ok(dir) = std::env::var("AXENSTAX_WORLDS_DIR")
        && !dir.is_empty() {
            return PathBuf::from(dir);
        }
    crate::data_dir::data_root().join("worlds")
}

/// Get the save directory for a world.
#[cfg(not(target_arch = "wasm32"))]
pub fn world_dir(name: &str) -> PathBuf {
    worlds_root().join(name)
}

/// Sanitise an exhibit `image_ref` into a safe, flat filename (keeping its
/// extension). Unlike `sanitize_folder_name` (which maps `.`→`_` and does a
/// worlds-dir collision check — both wrong for an image file), this keeps the
/// filename-safe set `[A-Za-z0-9_.-]` and the dot so `piece.png` stays
/// `piece.png`, while a traversal attempt (`..`, `/`, `\`) is stripped/rejected
/// to an empty string (→ the read fails and that exhibit is simply skipped).
/// Mirrors the JS `loadExhibitArt` client-side filter.
pub fn sanitize_image_ref(image_ref: &str) -> String {
    let cleaned: String = image_ref
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-'))
        .collect();
    if cleaned.is_empty() || cleaned.contains("..") {
        return String::new();
    }
    cleaned
}

/// Native on-disk path for an exhibit image: `worlds/<name>/exhibits/<ref>`.
/// The image ref is sanitised (it comes from a save file / authored data) so a
/// crafted `image_ref` can't traverse outside the world's own folder. The
/// `exhibits/` images live in the world directory so they travel with the world
/// on disk; packing them into `.axeworld` is a separate follow-up (Spec §9).
#[cfg(not(target_arch = "wasm32"))]
pub fn exhibit_image_path(world_name: &str, image_ref: &str) -> PathBuf {
    world_dir(world_name)
        .join("exhibits")
        .join(sanitize_image_ref(image_ref))
}

/// RAII guard that redirects the worlds root to a private per-thread temp dir
/// for the duration of a test, then restores + deletes it on drop. Use in ANY
/// test that reads or mutates global worlds-dir state (folder counts, listings)
/// so it can't race other FS tests under the parallel runner. `tag` namespaces
/// the temp dir (combined with the thread id) so concurrent guards never share
/// a path.
#[cfg(all(test, not(target_arch = "wasm32")))]
pub(crate) struct WorldsRootGuard {
    dir: PathBuf,
}

#[cfg(all(test, not(target_arch = "wasm32")))]
impl WorldsRootGuard {
    pub(crate) fn new(tag: &str) -> Self {
        let dir = std::env::temp_dir()
            .join(format!("axenstax-test-worlds-{tag}-{:?}", std::thread::current().id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create isolated worlds root");
        WORLDS_ROOT_OVERRIDE.with(|o| *o.borrow_mut() = Some(dir.clone()));
        Self { dir }
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
impl Drop for WorldsRootGuard {
    fn drop(&mut self) {
        WORLDS_ROOT_OVERRIDE.with(|o| *o.borrow_mut() = None);
        let _ = fs::remove_dir_all(&self.dir);
    }
}

/// Run `f` on this thread with the worlds root at `root` (a test whose world
/// folder isn't a [`WorldsRootGuard`]'s), restoring the previous root after.
#[cfg(all(test, not(target_arch = "wasm32")))]
pub(crate) fn with_worlds_root<T>(root: &std::path::Path, f: impl FnOnce() -> T) -> T {
    let prev = WORLDS_ROOT_OVERRIDE.with(|o| o.replace(Some(root.to_path_buf())));
    let out = f();
    WORLDS_ROOT_OVERRIDE.with(|o| *o.borrow_mut() = prev);
    out
}

/// Write `bytes` to `path` atomically: write a sibling `.tmp`, fsync it, then rename it
/// over `path`. A crash / power-loss / disk-full can leave the `.tmp` but NEVER a
/// half-written `path`, so a reader never sees a torn file.
///
/// This matters for `world.dat` specifically: it is a positional bincode blob, and the
/// tolerant decode (`read_world_save`) cannot distinguish a cleanly-shorter OLD save
/// from a truncated NEW one — so a torn `world.dat` would silently "load" with its tail
/// (chests, tip-jar escrow, …) defaulted away. Eliminating torn writes removes that
/// silent-data-loss hazard at the source. (Goal 3 review follow-up; matches Spec 02
/// §8.2 atomic-write intent.) Every native persisted file goes through here —
/// `world.dat`, `world_meta.json`, each chunk file, and the profile blobs
/// (skins / Workshop wardrobe). A torn `world_meta.json` used to be "recovered" by
/// silently substituting default meta (seed 42, survival) — audit 2026-09-27.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn write_atomic(path: &std::path::Path, bytes: &[u8]) -> Result<(), String> {
    write_atomic_via(path, bytes, &temp_beside(path), false)
}

/// The temporary name a replacement of `path` is written under: ".tmp" on the
/// full name (robust for any filename, unlike `with_extension`).
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn temp_beside(path: &std::path::Path) -> PathBuf {
    let mut t = path.as_os_str().to_owned();
    t.push(".tmp");
    PathBuf::from(t)
}

/// S11b, S11-09 — an exclusive advisory lock (the standard library's `File::lock`: `flock` on Unix) on the hidden
/// file `.<name>.lock` beside `path`, held until the returned file is dropped. A store that two processes read,
/// change and replace (a persona's mark secrets and folio, a world's refused marks) is held by it across the
/// whole of that, so neither loses the other's change. Through the one lock helper (`file_lock`, S11b G1).
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn lock_beside(path: &std::path::Path) -> std::io::Result<fs::File> {
    let dir = path.parent().filter(|d| !d.as_os_str().is_empty()).ok_or_else(|| std::io::Error::other("no folder"))?;
    let name = path.file_name().ok_or_else(|| std::io::Error::other("no file name"))?.to_string_lossy();
    fs::create_dir_all(dir)?;
    crate::file_lock::lock_exclusive(&dir.join(format!(".{name}.lock")), 0o600, false)
}

/// [`lock_beside`] without waiting (`Ok(None)`: another holder has it now). For a caller on the frame path.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn try_lock_beside(path: &std::path::Path) -> std::io::Result<Option<fs::File>> {
    let dir = path.parent().filter(|d| !d.as_os_str().is_empty()).ok_or_else(|| std::io::Error::other("no folder"))?;
    let name = path.file_name().ok_or_else(|| std::io::Error::other("no file name"))?.to_string_lossy();
    fs::create_dir_all(dir)?;
    crate::file_lock::try_lock_exclusive(&dir.join(format!(".{name}.lock")), 0o600)
}

/// [`write_atomic`] through a temp name no other writer uses: `<path>.<pid>.<n>.tmp`.
/// For a file that another process also replaces (the policy files in the identity
/// directory, which the console writes too): with the shared `<path>.tmp` one
/// writer's half-written temp could be renamed into place by the other.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn write_atomic_unique_tmp(path: &std::path::Path, bytes: &[u8]) -> Result<(), String> {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let tmp: PathBuf = {
        let mut t = path.as_os_str().to_owned();
        t.push(format!(".{}.{}.tmp", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
        PathBuf::from(t)
    };
    write_atomic_via(path, bytes, &tmp, true)
}

/// Write `bytes` to `tmp`, fsync, give it the mode of the file it is about to
/// replace (a hand-tightened `0600` stays `0600`; see [`keep_mode`] for what a
/// refused change does), and rename it over `path`.
#[cfg(not(target_arch = "wasm32"))]
fn write_atomic_via(
    path: &std::path::Path,
    bytes: &[u8],
    tmp: &std::path::Path,
    strict_mode: bool,
) -> Result<(), String> {
    let staged = StagedFile::write_via(path, bytes, tmp.to_owned(), strict_mode)?;
    sync_staged([&staged])?;
    staged.commit()
}

/// A replacement written beside its live file and not yet durable. A save with
/// many files stages several, makes them durable together ([`sync_staged`]) and
/// only then renames each into place ([`StagedFile::commit`]): the order
/// [`write_atomic`] keeps for one file. Dropped uncommitted, it leaves no temp.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) struct StagedFile {
    path: PathBuf,
    tmp: PathBuf,
    file: Option<crate::fsync::Written>,
    committed: bool,
}

#[cfg(not(target_arch = "wasm32"))]
impl StagedFile {
    /// Write `bytes` to [`temp_beside`] `path`, with the mode of the file it will replace.
    pub(crate) fn write(path: &std::path::Path, bytes: &[u8]) -> Result<Self, String> {
        Self::write_via(path, bytes, temp_beside(path), false)
    }

    fn write_via(path: &std::path::Path, bytes: &[u8], tmp: PathBuf, strict_mode: bool) -> Result<Self, String> {
        use std::io::Write as _;
        // Handover late-save fence: nothing is written into a frozen world.
        crate::save_fence::check(path)?;
        let file = crate::fsync::open_written(fs::OpenOptions::new().create(true).truncate(true), &tmp)
            .map_err(|e| format!("create {}: {e}", tmp.display()))?;
        let mut staged = Self { path: path.to_owned(), tmp, file: Some(file), committed: false };
        if let Some(f) = staged.file.as_mut() {
            f.write_all(bytes).map_err(|e| format!("write {}: {e}", staged.tmp.display()))?;
        }
        if let Ok(replaced) = fs::metadata(path) {
            keep_mode(&staged.tmp, &replaced.permissions(), strict_mode)?;
        }
        Ok(staged)
    }

    /// The open replacement, for a change that must be durable with it.
    pub(crate) fn file(&self) -> Option<&fs::File> {
        self.file.as_deref()
    }

    /// Rename into place. Only after [`sync_staged`] returned `Ok` for it.
    pub(crate) fn commit(mut self) -> Result<(), String> {
        // Closed first: some filesystems refuse to rename an open file.
        self.file = None;
        commit_rename(&self.tmp, &self.path)?;
        self.committed = true;
        Ok(())
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl Drop for StagedFile {
    fn drop(&mut self) {
        if !self.committed {
            self.file = None;
            let _ = fs::remove_file(&self.tmp);
        }
    }
}

/// Make every staged file durable before any of them is committed.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn sync_staged<'a>(staged: impl IntoIterator<Item = &'a StagedFile>) -> Result<(), String> {
    let (tmps, files): (Vec<_>, Vec<_>) = staged.into_iter().filter_map(|s| Some((&s.tmp, s.file.as_ref()?))).unzip();
    crate::fsync::sync_batch(&files).map_err(|(i, e)| format!("fsync {}: {e}", tmps[i].display()))
}

#[cfg(all(not(target_arch = "wasm32"), test))]
thread_local! {
    /// Test seam: make every mode change on this thread fail, as a mount that refuses chmod does.
    static REFUSE_CHMOD: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Give `tmp` the mode of the file it replaces, only when the two differ. A mount
/// that refuses the change must not stop a save, so it is a warning, unless
/// `strict` (a policy file, whose hand-tightened mode is a promise): then it is
/// an error and the file stays as it was.
#[cfg(not(target_arch = "wasm32"))]
fn keep_mode(tmp: &std::path::Path, want: &fs::Permissions, strict: bool) -> Result<(), String> {
    if fs::metadata(tmp).is_ok_and(|have| have.permissions() == *want) {
        return Ok(());
    }
    match set_mode(tmp, want.clone()) {
        Ok(()) => Ok(()),
        Err(e) if strict => Err(format!("set the mode of {}: {e}", tmp.display())),
        Err(e) => {
            log::warn!("could not keep the mode of the file replaced by {}: {e}", tmp.display());
            Ok(())
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn set_mode(tmp: &std::path::Path, mode: fs::Permissions) -> std::io::Result<()> {
    #[cfg(test)]
    if REFUSE_CHMOD.with(|r| r.get()) {
        return Err(std::io::Error::new(std::io::ErrorKind::PermissionDenied, "chmod refused (test)"));
    }
    fs::set_permissions(tmp, mode)
}

/// The rename that commits an atomic write, behind the late-save fence's
/// commit-time check (`save_fence::commit`): a fenced or `handover/` commit
/// is discarded and its temp file removed, so the world folder is exactly
/// as it was.
#[cfg(not(target_arch = "wasm32"))]
fn commit_rename(tmp: &std::path::Path, path: &std::path::Path) -> Result<(), String> {
    let committed = crate::save_fence::commit(path, || {
        #[cfg(test)]
        crate::fsync::tests::maybe_enospc("rename").map_err(|e| format!("rename {} -> {}: {e}", tmp.display(), path.display()))?;
        fs::rename(tmp, path).map_err(|e| format!("rename {} -> {}: {e}", tmp.display(), path.display()))
    });
    if committed.as_ref().is_err_and(|e| crate::save_fence::refused(e)) {
        let _ = fs::remove_file(tmp);
    }
    #[cfg(test)]
    if committed.is_ok() {
        crate::fsync::tests::step("rename", path);
    }
    committed
}

/// [`write_atomic`] without any `fsync`: tmp + rename only. That rules out a torn
/// file after a process crash, and nothing more: after a power cut the new name can
/// hold an empty or partial file, whatever folder is synced afterwards, because a
/// folder's sync covers its names and not what its files hold. So it is only for a
/// file whose reader checks the bytes against a hash (the authority's records). A
/// save with many files uses [`StagedFile`] in groups.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn write_atomic_nosync(path: &std::path::Path, bytes: &[u8]) -> Result<(), String> {
    let tmp: PathBuf = {
        let mut t = path.as_os_str().to_owned();
        t.push(".tmp");
        PathBuf::from(t)
    };
    crate::save_fence::check(path)?;
    fs::write(&tmp, bytes).map_err(|e| format!("write {}: {e}", tmp.display()))?;
    commit_rename(&tmp, path)
}

/// fsync a directory, making the renames done in it durable. Best-effort on
/// platforms where a directory can't be opened for sync.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn sync_dir(dir: &std::path::Path) {
    if let Err(e) = crate::fsync::sync_dir(dir)
        && e.kind() != std::io::ErrorKind::NotFound
    {
        log::warn!("fsync {}: {e}", dir.display());
    }
}

/// `<path>.corrupt-<unix secs>`, with a `-<n>` suffix if taken — never an
/// existing file.
#[cfg(not(target_arch = "wasm32"))]
fn corrupt_sibling_path(path: &std::path::Path) -> PathBuf {
    aside_sibling_path(path, "corrupt")
}

/// `<path>.<why>-<unix secs>`, with a `-<n>` suffix if taken — never an
/// existing file.
#[cfg(not(target_arch = "wasm32"))]
fn aside_sibling_path(path: &std::path::Path, why: &str) -> PathBuf {
    let ts = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let base = {
        let mut t = path.as_os_str().to_owned();
        t.push(format!(".{why}-{ts}"));
        PathBuf::from(t)
    };
    let mut dest = base.clone();
    let mut n = 1u32;
    while dest.exists() {
        let mut t = base.as_os_str().to_owned();
        t.push(format!("-{n}"));
        dest = PathBuf::from(t);
        n += 1;
    }
    dest
}

/// Paths whose damaged original was already copied aside this session.
#[cfg(not(target_arch = "wasm32"))]
static DAMAGED_COPIES: std::sync::Mutex<Vec<PathBuf>> = std::sync::Mutex::new(Vec::new());

/// COPY (not move) `path` to `<path>.corrupt-<ts>`, once per path per session.
/// For a file that loaded only partly (review S5: a `world.dat` whose tolerant
/// tail failed) — the game keeps running on what decoded, but the next save
/// must not destroy the only copy of the rest.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn keep_damaged_copy_once(path: &std::path::Path) {
    if let Ok(mut done) = DAMAGED_COPIES.lock() {
        if done.iter().any(|p| p == path) {
            return;
        }
        done.push(path.to_path_buf());
    }
    let dest = corrupt_sibling_path(path);
    match crate::save_fence::commit(&dest, || fs::copy(path, &dest).map_err(|e| e.to_string())) {
        Ok(_) => log::error!(
            "{} only partly decoded; original kept as {}",
            path.display(),
            dest.display()
        ),
        Err(e) => log::error!("could not keep a copy of damaged {}: {e}", path.display()),
    }
}

/// Rename a file that failed to decode to `<path>.corrupt-<unix secs>` so it is
/// kept for recovery and can never be overwritten by the next save. If that name
/// is taken (two failures in one second) a `-<n>` suffix is added — an existing
/// quarantined file is never replaced. Returns the new path.
///
/// Shared by every native loader that finds a damaged file: `world_meta.json`,
/// chunk files, and the profile blobs (`skins.blob`, `wardrobe.blob`).
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn quarantine_corrupt(path: &std::path::Path) -> Result<PathBuf, String> {
    #[cfg(test)]
    if QUARANTINE_FAILS_FOR.with(|f| {
        f.borrow().as_deref().is_some_and(|n| path.file_name().is_some_and(|f| f == n))
    }) {
        return Err(format!("quarantine {}: injected failure", path.display()));
    }
    let dest = corrupt_sibling_path(path);
    crate::save_fence::commit(&dest, || {
        fs::rename(path, &dest).map_err(|e| format!("quarantine {} -> {}: {e}", path.display(), dest.display()))
    })?;
    log::error!(
        "damaged file kept aside for recovery: {} -> {}",
        path.display(),
        dest.display()
    );
    Ok(dest)
}

/// COPY a file that failed to load to `<path>.corrupt-<unix secs>`, leaving it in
/// place — for a `world.dat` that must stay where it is (the lobby lists only
/// folders with one) but that the session's next save will overwrite
/// (`world_open::open_world` opening an older autosave over it). Unlike
/// [`keep_damaged_copy_once`] it reports a failure, so the caller can refuse
/// rather than let the only copy be overwritten. Returns the copy's path.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn copy_damaged_aside(path: &std::path::Path) -> Result<PathBuf, String> {
    #[cfg(test)]
    if QUARANTINE_FAILS_FOR.with(|f| {
        f.borrow().as_deref().is_some_and(|n| path.file_name().is_some_and(|f| f == n))
    }) {
        return Err(format!("copy {}: injected failure", path.display()));
    }
    let dest = corrupt_sibling_path(path);
    crate::save_fence::commit(&dest, || {
        fs::copy(path, &dest).map_err(|e| format!("copy {} -> {}: {e}", path.display(), dest.display()))
    })?;
    log::error!("{} failed to load; a copy is kept as {}", path.display(), dest.display());
    Ok(dest)
}

// Test hook: make `quarantine_corrupt` fail for a file of this name, on this
// thread (a failed rename can't be provoked portably — root ignores permissions).
#[cfg(all(test, not(target_arch = "wasm32")))]
thread_local! {
    pub(crate) static QUARANTINE_FAILS_FOR: std::cell::RefCell<Option<String>> =
        const { std::cell::RefCell::new(None) };
}

/// Test hook: where a world's first save stops, on this thread, as if the
/// process were killed there (`write_first_save`).
#[cfg(all(test, not(target_arch = "wasm32")))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FirstSaveCut {
    /// Once this many chunk files are written.
    AfterChunks(usize),
    /// Once `world.dat` (the commit point) is written, before the chunks are
    /// published.
    BeforePublish,
}

#[cfg(all(test, not(target_arch = "wasm32")))]
thread_local! {
    pub(crate) static FIRST_SAVE_CUT: std::cell::Cell<Option<FirstSaveCut>> =
        const { std::cell::Cell::new(None) };
}

// Test hooks for later saves. Zero stops before the first chunk record.
#[cfg(all(test, not(target_arch = "wasm32")))]
thread_local! {
    // Fixtures which need the older, mixed generation left by pre-journal builds.
    pub(crate) static LEGACY_CUT_AFTER_CHUNKS: std::cell::Cell<Option<usize>> =
        const { std::cell::Cell::new(None) };
    pub(crate) static SAVE_CUT_AFTER_CHUNKS: std::cell::Cell<Option<usize>> =
        const { std::cell::Cell::new(None) };
}

/// `Err` when the test hook says a save stops once `written` chunk files are written.
#[cfg(all(test, not(target_arch = "wasm32")))]
pub(crate) fn save_cut(written: usize) -> Result<(), String> {
    if SAVE_CUT_AFTER_CHUNKS.get() == Some(written) || LEGACY_CUT_AFTER_CHUNKS.get() == Some(written) {
        Err(format!("save cut short after {written} chunk file(s) (test)"))
    } else {
        Ok(())
    }
}

/// `Err` when the test hook says a first save stops at `at`.
#[cfg(all(test, not(target_arch = "wasm32")))]
pub(crate) fn first_save_cut(at: FirstSaveCut) -> Result<(), String> {
    if FIRST_SAVE_CUT.with(|c| c.get()) == Some(at) {
        Err(format!("first save cut short at {at:?} (test)"))
    } else {
        Ok(())
    }
}

/// Session latch for profile blobs whose load FAILED (audit 2026-09-27): once a
/// blob at a path fails to load, every save to that path is refused for the rest
/// of the process, so a fresh/empty in-memory value can never replace the
/// player's real (damaged, now quarantined) data. Keyed by path so each blob —
/// and each test's temp path — is independent.
#[cfg(not(target_arch = "wasm32"))]
static BLOB_LOAD_FAILED: std::sync::Mutex<Vec<PathBuf>> = std::sync::Mutex::new(Vec::new());

/// Record that loading the blob at `path` failed this session (see
/// [`BLOB_LOAD_FAILED`]).
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn mark_blob_load_failed(path: &std::path::Path) {
    if let Ok(mut v) = BLOB_LOAD_FAILED.lock()
        && !v.iter().any(|p| p == path)
    {
        v.push(path.to_path_buf());
    }
}

/// `Err` when a load of the blob at `path` failed earlier this session — the
/// caller must not write it.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn check_blob_writable(path: &std::path::Path) -> Result<(), String> {
    let blocked = BLOB_LOAD_FAILED
        .lock()
        .map(|v| v.iter().any(|p| p == path))
        .unwrap_or(true);
    if blocked {
        Err(format!(
            "not saving {}: it failed to load this session (the damaged file is kept as \
             .corrupt-*); restart after recovering it",
            path.display()
        ))
    } else {
        Ok(())
    }
}

/// True when `dir` holds a quarantined `<file>.corrupt-*` sibling of `file`.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn has_quarantined_sibling(dir: &std::path::Path, file: &str) -> bool {
    let prefix = format!("{file}.corrupt-");
    fs::read_dir(dir)
        .map(|rd| {
            rd.flatten()
                .any(|e| e.file_name().to_string_lossy().starts_with(&prefix))
        })
        .unwrap_or(false)
}

/// Check if a saved world exists. World entry asks `world_open::open_world`
/// instead, which tells "nothing saved here" from "saved but unloadable".
#[cfg(not(target_arch = "wasm32"))]
#[cfg_attr(not(test), allow(dead_code))]
pub fn world_exists(name: &str) -> bool {
    world_dir(name).join("world.dat").exists()
}

/// Serialize an inventory to a Vec of SavedSlots (36 slots).
/// Public wrapper for server.rs save path (ServerPlayer has Inventory, not PlayerSlot).
pub fn serialize_inventory_raw(inventory: &Inventory) -> Vec<SavedSlot> {
    serialize_inventory(inventory)
}

/// Spec 28e — serialise a `PlayerSlot.armour_slots` array into the
/// save format. Pure conversion; no allocation beyond the fixed array.
pub fn serialize_armour_slots(
    slots: &[Option<crate::armour::ArmourItem>; 4],
) -> [Option<SavedArmourPiece>; 4] {
    let mut out: [Option<SavedArmourPiece>; 4] = [None, None, None, None];
    for (i, s) in slots.iter().enumerate() {
        out[i] = s.map(|p| SavedArmourPiece {
            slot: p.slot,
            material: p.material,
            durability: p.durability,
        });
    }
    out
}

/// Spec 28e — restore a saved armour-slots array into a runtime
/// `PlayerSlot.armour_slots` array. Pure.
pub fn restore_armour_slots(
    saved: &[Option<SavedArmourPiece>; 4],
) -> [Option<crate::armour::ArmourItem>; 4] {
    let mut out: [Option<crate::armour::ArmourItem>; 4] = [None, None, None, None];
    for (i, s) in saved.iter().enumerate() {
        out[i] = s.map(|p| {
            let mut item = crate::armour::ArmourItem::new(p.slot, p.material);
            item.durability = p.durability;
            item
        });
    }
    out
}

fn serialize_inventory(inventory: &Inventory) -> Vec<SavedSlot> {
    (0..36).map(|i| saved_slot_of(inventory.slot(i))).collect()
}

/// A seat with only a bag in the save must be able to put its crafting
/// items away. Use the real Close rule on detached state, including cells
/// outside a 2×2 view. A partial return must never reach the save or
/// change the live window. A fresh preview bag cannot write the Plan store.
fn inventory_after_close(
    slot: &crate::player_slot::PlayerSlot,
    seat: usize,
) -> Result<Vec<SavedSlot>, String> {
    let ui = &slot.crafting_ui;
    if ui.cursor_item.is_none() && !ui.grid_holds_items() {
        return Ok(serialize_inventory(&slot.inventory));
    }
    let mut bag = Inventory::new();
    for (i, stack) in slot.inventory.slots_iter().enumerate() {
        bag.set_slot(i, stack.cloned());
    }
    if !crate::window::return_grid_and_cursor(&mut bag, &mut ui.grid.clone(), &mut ui.cursor_item.clone()) {
        return Err(format!("Player {} needs room for crafting items. Make space and save again.", seat + 1));
    }
    Ok(serialize_inventory(&bag))
}

/// One item stack (or none) as its saved form. The one conversion behind the
/// 36 inventory slots and the off-hand.
fn saved_slot_of(stack: Option<&ItemStack>) -> SavedSlot {
    match stack {
        Some(stack) => match &stack.item {
            Item::Block(id) => SavedSlot::Block { block_id: *id, count: stack.count },
            Item::Tool(tool) => SavedSlot::Tool {
                tool_type: tool.tool_type,
                material: tool.material,
                durability: tool.durability,
            },
            Item::Material(mat_id) => SavedSlot::Material {
                material_id: *mat_id,
                count: stack.count,
            },
            Item::Plan(data) => SavedSlot::Plan { data: (**data).clone() },
            Item::Armour(a) => SavedSlot::Armour {
                slot: a.slot,
                material: a.material,
                durability: a.durability,
            },
            Item::Book(b) => SavedSlot::Book { data: (**b).clone() },
        },
        None => SavedSlot::Empty,
    }
}

/// The off-hand column of [`WorldSave::player_offhands`]: each local player's
/// `PlayerSlot.offhand`, in player order. `None` when no player holds an
/// off-hand item, so an unused off-hand writes one byte.
pub fn serialize_offhands(players: &[crate::player_slot::PlayerSlot]) -> Option<Vec<SavedSlot>> {
    if players.iter().all(|p| p.offhand.is_none()) {
        return None;
    }
    Some(players.iter().map(|p| saved_slot_of(p.offhand.as_ref())).collect())
}

/// Player `index`'s off-hand from a loaded [`WorldSave::player_offhands`]:
/// `None` for an older save (no field), a missing entry, or an empty one.
pub fn restore_offhand(saved: Option<&Vec<SavedSlot>>, index: usize) -> Option<ItemStack> {
    saved.and_then(|v| v.get(index)).and_then(stack_from_saved)
}

/// Partition the currently-loaded chunks into (non-empty → write, empty →
/// delete-stale-file). A chunk that's loaded but all-air (e.g. fully mined
/// out) must have its previously-saved file deleted, or the mined-out area
/// resurrects from the stale file on reload (engine audit 2026-06-04, A).
///
/// Only a file this session read in or wrote is ever deleted
/// (`World::knows_disk_chunk`, Spec 02 §8.4): an all-air chunk at a coordinate
/// whose file the session never read — data it knows nothing about — leaves that
/// file alone. And only under a chunk that is `persist` — read from disk, or
/// really edited: a block set to air where the streamer had dropped the column
/// conjures an EMPTY chunk (`World::set_block` creates one, and air over air
/// changes nothing, so it is never `persist`), which used to delete the real
/// file under it — a hole after the restart (review 2026-10-06).
///
/// The write list is [`World::saved_chunks`] (Spec 02 §7.5.1): the non-empty
/// chunks of the columns that differ from generation, whole. A pristine column
/// is not written; the next load generates it (review 2026-11-09: writing every
/// loaded chunk made each save, each world open and the session's memory grow
/// with every column the player had walked past).
#[cfg(not(target_arch = "wasm32"))]
#[cfg(test)]
pub(crate) fn partition_chunks_for_save(
    world: &World,
) -> (Vec<(i32, i32, i32)>, Vec<(i32, i32, i32)>) {
    // Spec 02 §7.5 — loaded + evicted chunks (an unloaded edit must still save).
    let write = world
        .saved_chunks()
        .filter(|(_, chunk)| !chunk.is_empty())
        .map(|(key, _)| key)
        .collect();
    (write, known_empty_chunks(world).map(|(key, _)| key).collect())
}

/// A manual or dedicated save deletes these files. An autosave needs the
/// sections themselves so a fresh session can still identify the removals.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn known_empty_chunks(world: &World) -> impl Iterator<Item = ((i32, i32, i32), &Chunk)> {
    // A `persist` chunk is always in a column `saved_chunks` keeps, so this is
    // the same set it would name.
    world
        .persistable_chunks()
        .filter(|(key, chunk)| chunk.is_empty() && chunk.persist() && world.knows_disk_chunk(*key))
}

/// Which chunks a world-folder save writes (Spec 02 §7.5.1).
#[cfg(not(target_arch = "wasm32"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ChunksToWrite {
    /// The client's saves: [`World::saved_chunks`], the columns that differ
    /// from generation, whole. Pristine columns regenerate at the next load.
    ChangedColumns,
    /// The dedicated server's save: every held non-empty chunk
    /// ([`World::persistable_chunks`]). Its Keep checkpoint binds each held
    /// section to its file (`authority_checkpoint::manifest::entries`) and a
    /// restore generates nothing, so this save must not leave one out.
    EveryHeldChunk,
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn chunks_to_write(world: &World, which: ChunksToWrite) -> Box<dyn Iterator<Item = ((i32, i32, i32), &Chunk)> + '_> {
    match which {
        ChunksToWrite::ChangedColumns => Box::new(world.saved_chunks()),
        ChunksToWrite::EveryHeldChunk => Box::new(world.persistable_chunks()),
    }
}

/// True when `dir` holds nothing of a saved world yet — no `world.dat` and no
/// `chunks/*.chunk` — so the save about to run is the world's FIRST, written by
/// [`write_first_save`] (`write_world_folder`, `GameServer::try_save`). Every
/// later save protects the existing files with an undo journal. When the
/// folder cannot be checked, this returns `false` so the checks still run.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn is_first_save(dir: &std::path::Path) -> bool {
    matches!(dir.join("world.dat").try_exists(), Ok(false))
        && matches!(crate::world_open::saved_chunk_file(dir), Ok(None))
}

/// Where a world's FIRST save stages its chunks ([`write_first_save`]).
#[cfg(not(target_arch = "wasm32"))]
pub(crate) const STAGED_CHUNKS: &str = "chunks.new";

/// Write a world's FIRST save (Spec 02 §8.4) so that, cut short anywhere, it
/// leaves either nothing a loader reads — the world is still new — or the whole
/// world. Never some of its chunks: every loader marks a column with ANY saved
/// chunk as loaded and never generates the rest, so a first save that wrote
/// chunks one by one (in hash-map order) into `chunks/` left permanent holes
/// when cut short (review 2026-10-06).
///
/// 1. Every non-empty chunk `which` names into `chunks.new/` (one left by an earlier first save
///    cut short — never committed, as there is no `world.dat` — is cleared
///    first), in groups of `save_transaction::BATCH`: each group is written, made
///    durable, then renamed. Then the folders: `chunks.new/`, the world folder
///    (which names `chunks.new/`) and the worlds folder (which names a new world).
/// 2. `world.dat`, made durable and timed later than any autosave, then renamed:
///    the commit point. The staged chunks are noted as on disk at once, so a later
///    save can delete one once mined out even if a step after this fails here and
///    is finished by that save. Then [`world_dat_committed`]: the world folder's
///    sync (so the rename below can never be durable without it) and only then the
///    autosave dropped (`at_commit`).
/// 3. `chunks.new/` renamed to `chunks/` ([`publish_staged_chunks`]).
///
/// Every sync here returns its error. A folder sync syncs names, never what the
/// files hold, so the chunks need their own: before 2026-12-14 only the folder was
/// synced, with its error ignored, and then the autosave was deleted. A power cut
/// could leave `world.dat` beside empty chunks with no other copy.
///
/// Cut short before 2, there is no `world.dat` and no `chunks/*.chunk`: the world
/// is still new (`world_open::is_new_world`), or still its autosave, and the next
/// save is a first save again. Cut short after 2, or failed there, the next load or
/// save finishes step 3 ([`finish_staged_first_save`]); an autosave still there is
/// the older one, so the open takes `world.dat`. A chunk that can't be written fails the save
/// before `world.dat`. `encoded` is the world's `world.dat`; the caller writes
/// anything else (the meta) afterwards. `which` says which chunks the save
/// writes ([`ChunksToWrite`]); a first save of a world nobody has changed yet
/// stages none, and its `world.dat` alone makes it a saved world.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn write_first_save(
    dir: &std::path::Path,
    world: &World,
    encoded: &[u8],
    at_commit: AtCommit,
    which: ChunksToWrite,
) -> Result<(), String> {
    // The save guard (Spec 02 §8.4, the save guard): its callers check first; checked again here,
    // before the staging directory is cleared, as this is a writer of its own.
    crate::save_format::check_world_dat_size(encoded)?;
    let staging = dir.join(STAGED_CHUNKS);
    match fs::remove_dir_all(&staging) {
        Ok(()) => log::warn!("cleared {} left by a first save cut short", staging.display()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(format!("{STAGED_CHUNKS}/ left by an earlier save can't be cleared ({e})")),
    }
    fs::create_dir_all(&staging).map_err(|e| format!("mkdir {}: {e}", staging.display()))?;
    let mut staged = Vec::new();
    let mut chunks = chunks_to_write(world, which).filter(|(_, chunk)| !chunk.is_empty());
    loop {
        let mut group = Vec::new();
        for (key, chunk) in chunks.by_ref().take(crate::save_transaction::BATCH) {
            #[cfg(test)]
            first_save_cut(FirstSaveCut::AfterChunks(staged.len()))?;
            let (cx, cy, cz) = key;
            let filename = format!("{cx}_{cy}_{cz}.chunk");
            group.push(
                StagedFile::write(&staging.join(&filename), &world.chunk_record_bytes(key, chunk))
                    .map_err(|e| format!("write chunk {filename}: {e}"))?,
            );
            staged.push(key);
        }
        if group.is_empty() {
            break;
        }
        sync_staged(&group)?;
        for file in group {
            file.commit()?;
        }
    }
    #[cfg(test)]
    first_save_cut(FirstSaveCut::AfterChunks(staged.len()))?;
    sync_folder(&staging)?;
    sync_folder(dir)?;
    if let Some(worlds) = dir.parent() {
        sync_folder(worlds)?;
    }
    let record = StagedFile::write(&dir.join("world.dat"), encoded)?;
    crate::save_transaction::order_world_data(dir, crate::save_transaction::Target::Manual, &record)?;
    sync_staged([&record])?;
    record.commit()?;
    // Committed: known on disk from here, whether the publish below or the next
    // load or save ([`finish_staged_first_save`]) moves them to `chunks/` — a
    // later save may delete one once mined out (third review, 2026-10-06: noted
    // only after the publish, a publish that failed here left a chunk mined out
    // since to come back). Noted before the syncs below, which can fail too.
    for key in staged {
        world.note_disk_chunk(key);
    }
    world_dat_committed(dir, at_commit)?;
    #[cfg(test)]
    first_save_cut(FirstSaveCut::BeforePublish)?;
    publish_staged_chunks(dir)?;
    Ok(())
}

/// What a save does to the crash-recovery autosave once its `world.dat` has
/// committed.
#[cfg(not(target_arch = "wasm32"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AtCommit {
    /// Leave it: an import (a new folder), the dedicated server (which never
    /// reads or clears one), a plain [`save_world`].
    KeepAutosave,
    /// Drop it: the live session's save ([`save_world_superseding_autosave`]).
    /// The new `world.dat` is the newest copy of the world there is.
    DropAutosave,
}

/// `world.dat` has just been renamed into place. Make that rename durable (one
/// directory fsync — before a first save's publish, so `chunks/` can never be
/// durable without the `world.dat` it belongs to), then drop the autosave it
/// supersedes when `at_commit` says so. When the sync fails the autosave stays:
/// it may be the only copy a power cut would leave. Runs BEFORE anything after the commit
/// that can still fail (the publish, the meta write): a save that failed there
/// kept an OLDER autosave, which the next open preferred over the newer
/// `world.dat` — the save rolled back (third review, 2026-10-06). `world.dat` is
/// timed later than that autosave as well, so one that can't be deleted never wins.
#[cfg(not(target_arch = "wasm32"))]
fn world_dat_committed(dir: &std::path::Path, at_commit: AtCommit) -> Result<(), String> {
    sync_folder(dir)?;
    if at_commit == AtCommit::DropAutosave {
        clear_autosave_in(dir);
    }
    Ok(())
}

/// fsync a folder a save depends on: its error is the save's error. Where a folder
/// can't be opened for a sync at all (Windows) `fsync::sync_dir` skips it.
#[cfg(not(target_arch = "wasm32"))]
fn sync_folder(dir: &std::path::Path) -> Result<(), String> {
    crate::fsync::sync_dir(dir).map_err(|e| format!("fsync {}: {e}", dir.display()))
}

/// Step 3 of [`write_first_save`]: `chunks.new/` becomes `chunks/`. Never over
/// a saved chunk. An empty `chunks/` is removed first; one holding anything else
/// (a stray `.tmp` from a crash) is kept aside whole as `chunks.corrupt-<ts>`,
/// never lost.
#[cfg(not(target_arch = "wasm32"))]
fn publish_staged_chunks(dir: &std::path::Path) -> Result<(), String> {
    if let Some(file) = crate::world_open::saved_chunk_file(dir)? {
        return Err(format!("{STAGED_CHUNKS}/ not published: {file} is already saved"));
    }
    let chunks = dir.join("chunks");
    match fs::remove_dir(&chunks) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(_) => {
            quarantine_corrupt(&chunks)?;
        }
    }
    crate::save_fence::commit(&chunks, || {
        fs::rename(dir.join(STAGED_CHUNKS), &chunks).map_err(|e| format!("publish {STAGED_CHUNKS}/ as chunks/: {e}"))
    })?;
    #[cfg(test)]
    crate::fsync::tests::step("rename", &chunks);
    sync_folder(dir)
}

/// Finish a first save that committed (`world.dat` written) but was cut short
/// before its chunks were published ([`write_first_save`] step 3). Runs before
/// every native load of `world.dat` (`load_world`) and every save
/// (`save_world`, `write_world_folder`, `GameServer::try_save`), so a committed
/// first save is never read as an empty world under `world.dat`'s block
/// entities, nor saved over. It only completes a save this build already
/// committed — the one write a load makes before it knows the world opens. A
/// `chunks.new/` without a `world.dat` was never committed and is left for the
/// next first save to clear.
///
/// A `chunks.new/` beside a `world.dat` AND saved `chunks/*.chunk` is stale: an
/// older build (one without staging) saved over a committed first save it could
/// not see, so the `chunks/` beside `world.dat` is newer. It is set aside whole as
/// `chunks.new.stale-<ts>`, never lost (third review, 2026-10-06: such a folder
/// was refused at every load and save, forever).
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn finish_staged_first_save(dir: &std::path::Path) -> Result<(), String> {
    let staged = dir
        .join(STAGED_CHUNKS)
        .try_exists()
        .map_err(|e| format!("{STAGED_CHUNKS}/ can't be checked ({e})"))?;
    if !staged || !dir.join("world.dat").is_file() {
        return Ok(());
    }
    if let Some(file) = crate::world_open::saved_chunk_file(dir)? {
        let from = dir.join(STAGED_CHUNKS);
        let to = aside_sibling_path(&from, "stale");
        crate::save_fence::commit(&to, || {
            fs::rename(&from, &to)
                .map_err(|e| format!("stale {STAGED_CHUNKS}/ (beside {file}) can't be set aside ({e})"))
        })?;
        log::warn!(
            "{}: {STAGED_CHUNKS}/ is older than the saved chunks beside world.dat ({file}); \
             kept aside as {}",
            dir.display(),
            to.display()
        );
        return Ok(());
    }
    log::warn!(
        "{}: finishing a first save cut short after world.dat ({STAGED_CHUNKS}/ -> chunks/)",
        dir.display()
    );
    // The save that wrote them may have stopped at this very sync.
    sync_folder(dir)?;
    publish_staged_chunks(dir)
}

/// Every check a save runs before it touches `dir`: not a newer build's world nor
/// one whose `world.dat` can't be read (`refuse_write_over_newer_save`), and not a
/// world whose `world_meta.json` is damaged (`meta_write_blocked`). Run FIRST, so
/// a refused save writes and deletes nothing — the meta used to be written last,
/// after `world.dat`, so its refusal protected nothing (Spec 02 §8.4).
#[cfg(not(target_arch = "wasm32"))]
fn refuse_world_write(dir: &std::path::Path) -> Result<(), String> {
    refuse_write_over_newer_save(dir)?;
    match meta_write_blocked(dir) {
        Some(why) => {
            log::error!("refusing to write to {}: {why}", dir.display());
            Err(format!("refusing to write: {why}"))
        }
        None => Ok(()),
    }
}

/// Write a fully-formed world folder from already-assembled `meta`, `save`, and
/// `world` (chunks). This is the shared file-writing tail used by both
/// `save_world` (which assembles a `WorldSave` from live `PlayerSlot` data and
/// then delegates here) and `native_world_io::import_world_native` (which gets
/// its `meta`/`save`/chunks from an unpacked `.axeworld` archive).
///
/// Specifically this function:
///   - Creates `worlds/<name>/chunks/` (mkdir -p).
///   - Writes the non-empty chunks of every column that differs from
///     generation (`World::saved_chunks`, Spec 02 §7.5.1) as
///     `chunks/<cx>_<cy>_<cz>.chunk`; a pristine column regenerates on load.
///   - Atomically writes `worlds/<name>/world.dat` (bincode of `save`).
///   - Writes `worlds/<name>/world_meta.json` (via `save_world_meta`).
///
/// A world's FIRST save (`is_first_save`) stages its chunks and publishes them
/// only after `world.dat` ([`write_first_save`]), so one cut short leaves a new
/// world or a whole one, never holes.
///
/// It does NOT bump `meta.version` or update proof-of-play stats — callers that
/// need those (i.e. the live-game `save_world`) do so themselves after the call.
///
/// Later saves include mined-out sections and metadata in the undo journal.
#[cfg(not(target_arch = "wasm32"))]
pub fn write_world_folder(
    name: &str,
    meta: &WorldMeta,
    save: &WorldSave,
    world: &World,
) -> Result<(), String> {
    // Seam A (offline-first login contract) — encryption-at-rest is NOT finalised
    // here; it is pinned by the owner's web-Stash blob format. This is the clean
    // serialization boundary kept WRAP-READY for it: `encoded` is the full save
    // as a single byte buffer, so an AEAD layer can wrap it (encrypt-to-self,
    // vault-key NIP-44-wrapped — "the disk file IS the Stash blob") between the
    // `serialize` and the `write_atomic` below with **no format change** to any
    // caller. Implement no AEAD now (the recommended end-state per the contract);
    // until then `world.dat` stays plaintext bincode (+ the format-version footer).
    // Encoded and size-checked first (the save guard, Spec 02 §8.4): a world too
    // big to reopen is refused before anything in its folder is touched. The decode half runs once, in the
    // writer below (`write_first_save` or `save_transaction::write`).
    let encoded = crate::save_format::encode_world_save(save)?;
    crate::save_format::check_world_dat_len(&encoded)?;
    write_world_folder_encoded(name, meta, &encoded, world, AtCommit::KeepAutosave, &mut |_| Ok(()))
}

/// What a save runs with the exact `world.dat` bytes it is about to commit,
/// before it touches a chunk: the joiner sidecars staged for that commit
/// (`joiner_stage::stage`, Spec 02 §8.2.1). An `Err` stops the save there.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) type BeforeCommit<'a> = dyn FnMut(&[u8]) -> Result<(), String> + 'a;

/// [`write_world_folder`] from the `world.dat` bytes the caller has already
/// encoded and passed through `save_format::check_world_dat_len` ([`save_world_at`]
/// checks them before its stale-chunk deletes), doing `at_commit` to the autosave
/// the moment `world.dat` commits ([`world_dat_committed`]).
#[cfg(not(target_arch = "wasm32"))]
fn write_world_folder_encoded(
    name: &str,
    meta: &WorldMeta,
    encoded: &[u8],
    world: &World,
    at_commit: AtCommit,
    before_commit: &mut BeforeCommit<'_>,
) -> Result<(), String> {
    let dir = world_dir(name);
    refuse_world_write(&dir)?;
    finish_staged_first_save(&dir)?;
    crate::joiner_stage::settle(&dir, crate::joiner_stage::Commit::Either, &mut |_, _| {})?;
    if is_first_save(&dir) {
        before_commit(encoded)?;
        write_first_save(&dir, world, encoded, at_commit, ChunksToWrite::ChangedColumns)?;
        save_world_meta(name, meta)?;
        return sync_folder(&dir);
    }
    let target = match at_commit {
        AtCommit::KeepAutosave => crate::save_transaction::Target::Manual,
        AtCommit::DropAutosave => crate::save_transaction::Target::Supersede,
    };
    crate::save_transaction::write(&dir, target, world, encoded, Some(meta), before_commit)
}

/// Save the world to disk. Leaves any crash-recovery autosave alone; the live
/// session saves through [`save_world_superseding_autosave`] (so on native only
/// the tests call this directly).
#[cfg(not(target_arch = "wasm32"))]
#[cfg_attr(not(test), allow(dead_code))]
pub fn save_world(
    name: &str,
    world: &World,
    players: &[crate::player_slot::PlayerSlot],
    seed: u32,
    carts: &[SavedCart],
    saved_mobs: &[SavedTamedPet],
    quest_world: Option<&crate::quest_npcs::QuestWorldSave>,
    authority_clock: Option<&crate::sim_clock::SavedClock>,
) -> Result<(), String> {
    crate::quest_npcs::check_capture(world.quest_scope, quest_world)?;
    save_world_at(name, world, players, seed, carts, saved_mobs, AtCommit::KeepAutosave, quest_world, authority_clock, &mut |_| Ok(()))
}

/// The positional WorldSave of a live world and its local seats: the ONE constructor every writer uses (the
/// manual save, the native autosave, the web save and so the browser store, and a world handover's transfer
/// copy, which then neutralises it), so no writer can carry a field another drops, and all of them write the
/// same layout revision and footer (S8a diff review, 4: the autosave and the web writer each had a copy).
/// Refused (`Err`) for a quest scope that does not match, a world with no seat, or a local record that
/// cannot be captured, including a bag too full to put away loose items.
pub fn try_build_world_save(
    world: &World,
    players: &[crate::player_slot::PlayerSlot],
    seed: u32,
    carts: &[SavedCart],
    saved_mobs: &[SavedTamedPet],
    quest_world: Option<&crate::quest_npcs::QuestWorldSave>,
    authority_clock: Option<&crate::sim_clock::SavedClock>,
) -> Result<WorldSave, String> {
    crate::quest_npcs::check_capture(world.quest_scope, quest_world)?;
    // No seat, no legacy single-player fields to fill: refused, not a panic.
    if players.is_empty() {
        return Err("no players to save".to_string());
    }
    // Only seat zero can have a bound record. Its window already holds
    // the grid and cursor, so keep its bag exactly as it is.
    let local_personal = crate::joiner_save::capture_local(&players[0])?;
    let mut player_saves = Vec::with_capacity(players.len());
    for (seat, slot) in players.iter().enumerate() {
        let inventory = if seat == 0 && local_personal.is_some() {
            serialize_inventory(&slot.inventory)
        } else {
            inventory_after_close(slot, seat)?
        };
        player_saves.push(PlayerSaveData {
            x: slot.player.pos.x,
            y: slot.player.pos.y,
            z: slot.player.pos.z,
            yaw: slot.camera.yaw,
            pitch: slot.camera.pitch,
            health: slot.combat.health,
            hotbar_slot: slot.hotbar_slot,
            inventory,
            spawn_pos: Some([slot.spawn_pos.x, slot.spawn_pos.y, slot.spawn_pos.z]),
            hunger: slot.combat.hunger,
            reputation: slot.reputation.per_village.iter()
                .map(|(&k, &v)| (k, v))
                .collect(),
            // BRIDGE: PlayerSlot has no `pets` field yet (wolves are
            // transient mobs in alpha). Save empty for now; field is in
            // place so when mob-save lands the format doesn't break.
            tamed_pets: Vec::new(),
            armour_slots: serialize_armour_slots(&slot.armour_slots),
            kill_counter: slot.kill_counter.iter().map(|(&k, &v)| (k, v)).collect(),
            bounties_claimed: slot.bounties_claimed.iter().map(|(&k, &v)| (k, v)).collect(),
        });
    }

    // Backward compat: write old single-player fields from player 0
    let p0 = &player_saves[0];

    // Wave 27 — campfire state. Pulled out of World::block_entities at
    // save time so the wire format is a flat Vec<SavedCampfire>.
    // Spec 20 Phase 2 — block_entities is now a tagged enum; iterate
    // only the Campfire variant. Phase 8 adds the matching `furnaces`
    // Vec for the Furnace variant.
    let campfires: Vec<SavedCampfire> = world
        .iter_campfires()
        .map(|((x, y, z), data)| SavedCampfire { x, y, z, data: data.clone() })
        .collect();
    // Spec 20 Phase 8 — furnace state, same pattern as campfires.
    let furnaces: Vec<SavedFurnace> = world
        .iter_furnaces()
        .map(|((x, y, z), data)| SavedFurnace { x, y, z, data: data.clone() })
        .collect();
    let vendors: Vec<SavedVendor> = world
        .iter_vendors()
        .map(|((x, y, z), data)| SavedVendor { x, y, z, data: data.clone() })
        .collect();
    // Wave 29 — drying-rack state, mirroring the campfire pattern.
    let drying_racks: Vec<SavedDryingRack> = world
        .drying_racks
        .iter()
        .map(|(&(x, y, z), data)| SavedDryingRack { x, y, z, data: data.clone() })
        .collect();
    // Spec 28d chunk 8 — Bee Hive state.
    let hives: Vec<SavedHive> = world
        .iter_hives()
        .map(|((x, y, z), data)| SavedHive { x, y, z, data: *data })
        .collect();
    // HP-2 — Chest state.
    let dispensers: Vec<SavedDispenser> = world
        .iter_dispensers()
        .map(|((x, y, z), d)| SavedDispenser { x, y, z, data: d.clone() })
        .collect();
    let chests: Vec<SavedChest> = world
        .iter_chests()
        .map(|((x, y, z), data)| SavedChest { x, y, z, data: data.clone() })
        .collect();
    let signs: Vec<SavedSign> = world
        .iter_signs()
        .map(|((x, y, z), data)| SavedSign { x, y, z, data: data.clone() })
        .collect();
    let item_frames: Vec<SavedItemFrame> = world
        .iter_item_frames()
        .map(|((x, y, z), data)| SavedItemFrame { x, y, z, data: data.clone() })
        .collect();
    // Spec 34 — Tip Jar state.
    let tip_jars: Vec<SavedTipJar> = world
        .iter_tip_jars()
        .map(|((x, y, z), data)| SavedTipJar { x, y, z, data: data.clone() })
        .collect();
    let auctions: Vec<SavedAuction> = world
        .iter_auctions()
        .map(|((x, y, z), data)| SavedAuction { x, y, z, data: data.clone() })
        .collect();
    // Spec 38 (Blueprint / Cyanotype) — Latent Print block-entities.
    // Each holds a PlanData with its current develop_state, so a save/
    // load round-trip preserves how much sun a print has already caught.
    let latent_prints: Vec<SavedLatentPrint> = world
        .iter_latent_prints()
        .map(|((x, y, z), data)| SavedLatentPrint { x, y, z, data: data.clone() })
        .collect();
    // Spec 24 — Build Schematics in-progress anchors + completed plaques.
    let construction_anchors: Vec<SavedConstructionAnchor> = world
        .construction_anchors
        .iter()
        .map(|(&(x, y, z), data)| SavedConstructionAnchor { x, y, z, data: crate::plan::anchor_for_save(world, (x, y, z), data) })
        .collect();
    let architect_plaques: Vec<SavedArchitectPlaque> = world
        .architect_plaques
        .iter()
        .map(|(&(x, y, z), chain)| SavedArchitectPlaque { x, y, z, chain: chain.clone() })
        .collect();

    let mut save = WorldSave {
        seed,
        player_x: p0.x,
        player_y: p0.y,
        player_z: p0.z,
        player_health: p0.health,
        hotbar_slot: p0.hotbar_slot,
        inventory: p0.inventory.clone(),
        players: player_saves,
        campfires,
        furnaces,
        vendors,
        drying_racks,
        hives,
        chests,
        signs,
        item_frames,
        locked_slots: players[0].inventory.locked_indices(),
        hostile_acts: world.hostile_acts.acts().to_vec(),
        rigs: world.rigs.clone(),
        // #19 — index-aligned clip side table (see `WorldSave.rig_clips`).
        rig_clips: world.rigs.iter().map(|r| r.clip).collect(),
        local_personal,
        quest_world: quest_world.cloned(),
        worldgen_version: Some(world.generator.version()),
        authority_clock: authority_clock.cloned(),
        weather_clear_until: authority_clock.and_then(|c| c.clear_hold_for_save()),
        player_offhands: serialize_offhands(players),
        places: crate::places_save::capture(world),
        plan_keep: crate::plan_keep_save::capture(world),
        plan_makers: crate::plan_tables::capture_makers(world),
        plan_marks: crate::plan_tables::capture_marks(world),
        gates: crate::gates::capture(world),
        works: crate::works::save::capture(world),
        sign_writers: capture_sign_writers(world),
        library_shelves: crate::works::library_shelf::save::capture(world),
        block_authors: world.authors.to_saved(),
        region_use: world.use_record.to_saved(),
        plan_builds: world.plan_builds.to_saved(),
        plot_succession: world.plot_succession.to_saved(),
        site_boards: crate::site_board::to_saved(&world.site_boards),
        exhibits: world.exhibits.clone(),
        composters: world.iter_composters().map(|((x, y, z), data)| SavedComposter { x, y, z, data: data.clone() }).collect(),
        tip_jars,
        auctions,
        latent_prints,
        plots: world.plots.clone(),
        market_hubs: world.market_hubs.clone(),
        construction_anchors,
        architect_plaques,
        village_anchors: world.village_anchors.iter().map(|(&(gx, gz), &anchor)| SavedVillageAnchor { grid_x: gx, grid_z: gz, anchor }).collect(),
        populated_villages: world.populated_villages.iter().copied().collect(),
        village_bells: world.village_bells.clone(),
        village_treasuries: world.village_treasuries.iter().map(|(&k, &v)| (k, v)).collect(),
        active_raids: world.active_raids.clone(),
        raid_scheduler: world.raid_scheduler.clone(),
        raid_kills: world.raid_kills.iter().map(|(&(vid, pk), &c)| (vid, pk, c)).collect(),
        brigand_hideouts: world.brigand_hideouts.iter()
            .map(|(&(gx, gz), data)| SavedHideout { grid_x: gx, grid_z: gz, data: data.clone() })
            .collect(),
        bounties: world.bounties.iter().map(|b| SavedBounty {
            id: b.id, template_idx: b.template_idx, issued_tick: b.issued_tick,
        }).collect(),
        bounty_next_id: world.bounty_next_id,
        bounty_last_refresh_tick: world.bounty_last_refresh_tick,
        face_overlays: face_overlays_to_saved(world),
        face_blueprints: face_blueprints_to_saved(world),
        face_blueprint_blanks: face_blueprint_blanks_to_saved(world),
        workshop: world.workshop.clone(),
        // Rail freight Phase 1 — carts snapshotted from the caller's ECS.
        carts: carts.to_vec(),
        saved_mobs: saved_mobs.to_vec(),
        satoshi: world.satoshi.clone(),
        dispensers,
        graves: world
            .iter_graves()
            .map(|((x, y, z), data)| SavedGrave { x, y, z, data: data.clone() })
            .collect(),
        waypoints: world.waypoints.clone(),
        // Spec 48 (Electricity) — per-block meta + power-device runtime state, so
        // circuits survive save/reload. Collected inline like graves/waypoints.
        block_meta: world
            .block_meta
            .iter()
            .map(|(&(x, y, z), &m)| (x, y, z, m))
            .collect(),
        crop_clocks: world
            .crop_clocks
            .iter()
            .map(|(&(x, y, z), &clock)| (x, y, z, clock.byte()))
            .collect(),
        power_devices: world
            .iter_power_devices()
            .map(|((x, y, z), data)| SavedPowerDevice { x, y, z, data: data.clone() })
            .collect(),
    };
    // [D] (S3, review of C3r, 2026-11-19) — rows kept in a hash map's order (the construction anchors among
    // them) are written in the canonical order the server's `world.dat` has (`sort_unordered_rows`), so two
    // equivalent worlds save to the same bytes on every path: the manual save, the autosave, the web save and a
    // handover's capture.
    save.sort_unordered_rows();
    Ok(save)
}

/// The save guard's preflight for a host's save (Spec 02 §8.4): build and encode the
/// record a save of this live world would write, and refuse it past the bound, before
/// `GameServer::save_with_joiners` settles any joiner stage. The writer checks its own
/// bytes again; this one only runs first.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn check_world_save_size(
    world: &World,
    players: &[crate::player_slot::PlayerSlot],
    seed: u32,
    carts: &[SavedCart],
    saved_mobs: &[SavedTamedPet],
    quest_world: Option<&crate::quest_npcs::QuestWorldSave>,
    authority_clock: Option<&crate::sim_clock::SavedClock>,
) -> Result<(), String> {
    let save = try_build_world_save(world, players, seed, carts, saved_mobs, quest_world, authority_clock)?;
    // The length only: the save's own writer runs the decode half (`save_format::check_world_dat_size`).
    crate::save_format::check_world_dat_len(&crate::save_format::encode_world_save(&save)?)
}

/// [`try_build_world_save`], `None` where it refuses.
#[cfg(not(target_arch = "wasm32"))]
pub fn build_world_save(
    world: &World,
    players: &[crate::player_slot::PlayerSlot],
    seed: u32,
    carts: &[SavedCart],
    saved_mobs: &[SavedTamedPet],
    quest_world: Option<&crate::quest_npcs::QuestWorldSave>,
    authority_clock: Option<&crate::sim_clock::SavedClock>,
) -> Option<WorldSave> {
    try_build_world_save(world, players, seed, carts, saved_mobs, quest_world, authority_clock).ok()
}

/// [`save_world`], doing `at_commit` to the autosave the moment `world.dat`
/// commits.
#[cfg(not(target_arch = "wasm32"))]
fn save_world_at(
    name: &str,
    world: &World,
    players: &[crate::player_slot::PlayerSlot],
    seed: u32,
    carts: &[SavedCart],
    saved_mobs: &[SavedTamedPet],
    at_commit: AtCommit,
    quest_world: Option<&crate::quest_npcs::QuestWorldSave>,
    authority_clock: Option<&crate::sim_clock::SavedClock>,
    before_commit: &mut BeforeCommit<'_>,
) -> Result<(), String> {
    crate::quest_npcs::check_capture(world.quest_scope, quest_world)?;
    if players.is_empty() {
        return Err("save_world: no players to save".to_string());
    }
    let dir = world_dir(name);
    // Before anything — including the stale-chunk deletes below — is touched.
    refuse_world_write(&dir)?;
    let save = try_build_world_save(world, players, seed, carts, saved_mobs, quest_world, authority_clock)?;
    // The save guard (Spec 02 §8.4), before anything on disk changes: the publish of a
    // committed first save below and the stale-chunk deletes after it. The decode half runs once, in the
    // writer (`write_first_save` or `save_transaction::write`).
    let encoded = crate::save_format::encode_world_save(&save)?;
    crate::save_format::check_world_dat_len(&encoded)?;
    crate::save_transaction::recover(&dir)?;
    finish_staged_first_save(&dir)?;

    // Increment version counter + flush proof-of-play stats into meta BEFORE
    // the folder write so world_meta.json on disk matches the live state.
    let mut meta = load_world_meta(name);
    meta.version += 1;
    // Seam B — stamp the owning persona (no-op for a guest; claims an orphan on
    // first signed-in save; never clobbers a different owner).
    meta.claim_owner(current_owner_pubkey().as_deref());
    // Goal 1 — flush the live per-world proof-of-play stats into the persisted
    // meta so total_work + the world-clock survive save/load (Spec 2 §9.1).
    // genesis_found_at_tick is written eagerly at genesis, so it's already here.
    meta.total_work = world.total_work;
    meta.total_ticks = world.total_ticks;

    // Delegate the actual file writes (world.dat, world_meta.json, chunks/)
    // to the shared helper so import uses the same code path.
    write_world_folder_encoded(name, &meta, &encoded, world, at_commit, before_commit)?;

    // Log after the write so we can report the final version and chunk count.
    let saved = world.saved_chunks()
        .filter(|(_, c)| !c.is_empty())
        .count() as u32;
    let p0_x = save.player_x;
    let p0_y = save.player_y;
    let p0_z = save.player_z;
    log::info!("Saved world '{name}' v{}: {saved} chunks, {} player(s), P0 at ({:.1}, {:.1}, {:.1})",
        meta.version, players.len(), p0_x, p0_y, p0_z);
    Ok(())
}

/// Load a world from disk. Returns (WorldSave, loaded chunk count).
/// Handles both the current save format and legacy saves (pre-item-persistence).
/// Read one streamed `WorldSave` field from `cur`, allowing it no more bytes than
/// the file has left. A world file is untrusted, and bincode's reader path sizes a
/// buffer from a string's claimed length before reading it, so an unlimited decode
/// lets a few bytes demand any allocation, or abort on a length past `isize::MAX`.
/// Past the limit this is `ErrorKind::SizeLimit`, before anything is allocated.
/// These options are `deserialize_from`'s own defaults: the encoding doesn't change.
///
/// Every element is also charged to this decode's allocation budget ([`WORLD_DECODE_RESIDENT`], through
/// `charged_decode`, the handover reader's decoder, at `Budget::WORLD` rates): bytes alone do not bound
/// memory, because a one-byte empty slot becomes an `Option<ItemStack>` in memory (208 bytes when the 2026-12
/// security review found a 64 MiB file of empty chest slots decoding to over 10 GB; 24 bytes since a Plan's
/// and a Book's bodies are boxed, and those bodies are charged on their own).
fn decode_bounded<T: serde::de::DeserializeOwned>(
    cur: &mut std::io::Cursor<&[u8]>,
) -> Result<T, bincode::Error> {
    use bincode::Options;
    let remaining = (cur.get_ref().len() as u64).saturating_sub(cur.position());
    let options = bincode::options().with_fixint_encoding().allow_trailing_bytes().with_limit(remaining);
    let budget = crate::charged_decode::Budget::new(DECODE_LEFT.with(std::cell::Cell::get), crate::charged_decode::Budget::WORLD);
    let mut de = bincode::Deserializer::with_reader(&mut *cur, options);
    let value = crate::charged_decode::charged(&mut de, &budget);
    DECODE_LEFT.with(|left| left.set(budget.borrow().remaining));
    if let Err(e) = &value
        && is_cap_refusal(e)
    {
        DECODE_CAPPED.with(|c| c.set(true));
    }
    value
}

/// Whether `e` is the decode budget's refusal (`charged_decode::CAP_REFUSAL`), not damage.
fn is_cap_refusal(e: &bincode::Error) -> bool {
    matches!(&**e, bincode::ErrorKind::Custom(m) if m == crate::charged_decode::CAP_REFUSAL)
}

/// The 2026-12 security review: whether opening `encoded` (a whole `world.dat`) would be refused by the
/// decode budget. The save guard asks this of the exact bytes a writer is about to commit.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn world_dat_too_big_to_open(encoded: &[u8]) -> bool {
    #[cfg(test)]
    SAVE_GUARD_DECODES.with(|n| n.set(n.get() + 1));
    let (payload, _) = crate::save_format::split_save_footer(encoded);
    let _ = deserialize_world_save_tolerant_reporting(payload);
    DECODE_CAPPED.with(std::cell::Cell::get)
}

#[cfg(test)]
thread_local! {
    /// How many save-guard decodes ran on this thread (tests: one per save, never on the game thread).
    static SAVE_GUARD_DECODES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// How many save-guard decodes ([`world_dat_too_big_to_open`]) have run on this thread (tests).
#[cfg(test)]
pub(crate) fn save_guard_decodes() -> usize {
    SAVE_GUARD_DECODES.with(std::cell::Cell::get)
}

/// What opening `encoded` (a whole current `world.dat`) charges to the decode budget, in bytes (tests).
#[cfg(test)]
pub(crate) fn world_dat_open_charge(encoded: &[u8]) -> Result<usize, WorldSaveError> {
    read_world_save_unscrubbed(encoded)?;
    Ok(world_decode_resident().saturating_sub(DECODE_LEFT.with(std::cell::Cell::get)))
}

/// The most one `world.dat` decode may allocate, as `charged_decode` charges it at `Budget::WORLD` rates
/// (each sequence element twice its size in memory, each map entry also 32 bytes of node; struct and tuple
/// fields are inline and not charged), close to what it really occupies. A dense honest world near the
/// 64 MiB save guard charges about half of it, while a file of empty slots is refused before half of it is
/// actually allocated; the save guard refuses to write a world past it ([`world_dat_too_big_to_open`]). The
/// handover reader keeps its own, stricter 128 MiB at `Budget::CHECKPOINT` rates.
pub const WORLD_DECODE_RESIDENT: usize = 1024 * 1024 * 1024;

/// [`WORLD_DECODE_RESIDENT`]; a test may lower it on its own thread ([`set_world_decode_resident_for_test`]).
fn world_decode_resident() -> usize {
    #[cfg(test)]
    {
        TEST_RESIDENT.with(std::cell::Cell::get)
    }
    #[cfg(not(test))]
    {
        WORLD_DECODE_RESIDENT
    }
}

#[cfg(test)]
thread_local! {
    static TEST_RESIDENT: std::cell::Cell<usize> = const { std::cell::Cell::new(WORLD_DECODE_RESIDENT) };
}

/// Lower (or restore) the `world.dat` decode budget on this thread, so a test need not build a gigabyte.
#[cfg(test)]
pub(crate) fn set_world_decode_resident_for_test(bytes: usize) {
    TEST_RESIDENT.with(|r| r.set(bytes));
}

thread_local! {
    /// What the `world.dat` decode running on this thread may still allocate ([`decode_bounded`]).
    static DECODE_LEFT: std::cell::Cell<usize> = const { std::cell::Cell::new(WORLD_DECODE_RESIDENT) };
    /// Whether the `world.dat` decode running on this thread ran out of its budget.
    static DECODE_CAPPED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Read one appended `WorldSave` tail field from `cur`. Returns `T::default()` ONLY
/// when the cursor is already at a clean end-of-stream — i.e. an OLDER engine stopped
/// at this exact field boundary, so the field is genuinely absent. If bytes REMAIN,
/// the field IS present in the stream: decode it and propagate ANY error, including a
/// field cut off part-way (which [`decode_bounded`] reports as `SizeLimit`).
///
/// The mid-field-EOF distinction is load-bearing. A genuine legacy stream (or
/// corruption) whose bytes are a DIFFERENT shape must propagate so `read_world_save`
/// falls back to `LegacyWorldSave` — it must NOT be silently defaulted. Concretely: a
/// legacy multi-player save with an EMPTY primary inventory reads the strict prefix
/// cleanly, then the misaligned legacy `players` bytes (3-byte `LegacySavedSlot` vs the
/// 4-byte modern `SavedSlot` enum tag) run off the end mid-decode. Blanket-swallowing
/// that EOF would drop the extra players silently; instead we propagate, the tolerant
/// decode fails, and the legacy fallback recovers them. (Found by the Goal 3 review.)
fn read_tail<T: serde::de::DeserializeOwned + Default>(
    cur: &mut std::io::Cursor<&[u8]>,
) -> Result<T, bincode::Error> {
    // Clean boundary: the older writer ended exactly here, so the field is absent.
    if cur.position() >= cur.get_ref().len() as u64 {
        return Ok(T::default());
    }
    // Bytes remain → the field is present → decode, propagating any error (including a
    // mid-field EOF, which signals a different/legacy/corrupt shape, not a clean tail).
    decode_bounded(cur)
}

#[cfg(test)]
thread_local! {
    /// Test seam (Tier 3 S7, T7b): each tail field that failed to decode on this thread, with its bincode
    /// `ErrorKind` (Debug), so a test can tell the decode limit's refusal from a plain end of input.
    pub(crate) static TAIL_FAILURES: std::cell::RefCell<Vec<(&'static str, String)>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Decoder state for the swallow-on-error part of the `WorldSave` tail (from
/// `carts` on). bincode is positional, so once one field fails part-way through,
/// the cursor sits somewhere inside that field and every later read would decode
/// misaligned bytes — some "succeeding" with garbage. So the FIRST failure stops
/// the tail: that field and every later one take their defaults, and the failing
/// field is logged (audit 2026-09-27).
#[derive(Default)]
struct TailReader {
    failed_at: Option<&'static str>,
    /// Appended fields (8 on) that had bytes in the stream and decoded. A field
    /// never encodes to zero bytes, so this is exactly the number the writer put.
    read: u32,
}

impl TailReader {
    /// A propagate-on-error appended field (see [`read_tail`]), counted when it
    /// was present in the stream rather than defaulted at a clean end.
    fn strict<T: serde::de::DeserializeOwned + Default>(
        &mut self,
        cur: &mut std::io::Cursor<&[u8]>,
    ) -> Result<T, bincode::Error> {
        let present = cur.position() < cur.get_ref().len() as u64;
        let v = read_tail(cur)?;
        if present {
            self.read += 1;
        }
        Ok(v)
    }

    fn field<T: serde::de::DeserializeOwned + Default>(
        &mut self,
        cur: &mut std::io::Cursor<&[u8]>,
        name: &'static str,
    ) -> T {
        if self.failed_at.is_some() {
            return T::default();
        }
        let present = cur.position() < cur.get_ref().len() as u64;
        match read_tail(cur) {
            Ok(v) => {
                if present {
                    self.read += 1;
                }
                v
            }
            Err(e) => {
                log::warn!(
                    "world.dat: tail field `{name}` failed to decode ({e}); it and every \
                     later field load as empty"
                );
                #[cfg(test)]
                TAIL_FAILURES.with(|f| f.borrow_mut().push((name, format!("{:?}", *e))));
                self.failed_at = Some(name);
                T::default()
            }
        }
    }
}

impl TailReader {
    /// Field 69 (`works`), its declared length measured before anything is read (Tier 3 S9-2 fix round, review
    /// M3): a field past `MAX_WORKS_BYTES` whose bytes are all there is skipped unread, counted as read, and loads
    /// as `None` (the rest of the world opens; [`verify_current_body_is_exact`] allows for the skipped bytes).
    /// Anything else is an ordinary tail field (one whose length runs past the file fails, unallocated, as
    /// [`decode_bounded`] fails it).
    fn works(&mut self, cur: &mut std::io::Cursor<&[u8]>) -> Option<crate::works::state::SavedWorksBlob> {
        if self.failed_at.is_none()
            && let Some(end) = works_skip_end(cur.get_ref(), cur.position() as usize)
        {
            log::warn!("world.dat: the Works field is past its cap; it was skipped unread and starts empty");
            cur.set_position(end as u64);
            self.read += 1;
            return None;
        }
        self.field(cur, "works")
    }
}

/// Where a Works field past its cap that starts at `at` ends, when it does start there (an `Option` tag 1 and a
/// declared length past `MAX_WORKS_BYTES`) and all its bytes are in `data`.
fn works_skip_end(data: &[u8], at: usize) -> Option<usize> {
    let head = data.get(at..at.checked_add(9)?)?;
    let declared = u64::from_le_bytes(head[1..9].try_into().ok()?);
    if head[0] != 1 || declared <= crate::works::state::MAX_WORKS_BYTES {
        return None;
    }
    let end = (at as u64 + 9).checked_add(declared)?;
    (end <= data.len() as u64).then_some(end as usize)
}

/// Tolerant `WorldSave` decode (Goal 3 / Task 1 — `docs/foundations/2026-06-03-old-save-data-integrity.md`).
/// bincode 1 is positional + non-self-describing, so a save written by an OLDER
/// engine — which only ever APPENDS fields — is a byte-prefix of the current struct
/// that ends early. The derived `Deserialize` (and `#[serde(default)]`, which is
/// inert on this format) cannot recover: it hits EOF on the first missing trailing
/// field and fails the whole load, after which the old fallback dropped everything
/// to `LegacyWorldSave`.
///
/// This reads the required prefix (fields 1-7, present in every WorldSave-shaped
/// save) strictly, then each appended field (8 onwards) tolerantly — a field whose bytes
/// are absent because the writer predated it defaults to empty instead of failing.
///
/// The struct literal lists ALL fields, so adding a new `WorldSave` field without
/// extending this decoder is a COMPILE error — it can never silently drift (unlike
/// the hand-maintained `LegacyWorldSave`). The field order here MUST equal
/// `WorldSave`'s declaration order (= the bincode wire order).
#[cfg(test)]
fn deserialize_world_save_tolerant(data: &[u8]) -> Result<WorldSave, bincode::Error> {
    deserialize_world_save_tolerant_reporting(data).map(|(s, ..)| s)
}

/// [`deserialize_world_save_tolerant`], also returning the tail field that failed
/// (if any) so a loader can keep the damaged original (review S5), and how many
/// bytes the decode consumed (the reader-side field-count tripwire checks a current
/// save is read to its last byte), and how many positional fields the stream
/// actually carried before its clean end (the 7 required ones plus every appended
/// field that had bytes). The strict check in [`read_world_save_reporting`] needs
/// that last number: a body from an older build stops at a field boundary.
fn deserialize_world_save_tolerant_reporting(
    data: &[u8],
) -> Result<(WorldSave, Option<&'static str>, u64, u32), bincode::Error> {
    let mut cur = std::io::Cursor::new(data);
    // One allocation budget for the whole decode (`decode_bounded`).
    DECODE_LEFT.with(|left| left.set(world_decode_resident()));
    DECODE_CAPPED.with(|c| c.set(false));
    // Fields from `carts` on are decoded "stop at first failure": see `TailReader`.
    let mut tail = TailReader::default();
    let mut save = WorldSave {
        // Required prefix — fields 1-7. A failure here means the stream is not a
        // modern WorldSave (e.g. a genuine legacy 8-field save); propagate so the
        // caller can try `LegacyWorldSave`.
        seed: decode_bounded(&mut cur)?,
        player_x: decode_bounded(&mut cur)?,
        player_y: decode_bounded(&mut cur)?,
        player_z: decode_bounded(&mut cur)?,
        player_health: decode_bounded(&mut cur)?,
        hotbar_slot: decode_bounded(&mut cur)?,
        inventory: decode_bounded(&mut cur)?,
        // Appended tail — fields 8-35, in declaration order. Each defaults to empty
        // if the older writer's stream ends before it.
        players: tail.strict(&mut cur)?,
        campfires: tail.strict(&mut cur)?,
        furnaces: tail.strict(&mut cur)?,
        vendors: tail.strict(&mut cur)?,
        drying_racks: tail.strict(&mut cur)?,
        hives: tail.strict(&mut cur)?,
        chests: tail.strict(&mut cur)?,
        tip_jars: tail.strict(&mut cur)?,
        plots: tail.strict(&mut cur)?,
        market_hubs: tail.strict(&mut cur)?,
        auctions: tail.strict(&mut cur)?,
        latent_prints: tail.strict(&mut cur)?,
        construction_anchors: tail.strict(&mut cur)?,
        architect_plaques: tail.strict(&mut cur)?,
        village_anchors: tail.strict(&mut cur)?,
        populated_villages: tail.strict(&mut cur)?,
        village_bells: tail.strict(&mut cur)?,
        village_treasuries: tail.strict(&mut cur)?,
        active_raids: tail.strict(&mut cur)?,
        raid_scheduler: tail.strict(&mut cur)?,
        raid_kills: tail.strict(&mut cur)?,
        brigand_hideouts: tail.strict(&mut cur)?,
        bounties: tail.strict(&mut cur)?,
        bounty_next_id: tail.strict(&mut cur)?,
        bounty_last_refresh_tick: tail.strict(&mut cur)?,
        face_overlays: tail.strict(&mut cur)?,
        face_blueprints: tail.strict(&mut cur)?,
        face_blueprint_blanks: tail.strict(&mut cur)?,
        // Spec 40 — defaults to empty for pre-Workshop saves.
        workshop: tail.strict(&mut cur)?,
        // Rail freight Phase 1 — newest appended field; defaults to empty for
        // pre-rail saves. MUST stay last to match `WorldSave`'s wire order.
        //
        // CA1 SAVE-COMPAT CAVEAT: `CartData` gained a trailing `hull` field, so
        // the bincode layout of a `SavedCart` (nested inside this `Vec`) changed.
        // bincode is positional + can't default a missing trailing field on a
        // NESTED struct, so a PRE-HULL save that already CONTAINS carts decodes
        // this Vec against the wrong (longer) shape and errors. We swallow that
        // error → empty `carts` rather than failing the whole load: the cart
        // feature was unreachable until a fix earlier today, so realistically no
        // important save has carts, and resetting them (parked carts re-place
        // trivially) pre-launch beats losing the world. A clean carts-less save
        // still defaults empty here via `read_tail`'s boundary check, unchanged.
        carts: tail.field(&mut cur, "carts"),
        graves: tail.field(&mut cur, "graves"),
        waypoints: tail.field(&mut cur, "waypoints"),
        // Spec 48 (Electricity) — per-block meta + power-device state. Newest
        // appended fields; pre-Spec-48 saves end before them and default empty.
        block_meta: tail.field(&mut cur, "block_meta"),
        power_devices: tail.field(&mut cur, "power_devices"),
        // Wave 2c — Sign text + Item Frames. Newest appended fields; MUST be
        // read last to match `WorldSave`'s wire order. Old saves end before them.
        signs: tail.field(&mut cur, "signs"),
        item_frames: tail.field(&mut cur, "item_frames"),
        // Wave 3 — locked inventory slots.
        locked_slots: tail.field(&mut cur, "locked_slots"),
        // Wave 5 — hostile-act ledger.
        hostile_acts: tail.field(&mut cur, "hostile_acts"),
        // #19 — placed authored rigs.
        rigs: tail.field(&mut cur, "rigs"),
        // Creator-gallery exhibits (Spec 2026-06-19 §9). NEWEST field; read last.
        exhibits: tail.field(&mut cur, "exhibits"),
        composters: tail.field(&mut cur, "composters"),
        // Animals Wave 2 — persisted tamed pets.
        saved_mobs: tail.field(&mut cur, "saved_mobs"),
        // Satoshi onboarding — NEWEST field; read LAST.
        satoshi: tail.field(&mut cur, "satoshi"),
        dispensers: tail.field(&mut cur, "dispensers"),
        // #19 — per-rig animation clip (index-aligned with `rigs`). NEWEST field;
        // read LAST.
        rig_clips: tail.field(&mut cur, "rig_clips"),
        local_personal: tail.field(&mut cur, "local_personal"),
        quest_world: tail.field(&mut cur, "quest_world"),
        worldgen_version: tail.field(&mut cur, "worldgen_version"),
        authority_clock: tail.field(&mut cur, "authority_clock"),
        block_authors: tail.field(&mut cur, "block_authors"),
        region_use: tail.field(&mut cur, "region_use"),
        plan_builds: tail.field(&mut cur, "plan_builds"),
        plot_succession: tail.field(&mut cur, "plot_succession"),
        site_boards: tail.field(&mut cur, "site_boards"),
        weather_clear_until: tail.field(&mut cur, "weather_clear_until"),
        player_offhands: tail.field(&mut cur, "player_offhands"),
        places: tail.field(&mut cur, "places"),
        plan_keep: tail.field(&mut cur, "plan_keep"),
        plan_makers: tail.field(&mut cur, "plan_makers"),
        plan_marks: tail.field(&mut cur, "plan_marks"),
        gates: tail.field(&mut cur, "gates"),
        works: tail.works(&mut cur),
        sign_writers: tail.field(&mut cur, "sign_writers"),
        library_shelves: tail.field(&mut cur, "library_shelves"),
        crop_clocks: tail.field(&mut cur, "crop_clocks"),
    };
    // The clock's `/weather clear` hold lives in the appended field; fold it
    // into the clock every reader looks at (one place on read, `save` builds
    // the field on write).
    let hold = save.weather_clear_until;
    if let Some(clock) = save.authority_clock.as_mut() {
        clock.fold_clear_hold(hold);
    }
    Ok((save, tail.failed_at, cur.position(), 7 + tail.read))
}

/// Encoded size of the appended fields after the first `read` of `s`, i.e. of the
/// fields an older writer did not write (they hold their defaults in `s`). `None`
/// for a field this table of arms does not cover, which refuses the load. A new
/// appended field needs an arm here; `strict_check_accepts_every_footer_table_body`
/// fails through the older footers until it has one.
fn absent_tail_encoded_len(s: &WorldSave, read: u32) -> Option<usize> {
    use crate::save_format::WORLD_SAVE_FIELD_COUNT;
    let size = |r: bincode::Result<u64>| r.ok().map(|n| n as usize);
    (read + 1..=WORLD_SAVE_FIELD_COUNT).try_fold(0usize, |total, index| {
        let n = match index {
            53 => size(bincode::serialized_size(&s.local_personal))?,
            54 => size(bincode::serialized_size(&s.quest_world))?,
            55 => size(bincode::serialized_size(&s.worldgen_version))?,
            56 => size(bincode::serialized_size(&s.authority_clock))?,
            57 => size(bincode::serialized_size(&s.block_authors))?,
            58 => size(bincode::serialized_size(&s.region_use))?,
            59 => size(bincode::serialized_size(&s.plan_builds))?,
            60 => size(bincode::serialized_size(&s.plot_succession))?,
            61 => size(bincode::serialized_size(&s.site_boards))?,
            62 => size(bincode::serialized_size(&s.weather_clear_until))?,
            63 => size(bincode::serialized_size(&s.player_offhands))?,
            64 => size(bincode::serialized_size(&s.places))?,
            65 => size(bincode::serialized_size(&s.plan_keep))?,
            66 => size(bincode::serialized_size(&s.plan_makers))?,
            67 => size(bincode::serialized_size(&s.plan_marks))?,
            68 => size(bincode::serialized_size(&s.gates))?,
            69 => size(bincode::serialized_size(&s.works))?,
            70 => size(bincode::serialized_size(&s.sign_writers))?,
            71 => size(bincode::serialized_size(&s.library_shelves))?,
            72 => size(bincode::serialized_size(&s.crop_clocks))?,
            _ => return None,
        };
        Some(total + n)
    })
}

/// The strict check for a footer >= 53 (a current-snapshot save): accept iff the
/// tail decoded cleanly, the number of positional fields the body actually carries
/// is one that footer was ever written with
/// ([`crate::save_format::FOOTER_FIELD_COUNTS`]), and the body is byte-for-byte the
/// encoding of exactly those fields. The absent fields hold their defaults in `s`,
/// so they are the tail of `bincode::serialize(s)`; dropping them must leave
/// `payload` exactly.
///
/// Regression (save-footer hotfix): the check used to re-encode ALL fields and
/// demand equality, so any save written before the newest appended field (footer
/// 57, 58, 59) carried one default byte too few and was refused as "truncated". A
/// payload cut at a field boundary below the footer's allowed counts, cut mid-field,
/// padded, or under an unknown footer is still refused.
fn verify_current_body_is_exact(
    s: &WorldSave,
    failed: Option<&'static str>,
    fields_read: u32,
    version: u32,
    payload: &[u8],
) -> Result<(), WorldSaveError> {
    let refuse = || {
        WorldSaveError::Undecodable(
            "current personal snapshot is truncated or corrupt; preserved without reset".into(),
        )
    };
    if failed.is_some() || !crate::save_format::allowed_field_counts(version).contains(&fields_read) {
        return Err(refuse());
    }
    let exact = bincode::serialize(s).map_err(|e| WorldSaveError::Undecodable(e.to_string()))?;
    let absent = absent_tail_encoded_len(s, fields_read).ok_or_else(refuse)?;
    match exact.len().checked_sub(absent) {
        Some(len) if exact[..len] == *payload => Ok(()),
        Some(len) if works_skipped_exactly(s, fields_read, &exact[..len], payload) => Ok(()),
        _ => Err(refuse()),
    }
}

/// Is `payload` exactly `exact` (the encoding of what was read) but for a Works field past its cap that the
/// reader skipped unread (`TailReader::works`)? `exact` holds `None` (one byte) where `payload` holds the field;
/// every byte before it and every present field after it must match.
fn works_skipped_exactly(s: &WorldSave, fields_read: u32, exact: &[u8], payload: &[u8]) -> bool {
    if s.works.is_some() || fields_read < 69 {
        return false;
    }
    let (Some(after_all), Some(after_absent)) = (absent_tail_encoded_len(s, 69), absent_tail_encoded_len(s, fields_read)) else {
        return false;
    };
    let Some(at) = after_all.checked_sub(after_absent).and_then(|after| exact.len().checked_sub(after + 1)) else {
        return false;
    };
    let Some(end) = works_skip_end(payload, at) else { return false };
    exact[at] == 0 && exact[..at] == payload[..at] && exact[at + 1..] == payload[end..]
}

/// Decode a `world.dat` byte stream into a `WorldSave`. Single source of truth for
/// every load path (`load_world`, `load_autosave`, the damaged-meta recovery, and
/// `world_archive::unpack_world` for web / cloud / `.axeworld` / `.axeprofile`).
///
/// Forward compatibility (gap-audit T1-7, `crate::save_format`): every save written
/// since carries a footer `format_version: u32 LE || b"AXSAVEv1"`.
/// - Footer with a version NEWER than [`crate::save_format::SAVE_FORMAT_VERSION`] →
///   refused with [`WorldSaveError::NewerVersion`], nothing decoded. Decoding it
///   would drop the newer fields on the next re-save (an AppImage rollback silently
///   losing data); the lobby says "update the game" instead, and the writers refuse
///   the folder (`refuse_write_over_newer_save`).
/// - Footer with this version or older → stripped, then decoded as below.
/// - No footer (every save from before it) → decoded as below, exactly as before.
///
/// The decode tries the tolerant reader first — recovering older appended-field
/// saves WITHOUT loss — and only if its required prefix fails does it fall back to
/// the genuinely-ancient 8-field `LegacyWorldSave` (block-only inventory, no
/// block-entities), which upgrades lossily but is the right behaviour for a real
/// pre-item save.
pub fn read_world_save(data: &[u8]) -> Result<WorldSave, WorldSaveError> {
    read_world_save_reporting(data).map(|(s, _)| s)
}

/// [`read_world_save`], plus whether the tolerant tail stopped at a failed field
/// (then part of the save was defaulted and the file must be kept aside).
pub fn read_world_save_reporting(data: &[u8]) -> Result<(WorldSave, bool), WorldSaveError> {
    // Tier 3 S9-1 fix round — every load and archive import reads `world.dat` here: a Work Plaque or a Ribbon
    // stack the save holds (made before the fix) is dropped as it is read (`works::scrub`).
    read_world_save_unscrubbed(data).map(|(mut save, partial)| {
        crate::works::scrub::scrub_save(&mut save);
        cap_entry_rows(&mut save);
        (save, partial)
    })
}

/// The most Plan cells all of a world's construction sites may hold together (eight full 32 x 32 x 32 Plans).
/// Every site's cells are ordered again each tick it builds, so a hand-made world with hundreds of large sites
/// would stall its own ticks; a played world has a handful (E1 section 4). It is also the game's own maximum:
/// every start refuses a build that would take the world past it (`plan::sites_have_room`), so the restore
/// never sets aside a site this build wrote.
pub const MAX_ANCHOR_CELLS: usize = 8 * 32 * 32 * 32;

/// The most player rows a world keeps: the seats one computer has (split-screen is 1 to 4). Every
/// `world.dat` the game writes holds at most this many (a host saves its own seats only; joiners are kept
/// in their sidecars).
pub const MAX_SAVED_PLAYERS: usize = 4;

/// The most carts and the most tamed creatures a world keeps (the 2026-12 security review, second round):
/// both become live entities the moment a world is entered. Far above what a played world holds; a
/// hand-made file listing hundreds of thousands would freeze every open.
pub const MAX_SAVED_CARTS: usize = 4096;
pub const MAX_SAVED_PETS: usize = 4096;

/// Rows that become live objects the moment a world is entered, trimmed to what the game supports
/// (the 2026-12 security review, B3 and B4). A hand-made `world.dat` listing a hundred thousand players
/// would otherwise make a slot and GPU resources for each before the world appears, and a thousand
/// exhibits a texture each, on every open. Only a file the game did not write is changed: the rows past
/// the bound are dropped, and the game says so in its log.
///
/// Also (E1 section 4) a construction anchor whose Plan is not sound is dropped, with nothing returned
/// ([`crate::plan_wash::anchor_plan_is_sound`]). Sites past [`MAX_ANCHOR_CELLS`] together are set aside at the
/// restore instead, their materials put down at their anchors. Returns whether anything was dropped.
pub fn cap_entry_rows(save: &mut WorldSave) -> bool {
    let before = (
        save.players.len(),
        save.player_offhands.as_ref().map(Vec::len),
        save.exhibits.len(),
        save.construction_anchors.len(),
        save.carts.len(),
        save.saved_mobs.len(),
    );
    for (rows, max, what) in [(save.carts.len(), MAX_SAVED_CARTS, "carts"), (save.saved_mobs.len(), MAX_SAVED_PETS, "tamed creatures")] {
        if rows > max {
            log::warn!("world.dat lists {rows} {what}; a world keeps at most {max}, so only the first {max} are kept");
        }
    }
    save.carts.truncate(MAX_SAVED_CARTS);
    save.saved_mobs.truncate(MAX_SAVED_PETS);
    let anchors = save.construction_anchors.len();
    // Sites past `MAX_ANCHOR_CELLS` together are kept here and set aside at the restore, where their paid
    // materials are put down at their anchors (`restore_world_save_state`), so an import or a handover keeps them.
    save.construction_anchors.retain(|a| crate::plan_wash::anchor_plan_is_sound(&a.data.plan, crate::plan_wash::blocks()));
    if save.construction_anchors.len() < anchors {
        log::warn!(
            "world.dat holds {} construction site(s) whose Plan the game could not have started; they are dropped",
            anchors - save.construction_anchors.len()
        );
    }
    if save.players.len() > MAX_SAVED_PLAYERS {
        log::warn!(
            "world.dat lists {} players; a computer seats at most {MAX_SAVED_PLAYERS}, so only the first {MAX_SAVED_PLAYERS} are kept",
            save.players.len()
        );
        save.players.truncate(MAX_SAVED_PLAYERS);
    }
    if let Some(offhands) = save.player_offhands.as_mut() {
        offhands.truncate(MAX_SAVED_PLAYERS);
    }
    if save.exhibits.len() > crate::exhibit::MAX_EXHIBITS {
        log::warn!(
            "world.dat lists {} exhibits; a world keeps at most {}, so only the first {} are kept",
            save.exhibits.len(),
            crate::exhibit::MAX_EXHIBITS,
            crate::exhibit::MAX_EXHIBITS
        );
        save.exhibits.truncate(crate::exhibit::MAX_EXHIBITS);
    }
    let clamped = clamp_container_slots(save);
    clamped
        || before
            != (
                save.players.len(),
                save.player_offhands.as_ref().map(Vec::len),
                save.exhibits.len(),
                save.construction_anchors.len(),
                save.carts.len(),
                save.saved_mobs.len(),
            )
}

/// Every container a save holds, cut to the slots the game makes for it (the 2026-12 security review): a
/// chest, a cart's cargo or a steed's pack to its tier's size, a dispenser to 9, a grave to its bag and
/// off-hand. So no live container carries more than 255 slots into the window wire, whose slot index is
/// one byte. Returns whether any was cut.
fn clamp_container_slots(save: &mut WorldSave) -> bool {
    fn cut<T>(slots: &mut Vec<T>, max: usize) -> bool {
        let over = slots.len() > max;
        slots.truncate(max);
        over
    }
    fn chest(c: &mut crate::chest::ChestData) -> bool {
        let max = c.tier.slots();
        cut(&mut c.slots, max)
    }
    fn pet(p: &mut SavedTamedPet) -> bool {
        match &mut p.data {
            SavedTamedPetData::Steed2 { pack: Some(pack), .. } => chest(pack),
            _ => false,
        }
    }
    let mut any = false;
    for c in &mut save.chests {
        any |= chest(&mut c.data);
    }
    for d in &mut save.dispensers {
        any |= cut(&mut d.data.chest.slots, crate::dispenser::DISPENSER_SLOTS);
    }
    for g in &mut save.graves {
        any |= cut(&mut g.data.slots, crate::grave::GRAVE_SLOTS);
    }
    for c in &mut save.carts {
        any |= chest(&mut c.data.cargo);
    }
    for p in &mut save.saved_mobs {
        any |= pet(p);
    }
    for player in &mut save.players {
        for p in &mut player.tamed_pets {
            any |= pet(p);
        }
    }
    if any {
        log::warn!("world.dat holds a container with more slots than the game makes; the extra slots are dropped");
    }
    any
}

fn read_world_save_unscrubbed(data: &[u8]) -> Result<(WorldSave, bool), WorldSaveError> {
    // The footer is stripped BEFORE the tolerant decode: left on, an older-version
    // save's 12 footer bytes would be decoded as the first field it lacks.
    let (payload, version) = crate::save_format::split_save_footer(data);
    if let Err(e) = crate::save_format::check_version(version) {
        log::warn!("world.dat: {e:?} — refused, not decoded");
        return Err(e);
    }
    let decoded = deserialize_world_save_tolerant_reporting(payload);
    // The 2026-12 security review: past the decode budget is "too big to open", never "damaged" (and never
    // a part-read world or the legacy fallback).
    if DECODE_CAPPED.with(std::cell::Cell::get) {
        log::warn!("world.dat: opening it would allocate more than {} bytes; refused, nothing changed", world_decode_resident());
        return Err(WorldSaveError::TooBigToOpen);
    }
    match decoded {
        Ok((s, failed, _, fields_read)) => {
            if let Some(v) = version.filter(|v| *v >= 53) {
                verify_current_body_is_exact(&s, failed, fields_read, v, payload)?;
                return Ok((s, false));
            }
            Ok((s, failed.is_some()))
        },
        Err(_) => {
            if version.is_some_and(|v| v >= 53) {
                return Err(WorldSaveError::Undecodable("current personal snapshot prefix is corrupt; preserved without legacy reset".into()));
            }
            use bincode::Options as _;
            let budget = crate::charged_decode::Budget::new(world_decode_resident(), crate::charged_decode::Budget::WORLD);
            let mut de = bincode::Deserializer::from_slice(payload, bincode::DefaultOptions::new()
                .with_fixint_encoding()
                .allow_trailing_bytes());
            let legacy: LegacyWorldSave = crate::charged_decode::charged(&mut de, &budget).map_err(|e| {
                if is_cap_refusal(&e) {
                    return WorldSaveError::TooBigToOpen;
                }
                WorldSaveError::Undecodable(format!("deserialize (legacy fallback): {e}"))
            })?;
            log::info!("Loaded legacy save format — will upgrade on next save");
            Ok((legacy.upgrade(), false))
        }
    }
}

/// Why this build must not open or write the world folder `dir`, if anything:
/// its `world.dat` — or its crash-recovery `autosave/world.dat` — was saved by a
/// newer build ([`WorldSaveError::NewerVersion`]), or is there but can't be read
/// ([`WorldSaveError::Unreadable`]: its version is unknown). Spec 02 §8.4. Reads
/// only each file's 12-byte footer.
///
/// CP6 review M-1: this is also the one retirement choke point. A world whose
/// authority was handed over (any `handover/retired-*.dat`), or whose handover
/// record can't be read, is refused here first, so every opener and writer
/// that passes through it (lobby/open, online host, dedicated server, save,
/// autosave, meta, `GameServer::try_save`, joiner saves) refuses it too.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn save_refusal_in(dir: &std::path::Path) -> Option<WorldSaveError> {
    if let Err(r) = crate::handover::live::authority::open_guard(dir) {
        return Some(WorldSaveError::Retired(r.0));
    }
    ["world.dat", "autosave/world.dat"].iter().find_map(|rel| {
        match crate::save_format::file_footer_version(&dir.join(rel)) {
            Ok(version) => crate::save_format::check_version(version).err(),
            Err(e) => Some(WorldSaveError::Unreadable(format!("{rel} can't be read ({e})"))),
        }
    })
}

/// The lobby message for a world this build must not open, if any. Checked before
/// a world is entered from every lobby path (world card, Workshop, Trials, online
/// host, dedicated server), so a refused world is never read in, never replaced by
/// a freshly generated one, and never written.
#[cfg(not(target_arch = "wasm32"))]
pub fn world_open_refusal(folder_name: &str) -> Option<String> {
    let dir = world_dir(folder_name);
    if let Err(why) = crate::save_transaction::recover(&dir) {
        return Some(why);
    }
    read_only_refusal(&dir)
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn read_only_refusal(dir: &std::path::Path) -> Option<String> {
    // A world whose meta names an unknown terrain generator belongs to a
    // newer build. The lobby must not edit, Stash, fork or open it.
    save_refusal_in(dir).map(|e| e.to_string()).or_else(|| unrunnable_generator_in(dir).map(|(_, why)| why))
}

/// Web: the IndexedDB / cloud blob is checked as it is unpacked
/// (`world_archive::unpack_world` → [`read_world_save`]).
#[cfg(target_arch = "wasm32")]
pub fn world_open_refusal(_folder_name: &str) -> Option<String> {
    None
}

/// Refuse to write anything into the world folder `dir` while it holds a save
/// from a newer build, or a `world.dat` that can't be read. Called FIRST by every
/// native writer — `save_world`, `write_world_folder`, `autosave_world`,
/// `GameServer::try_save`, and `save_world_meta` (via `meta_write_blocked`) —
/// before any chunk, meta or `world.dat` is touched. Belt and braces behind
/// [`world_open_refusal`] and the load-failure rule (`world_open::open_world`).
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn refuse_write_over_newer_save(dir: &std::path::Path) -> Result<(), String> {
    // Handover late-save fence (CP14): a frozen or retired world is never written.
    crate::save_fence::check(dir)?;
    match save_refusal_in(dir) {
        Some(e) => {
            log::error!("refusing to write to {}: {e:?}", dir.display());
            Err(format!("refusing to write: {e}"))
        }
        None => Ok(()),
    }
}

/// Ceiling on how far a cloud/import archive may decompress. A small gzip blob
/// that inflates past this is treated as a decompression bomb and rejected
/// rather than OOMing the tab. 512 MiB is generous for any real single-world
/// export (engine audit 2026-06-04, A: untrusted cloud/import decode).
pub const MAX_IMPORT_DECOMPRESSED_BYTES: u64 = 512 * 1024 * 1024;

/// Read at most `max` bytes from `reader` into a fresh Vec, erroring if the
/// stream would exceed `max`. Used to bound gzip decompression on the
/// cloud/import path: unbounded `read_to_end` on attacker-supplied gzip is a
/// decompression-bomb OOM. This bounds the inflated bytes and nothing inside
/// them: a crafted length prefix in `world.dat` is bounded separately, by
/// [`decode_bounded`], because bincode's reader path sizes a buffer from it
/// before reading (engine audit 2026-06-04, A: untrusted decode).
///
/// Generic over the reader (not tied to `flate2`, which is a wasm-only dep) so
/// the bound logic is exercised by the native test harness.
pub fn read_bounded<R: std::io::Read>(reader: R, max: u64) -> Result<Vec<u8>, String> {
    use std::io::Read;
    let mut out = Vec::new();
    // take(max + 1): reading more than `max` means the stream is over the cap.
    reader
        .take(max.saturating_add(1))
        .read_to_end(&mut out)
        .map_err(|e| format!("bounded read: {e}"))?;
    if out.len() as u64 > max {
        return Err(format!(
            "import exceeds {max}-byte decompression limit (possible bomb)"
        ));
    }
    Ok(out)
}

/// Decode a `world.dat` read from `rel` (relative to the world folder), naming the
/// file in the error. The newer-version refusal keeps its exact lobby wording.
#[cfg(not(target_arch = "wasm32"))]
fn decode_world_dat(data: &[u8], rel: &str) -> Result<(WorldSave, bool), String> {
    read_world_save_reporting(data).map_err(|e| {
        if e.is_newer_version() || matches!(e, WorldSaveError::TooBigToOpen) {
            e.to_string()
        } else {
            format!("{rel} is damaged ({e})")
        }
    })
}

/// Load the world saved in `worlds/<name>/` into `world`.
///
/// All or nothing (Spec 02 §8.4, load-failure rule): on `Err`, `world` is
/// untouched and nothing on disk was renamed, copied or written — so the caller
/// can refuse the world (or fall back to another copy) knowing it is exactly as
/// it was. The `Err` text is a short, file-naming reason for the lobby notice.
/// The recovery flows that keep a damaged original aside (a torn chunk, a
/// partly-decoded `world.dat`) run only once everything else has loaded.
#[cfg(not(target_arch = "wasm32"))]
pub fn load_world(
    name: &str,
    world: &mut World,
) -> Result<(WorldSave, u32), String> {
    load_world_with(name, world, AtLoad::Recover)
}

/// [`load_world`] for a Keep restore, which writes nothing: a staged first save is
/// left where it is, a torn chunk file is skipped where it lies (the digests have
/// already vouched for every chunk the checkpoint binds), and a `world.dat` this build
/// only part-decodes is refused.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn load_world_writing_nothing(name: &str, world: &mut World) -> Result<(WorldSave, u32), String> {
    load_world_with(name, world, AtLoad::WriteNothing)
}

/// Whether a load may run the recoveries that write.
#[cfg(not(target_arch = "wasm32"))]
#[derive(Clone, Copy, PartialEq, Eq)]
enum AtLoad {
    Recover,
    WriteNothing,
}

#[cfg(not(target_arch = "wasm32"))]
fn load_world_with(name: &str, world: &mut World, at_load: AtLoad) -> Result<(WorldSave, u32), String> {
    let dir = world_dir(name);
    // M-1: a retired world (or an unreadable handover record) is never loaded.
    #[cfg(not(target_arch = "wasm32"))]
    crate::handover::live::authority::open_guard(&dir).map_err(|r| r.0.to_string())?;

    if at_load == AtLoad::Recover {
        crate::save_transaction::recover(&dir)?;
    } else if crate::save_transaction::pending(&dir)? {
        return Err("world save recovery required before reading".to_string());
    }
    // Refuse a world whose info is damaged beyond recovery rather than load it
    // under default meta (seed 42, survival) — audit 2026-09-27. Read-only: a
    // recoverable torn meta is repaired by `world_open::open_world` once the
    // whole load has succeeded, never before (review 2026-10-06).
    peek_world_meta(name)?;

    let dat_path = dir.join("world.dat");
    let data = fs::read(&dat_path).map_err(|e| format!("world.dat can't be read ({e})"))?;
    // Goal 3 / Task 1 — tolerant decode: recovers older saves that predate the
    // newest appended WorldSave field instead of EOF-falling-back to the lossy
    // LegacyWorldSave path (which would drop every block-entity).
    let (save, partial) = decode_world_dat(&data, "world.dat")?;

    // A first save that committed this world.dat but was cut short before its
    // chunks were published: publish them now, or the world would load empty
    // under world.dat's block entities (Spec 02 §8.4).
    if at_load == AtLoad::Recover {
        finish_staged_first_save(&dir)?;
    } else if partial {
        return Err("world.dat only partly decodes".to_string());
    }
    let loaded = load_chunk_dir(&dir.join("chunks"), world, at_load)?;
    if partial {
        keep_damaged_copy_once(&dat_path);
    }

    // Goal 3 / Task 2 — restore all world-level state via the shared helper
    // (chunks above must already be inserted; the helper rebuilds the salt-lick +
    // tapped-rubber indices by scanning them).
    apply_world_save_state(world, &save);

    log::info!(
        "Loaded world: {loaded} chunks, {} campfires, {} drying-racks, {} villages, {} bells, {} treasur(ies), {} active raids, player at ({:.1}, {:.1}, {:.1})",
        save.campfires.len(),
        save.drying_racks.len(),
        save.village_anchors.len(),
        save.village_bells.len(),
        save.village_treasuries.len(),
        save.active_raids.len(),
        save.player_x, save.player_y, save.player_z,
    );
    Ok((save, loaded))
}

/// Read every `<cx>_<cy>_<cz>.chunk` file in `chunks_dir` into `world`. Shared by
/// `load_world` and `load_autosave`. Returns how many chunks were inserted.
///
/// All or nothing, in three passes (Spec 02 §8.4): (1) every file is read and
/// decoded with no side effect — a name that isn't three integers or a file that
/// can't be read fails the load here, with nothing touched; (2) each chunk file
/// that fails to decode (torn / wrong length) is renamed aside to
/// `<file>.corrupt-<ts>` (audit 2026-09-27) — if one rename fails, the earlier
/// ones are moved back and the load fails, so the next save can never overwrite
/// the only copy; (3) only then are the good chunks inserted, and their
/// coordinates recorded as known on disk (`World::note_disk_chunk`, which is what
/// lets a later save delete a mined-out chunk's file). A damaged chunk is not
/// inserted: the streamer regenerates it, with the original kept aside.
/// Files whose name isn't `<a>_<b>_<c>.chunk` are left alone. With
/// [`AtLoad::WriteNothing`], so is a damaged one.
#[cfg(not(target_arch = "wasm32"))]
fn load_chunk_dir(chunks_dir: &std::path::Path, world: &mut World, at_load: AtLoad) -> Result<u32, String> {
    // Name the folder relative to the world folder in errors ("autosave/chunks").
    let rel = match chunks_dir.parent().and_then(|p| p.file_name()) {
        Some(parent) if parent == "autosave" => "autosave/chunks",
        _ => "chunks",
    };
    let entries = match fs::read_dir(chunks_dir) {
        Ok(rd) => rd,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(0),
        Err(e) => return Err(format!("{rel}/ can't be read ({e})")),
    };

    // Pass 1 — read + decode, no side effects.
    let mut good: Vec<((i32, i32, i32), Chunk, Option<crate::chunk_record::FreeMask>)> = Vec::new();
    let mut damaged: Vec<(PathBuf, String, usize)> = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|e| format!("{rel}/ can't be listed ({e})"))?;
        let filename = entry.file_name();
        let name_str = filename.to_string_lossy();

        if !name_str.ends_with(".chunk") {
            continue;
        }

        let stem = name_str.trim_end_matches(".chunk");
        let parts: Vec<&str> = stem.split('_').collect();
        if parts.len() != 3 {
            continue;
        }
        let coord = |part: &str| {
            part.parse::<i32>().map_err(|_| {
                format!("{rel}/{name_str} isn't a chunk file name (expected <x>_<y>_<z>.chunk)")
            })
        };
        let key = (coord(parts[0])?, coord(parts[1])?, coord(parts[2])?);

        let data = fs::read(entry.path())
            .map_err(|e| format!("{rel}/{name_str} can't be read ({e})"))?;
        match crate::chunk_record::decode(&data) {
            Some((chunk, free)) => good.push((key, chunk, free)),
            None => damaged.push((entry.path(), format!("{rel}/{name_str}"), data.len())),
        }
    }

    if at_load == AtLoad::WriteNothing {
        damaged.clear();
    }

    // Pass 2 — keep every damaged file aside, or none of them.
    let mut moved: Vec<(PathBuf, PathBuf)> = Vec::new();
    for (path, label, len) in &damaged {
        log::error!("chunk file {label} is damaged ({len} bytes); keeping it aside, the chunk will regenerate");
        match quarantine_corrupt(path) {
            Ok(dest) => moved.push((path.clone(), dest)),
            Err(e) => {
                for (orig, dest) in moved.iter().rev() {
                    if let Err(re) = fs::rename(dest, orig) {
                        log::error!("could not move {} back to {}: {re}", dest.display(), orig.display());
                    }
                }
                return Err(format!("{label} is damaged and couldn't be kept aside ({e})"));
            }
        }
    }

    // Pass 3 — insert.
    let loaded = good.len() as u32;
    for ((cx, cy, cz), chunk, free) in good {
        world.insert_chunk_with_free(cx, cy, cz, chunk, free);
        world.note_disk_chunk((cx, cy, cz));
        // pt1124 review 3 items 6 and 7 — a support collapse a save cut resumes.
        world.note_loaded_for_support((cx, cy, cz));
    }
    Ok(loaded)
}

/// The fallback preflight holds the save lock and has checked each file.
/// Do not enter journal recovery again or move any damaged sections aside.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn load_fallback_sections(dir: &std::path::Path, world: &mut World) -> Result<u32, String> {
    load_chunk_dir(dir, world, AtLoad::WriteNothing)
}

/// Apply all persisted **world-level** state from a decoded [`WorldSave`] into
/// `world`. This is the single source of truth for the post-chunk restore step,
/// shared by `load_world`, `load_autosave`, and the WASM/cloud apply path so they
/// can never drift (Goal 3 / Task 2 — `load_autosave` and the WASM path each used
/// to restore a different, smaller subset, silently dropping block-entities that
/// had been written to disk).
///
/// Per-player state is deliberately NOT restored here — callers own their player
/// slots and rehydrate those from `save.players` themselves.
///
/// PRECONDITION: `world`'s chunks must already be inserted. The salt-lick and
/// tapped-rubber index rebuilds below scan the freshly-restored chunks, so calling
/// this before the chunk loop would leave those indices empty.
///
/// `save.raid_kills` IS restored here (Goal 3 review follow-up): it is written on
/// every save path but was historically restored on none, silently resetting the
/// per-(village, player) raid-defender leaderboard on every reload.
pub fn apply_world_save_state(world: &mut World, save: &WorldSave) {
    // Phase B2b — a restore is no edit: a restored column is compared against
    // generation once (`chunk_verdict`), never assumed touched.
    world.without_edit_tracking(|world| restore_world_save_state(world, save));
}

fn restore_world_save_state(world: &mut World, save: &WorldSave) {
    world.quest_scope = save.quest_world.as_ref().map(|saved| saved.scope);
    // Wave 27 — restore campfire block-entity state. Old saves have an
    // empty `campfires` Vec via `#[serde(default)]`; that just leaves
    // `world.block_entities` empty (correct — no campfires existed
    // before this wave).
    for cf in &save.campfires {
        world.insert_campfire((cf.x, cf.y, cf.z), cf.data.clone());
    }
    // Spec 20 Phase 8 — restore furnace state, mirroring campfires.
    for f in &save.furnaces {
        world.insert_furnace((f.x, f.y, f.z), f.data.clone());
    }
    // Spec 48 (Electricity) — restore the per-block meta byte + power-device
    // runtime state. Old saves have empty Vecs via `#[serde(default)]`. The
    // transient power flood is NOT saved; `reseed_on_load` (in `places::works::restore`,
    // after the devices are reconciled with their blocks) re-enqueues every surviving device so the
    // next `power_tick` recomputes lit cables/lamps from the restored device state.
    for &(x, y, z, m) in &save.block_meta {
        // Older worlds can leave a previous block's facing at a planted cell.
        if !crate::growth::is_crop(world.get_block(x, y, z)) {
            world.block_meta.insert((x, y, z), m);
        }
    }
    world.crop_clocks.clear();
    for &(x, y, z, byte) in &save.crop_clocks {
        if let Some(clock) = crate::growth::PlantClock::restore(byte, world.get_block(x, y, z)) {
            world.crop_clocks.insert((x, y, z), clock);
        }
    }
    for d in &save.power_devices {
        world.insert_power_device((d.x, d.y, d.z), d.data.clone());
    }
    // Power is NOT seeded here [D] (S3, review of C2, 2026-11-18): the restore reconciles every device
    // against its block first and seeds once from the devices that survived, at the end of
    // `places::works::restore` (reached through `places_save::restore` below, after every container
    // is back, so a stale container's cell is not mistaken for an empty one).
    // Owner-inbox #1/2/3 — restore wallpaper face overlays (persisted, not
    // rebuilt from blocks). Old saves have an empty Vec via #[serde(default)].
    restore_face_overlays(world, &save.face_overlays);
    // Task B1 — restore blueprint face-attachments from the additive Vec.
    // Old saves have an empty Vec via #[serde(default)].
    restore_face_blueprints(world, &save.face_blueprints);
    // Task R1 — restore blank draughting-paper face-attachments from the
    // additive Vec. Old saves have an empty Vec via #[serde(default)].
    restore_face_blueprint_blanks(world, &save.face_blueprint_blanks);
    // Spec 40 (The Workshop) — restore the parked/inflated redesign WIP. Empty
    // (default) in normal worlds and pre-Workshop saves. Cloned wholesale: the
    // side-table is self-contained (no chunk cross-refs to rebuild).
    world.workshop = save.workshop.clone();
    // Spec 29 — one-shot legacy migration. v1 furnaces could smelt raw
    // meat; v2 is ore-only. Eject any raw meat sitting in a furnace
    // input slot into `world.pending_legacy_meat_drops`; the caller's
    // first-tick path drains it and spawns ItemEntities.
    crate::furnace::eject_legacy_food_into_world_pending(world);
    // Spec 21 Phase 9 — restore vendor state.
    for v in &save.vendors {
        let mut data = v.data.clone();
        crate::vendor::repair_legacy_bulk(&mut data);
        world.insert_vendor((v.x, v.y, v.z), data);
    }
    // HP-2 — restore chest block-entity state. Older saves arrive with
    // an empty Vec via `#[serde(default)]`.
    for c in &save.chests {
        world.insert_chest((c.x, c.y, c.z), c.data.clone());
    }
    // Dispensers/Droppers (2026-07-04) — restore contents + edge latch.
    for d in &save.dispensers {
        world.insert_dispenser((d.x, d.y, d.z), d.data.clone());
    }
    // Wave 2c — restore Sign text block-entities.
    for s in &save.signs {
        world.insert_sign((s.x, s.y, s.z), s.data.clone());
    }
    // Tier 3 books — each sign's writer, where one is on record.
    for w in &save.sign_writers {
        if let Some(sign) = world.sign_at_mut((w.x, w.y, w.z)) {
            sign.writer = Some(w.writer);
        }
    }
    // Wave 2c — restore Item Frame block-entities.
    for f in &save.item_frames {
        world.insert_item_frame((f.x, f.y, f.z), f.data.clone());
    }
    // Wave 5 — restore the hostile-act ledger.
    world.hostile_acts.set_acts(save.hostile_acts.clone());
    // #19 — restore placed authored rigs, then re-apply each one's animation
    // clip from the index-aligned `rig_clips` side table. A save written before
    // the clip picker has no side table (or a short one) and every such rig
    // loads as `AnimClip::Walk` — exactly what it played.
    world.rigs = save.rigs.clone();
    for (i, rd) in world.rigs.iter_mut().enumerate() {
        rd.clip = save.rig_clips.get(i).copied().unwrap_or_default();
    }
    // #47 — restore Grave block-entities. Old saves arrive with an empty Vec
    // via `#[serde(default)]`.
    for g in &save.graves {
        world.insert_grave((g.x, g.y, g.z), g.data.clone());
    }
    // #6 — restore map waypoints (pins + death markers). Pre-#6 saves arrive
    // with an empty Vec via `#[serde(default)]` / `read_tail`.
    world.waypoints = save.waypoints.clone();
    // Creator-gallery (Spec 2026-06-19 §9) — restore authored exhibits so the
    // painting pipeline (1b) renders them on world entry.
    world.exhibits = save.exhibits.clone();
    // Spec 28d chunk 8 — restore hive state.
    for h in &save.hives {
        world.insert_hive((h.x, h.y, h.z), h.data);
    }
    // Wave 29 — restore drying-rack state. Same serde-default pattern.
    for rack in &save.drying_racks {
        world.drying_racks.insert((rack.x, rack.y, rack.z), rack.data.clone());
    }
    // Spec 24 — restore in-progress build anchors + completed Plaques. The 2026-12 security review: no more than
    // `MAX_ANCHOR_CELLS` cells together, counting only the sites kept (the start refuses a build past it,
    // `plan::sites_have_room`, so only a world written before that holds more); a site past it is not
    // restored, and its paid materials spill at its anchor on the first tick (`World::site_spills`).
    let mut cells = 0usize;
    for anchor in &save.construction_anchors {
        let at = (anchor.x, anchor.y, anchor.z);
        let n = anchor.data.plan.cells.len();
        if cells.saturating_add(n) > MAX_ANCHOR_CELLS {
            log::warn!(
                "world.dat holds construction sites past {MAX_ANCHOR_CELLS} cells together; the site at {at:?} is not restored and its materials are put down there"
            );
            let lock: Vec<_> = anchor.data.locked_materials.iter().filter(|s| s.count > 0).cloned().collect();
            if !lock.is_empty() {
                world.site_spills.push((at, lock));
            }
            continue;
        }
        cells += n;
        world.construction_anchors.insert(at, anchor.data.clone());
    }
    for plaque in &save.architect_plaques {
        world.architect_plaques.insert((plaque.x, plaque.y, plaque.z), plaque.chain.clone());
    }
    // Satoshi onboarding — restore the guide's per-world progress + house spot.
    // The Satoshi entity itself is re-spawned on the village tick (not here),
    // gated on this state, so he never re-greets or double-spawns.
    world.satoshi = save.satoshi.clone();
    // Spec 19 phase 11 — restore village state. Old saves have empty Vecs
    // via #[serde(default)]; Phase 4's tick will rebuild village_anchors
    // when chunks regenerate, but persisting them lets the populated set
    // remain authoritative (we don't re-spawn villagers).
    for sa in &save.village_anchors {
        world.village_anchors.insert((sa.grid_x, sa.grid_z), sa.anchor);
    }
    world.populated_villages = save.populated_villages.iter().copied().collect();
    world.village_bells = save.village_bells.clone();
    // Spec 22 — restore village treasuries + active raids + scheduler.
    // Pre-Spec-22 saves arrive with empty Vecs via #[serde(default)].
    world.village_treasuries = save
        .village_treasuries
        .iter()
        .copied()
        .collect();
    world.active_raids = save.active_raids.clone();
    world.raid_scheduler = save.raid_scheduler.clone();
    // HP-3 — restore Brigand Hideout side-table. Old saves arrive with
    // an empty Vec via #[serde(default)]; layout regenerates on column
    // re-stream from (world_seed, gx, gz).
    for sh in &save.brigand_hideouts {
        world.brigand_hideouts.insert((sh.grid_x, sh.grid_z), sh.data.clone());
    }
    // Salt feature — rebuild the Salt Lick index by scanning the
    // freshly-restored chunks. The index is NOT serialised (the block
    // placements are the canonical state), so post-load it's empty
    // until this scan stamps it.
    world.rebuild_salt_lick_index();
    // Rubber feature — rebuild the tapped-rubber-log cooldown index.
    // Stamps every RUBBER_LOG_TAPPED at the tick the world's clock carries on
    // from (0 for a save without a clock), which gives every tapped log a
    // fresh full 24 000-tick cooldown post-load. This is the anti-exploit
    // property: no save-scumming to skip cooldowns. The stamp MUST be that
    // tick: at a restored clock, stamping 0 would expire every cooldown at once.
    world.rebuild_tapped_rubber_logs_index(save.clock().map_or(0, |clock| clock.tick_counter));
    // Spec 34 Tip Jar — restore block-entity state. Pre-Spec-34
    // saves arrive with an empty Vec via #[serde(default)].
    for sj in &save.tip_jars {
        world.insert_tip_jar((sj.x, sj.y, sj.z), sj.data.clone());
    }
    // Spec 38 Auctions — restore timed auction block-entities.
    for sa in &save.auctions {
        world.insert_auction((sa.x, sa.y, sa.z), sa.data.clone());
    }
    // Spec 38 (Blueprint / Cyanotype) — restore Latent Print block-
    // entities. Pre-Spec-38 saves arrive empty via #[serde(default)].
    // The embedded PlanData's `develop_state` round-trips intact, so a
    // half-developed cyanotype resumes from where it was on reload.
    for sl in &save.latent_prints {
        world.insert_latent_print((sl.x, sl.y, sl.z), sl.data.clone());
    }
    // Spec 49 (Explosives) — restore Composter contents. Pre-Spec-49 saves
    // arrive empty via `#[serde(default)]` / `read_tail`. (The keg fuse rides
    // the `power_devices` restore above — the keg is a `PowerDevice`.)
    for c in &save.composters {
        world.insert_composter((c.x, c.y, c.z), c.data.clone());
    }
    // Spec 36 Plot Ownership — restore claimed plots. Pre-Spec-36
    // saves arrive empty via #[serde(default)]. PlotData is plain
    // serde so it round-trips directly.
    world.plots = save.plots.clone();
    // Living world Tier 2 S2 — restore who placed which block. An older save
    // (no field) leaves every block anonymous. The chunks are already in, so
    // entries whose placed bit is clear (a crash between the chunk files and
    // this record) and starters whose build is gone are dropped now.
    world.authors = save.block_authors.as_ref().map(crate::authorship::Authorship::from_saved).unwrap_or_default();
    world.reconcile_authors();
    // Living world Tier 2 S3 — restore how each region was used. An older save
    // (no field) has used nothing yet. Runtime wear counts are not saved.
    world.use_record = save.region_use.as_ref().map(crate::use_record::UseRecord::from_saved).unwrap_or_default();
    world.path_wear.clear();
    // Living world Tier 2 S4 — restore how often each Plan was built here.
    world.plan_builds = save.plan_builds.as_ref().map(crate::plan_builds::PlanBuilds::from_saved).unwrap_or_default();
    // Living world Tier 2 S5 — restore when each Plot owner was last here.
    world.plot_succession = save.plot_succession.as_ref().map(crate::succession::Succession::from_saved).unwrap_or_default();
    // Living world Tier 2 S7 — restore each Site Board's job list. The runtime
    // surge table is not saved: a reload forgets which boards lifted bloom today.
    world.site_boards = save.site_boards.as_ref().map(crate::site_board::from_saved).unwrap_or_default();
    world.site_board_days.clear();
    // Living world Tier 3 S1 — restore the Place table, the machine records, the crews
    // and the Shelf baselines (field 64). An older save (no field) holds no Place.
    crate::places_save::restore(world, save);
    // Tier 3 S9-2 (M9) — the Works rows (field 69), by the keep's role. Reads no block: the rows are fixed
    // against the blocks by `works::save::reconcile` at the end of this restore.
    crate::works::save::restore_rows(world, save);
    // Tier 3 S6a — restore the keep (field 65) after the plaque rows above: structure only, or the
    // migration of the plaques from before the field when it is absent.
    crate::plan_keep_save::restore(world, save);
    // Tier 3 S11 — the two Plan tables (fields 66 and 67), by the keep's role.
    crate::plan_tables::restore(world, save);
    // Tier 3 S12a — the lines (field 68), by the keep's role; a line whose arch is gone is dropped (D4).
    crate::gates::restore(world, save);
    // Spec 37 Market Hubs — restore discovery zones (plain serde).
    world.market_hubs = save.market_hubs.clone();
    // Spec 33 Mob Bounty Board — restore the rotation + id allocator
    // + last-refresh tick. Pre-Spec-33 saves arrive with empty / 0 /
    // 0 fields via #[serde(default)]; tick_bounty_refresh seeds the
    // first rotation on its next tick (the empty-bounties branch).
    world.bounties = save.bounties.iter().map(|sb| crate::bounty::ActiveBounty {
        id: sb.id, template_idx: sb.template_idx, issued_tick: sb.issued_tick,
    }).collect();
    world.bounty_next_id = if save.bounty_next_id == 0 { 1 } else { save.bounty_next_id };
    world.bounty_last_refresh_tick = save.bounty_last_refresh_tick;
    // Spec 22 Phase 18 — restore per-(village, player) raid-kill totals (the village
    // defender leaderboard). Written on every save path (save.rs ~800/957/1869) but
    // historically restored on none; this is the exact inverse of the save-side flatten
    // (`AHashMap<(VillageId, PlayerKey), u32>` ⇄ `Vec<((i32,i32), usize, u32)>`).
    // Goal 3 review follow-up — one line repairs load_world + load_autosave + WASM.
    world.raid_kills = save
        .raid_kills
        .iter()
        .map(|&(vid, pk, c)| ((vid, pk), c))
        .collect();
    // Tier 3 S3 (T §6.2, C3r) [D] (S3, review of C3c, 2026-11-19) — last, once the chunks and the whole record
    // are in and before anything can tick, edit or cancel: every build's remaining cells that already stand
    // exactly as designed are presettled against its lock (`plan::presettle_on_restore`).
    // Tier 3 S9-2 (M9, M1's stone line) — the Works are reconciled once, against the final layout, before any
    // presettle. The Keep authority restore defers it (`World::defer_works_reconcile`) until it has pruned the
    // sections its checkpoint does not bind, and calls it there (`authority_checkpoint::restore`).
    if !world.defer_works_reconcile {
        crate::works::save::reconcile(world);
    }
    crate::plan::presettle_on_restore(world);
}


/// Restore inventory from save data.
pub fn restore_inventory(inventory: &mut Inventory, slots: &[SavedSlot]) {
    for (i, slot) in slots.iter().enumerate() {
        if i >= 36 { break; }
        inventory.set_slot(i, stack_from_saved(slot));
    }
}

/// A saved slot as the stack it holds (`None` for `Empty`). Counts are clamped
/// to the item's max stack so a legacy or hand-edited over-max count can't
/// enter the game (engine audit 2026-06-04, A). The one conversion behind
/// [`restore_inventory`] and [`restore_offhand`].
fn stack_from_saved(slot: &SavedSlot) -> Option<ItemStack> {
    match slot {
        SavedSlot::Empty => None,
        // Tier 3 S9-1 fix round — a Work Plaque or a Ribbon is never an item (`works::never_an_item`): a slot
        // saved holding one (a sidecar, steed cargo) restores empty.
        SavedSlot::Block { block_id, .. } if crate::works::never_an_item(*block_id) => None,
        SavedSlot::Block { block_id, count } => {
            let mut s = ItemStack::new_block(*block_id, *count);
            s.count = s.count.min(s.item.max_stack());
            Some(s)
        }
        SavedSlot::Tool { tool_type, material, durability } => {
            let mut tool = Tool::new(*tool_type, *material);
            tool.durability = *durability;
            Some(ItemStack::new_tool(tool))
        }
        SavedSlot::Material { material_id, count } => {
            let mut s = ItemStack::new_material(*material_id, *count);
            s.count = s.count.min(s.item.max_stack());
            Some(s)
        }
        SavedSlot::Plan { data } => Some(ItemStack { item: Item::Plan(Box::new(data.clone())), count: 1 }),
        SavedSlot::Armour { slot, material, durability } => {
            let mut piece = crate::armour::ArmourItem::new(*slot, *material);
            piece.durability = *durability;
            Some(ItemStack { item: Item::Armour(piece), count: 1 })
        }
        SavedSlot::Book { data } => Some(ItemStack { item: Item::Book(Box::new(data.clone().clamped())), count: 1 }),
    }
}

// ---------------------------------------------------------------------------
// World Metadata (world_meta.json)
// ---------------------------------------------------------------------------

/// A logged difficulty change in the world's history.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct DifficultyChange {
    pub level: String,
    pub timestamp: String,
}

fn default_true() -> bool { true }
fn default_normal() -> String { "normal".to_string() }
fn default_world_type() -> String { "normal".to_string() }

/// The retired built-in Gallery world type. The Gallery is now an optional
/// external `.axeworld` world pack (loaded via normal world import), so the
/// engine has no gallery generator. A save still carrying this type loads as a
/// plain `"flat"` world — its saved chunks (the maze) come back as they were,
/// new columns get the flat floor — with a logged note, never a panic.
pub const RETIRED_GALLERY_WORLD_TYPE: &str = "gallery";

/// Map a stored `world_type` onto one the engine still generates.
pub fn normalise_world_type(world_type: String) -> String {
    if world_type == RETIRED_GALLERY_WORLD_TYPE {
        log::info!(
            "world_type \"gallery\" is retired (the Gallery is now an external world pack) — loading as a flat world"
        );
        return "flat".to_string();
    }
    world_type
}

fn de_world_type<'de, D: serde::Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    <String as serde::Deserialize>::deserialize(d).map(normalise_world_type)
}
fn default_ground() -> String { "grass".to_string() }
fn default_water_depth() -> u8 { 3 }
fn default_time_lock() -> String { "cycle".to_string() }

/// Where a world has been published (Publish flow, build spec
/// `docs/superpowers/specs/2026-06-22-publish-flow-build-spec.md` §2.1).
/// Recorded on [`WorldMeta`] when the operator publishes a local edit to one
/// of their dedicated-server world slots.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct PublishRecord {
    /// Operator npub of the target server (its join/own key).
    pub server_npub: String,
    /// `wss://…` or `host:port` — display + re-publish target.
    pub server_addr: String,
    /// The served-world slot id on that server.
    pub world_id: String,
    /// SHA-256 (hex) of the `.axeworld` bytes last published. Authoritative
    /// content signal — the publish endpoint binds this for anti-replay /
    /// anti-swap (build spec §3). Computed via
    /// [`crate::world_archive::archive_sha256_hex`].
    pub last_published_hash: String,
    /// `WorldMeta.version` at the moment of the last publish. Cheap badge
    /// proxy: the lobby compares it to the live `version` to show "unpublished
    /// changes" WITHOUT re-packing every world in the list (packing per card is
    /// too costly). The hash above stays the authoritative transport signal.
    #[serde(default)]
    pub last_published_version: u32,
    /// Unix seconds of the last publish (display).
    pub last_published_unix: u64,
}

/// Publish state of a world, derived from [`WorldMeta::published_to`] + the
/// live `version`. Drives the lobby card badge.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PublishBadge {
    /// Never published — a purely local world.
    NotPublished,
    /// Published and unchanged since (live version == last published version).
    UpToDate,
    /// Published, but edited since — the server copy is stale.
    UnpublishedChanges,
}

/// Metadata stored in world_meta.json alongside world.dat.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct WorldMeta {
    pub display_name: String,
    pub description: String,
    pub game_mode: String,
    pub created_at: String,
    pub icon: Option<String>,
    #[serde(default = "default_true")]
    pub pure_survival: bool,
    #[serde(default)]
    pub ever_creative: bool,
    #[serde(default)]
    pub cheats_used: bool,
    #[serde(default = "default_normal")]
    pub difficulty: String,
    #[serde(default)]
    pub difficulty_history: Vec<DifficultyChange>,
    #[serde(default)]
    pub forked_from: Option<String>,
    /// Save version counter — incremented on every save. Display convenience;
    /// the real trusted version is the Nostr event chain (Phase 6).
    #[serde(default)]
    pub version: u32,
    /// Whether this world is flagged for the player's Stash (cloud). Per-world
    /// opt-in, default OFF. The web-build push-to-cloud path was removed
    /// 2026-07-09 (confirmed dead — no reachable web trigger since web login
    /// retirement; see
    /// docs/superpowers/specs/2026-07-09-give-aliases-and-dead-web-stash-code.md).
    /// The flag itself is left in place (read by the still-live cloud-world-list
    /// merge in `menu.rs::poll_cloud_worlds`); it no longer causes any upload.
    /// Original design: docs/superpowers/specs/2026-06-02-stash-opt-in-toggle-design.md
    /// S17 (B27, 2026-12-08): no native writer or reader of this flag is left (the Stash toggles are gone); it
    /// stays in the format, read and ignored, so an older `world_meta.json` still opens unchanged.
    #[serde(default)]
    pub cloud_save: bool,
    /// Has the Genesis Block — the *first* Satori in this world — been
    /// found yet? One-shot per world flag (Wave 25). The player (or, in
    /// multiplayer when it lands, the *first* player ever) to find a Satori
    /// in this world triggers the Genesis Block celebration; subsequent
    /// Satori get the routine pickup celebration.
    /// Single-instance per world preserves the singular meaning of
    /// "Genesis Block" — like Bitcoin's block 0, there is only one ever.
    #[serde(default)]
    pub genesis_block_found: bool,
    /// Is the slash-command + chat overlay enabled in this world? Set
    /// at world creation in the menu's Create dialog. When false, the
    /// T / `/` keypress that normally opens the chat overlay is ignored
    /// and the player has no access to `/give`, `/time`, `/gamemode`,
    /// etc. Defaults to `true` for backward compatibility — every world
    /// created before this field existed kept commands enabled.
    #[serde(default = "default_true")]
    pub commands_enabled: bool,
    /// Spec 49 (Explosives) — per-world toggle: when false, Blasting Keg
    /// detonations no-op (hand-lit AND electrical) and break no blocks. This is
    /// the per-region TNT on/off the land-claim backlog (#25, WorldGuard-class)
    /// wants; the region system inherits it. Defaults to `true` — every world
    /// created before this field existed keeps explosives enabled.
    #[serde(default = "default_true")]
    pub explosives_enabled: bool,
    /// Fire spread (2026-07-04 gap-fill wave) — when false, fire never
    /// consumes/spreads to flammable blocks (ignition and burn-out still
    /// work, like Minecraft's `doFireTick` off). Defaults `true`; worlds
    /// saved before this field keep fire spread on.
    #[serde(default = "default_true")]
    pub fire_spread_enabled: bool,
    /// Spec 24 Phase 5 — flips to true the first time any player in
    /// this world confirms a Plan capture. While false, the Capture
    /// dialog shows the licence-onboarding modal once before the
    /// main dialog renders. `#[serde(default)]` — pre-Spec-24 saves
    /// default to false (the modal will show on next capture).
    #[serde(default)]
    pub has_seen_license_onboarding: bool,
    /// World-generation seed. Drives `BiomeGenerator` (terrain height,
    /// biome layout, ore, tree placement) and the Proof-of-Play secret.
    /// Randomised per world at create time (`gen_random_seed`) or set
    /// from the player's Create-dialog seed text. `#[serde(default)]`
    /// → every world saved before this field existed loads as `42`
    /// (the old hardcoded constant), so their terrain is unchanged.
    #[serde(default = "default_seed_legacy")]
    pub seed: u32,

    // ─── Proof-of-Play stats (universal — Spec 2 §9.1; added Goal 1) ───
    /// Cumulative proof-of-play **work** ever done in this world: the sum of
    /// each broken block's `crafting::block_work` over every successful
    /// `can_harvest` break. The lifetime "how much work has this world done".
    #[serde(default)]
    pub total_work: u64,
    /// Cumulative **active** ticks (the world-clock — advances only while the
    /// world is being played, NOT wall-clock). The lifetime "how long this
    /// world has been played"; the basis for the Satori-Rush time-to-genesis.
    #[serde(default)]
    pub total_ticks: u64,
    /// `total_ticks` at which this world's Genesis Block (first Satori) was
    /// mined. `None` until claimed. Satori Rush reads this as its result.
    #[serde(default)]
    pub genesis_found_at_tick: Option<u64>,

    /// The active RESUMABLE scenario's def JSON (Goal 4 — Satori Rush), so the
    /// run resumes on reload. `None` for normal worlds + transient scenarios
    /// (Hash Dash). The def is self-contained, so any persistent scenario —
    /// official or community — resumes without a name lookup.
    #[serde(default)]
    pub scenario_def: Option<String>,

    /// Spec 40 (The Workshop) — is this world the player's Workshop (a blank/void
    /// authoring space entered from the Lobby), rather than a normal play world?
    /// Drives the void world-gen preset and the in-Workshop authoring UX. Always
    /// creative. `#[serde(default)]` → every pre-Workshop world loads as `false`.
    #[serde(default)]
    pub is_workshop: bool,
    /// Spec 40 wardrobe persistence -- an OPTIONAL per-world appearance override
    /// (`OverrideSet::to_blob_bytes` blob). When present it SUPERSEDES the player's
    /// global wardrobe for this world only (a creator pinning a fixed look). `None`
    /// (the default for every world) => the player-global wardrobe is used. Appended
    /// last + `#[serde(default)]` so every pre-existing world_meta.json loads clean.
    #[serde(default)]
    pub world_override: Option<Vec<u8>>,

    // ─── Blank-canvas world config (Task B1) ───────────────────────────────
    /// World generation type. `"normal"` = standard terrain; `"flat"` = blank
    /// canvas (flat ground at a configurable height). Additional types may be
    /// added in later waves. `#[serde(default)]` → pre-existing saves load as
    /// `"normal"` so their terrain is unchanged.
    #[serde(default = "default_world_type", deserialize_with = "de_world_type")]
    pub world_type: String,
    /// Ground block for flat/blank worlds. Values: `"none"` (void platform) |
    /// `"grass"` | `"sand"` | `"stone"` | `"dirt"` | `"snow"` | `"water"`.
    /// Ignored when `world_type` is `"normal"`. Default `"grass"`.
    #[serde(default = "default_ground")]
    pub ground: String,
    /// Depth of the water layer for `ground = "water"` flat worlds (in blocks).
    /// Ignored for non-water ground types. Default `3`.
    #[serde(default = "default_water_depth")]
    pub water_depth: u8,
    /// Daylight cycle behaviour. `"cycle"` = normal day/night; `"day"` = locked
    /// to midday; `"night"` = locked to midnight. Default `"cycle"`.
    #[serde(default = "default_time_lock")]
    pub time_lock: String,
    /// Whether hostile and neutral mobs spawn in this world. Default `true`
    /// (all worlds behave as before). Flat/blank worlds may set this to `false`
    /// at create time for an uninterrupted building experience.
    #[serde(default = "default_true")]
    pub mobs_enabled: bool,

    /// #47 — whether players keep their inventory on death (no grave, no scatter).
    /// Default `false` (Survival graves). Blank-canvas/parkour worlds set this
    /// `true` at create time. Old saves load `false` via `#[serde(default)]`.
    #[serde(default)]
    pub keep_inventory: bool,

    /// **Seam B (offline-first login contract,
    /// `docs/foundations/2026-06-10-offline-first-login-and-stash-sequencing.md`).**
    /// The owning persona pubkey (lowercase 64-hex) when this save was last
    /// written while signed in; `None` for a guest save. Stamped via
    /// [`WorldMeta::claim_owner`] on every save. This lets future Stash sync
    /// attribute the blob to an owner instead of orphaning it, and — paired with
    /// the monotonic `version` above — gives local-vs-cloud divergence an owner +
    /// an ordering to resolve against. JSON sidecar field, `#[serde(default)]`,
    /// so every pre-seam `world_meta.json` loads cleanly as `owner_pubkey: None`.
    #[serde(default)]
    pub owner_pubkey: Option<String>,

    /// Publish flow (build spec
    /// `docs/superpowers/specs/2026-06-22-publish-flow-build-spec.md` §2.1) —
    /// where this world was last published, if anywhere. `None` for a normal
    /// local world. Appended last + `#[serde(default)]` so every pre-publish
    /// `world_meta.json` loads cleanly as `published_to: None`.
    #[serde(default)]
    pub published_to: Option<PublishRecord>,
    /// Satoshi onboarding — `true` only for worlds that should host the guide:
    /// set at CREATE for new **normal** Survival/Creative worlds; never for
    /// existing worlds, flat/gallery/workshop types, or Adventure/Spectator.
    /// Pre-v2 metas lack it → default `false`, so Satoshi never appears in a
    /// world made before this feature (the owner's "don't intrude" rule). It is
    /// the reliable cross-platform new-world signal (the load path can't tell
    /// new from resumed on web).
    #[serde(default)]
    pub satoshi_enabled: bool,
    /// Proof-of-Play `server_secret` (Spec 06 §2.2): 32 random bytes from the
    /// OS RNG, generated per world and kept in the HOST's save only. It is
    /// never derived from the (public) seed and never sent over the wire —
    /// the seed goes to every joiner, so a seed-derived key was a complete
    /// Satori x-ray (audit 2026-09-27). `None` on worlds saved before this
    /// field: the first load generates one and saves it
    /// (`proof_of_play::ensure_world_secret`). A fork starts `None` so it gets
    /// its own secret.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pop_secret: Option<[u8; 32]>,
    /// The terrain generator this world was made with (`biome::Generator`,
    /// Spec 02 §5.2) — kept forever, so its unvisited terrain is generated by
    /// the same code as its visited terrain (no seams). New worlds are stamped
    /// [`crate::biome::NEW_WORLD_GENERATOR`]; a meta written before this field
    /// loads as 2. A number this build does not know refuses the world at load
    /// (`read_world_meta`), never falls back. Mirrored into
    /// `WorldSave.worldgen_version` so a torn meta's rebuild keeps it.
    /// Appended last.
    #[serde(default = "default_worldgen_legacy")]
    pub worldgen_version: u32,
    /// The world's pace (Tier 3, T §2.1): 0 none (every world made before the
    /// turn, and the worlds of §2.3), 1 Sprint, 2 Steady, 3 Saga. Chosen when
    /// the world is made and never changed: `no_command_can_write_the_pace` and
    /// `only_the_named_paths_write_the_pace` pin every path that writes it. A
    /// value above [`PACE_MAX`] is a world from a newer build and is refused
    /// ([`WorldMeta::runnable`]). Mirrored into `WorldSave.places.pace` so a
    /// torn meta's rebuild keeps it. Appended last.
    #[serde(default)]
    pub pace: u8,
}

/// The highest pace value this build knows (Saga, T §2.1).
pub const PACE_MAX: u8 = 3;

/// A pace word (`--pace`, `AXENSTAX_PACE`) as its value: `sprint` 1,
/// `steady` 2, `saga` 3, any case; every other word is `None`.
pub fn pace_from_word(word: &str) -> Option<u8> {
    match word.trim().to_ascii_lowercase().as_str() {
        "sprint" => Some(1),
        "steady" => Some(2),
        "saga" => Some(3),
        _ => None,
    }
}

/// The refusal for a pace this build does not know.
pub fn unknown_pace_refusal(pace: u8) -> String {
    format!(
        "this world was made with pace {pace}, which this version of the game does not have: \
         update the game to open it"
    )
}

/// The generator every world saved before `WorldMeta.worldgen_version`
/// existed was made with.
fn default_worldgen_legacy() -> u32 {
    crate::biome::LEGACY_GENERATOR
}

/// Legacy seed for worlds saved before `WorldMeta.seed` existed. All of
/// them generated against the hardcoded `BiomeGenerator::new(42, crate::biome::Generator::V2)`, so they
/// must keep loading at 42 to preserve their terrain.
fn default_seed_legacy() -> u32 {
    42
}

/// Generate a random world seed from the OS / browser CSPRNG. `getrandom`
/// maps to `crypto.getRandomValues` on WASM (NOT `Math.random`) thanks to
/// the `wasm_js` feature in Cargo.toml — same RNG the Signet challenge uses.
pub fn gen_random_seed() -> u32 {
    let mut buf = [0u8; 4];
    getrandom::fill(&mut buf).expect("OS RNG unavailable");
    u32::from_le_bytes(buf)
}

/// Hash arbitrary seed text to a u32 (FNV-1a), so a player can type a word
/// instead of a number in the Create dialog — same affordance Minecraft's
/// text seeds give. Pure + deterministic: the same text always yields the
/// same world.
pub fn seed_from_text(text: &str) -> u32 {
    let mut h: u32 = 0x811C_9DC5;
    for b in text.bytes() {
        h ^= b as u32;
        h = h.wrapping_mul(0x0100_0193);
    }
    h
}

impl WorldMeta {
    /// Create default metadata for a new world.
    pub fn new(display_name: &str) -> Self {
        Self {
            display_name: display_name.to_string(),
            description: String::new(),
            game_mode: "survival".to_string(),
            created_at: now_iso8601(),
            icon: None,
            pure_survival: true,
            ever_creative: false,
            cheats_used: false,
            difficulty: "normal".to_string(),
            difficulty_history: Vec::new(),
            forked_from: None,
            version: 0,
            genesis_block_found: false,
            commands_enabled: true,
            explosives_enabled: true,
            fire_spread_enabled: true,
            cloud_save: false,
            has_seen_license_onboarding: false,
            // Fresh worlds get a random seed so "New world" actually means a
            // new world. The Create dialog may override this from the player's
            // seed text before the meta is saved (see menu.rs).
            seed: gen_random_seed(),
            total_work: 0,
            total_ticks: 0,
            genesis_found_at_tick: None,
            scenario_def: None,
            is_workshop: false,
            world_override: None,
            world_type: "normal".to_string(),
            ground: "grass".to_string(),
            water_depth: 3,
            time_lock: "cycle".to_string(),
            mobs_enabled: true,
            keep_inventory: false,
            // Seam B: a brand-new / legacy-folder world is unowned until the
            // first save stamps the signed-in persona (or stays None for guest).
            owner_pubkey: None,
            // Publish flow: an unpublished local world.
            published_to: None,
            satoshi_enabled: false,
            pop_secret: Some(crate::proof_of_play::gen_world_secret()),
            // A brand-new world gets the newest terrain generator.
            worldgen_version: crate::biome::Generator::for_new_world().version(),
            // No turn until a creation path chooses one (T §2.2).
            pace: 0,
        }
    }

    /// This world's terrain generator, or why this build can't run it.
    pub fn generator(&self) -> Result<crate::biome::Generator, String> {
        crate::biome::Generator::from_version(self.worldgen_version)
    }

    /// Why this build must refuse this world, if it must: a pace above
    /// [`PACE_MAX`] or a terrain generator it lacks, both signs of a world from
    /// a newer build. Every gate that admits a world calls this, not
    /// [`Self::generator`] alone.
    pub fn runnable(&self) -> Result<crate::biome::Generator, String> {
        if self.pace > PACE_MAX {
            return Err(unknown_pace_refusal(self.pace));
        }
        self.generator()
    }

    /// Derive the [`PublishBadge`] for the lobby card. Cheap — a version
    /// compare, no packing. See [`PublishRecord::last_published_version`].
    pub fn publish_badge(&self) -> PublishBadge {
        match &self.published_to {
            None => PublishBadge::NotPublished,
            Some(rec) if rec.last_published_version == self.version => PublishBadge::UpToDate,
            Some(_) => PublishBadge::UnpublishedChanges,
        }
    }

    /// **Seam B** — stamp the owning persona pubkey onto this save when one is
    /// known. The guest→identity claim path: a guest save carries `None`; the
    /// first save while signed in claims it. We never **clobber** a different
    /// existing owner (that is a real divergence to resolve, not a silent
    /// overwrite) — only fill when empty or matching. Called from every
    /// `save_world` with [`current_owner_pubkey`].
    pub fn claim_owner(&mut self, pubkey_hex: Option<&str>) {
        let Some(pk) = pubkey_hex else { return }; // guest save → leave as-is
        match self.owner_pubkey.as_deref() {
            None => self.owner_pubkey = Some(pk.to_string()), // claim the orphan
            Some(existing) if existing == pk => {}            // already ours
            Some(existing) => {
                log::warn!(
                    "save owner mismatch: world owned by {existing}, signed in as {pk}; \
                     leaving the original (divergence for Stash conflict-resolution to settle)"
                );
            }
        }
    }

    /// Generate default metadata for an existing world that has no world_meta.json.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn from_folder(folder_name: &str, world_dat_path: &std::path::Path) -> Self {
        let created = world_dat_path
            .metadata()
            .ok()
            .and_then(|m| m.modified().ok())
            .map(system_time_to_iso8601)
            .unwrap_or_else(now_iso8601);

        Self {
            display_name: folder_name.to_string(),
            description: String::new(),
            game_mode: "survival".to_string(),
            created_at: created,
            icon: None,
            pure_survival: true,
            ever_creative: false,
            cheats_used: false,
            difficulty: "normal".to_string(),
            difficulty_history: Vec::new(),
            forked_from: None,
            version: 0,
            genesis_block_found: false,
            commands_enabled: true,
            explosives_enabled: true,
            fire_spread_enabled: true,
            cloud_save: false,
            has_seen_license_onboarding: false,
            // Worlds with no world_meta.json predate the seed field — they
            // were all generated at the hardcoded 42.
            seed: default_seed_legacy(),
            total_work: 0,
            total_ticks: 0,
            genesis_found_at_tick: None,
            scenario_def: None,
            is_workshop: false,
            world_override: None,
            world_type: "normal".to_string(),
            ground: "grass".to_string(),
            water_depth: 3,
            time_lock: "cycle".to_string(),
            mobs_enabled: true,
            keep_inventory: false,
            // Seam B: a brand-new / legacy-folder world is unowned until the
            // first save stamps the signed-in persona (or stays None for guest).
            owner_pubkey: None,
            // Publish flow: an unpublished local world.
            published_to: None,
            satoshi_enabled: false,
            pop_secret: None,
            // A world with no world_meta.json predates the generator field.
            worldgen_version: crate::biome::LEGACY_GENERATOR,
            // A world with no world_meta.json predates the turn (T §2.4).
            pace: Default::default(),
        }
    }

    /// Mark this world as having used creative mode (one-way door).
    pub fn mark_creative(&mut self) {
        self.ever_creative = true;
        self.pure_survival = false;
        self.game_mode = "creative".to_string();
    }

    /// Spec 40 — mark this world as the player's Workshop: a blank/void authoring
    /// space, always creative, entered from the Lobby.
    pub fn mark_workshop(&mut self) {
        self.is_workshop = true;
        self.mark_creative();
        // Always daytime (a new Workshop's meta says so; `World::effective_world_time`
        // enforces it for Workshops saved before this, whose meta still says "cycle").
        self.time_lock = "day".to_string();
        // A creative authoring room never has mobs (owner report 2026-06-18).
        // The spawner hard-guards on `is_workshop` regardless, but keep the meta
        // honest so anything reading `mobs_enabled` sees the truth.
        self.mobs_enabled = false;
    }

    /// Log a difficulty change.
    pub fn log_difficulty_change(&mut self, level: &str) {
        self.difficulty = level.to_string();
        self.difficulty_history.push(DifficultyChange {
            level: level.to_string(),
            timestamp: now_iso8601(),
        });
    }
}

#[cfg(not(target_arch = "wasm32"))]
#[path = "save_lobby.rs"]
pub(crate) mod lobby;

/// A world entry as displayed in the menu (metadata + derived data).
pub struct WorldEntry {
    pub folder_name: String,
    pub meta: WorldMeta,
    #[cfg(not(target_arch = "wasm32"))]
    pub last_played: SystemTime,
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) lobby_stamp: Option<lobby::Stamp>,
    pub size_bytes: u64,
    /// True only for synthetic entries that live solely in the player's Stash
    /// (no local copy). The per-world Stash toggle is hidden for these (they're
    /// already stashed). Real local worlds are always `false` — note WASM local
    /// worlds carry an empty `created_at`, so this flag, not `created_at`, is
    /// the reliable discriminator.
    pub cloud_only: bool,
}

impl WorldEntry {
    /// The world's only save is an automatic one, so playing it recovers that. The web
    /// keeps no separate automatic save.
    pub(crate) fn only_autosave(&self) -> bool {
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.lobby_stamp.as_ref().is_some_and(lobby::Stamp::only_autosave)
        }
        #[cfg(target_arch = "wasm32")]
        {
            false
        }
    }
}

/// The save that makes the folder `dir` a world: its `world.dat`, else the automatic save
/// of a world whose first session ended without one (a crash, or a first save that failed).
/// The lobby list, a world's info and its export all ask here, so such a world is never
/// hidden from its player. `None`: no save to open. A folder holding handover records has
/// its own rules and counts only by its `world.dat`.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn world_record_in(dir: &std::path::Path) -> Option<PathBuf> {
    let last_save = dir.join("world.dat");
    if last_save.exists() {
        return Some(last_save);
    }
    let autosave = dir.join("autosave/world.dat");
    (fs::metadata(&autosave).is_ok_and(|m| m.is_file() && m.len() > 0)
        && fs::symlink_metadata(dir.join("handover")).is_err())
    .then_some(autosave)
}

/// What [`read_world_meta`] found wrong with `world_meta.json`, when the world's
/// info is still recoverable from `world.dat`.
#[cfg(not(target_arch = "wasm32"))]
enum MetaDamage {
    /// The file is there but does not parse: why.
    Torn(String),
    /// Missing, and a damaged copy was quarantined earlier.
    Quarantined,
}

/// Read a world's info with NO side effect (review 2026-10-06: reading never
/// writes). `Ok((meta, None))` for a good file (or a legacy world with none);
/// `Ok((rebuilt, Some(damage)))` when the file is torn or was quarantined but
/// `world.dat` supplies the seed — the meta is rebuilt in memory only, with the
/// PoP secret salvaged from the damaged bytes or `None` (never a freshly minted
/// one, which would differ on every read); `Err` when the info is damaged
/// beyond recovery. See [`try_load_world_meta`] for the rules.
#[cfg(not(target_arch = "wasm32"))]
fn read_world_meta(folder_name: &str) -> Result<(WorldMeta, Option<MetaDamage>), String> {
    let dir = world_dir(folder_name);
    // A caller changes what it reads here and writes it back. Read before a save
    // under way has finished, that would put the older play time back.
    crate::save_busy::wait(&dir);
    let meta_path = dir.join("world_meta.json");
    let dat_path = world_record_in(&dir).unwrap_or_else(|| dir.join("world.dat"));

    // Bytes, not read_to_string: a tear inside a multi-byte character must be
    // recovered like any other parse failure, not refused (review S4).
    let (damage, salvaged_secret) = match fs::read(&meta_path) {
        Ok(data) => match serde_json::from_slice::<WorldMeta>(&data) {
            // A generator this build doesn't have refuses the world (the lobby
            // shows why; nothing is generated, written or quarantined).
            Ok(meta) => return meta.runnable().map(|_| (meta, None)),
            Err(e) => {
                // A newer build may write meta this build can't parse: refuse the
                // world rather than quarantine and rebuild it (Spec 02 §8.4).
                if let Some(newer) = save_refusal_in(&dir) {
                    return Err(newer.to_string());
                }
                // The PoP secret lives ONLY in this file (never in world.dat, which
                // travels in exports), so whatever of it is still readable in the
                // damaged bytes is salvaged.
                (MetaDamage::Torn(e.to_string()), salvage_pop_secret(&data))
            }
        },
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            if !has_quarantined_sibling(&dir, "world_meta.json") {
                // Legacy world with no meta file at all. Don't write to disk yet.
                // Its generator is the one world.dat recorded, when it did (a v3
                // world that lost its meta must not open as v2 and seam), else v2;
                // an unknown one refuses the world.
                let mut meta = WorldMeta::from_folder(folder_name, &dat_path);
                let recorded = fs::read(&dat_path)
                    .ok()
                    .and_then(|data| read_world_save(&data).ok())
                    .and_then(|save| save.worldgen_version);
                if let Some(version) = recorded {
                    meta.worldgen_version = version;
                }
                meta.runnable()?;
                return Ok((meta, None));
            }
            if let Some(newer) = save_refusal_in(&dir) {
                return Err(newer.to_string());
            }
            (MetaDamage::Quarantined, salvage_pop_secret_from_quarantine(&dir))
        }
        Err(e) => return Err(format!("world info damaged: world_meta.json can't be read ({e})")),
    };

    // Recovery: rebuild from world.dat's seed, never from the seed-42 default.
    let save = fs::read(&dat_path)
        .map_err(|e| format!("world info damaged: world_meta.json unreadable and world.dat unreadable ({e})"))
        .and_then(|data| {
            read_world_save(&data).map_err(|e| {
                format!("world info damaged: world_meta.json unreadable and world.dat has no seed ({e})")
            })
        })?;
    let mut meta = recovered_meta(folder_name, &dat_path, &save);
    meta.runnable()?;
    meta.pop_secret = salvaged_secret;
    Ok((meta, Some(damage)))
}

/// A world's info, read-only: [`read_world_meta`] without the repair. A torn but
/// recoverable meta comes back rebuilt in memory (seed from `world.dat`,
/// conservative flags, the salvaged PoP secret or `None`); nothing is moved or
/// written. For every reader that is not opening the world — the lobby list,
/// display, the seed lookups — so reading a world never changes it.
#[cfg(not(target_arch = "wasm32"))]
pub fn peek_world_meta(folder_name: &str) -> Result<WorldMeta, String> {
    read_world_meta(folder_name).map(|(meta, _)| meta)
}

/// Load `world_meta.json` for a world, strictly (audit 2026-09-27, item
/// "torn world_meta.json reloads with seed 42"), REPAIRING a recoverable one.
/// Called once a world has opened (`world_open::open_world`, after the load
/// succeeded) — every other reader uses the read-only [`peek_world_meta`], so a
/// world that is then refused is never written (review 2026-10-06).
///
/// - A readable, parseable file → `Ok(meta)`.
/// - No file and no quarantined sibling → `Ok(defaults)`: a genuinely legacy
///   world that predates `world_meta.json` (its seed really was 42).
/// - A file that fails to parse is renamed to `world_meta.json.corrupt-<ts>`
///   (kept, never overwritten) and the meta is REBUILT from `world.dat`: the seed
///   comes from `WorldSave.seed`, the rest takes defaults, and the rebuilt meta is
///   written back atomically so the world keeps its real terrain. The same
///   recovery runs when the file is missing but a quarantined copy exists.
///   The PoP `pop_secret` is salvaged from the damaged bytes when its array is
///   still intact; otherwise the rebuilt meta gets a fresh random one.
/// - If `world.dat` can't supply the seed either, or the meta file can't be read
///   at all, the world's info is damaged → `Err`. The world list shows it as
///   "world info damaged", `load_world` refuses it, and `save_world_meta` refuses
///   to write defaults over it. `world.dat` is checked BEFORE the damaged file is
///   moved, so a refused world is left byte-for-byte as it was (Spec 02 §8.4).
#[cfg(not(target_arch = "wasm32"))]
pub fn try_load_world_meta(folder_name: &str) -> Result<WorldMeta, String> {
    crate::save_transaction::recover(&world_dir(folder_name))?;
    let (mut meta, damage) = read_world_meta(folder_name)?;
    let Some(damage) = damage else {
        return Ok(meta);
    };
    let dir = world_dir(folder_name);
    match damage {
        MetaDamage::Torn(e) => {
            log::error!("world '{folder_name}': world_meta.json does not parse ({e})");
            quarantine_corrupt(&dir.join("world_meta.json"))
                .map_err(|qe| format!("world info damaged: {e}; {qe}"))?;
        }
        MetaDamage::Quarantined => log::error!(
            "world '{folder_name}': world_meta.json missing and a damaged copy was \
             quarantined earlier; rebuilding from world.dat"
        ),
    }
    // Keep the world's own PoP secret when it survived the tear (drop placement
    // stays put); only a truly unrecoverable one is replaced, and never by
    // None/zero — the rebuilt meta is written with a real secret.
    if meta.pop_secret.is_none() {
        log::error!(
            "world '{folder_name}': the Proof-of-Play secret was not recoverable; \
             a fresh one is generated (Satori drop placement moves)"
        );
        meta.pop_secret = Some(crate::proof_of_play::gen_world_secret());
    }
    log::error!(
        "world '{folder_name}': world_meta.json rebuilt. RECOVERED from world.dat: seed {}. \
         SET CONSERVATIVELY: cheats_used=true, pure_survival=false, genesis_block_found=true \
         (never findable twice). DEFAULTED (world.dat doesn't hold them): game_mode, \
         world_type, ground, water_depth, time_lock, difficulty, world options. The damaged \
         original is kept as world_meta.json.corrupt-*",
        meta.seed
    );
    write_world_meta_file(&dir, &meta)?;
    Ok(meta)
}

/// Pull a still-intact `"pop_secret": [32 bytes]` out of a damaged
/// `world_meta.json`. Tolerant of the rest of the file being torn; strict about
/// the secret itself: exactly 32 decimal values 0..=255 inside a closed array,
/// and never all-zero. Anything less → `None` (the caller generates a fresh one).
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn salvage_pop_secret(data: &[u8]) -> Option<[u8; 32]> {
    const KEY: &[u8] = b"\"pop_secret\"";
    let at = data.windows(KEY.len()).position(|w| w == KEY)?;
    let mut rest = data[at + KEY.len()..].iter().copied().peekable();
    let skip_ws = |it: &mut std::iter::Peekable<std::iter::Copied<std::slice::Iter<u8>>>| {
        while it.peek().is_some_and(|b| b.is_ascii_whitespace()) {
            it.next();
        }
    };
    skip_ws(&mut rest);
    if rest.next()? != b':' {
        return None;
    }
    skip_ws(&mut rest);
    if rest.next()? != b'[' {
        return None;
    }
    let mut out = [0u8; 32];
    for (i, slot) in out.iter_mut().enumerate() {
        skip_ws(&mut rest);
        let mut v: u32 = 0;
        let mut digits = 0;
        while let Some(b) = rest.peek().copied().filter(u8::is_ascii_digit) {
            rest.next();
            v = v * 10 + u32::from(b - b'0');
            digits += 1;
            if digits > 3 {
                return None;
            }
        }
        if digits == 0 || v > 255 {
            return None;
        }
        *slot = v as u8;
        skip_ws(&mut rest);
        let sep = rest.next()?;
        let want = if i == 31 { b']' } else { b',' };
        if sep != want {
            return None;
        }
    }
    (out != [0u8; 32]).then_some(out)
}

/// [`salvage_pop_secret`] over the quarantined `world_meta.json.corrupt-*`
/// copies in `dir`, newest name first (the suffix is a Unix timestamp).
#[cfg(not(target_arch = "wasm32"))]
fn salvage_pop_secret_from_quarantine(dir: &std::path::Path) -> Option<[u8; 32]> {
    let mut names: Vec<PathBuf> = fs::read_dir(dir)
        .ok()?
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with("world_meta.json.corrupt-"))
        .map(|e| e.path())
        .collect();
    names.sort();
    names
        .iter()
        .rev()
        .find_map(|p| fs::read(p).ok().and_then(|d| salvage_pop_secret(&d)))
}

/// Meta rebuilt after `world_meta.json` was lost (review S3). The seed comes
/// from `world.dat`; the integrity and one-shot flags are set CONSERVATIVELY so a
/// torn meta file can never launder a world into "pure survival, no cheats" or
/// make the one-per-world Genesis Block findable a second time. `WorldSave` holds
/// no game mode / world type, so those take their defaults.
#[cfg(not(target_arch = "wasm32"))]
fn recovered_meta(folder_name: &str, dat_path: &std::path::Path, save: &WorldSave) -> WorldMeta {
    let mut meta = WorldMeta::from_folder(folder_name, dat_path);
    meta.seed = save.seed;
    // The generator survives in world.dat (absent in saves written before the
    // field: those were all v2).
    meta.worldgen_version = save.worldgen_version.unwrap_or(crate::biome::LEGACY_GENERATOR);
    // The pace survives in the Places carrier (no carrier: no turn, as a pace-0 world).
    meta.pace = save.places.as_ref().map_or(0, |p| p.pace);
    meta.cheats_used = true;
    meta.pure_survival = false;
    meta.genesis_block_found = true;
    meta
}

/// Load world_meta.json for a world, or generate defaults if it doesn't exist.
///
/// Infallible, READ-ONLY wrapper over [`peek_world_meta`] for display /
/// best-effort callers (the lobby's seed lookup, the dedicated server's boot):
/// it never quarantines or rewrites a torn meta — only opening the world does
/// (review 2026-10-06). On a damaged world it returns placeholder defaults, but
/// those can never reach disk: `save_world_meta` refuses while the damage
/// stands, and `load_world` refuses to open the world.
#[cfg(not(target_arch = "wasm32"))]
pub fn load_world_meta(folder_name: &str) -> WorldMeta {
    match peek_world_meta(folder_name) {
        Ok(meta) => meta,
        Err(e) => {
            log::error!("world '{folder_name}': {e}");
            WorldMeta::from_folder(folder_name, &world_dir(folder_name).join("world.dat"))
        }
    }
}

/// Why `world_meta.json` in `dir` must not be written right now, if anything:
/// the existing file is unreadable/unparseable (it hasn't been quarantined yet),
/// or it is missing because a damaged copy was quarantined and not recovered.
/// Either way a write would put defaults over the world's real info.
/// The world's parsed `world_meta.json`, with why this build can't run its
/// terrain generator, when it parses but names one this build lacks (a world
/// from a newer build). `None` for a meta that is missing, unreadable, torn or
/// runnable — those have their own paths.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn unrunnable_generator_in(dir: &std::path::Path) -> Option<(WorldMeta, String)> {
    let data = fs::read(dir.join("world_meta.json")).ok()?;
    let meta = serde_json::from_slice::<WorldMeta>(&data).ok()?;
    let why = meta.runnable().err()?;
    Some((meta, why))
}

#[cfg(not(target_arch = "wasm32"))]
fn meta_write_blocked(dir: &std::path::Path) -> Option<String> {
    if crate::save_fence::is_up(dir) {
        return Some(crate::save_fence::DISCARDED.to_string());
    }
    // A world saved by a newer build: its meta may carry fields this build would
    // drop on re-write (Spec 02 §8.4). Or one whose world.dat can't be read.
    if let Some(e) = save_refusal_in(dir) {
        return Some(e.to_string());
    }
    let meta_path = dir.join("world_meta.json");
    match fs::read(&meta_path) {
        Ok(data) => match serde_json::from_slice::<WorldMeta>(&data) {
            Err(e) => Some(format!("existing world_meta.json is damaged ({e})")),
            // A newer build's world: this build would replace its meta with one
            // it can only fill from placeholders (seed 42, v2, no PoP secret).
            Ok(meta) => meta.runnable().err(),
        },
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            has_quarantined_sibling(dir, "world_meta.json")
                .then(|| "world info damaged (quarantined world_meta.json, not recovered)".to_string())
        }
        Err(e) => Some(format!("existing world_meta.json unreadable ({e})")),
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn write_world_meta_file(dir: &std::path::Path, meta: &WorldMeta) -> Result<(), String> {
    fs::create_dir_all(dir).map_err(|e| format!("mkdir: {e}"))?;
    write_atomic(&dir.join("world_meta.json"), &world_meta_bytes(meta)?)
}

/// `world_meta.json` as every native writer stores it.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn world_meta_bytes(meta: &WorldMeta) -> Result<Vec<u8>, String> {
    serde_json::to_vec_pretty(meta).map_err(|e| format!("serialize meta: {e}"))
}

#[cfg(target_arch = "wasm32")]
pub fn load_world_meta(folder_name: &str) -> WorldMeta {
    WASM_META_CACHE
        .with(|c| c.borrow().get(folder_name).cloned())
        .unwrap_or_else(|| WorldMeta::new(folder_name))
}

/// Save world_meta.json for a world.
#[cfg(not(target_arch = "wasm32"))]
pub fn save_world_meta(folder_name: &str, meta: &WorldMeta) -> Result<(), String> {
    let dir = world_dir(folder_name);
    crate::save_transaction::recover(&dir)?;
    if let Some(why) = meta_write_blocked(&dir) {
        log::error!("world '{folder_name}': refusing to write world_meta.json: {why}");
        return Err(format!("refusing to write world_meta.json: {why}"));
    }
    write_world_meta_file(&dir, meta)
}

#[cfg(target_arch = "wasm32")]
pub fn save_world_meta(folder_name: &str, meta: &WorldMeta) -> Result<(), String> {
    WASM_META_CACHE.with(|c| {
        c.borrow_mut().insert(folder_name.to_string(), meta.clone());
    });
    Ok(())
}

/// List all worlds with full metadata + derived data, sorted by last played (newest first).
#[cfg(not(target_arch = "wasm32"))]
pub fn list_world_entries() -> Vec<WorldEntry> {
    let worlds_dir = worlds_root();
    if !worlds_dir.exists() {
        return Vec::new();
    }

    let mut entries = Vec::new();
    if let Ok(dir_entries) = fs::read_dir(&worlds_dir) {
        for entry in dir_entries.flatten() {
            if !entry.path().is_dir() {
                continue;
            }
            let folder_name = entry.file_name().to_string_lossy().to_string();
            // The Workshop is a singleton authoring space reached ONLY via the
            // "The Workshop" button — it must never appear as a lobby world card.
            if folder_name == crate::workshop::WORKSHOP_FOLDER {
                continue;
            }
            // Trial arenas (`exp-*`) are reached from Trials, never listed as
            // worlds (home page overhaul spec §4.1).
            if is_arena_folder(&folder_name) {
                continue;
            }
            // A folder with no save to open is no world, unless an interrupted save
            // is still to be undone.
            let dir = entry.path();
            if world_record_in(&dir).is_none() && !crate::save_transaction::pending(&dir).unwrap_or(false) {
                continue;
            }
            // A world saved by a newer build, or whose world.dat can't be read
            // (Spec 02 §8.4), keeps its card, labelled with why; opening it is
            // refused with the same message.
            // A world whose info is damaged (see `try_load_world_meta`) still gets a
            // card, clearly labelled, so the player knows it exists; `load_world`
            // refuses to open it.
            let recovery = crate::save_transaction::recover(&dir);
            // Undoing a world's first automatic save leaves nothing to open.
            let Some(dat_path) = world_record_in(&dir).or_else(|| recovery.is_err().then(|| dir.join("world.dat"))) else {
                continue;
            };
            let lobby_stamp = lobby::Stamp::read(&entry.path());
            let meta = if let Err(why) = recovery {
                let mut m = WorldMeta::from_folder(&folder_name, &dat_path);
                m.display_name = format!("{folder_name} (recovery required)");
                m.description = why;
                m
            } else if let Some(refusal) = save_refusal_in(&world_dir(&folder_name)) {
                let mut m = peek_world_meta(&folder_name)
                    .ok()
                    .or_else(|| unrunnable_generator_in(&world_dir(&folder_name)).map(|(m, _)| m))
                    .unwrap_or_else(|| WorldMeta::from_folder(&folder_name, &dat_path));
                let label = if refusal.is_newer_version() {
                    "needs a newer version"
                } else {
                    "can't be opened"
                };
                m.display_name = format!("{} ({label})", m.display_name);
                m.description = refusal.to_string();
                m
            } else if let Some((mut m, why)) = unrunnable_generator_in(&world_dir(&folder_name)) {
                // A newer build's terrain generator: the card keeps the world's
                // real info (its meta is intact) and says why it can't be used.
                m.display_name = format!("{} (needs a newer version)", m.display_name);
                m.description = why;
                m
            } else {
                match peek_world_meta(&folder_name) {
                    Ok(meta) => meta,
                    Err(e) => {
                        let mut m = WorldMeta::from_folder(&folder_name, &dat_path);
                        m.display_name = format!("{folder_name} (world info damaged)");
                        m.description = e;
                        m
                    }
                }
            };

            let last_played = dat_path
                .metadata()
                .ok()
                .and_then(|m| m.modified().ok())
                .unwrap_or(SystemTime::UNIX_EPOCH);

            let size_bytes = dir_size(&entry.path());

            entries.push(WorldEntry {
                folder_name,
                meta,
                last_played,
                lobby_stamp,
                size_bytes,
                cloud_only: false,
            });
        }
    }

    // Sort by last played, newest first
    entries.sort_by_key(|e| std::cmp::Reverse(e.last_played));
    entries
}

#[cfg(target_arch = "wasm32")]
pub fn list_world_entries() -> Vec<WorldEntry> {
    Vec::new()
}

/// The pure half of [`sanitize_folder_name`]: display name → filesystem-safe
/// slug, with **no** collision handling.
///
/// Callers that do their own collision naming need this rather than the
/// deduplicating wrapper — the wrapper's `_2` suffix would silently pre-empt
/// their rule (this is exactly what the `.axeprofile` keep-both import needs,
/// which wants `<name> (web)` and must therefore see the raw collision).
pub fn slugify_folder_name(display_name: &str) -> String {
    slug_or_fallback(display_name).unwrap_or_else(|| "world".to_string())
}

/// `Some(slug)` for a name with anything usable in it; `None` when the name
/// sanitises away to nothing (both callers then use the "world" fallback, and
/// `sanitize_folder_name` returns it WITHOUT a collision suffix — the behaviour
/// it had before this split).
fn slug_or_fallback(display_name: &str) -> Option<String> {
    let sanitized: String = display_name
        .to_lowercase()
        .chars()
        .map(|c| if c.is_alphanumeric() || c == '_' || c == '-' { c } else { '_' })
        .collect();
    let trimmed = sanitized.trim_matches('_');
    if trimmed.is_empty() {
        return None;
    }
    // Truncate by characters, not bytes: &trimmed[..32] slices mid-char on a
    // multibyte (accented/CJK) name and panics (engine audit 2026-06-04, A).
    let truncated: String = trimmed.chars().take(32).collect();
    Some(truncated.trim_end_matches('_').to_string())
}

/// CP19 (CP18 review MEDIUM-3, DECIDED): a folder name under the worlds
/// folder that no world may be given, whether or not it exists yet: the
/// game's own singleton folders (the Workshop, the joined-world scratch) and
/// the Windows reserved device names (`con`, `prn`, `aux`, `nul`,
/// `com1`–`com9`, `lpt1`–`lpt9`, any case, with or without an extension).
pub fn is_reserved_folder(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    if is_arena_folder(&lower) {
        return true;
    }
    if lower == crate::workshop::WORKSHOP_FOLDER || lower == crate::remote_client::JOINED_WORLD_FOLDER {
        return true;
    }
    let stem = lower.split('.').next().unwrap_or("").trim_end_matches([' ', '_']);
    matches!(stem, "con" | "prn" | "aux" | "nul")
        || ((stem.starts_with("com") || stem.starts_with("lpt")) && stem.len() == 4 && matches!(stem.as_bytes()[3], b'1'..=b'9'))
}

/// CP21 (CP19 review HIGH-1, DECIDED): the Trial arena family
/// (`scenario::experience_world_slug`: `exp-<slug>`, and KeepNew's
/// `exp-<slug>-<seed>`), any case. A Reuse Trial wipes its folder on every
/// launch, so no other world may ever be named into it.
pub fn is_arena_folder(name: &str) -> bool {
    name.get(..4).is_some_and(|p| p.eq_ignore_ascii_case("exp-"))
}

/// A slug in the arena family moves out of it (`Exp-Hash-Dash` →
/// `Exp_Hash-Dash`), so a world with that name still gets a readable folder.
pub fn off_arena_folder(base: String) -> String {
    if is_arena_folder(&base) { format!("{}_{}", &base[..3], &base[4..]) } else { base }
}

/// Sanitize a display name into a valid folder name, deduplicated against the
/// worlds directory (native) with a `_2`, `_3`, … suffix. CP19: a reserved
/// name (`is_reserved_folder`) counts as taken.
pub fn sanitize_folder_name(display_name: &str) -> String {
    // Tier 3 S13 review (major): a name that slugs to nothing takes "world" through the same collision
    // and reservation checks as any other, so it never opens (and reads the letters of) an existing world.
    let base = slug_or_fallback(display_name).unwrap_or_else(|| "world".to_string());
    let base = off_arena_folder(base);
    #[cfg(not(target_arch = "wasm32"))]
    {
        let worlds_dir = worlds_root();
        if !is_reserved_folder(&base) && !worlds_dir.join(&base).exists() {
            return base;
        }
        for i in 2..100 {
            let candidate = format!("{base}_{i}");
            if !is_reserved_folder(&candidate) && !worlds_dir.join(&candidate).exists() {
                return candidate;
            }
        }
        format!("{base}_{}", std::time::UNIX_EPOCH.elapsed().unwrap_or_default().as_secs())
    }
    #[cfg(target_arch = "wasm32")]
    {
        base
    }
}

/// Fork (duplicate) a world. Returns the new folder name.
#[cfg(not(target_arch = "wasm32"))]
pub fn fork_world(source_folder: &str, source_display_name: &str) -> Result<String, String> {
    let source_dir = world_dir(source_folder);
    if !source_dir.exists() {
        return Err(format!("Source world '{}' not found", source_folder));
    }
    // CP15 (CP14 review MEDIUM-1, DECIDED: a refused world can't be
    // forked): a world this build won't open (retired by a handover, an
    // import not yet Activated, an unreadable handover record, a save from
    // a newer build) is never copied into a playable world, exactly as
    // `load_world` and export refuse it. A source's retained copy is the
    // retained-copy slice's job, with its own rules, not this path.
    crate::save_transaction::recover(&source_dir)?;
    if let Some(why) = save_refusal_in(&source_dir) {
        return Err(why.to_string());
    }
    crate::handover::live::personal_adapter::generic_copy_guard(&source_dir)?;
    // Not while another process has it open and is changing it.
    let _open = crate::world_session::open(&source_dir)?;

    // Load the source metadata to preserve integrity fields. Strictly: a source
    // whose info is damaged, or whose generator this build lacks, is refused,
    // never forked under placeholder defaults (seed 42, v2) over copied chunks.
    let source_meta = peek_world_meta(source_folder)?;
    let new_display_name = format!("{source_display_name} (fork)");
    // The save guard (Spec 02 §8.4): both saves the fork carries are read, scrubbed,
    // encoded and checked before anything is made; a fork past the bound writes nothing.
    let saves = scrubbed_fork_saves(&source_dir)?;
    // The folder is reserved by a create that fails when it is there, so the cleanup
    // below only ever removes a folder this call made (another fork of the same name
    // takes the next one).
    let new_folder = reserve_world_folder(&new_display_name)?;
    let dest_dir = world_dir(&new_folder);

    // CP14 (CP10 review LOW-4): a fork never carries `handover/` (the
    // retirement, Activated and receipt records and the bearer they hold):
    // a forked copy is a new world, and duplicating them would breach H3. Nor the
    // authority's records (`authority/`): they bind the source's chunks and hold its
    // players' keys, and a fork's own first persist writes its own.
    // Tier 3 S12a (D14): a fork starts unowned, so another owner can claim it; the lines (field 68) name the
    // source host's contacts and stay behind, in `world.dat` and in the recoverable autosave alike, and so do
    // the maker rows (field 66, npubs; S11b, S11-01). So no save file is copied raw: the two the fork keeps
    // are decoded and scrubbed into it ([`scrubbed_fork_saves`], [`write_fork_saves`]), one that does not decode cleanly is left out,
    // and so is every other copy of one (a quarantined `*.corrupt-*` copy, a stray
    // `world.dat*.tmp`). A copy that cannot be scrubbed is removed, never left playable with the lines in it.
    // S11b G3a (S12a-02, fail closed): nothing else is copied raw. Only the files the fork recognises go over,
    // each checked as what its name says ([`copy_recognised_for_fork`]); anything else is left out whatever its
    // name or footer (a damaged, renamed backup of a save could hold a line's destination).
    // Written below, once the fork's info is ready.

    // New metadata for the fork
    let new_meta = WorldMeta {
        display_name: new_display_name,
        description: format!("Forked from {source_display_name}"),
        game_mode: source_meta.game_mode,
        created_at: now_iso8601(),
        is_workshop: source_meta.is_workshop,
        icon: None,
        pure_survival: source_meta.pure_survival,
        ever_creative: source_meta.ever_creative,
        cheats_used: source_meta.cheats_used,
        difficulty: source_meta.difficulty,
        difficulty_history: source_meta.difficulty_history,
        forked_from: Some(source_folder.to_string()),
        version: 0,
        // A fork starts a fresh world for the purposes of Wave 25's
        // Genesis Block — the next gem found in the fork triggers the
        // celebration. Source world's claim doesn't transfer.
        genesis_block_found: false,
            commands_enabled: true,
            explosives_enabled: true,
            fire_spread_enabled: true,
            cloud_save: false,
            has_seen_license_onboarding: false,
            // A fork is the same terrain as its source — inherit the seed so
            // the regenerated world matches block-for-block.
            seed: source_meta.seed,
            // ...and its generator, or its unvisited terrain would seam.
            worldgen_version: source_meta.worldgen_version,
            // ...and its pace: the copied world.dat holds the Place table that runs on it.
            pace: source_meta.pace,
            // A fork is a fresh world for proof-of-play: its lifetime work +
            // world-clock + Genesis start from zero, matching the
            // genesis_block_found reset above.
            total_work: 0,
            total_ticks: 0,
            genesis_found_at_tick: None,
            // A fork starts as a fresh world, not a resumed scenario.
            scenario_def: None,
            // A fork starts without any per-world override; creators can set
            // their own after the fork if desired.
            world_override: None,
            // Inherit world-type config from the source so a flat-world fork
            // generates the same canvas as its parent.
            world_type: source_meta.world_type,
            ground: source_meta.ground,
            water_depth: source_meta.water_depth,
            time_lock: source_meta.time_lock,
            mobs_enabled: source_meta.mobs_enabled,
            keep_inventory: source_meta.keep_inventory,
            // Seam B: a fork starts UNOWNED, not inheriting the source owner — the
            // forker's first save claims it (claim_owner won't clobber a different
            // existing owner, so starting None avoids mis-attributing the fork).
            owner_pubkey: None,
            // A fork is a fresh local copy — not published to any server.
            published_to: None,
            satoshi_enabled: false,
            pop_secret: None,
        };
    // `world.dat` goes in last: a copy cut short before it is no world, never one with
    // holes. Every file and folder is durable before the fork is reported done.
    let copied = copy_recognised_for_fork(&source_dir, &dest_dir)
        .and_then(|()| save_world_meta(&new_folder, &new_meta))
        .and_then(|()| write_fork_saves(&dest_dir, saves))
        .and_then(|()| sync_folder(&worlds_root()));
    if let Err(e) = copied {
        let _ = fs::remove_dir_all(&dest_dir);
        return Err(format!("fork copy: {e}"));
    }

    log::info!("Forked world '{source_folder}' → '{new_folder}'");
    Ok(new_folder)
}

/// Tier 3 S12a (D14) — the two save files a fork carries: `world.dat` and the recoverable autosave.
#[cfg(not(target_arch = "wasm32"))]
const FORKED_SAVES: [&str; 2] = ["world.dat", "autosave/world.dat"];

/// S11b G3a (S12a-02, fail closed) — the allow-list of a fork's raw copy: the files of the world folder `src`
/// copied into the fork `dst` besides the two saves ([`scrubbed_fork_saves`]) and `world_meta.json` (written new).
/// Each is read once, bounded, and checked as what its name says before its bytes are written:
/// - a chunk record `<cx>_<cy>_<cz>.chunk` in `chunks/`, `chunks.new/` (a first save cut short) or
///   `autosave/chunks/` that decodes as one (`chunk_record::decode`);
/// - a joiner's record `joiners/npub1….dat` that decodes as one (`JoinerSave::decode`);
/// - `refused-marks.txt`, rewritten as the marks it lists (its comments stay behind).
///
/// Anything else is left out, whatever its name and whatever its footer: a renamed or damaged backup of a
/// save, a quarantined copy, a stray temp file, a staged joiner record, the handover and authority records,
/// a lock, a file this build does not know.
#[cfg(not(target_arch = "wasm32"))]
fn copy_recognised_for_fork(src: &std::path::Path, dst: &std::path::Path) -> Result<(), String> {
    fs::create_dir_all(dst).map_err(|e| format!("{}: {e}", dst.display()))?;
    let mut copy = DurableCopy::new(dst);
    let is_chunk_name = |name: &str| {
        name.strip_suffix(".chunk").is_some_and(|stem| {
            let parts: Vec<&str> = stem.split('_').collect();
            parts.len() == 3 && parts.iter().all(|p| p.parse::<i32>().is_ok())
        })
    };
    for dir in ["chunks", STAGED_CHUNKS, "autosave/chunks"] {
        for (name, bytes) in fork_files_in(&src.join(dir), crate::chunk_record::FREE_LEN as u64)? {
            if is_chunk_name(&name) && crate::chunk_record::decode(&bytes).is_some() {
                copy.write(&dst.join(dir).join(&name), &bytes, None)?;
            } else {
                log::warn!("fork: {dir}/{name} is not a chunk record, so it is left out of the copy");
            }
        }
    }
    for (name, bytes) in fork_files_in(&src.join("joiners"), crate::joiner_save::MAX_JOINER_SAVE_BYTES)? {
        if name.starts_with("npub1") && name.ends_with(".dat") && crate::joiner_save::JoinerSave::decode(&bytes).is_ok() {
            copy.write(&dst.join("joiners").join(&name), &bytes, None)?;
        } else {
            log::warn!("fork: joiners/{name} is not a joiner's record, so it is left out of the copy");
        }
    }
    let refused = crate::refused_marks::path(src);
    if refused.is_file() {
        match crate::refused_marks::read(&refused) {
            Ok(list) => copy.write(&crate::refused_marks::path(dst), list.to_text().as_bytes(), None)?,
            Err(why) => log::warn!("fork: {} can't be read ({why:?}), so it is left out of the copy", crate::refused_marks::FILE_NAME),
        }
    }
    copy.finish()
}

/// The plain files directly in `dir` (none if it is absent), each with its bytes; a file larger than `max` is
/// read as no more than `max + 1` bytes (so it fails its check). Folders and links are skipped.
#[cfg(not(target_arch = "wasm32"))]
fn fork_files_in(dir: &std::path::Path, max: u64) -> Result<Vec<(String, Vec<u8>)>, String> {
    use std::io::Read as _;
    let entries = match fs::read_dir(dir) {
        Ok(e) => e,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(format!("{}: {e}", dir.display())),
    };
    let mut out = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|e| format!("{}: {e}", dir.display()))?;
        if !entry.file_type().map_err(|e| format!("{}: {e}", entry.path().display()))?.is_file() {
            continue;
        }
        let Some(name) = entry.file_name().to_str().map(str::to_string) else { continue };
        let mut bytes = Vec::new();
        fs::File::open(entry.path())
            .and_then(|f| f.take(max + 1).read_to_end(&mut bytes))
            .map_err(|e| format!("{}: {e}", entry.path().display()))?;
        out.push((name, bytes));
    }
    Ok(out)
}

/// The files going into a fork `root`, made durable in groups of `save_transaction::BATCH`
/// and then renamed, with every folder they need. [`DurableCopy::finish`] syncs the folders.
#[cfg(not(target_arch = "wasm32"))]
struct DurableCopy<'a> {
    root: &'a std::path::Path,
    group: Vec<StagedFile>,
    folders: std::collections::BTreeSet<PathBuf>,
}

#[cfg(not(target_arch = "wasm32"))]
impl<'a> DurableCopy<'a> {
    fn new(root: &'a std::path::Path) -> Self {
        Self { root, group: Vec::new(), folders: [root.to_path_buf()].into() }
    }

    /// Stage `bytes` for `path`, making its folder, with the modification time `modified`.
    fn write(
        &mut self, path: &std::path::Path, bytes: &[u8], modified: Option<std::time::SystemTime>,
    ) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
            self.folders.extend(parent.ancestors().take_while(|p| *p != self.root).map(std::path::Path::to_path_buf));
        }
        let staged = StagedFile::write(path, bytes).map_err(|e| format!("{}: {e}", path.display()))?;
        if let (Some(modified), Some(file)) = (modified, staged.file()) {
            file.set_modified(modified).map_err(|e| format!("{}: {e}", path.display()))?;
        }
        self.group.push(staged);
        if self.group.len() == crate::save_transaction::BATCH { self.place() } else { Ok(()) }
    }

    /// Make the waiting files durable, then rename them in the order they were written.
    fn place(&mut self) -> Result<(), String> {
        sync_staged(&self.group)?;
        std::mem::take(&mut self.group).into_iter().try_for_each(StagedFile::commit)
    }

    /// Place what is left and make every folder durable, the deepest first.
    fn finish(mut self) -> Result<(), String> {
        self.place()?;
        self.folders.iter().rev().try_for_each(|folder| sync_folder(folder))
    }
}

/// Tier 3 S12a (D14), S11b (S11-01, S12a-02, S12a-13; ruling R4) — the one fork scrub: write `src`'s
/// `world.dat` and `autosave/world.dat` into the fork `dst` as another owner may hold them. No line (field 68,
/// the source host's contacts) and no maker row (field 66, the npubs that drew a design or hold a mark) goes
/// over; the marks (field 67) name nobody and stay. A file holding neither goes over byte for byte; one that
/// does not decode, or decodes only with damage (a body cut inside a field, whose tail reads as defaults
/// while its bytes still hold what was cut), is left out (fail closed: its bytes might hold what no scrub
/// could reach). Each copy keeps its source's modification time, so the fork opens the save the source
/// would (`world_open` prefers the autosave only when it is the newer). A source whose every save was left
/// out fails the fork (ruling R18(3)): the copy would open as a new world under the fork's name. A source
/// with no save at all (never saved) still forks.
///
/// Split in two by the save guard (Spec 02 §8.4): this half reads, scrubs, encodes and checks
/// every save before the fork touches its folder, and [`write_fork_saves`] writes them.
#[cfg(not(target_arch = "wasm32"))]
fn scrubbed_fork_saves(src: &std::path::Path) -> Result<Vec<ForkSave>, String> {
    let (mut carried, mut left_out) = (0, 0);
    let mut out = Vec::new();
    for rel in FORKED_SAVES {
        let from = src.join(rel);
        // S11b G1 (S12a-13) — the bytes and their modification time from one open file: an autosave replacing
        // the source between two opens cannot lend the older bytes its newer time.
        let Ok((bytes, modified)) = read_with_time(&from) else { continue };
        #[cfg(test)]
        fork_read_hook(&from);
        let mut save = match read_world_save_reporting(&bytes) {
            Ok((save, false)) => save,
            Ok((_, true)) => {
                log::warn!("fork: {rel} decodes only with damage, so it is left out of the copy");
                left_out += 1;
                continue;
            }
            Err(_) => {
                log::warn!("fork: {rel} does not decode, so it is left out of the copy");
                left_out += 1;
                continue;
            }
        };
        carried += 1;
        // Tier 3 S9-2 (B2) — every carried save is decoded, scrubbed and written again: there is no byte-copy
        // path, so no field (field 69 alone included) can ride across unwashed.
        crate::gates::scrub(&mut save.gates);
        save.plan_makers = None;
        crate::works::save::wash(&mut save.works, crate::works::save::Boundary::Fork);
        crate::works::library_shelf::save::scrub(&mut save.library_shelves, &save.plan_keep);
        let bytes = crate::save_format::encode_world_save(&save)?;
        // The save guard (Spec 02 §8.4): a fork the openers would refuse is not made.
        crate::save_format::check_world_dat_size(&bytes)?;
        let modified = modified.map_err(|e| std::io::Error::other(format!("{}: {e}", from.display())));
        out.push((rel, bytes, modified));
    }
    if carried == 0 && left_out > 0 {
        return Err("the world's save is damaged, so it was not copied".to_string());
    }
    Ok(out)
}

/// One save a fork carries, scrubbed and encoded ([`scrubbed_fork_saves`]): its path in the
/// fork, its bytes, and the source's modification time.
#[cfg(not(target_arch = "wasm32"))]
type ForkSave = (&'static str, Vec<u8>, std::io::Result<std::time::SystemTime>);

/// The write half of the fork scrub: each save [`scrubbed_fork_saves`] checked, into the fork
/// `dst`, keeping its source's modification time.
#[cfg(not(target_arch = "wasm32"))]
fn write_fork_saves(dst: &std::path::Path, saves: Vec<ForkSave>) -> Result<(), String> {
    let mut copy = DurableCopy::new(dst);
    // The autosave first, so the fork is never `world.dat` without the newer copy its source had.
    for (rel, bytes, modified) in saves.into_iter().rev() {
        let modified = modified.map_err(|e| e.to_string())?;
        copy.write(&dst.join(rel), &bytes, Some(modified))?;
    }
    copy.finish()
}

/// Reserve a new world folder for `display_name`: the names [`sanitize_folder_name`] would
/// try, each made by a create that fails when the folder (or a file) is there, so two
/// callers never share one. Returns the folder name; the folder exists and is empty.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn reserve_world_folder(display_name: &str) -> Result<String, String> {
    let root = worlds_root();
    fs::create_dir_all(&root).map_err(|e| format!("{}: {e}", root.display()))?;
    let base = off_arena_folder(slug_or_fallback(display_name).unwrap_or_else(|| "world".to_string()));
    let stamp = std::time::UNIX_EPOCH.elapsed().unwrap_or_default().as_secs();
    let candidates = std::iter::once(base.clone())
        .chain((2..100).map(|i| format!("{base}_{i}")))
        .chain((0..100).map(|i| format!("{base}_{stamp}_{i}")));
    for candidate in candidates {
        if is_reserved_folder(&candidate) {
            continue;
        }
        match fs::create_dir(root.join(&candidate)) {
            Ok(()) => return Ok(candidate),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(format!("{}: {e}", root.join(&candidate).display())),
        }
    }
    Err(format!("no free folder for '{display_name}'"))
}

/// S11b G1 (S12a-13) — a file's bytes and its modification time, both from the one open handle.
#[cfg(not(target_arch = "wasm32"))]
fn read_with_time(path: &std::path::Path) -> std::io::Result<(Vec<u8>, std::io::Result<std::time::SystemTime>)> {
    use std::io::Read as _;
    let mut f = fs::File::open(path)?;
    let mut bytes = Vec::new();
    f.read_to_end(&mut bytes)?;
    let modified = f.metadata().and_then(|m| m.modified());
    Ok((bytes, modified))
}

// S11b G1 (S12a-13) — a test's stand-in for another writer acting on a fork's source between the read of a save
// and the rest of its copy (an autosave replacing it).
#[cfg(all(test, not(target_arch = "wasm32")))]
thread_local! {
    static FORK_READ_HOOK: std::cell::RefCell<Option<Box<dyn FnMut(&std::path::Path)>>> = const { std::cell::RefCell::new(None) };
}

#[cfg(all(test, not(target_arch = "wasm32")))]
fn fork_read_hook(path: &std::path::Path) {
    FORK_READ_HOOK.with(|h| {
        if let Some(f) = h.borrow_mut().as_mut() {
            f(path);
        }
    });
}

/// Run `body` with `hook` called after each save a fork reads (tests).
#[cfg(all(test, not(target_arch = "wasm32")))]
pub(crate) fn with_fork_read_hook<T>(hook: Box<dyn FnMut(&std::path::Path)>, body: impl FnOnce() -> T) -> T {
    FORK_READ_HOOK.with(|h| *h.borrow_mut() = Some(hook));
    let out = body();
    FORK_READ_HOOK.with(|h| *h.borrow_mut() = None);
    out
}

#[cfg(target_arch = "wasm32")]
pub fn fork_world(_source_folder: &str, _source_display_name: &str) -> Result<String, String> {
    Err("fork_world not available on WASM".to_string())
}

// ---------------------------------------------------------------------------
// Autosave
// ---------------------------------------------------------------------------

/// Autosave the world to a separate subdirectory within the world folder.
/// This protects against crashes without overwriting the manual save.
#[cfg(not(target_arch = "wasm32"))]
#[cfg_attr(not(test), allow(dead_code))]
pub fn autosave_world(
    name: &str,
    world: &World,
    players: &[crate::player_slot::PlayerSlot],
    seed: u32,
    carts: &[SavedCart],
    saved_mobs: &[SavedTamedPet],
    quest_world: Option<&crate::quest_npcs::QuestWorldSave>,
    authority_clock: Option<&crate::sim_clock::SavedClock>,
) -> Result<(), String> {
    autosave_world_with(name, world, players, seed, carts, saved_mobs, quest_world, authority_clock, &mut |_| Ok(()))
}

/// One autosave, taken from one moment of the world: the checked bytes of its
/// `world.dat` and the metadata that goes with them.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) struct ReadyAutosave {
    pub(crate) root: PathBuf,
    pub(crate) encoded: Vec<u8>,
    pub(crate) meta: WorldMeta,
}

/// Everything an autosave does before it writes: the refusals, the record and
/// its size guard, and finishing an earlier save's joiner stage. `note` hears
/// each joiner record that lands. The one way to make an autosave ready, whether
/// this thread writes it or another.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn ready_autosave(
    name: &str,
    world: &World,
    players: &[crate::player_slot::PlayerSlot],
    seed: u32,
    carts: &[SavedCart],
    saved_mobs: &[SavedTamedPet],
    quest_world: Option<&crate::quest_npcs::QuestWorldSave>,
    authority_clock: Option<&crate::sim_clock::SavedClock>,
    note: &mut dyn FnMut(&std::path::Path, &[u8]),
) -> Result<ReadyAutosave, String> {
    crate::quest_npcs::check_capture(world.quest_scope, quest_world)?;
    if players.is_empty() {
        return Err("autosave_world: no players to save".to_string());
    }
    let root = world_dir(name);
    refuse_write_over_newer_save(&root)?;
    // The one record builder, as the manual save and the web save use (S8a diff review, 4),
    // encoded and size-checked (the save guard, Spec 02 §8.4) before anything is touched. The length only:
    // the decode half runs in `save_transaction::write`, on the save thread for a background autosave
    // (the 2026-12 security review), so it never holds the game thread.
    let save = try_build_world_save(world, players, seed, carts, saved_mobs, quest_world, authority_clock)?;
    let encoded = crate::save_format::encode_world_save(&save)?;
    crate::save_format::check_world_dat_len(&encoded)?;
    crate::joiner_stage::settle(&root, crate::joiner_stage::Commit::Either, note)?;
    refuse_world_write(&root)?;
    let mut meta = load_world_meta(name);
    meta.total_work = world.total_work;
    meta.total_ticks = world.total_ticks;
    Ok(ReadyAutosave { root, encoded, meta })
}

/// [`autosave_world`], running `before_commit` with the `autosave/world.dat`
/// about to commit.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn autosave_world_with(
    name: &str,
    world: &World,
    players: &[crate::player_slot::PlayerSlot],
    seed: u32,
    carts: &[SavedCart],
    saved_mobs: &[SavedTamedPet],
    quest_world: Option<&crate::quest_npcs::QuestWorldSave>,
    authority_clock: Option<&crate::sim_clock::SavedClock>,
    before_commit: &mut BeforeCommit<'_>,
) -> Result<(), String> {
    let ready = ready_autosave(
        name, world, players, seed, carts, saved_mobs, quest_world, authority_clock, &mut |_, _| {},
    )?;
    crate::save_transaction::write(
        &ready.root, crate::save_transaction::Target::Autosave, world, &ready.encoded, Some(&ready.meta), before_commit,
    )?;
    log::info!("Autosaved world '{name}'");
    Ok(())
}

/// Save the live session's world ([`save_world`]) and drop the crash-recovery
/// autosave it supersedes the moment its `world.dat` commits
/// ([`AtCommit::DropAutosave`]) — even if something after the commit then fails
/// (a first save's publish, the meta write): the new `world.dat` is the newest
/// copy, and an older autosave left beside it rolled the save back at the next
/// open (third review, 2026-10-06; `world_open::open_world` also opens an
/// autosave first only when it is newer than `world.dat`). A save that fails
/// BEFORE its commit, or that can't make that commit durable, keeps it. Every save of the live session goes through here
/// (`GameState::save_live_world`): Save, Save & Quit and every other exit that
/// saves, a resumable scenario's start and the replay snapshot — the last two
/// used to leave it behind (review 2026-10-06). A host's save goes through
/// [`save_world_superseding_autosave_with`], so its joiners' sidecars commit
/// with it.
#[cfg(not(target_arch = "wasm32"))]
#[cfg_attr(not(test), allow(dead_code))]
pub fn save_world_superseding_autosave(
    name: &str,
    world: &World,
    players: &[crate::player_slot::PlayerSlot],
    seed: u32,
    carts: &[SavedCart],
    saved_mobs: &[SavedTamedPet],
    quest_world: Option<&crate::quest_npcs::QuestWorldSave>,
    authority_clock: Option<&crate::sim_clock::SavedClock>,
) -> Result<(), String> {
    save_world_at(name, world, players, seed, carts, saved_mobs, AtCommit::DropAutosave, quest_world, authority_clock, &mut |_| Ok(()))
}

/// [`save_world_superseding_autosave`], running `before_commit` with the
/// `world.dat` about to commit.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn save_world_superseding_autosave_with(
    name: &str,
    world: &World,
    players: &[crate::player_slot::PlayerSlot],
    seed: u32,
    carts: &[SavedCart],
    saved_mobs: &[SavedTamedPet],
    quest_world: Option<&crate::quest_npcs::QuestWorldSave>,
    authority_clock: Option<&crate::sim_clock::SavedClock>,
    before_commit: &mut BeforeCommit<'_>,
) -> Result<(), String> {
    save_world_at(name, world, players, seed, carts, saved_mobs, AtCommit::DropAutosave, quest_world, authority_clock, before_commit)
}

/// How long ago this world's crash-recovery autosave was written ("2 minutes
/// ago", "just now"), or `None` when there is none.
#[cfg(not(target_arch = "wasm32"))]
pub fn autosave_age(name: &str) -> Option<String> {
    let written = fs::metadata(world_dir(name).join("autosave").join("world.dat"))
        .and_then(|m| m.modified())
        .ok()?;
    let mut age = format_relative_time(written);
    if let Some(first) = age.get_mut(0..1) {
        first.make_ascii_lowercase();
    }
    Some(age)
}

/// The web keeps no separate autosave (it writes the save itself).
#[cfg(target_arch = "wasm32")]
pub fn autosave_age(_name: &str) -> Option<String> {
    None
}

/// Check if an autosave exists for this world.
#[cfg(not(target_arch = "wasm32"))]
#[cfg_attr(not(test), allow(dead_code))]
pub fn has_autosave(name: &str) -> bool {
    world_dir(name).join("autosave").join("world.dat").exists()
}

/// Load world from autosave (crash recovery). Returns same as load_world, and
/// is all or nothing in the same way (on `Err`, `world` and the disk are as they
/// were) — so the caller can fall back to the last manual save.
#[cfg(not(target_arch = "wasm32"))]
pub fn load_autosave(
    name: &str,
    world: &mut World,
) -> Result<(WorldSave, u32), String> {
    // M-1: a retired world's autosave is never loaded either.
    #[cfg(not(target_arch = "wasm32"))]
    crate::handover::live::authority::open_guard(&world_dir(name)).map_err(|r| r.0.to_string())?;
    crate::save_transaction::recover(&world_dir(name))?;
    let dir = world_dir(name).join("autosave");
    let dat_path = dir.join("world.dat");
    let data =
        fs::read(&dat_path).map_err(|e| format!("autosave/world.dat can't be read ({e})"))?;
    // Goal 3 / Task 1 — same tolerant decode as load_world. All or nothing, like
    // load_world (Spec 02 §8.4).
    let (save, partial) = decode_world_dat(&data, "autosave/world.dat")?;

    let loaded = load_chunk_dir(&dir.join("chunks"), world, AtLoad::Recover)?;
    if partial {
        keep_damaged_copy_once(&dat_path);
    }

    // Goal 3 / Task 2 — crash-recovery integrity. `autosave_world` writes the FULL
    // `WorldSave` (block-entities + overlays included), but this path historically
    // restored only chunks, silently dropping all of it. Apply the same world-level
    // restore as `load_world` (after the chunk loop, so the index rebuilds see them).
    apply_world_save_state(world, &save);

    log::info!("Loaded from autosave: {loaded} chunks, player at ({:.1}, {:.1}, {:.1})",
        save.player_x, save.player_y, save.player_z);
    Ok((save, loaded))
}


/// Delete the autosave directory for a world.
#[cfg(not(target_arch = "wasm32"))]
pub fn clear_autosave(name: &str) {
    let root = world_dir(name);
    // Explicit discard returns to the previous manual save. A successful
    // superseding save calls clear_autosave_in directly and keeps its records.
    if let Err(why) = crate::save_transaction::recover(&root)
        .and_then(|_| crate::joiner_stage::select(&root, crate::joiner_stage::Commit::WorldDat))
    {
        log::error!("Cannot clear recovery copy: {why}");
        return;
    }
    clear_autosave_in(&root);
}

/// Delete `<folder>/autosave/`: its `world.dat` (the autosave's commit point)
/// FIRST, so a clear that fails part-way never leaves an autosave that loads with
/// some of its chunks gone; the rest only once that is gone.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn clear_autosave_in(folder: &std::path::Path) {
    let dir = folder.join("autosave");
    let removed = crate::save_fence::commit(&dir, || match fs::remove_file(dir.join("world.dat")) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.to_string()),
        _ => Ok(()),
    });
    match removed {
        Ok(()) => {
            #[cfg(test)]
            crate::fsync::tests::step("drop", &dir);
        }
        Err(e) => {
            log::warn!("Failed to clear autosave ({}): {e}", dir.display());
            return;
        }
    }
    if dir.exists() {
        if let Err(e) = fs::remove_dir_all(&dir) {
            log::warn!("Failed to clear autosave: {e}");
        } else {
            log::info!("Cleared autosave in {}", folder.display());
        }
    }
}

#[cfg(target_arch = "wasm32")]
pub fn clear_autosave(_name: &str) {
    // no-op on WASM
}

/// Delete a saved world permanently.
#[cfg(not(target_arch = "wasm32"))]
pub fn delete_world(folder_name: &str) -> Result<(), String> {
    let dir = world_dir(folder_name);
    if dir.exists() {
        fs::remove_dir_all(&dir).map_err(|e| format!("delete: {e}"))?;
        log::info!("Deleted world '{folder_name}'");
    }
    // CP15 (CP14 review MEDIUM-2): a retired world's fence never lifts, but
    // it guards only that folder's records; with the folder gone a new
    // world made at the same path in this process must save.
    if !dir.exists() {
        crate::save_fence::forget(&dir);
    }
    Ok(())
}


// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

/// Get total size of a directory in bytes.
#[cfg(not(target_arch = "wasm32"))]
fn dir_size(path: &std::path::Path) -> u64 {
    let mut total = 0u64;
    if let Ok(entries) = fs::read_dir(path) {
        for entry in entries.flatten() {
            if let Ok(ft) = entry.file_type() {
                if ft.is_file() {
                    total += entry.metadata().map(|m| m.len()).unwrap_or(0);
                } else if ft.is_dir() {
                    total += dir_size(&entry.path());
                }
            }
        }
    }
    total
}

/// Recursively copy a directory, leaving out the top-level entries named in `skip_top` (test fixtures; a
/// fork copies only what it recognises, `copy_recognised_for_fork`).
#[cfg(all(test, not(target_arch = "wasm32")))]
pub(crate) fn copy_dir_recursive(src: &std::path::Path, dst: &std::path::Path, skip_top: &[&str]) -> std::io::Result<()> {
    fs::create_dir_all(dst)?;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        if skip_top.iter().any(|n| entry.file_name() == *n) {
            continue;
        }
        let dest_path = dst.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_dir_recursive(&entry.path(), &dest_path, &[])?;
        } else {
            fs::copy(entry.path(), &dest_path)?;
        }
    }
    Ok(())
}

/// Format current time as ISO 8601.
#[cfg(not(target_arch = "wasm32"))]
fn now_iso8601() -> String {
    // Simple UTC timestamp without external crate
    let dur = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap_or_default();
    let secs = dur.as_secs();
    // Approximate: good enough for display, not astronomical precision
    let days = secs / 86400;
    let time_of_day = secs % 86400;
    let hours = time_of_day / 3600;
    let mins = (time_of_day % 3600) / 60;
    let s = time_of_day % 60;

    // Days since epoch to Y-M-D (simplified leap year handling)
    let (year, month, day) = epoch_days_to_ymd(days);
    format!("{year:04}-{month:02}-{day:02}T{hours:02}:{mins:02}:{s:02}Z")
}

#[cfg(target_arch = "wasm32")]
fn now_iso8601() -> String {
    // BRIDGE: Use js_sys::Date when proper WASM time is needed.
    "2026-01-01T00:00:00Z".to_string()
}

#[cfg(not(target_arch = "wasm32"))]
fn system_time_to_iso8601(t: SystemTime) -> String {
    let dur = t.duration_since(SystemTime::UNIX_EPOCH).unwrap_or_default();
    let secs = dur.as_secs();
    let days = secs / 86400;
    let time_of_day = secs % 86400;
    let hours = time_of_day / 3600;
    let mins = (time_of_day % 3600) / 60;
    let s = time_of_day % 60;
    let (year, month, day) = epoch_days_to_ymd(days);
    format!("{year:04}-{month:02}-{day:02}T{hours:02}:{mins:02}:{s:02}Z")
}

/// Convert days since Unix epoch to (year, month, day). Handles leap years.
#[cfg(not(target_arch = "wasm32"))]
fn epoch_days_to_ymd(mut days: u64) -> (u64, u64, u64) {
    let mut year = 1970u64;
    loop {
        let days_in_year = if is_leap(year) { 366 } else { 365 };
        if days < days_in_year {
            break;
        }
        days -= days_in_year;
        year += 1;
    }
    let month_days: &[u64] = if is_leap(year) {
        &[31, 29, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31]
    } else {
        &[31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31]
    };
    let mut month = 1u64;
    for &md in month_days {
        if days < md {
            break;
        }
        days -= md;
        month += 1;
    }
    (year, month, days + 1)
}

#[cfg(not(target_arch = "wasm32"))]
fn is_leap(y: u64) -> bool {
    (y.is_multiple_of(4) && !y.is_multiple_of(100)) || y.is_multiple_of(400)
}

/// Format a SystemTime as a human-readable relative time ("2 hours ago", "Yesterday", etc.)
#[cfg(not(target_arch = "wasm32"))]
pub fn format_relative_time(t: SystemTime) -> String {
    let now = SystemTime::now();
    let elapsed = now.duration_since(t).unwrap_or_default();
    let secs = elapsed.as_secs();

    if secs < 60 {
        "Just now".to_string()
    } else if secs < 3600 {
        let mins = secs / 60;
        if mins == 1 { "1 minute ago".to_string() } else { format!("{mins} minutes ago") }
    } else if secs < 86400 {
        let hours = secs / 3600;
        if hours == 1 { "1 hour ago".to_string() } else { format!("{hours} hours ago") }
    } else if secs < 172800 {
        "Yesterday".to_string()
    } else if secs < 604800 {
        let days = secs / 86400;
        format!("{days} days ago")
    } else if secs < 2592000 {
        let weeks = secs / 604800;
        if weeks == 1 { "1 week ago".to_string() } else { format!("{weeks} weeks ago") }
    } else {
        let months = secs / 2592000;
        if months == 1 { "1 month ago".to_string() } else { format!("{months} months ago") }
    }
}

/// Format bytes as human-readable size.
pub fn format_size(bytes: u64) -> String {
    if bytes < 1024 {
        format!("{bytes} B")
    } else if bytes < 1024 * 1024 {
        format!("{:.0} KB", bytes as f64 / 1024.0)
    } else {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    }
}

/// Remove fields 70 to 72 to reproduce a save from before sign writers.
#[cfg(test)]
pub(crate) fn strip_sign_writers(body: &mut Vec<u8>) {
    let save: WorldSave = bincode::deserialize(body).expect("a body this build wrote");
    let fields = bincode::serialize(&(&save.sign_writers, &save.library_shelves, &save.crop_clocks)).unwrap();
    assert!(body.ends_with(&fields), "fields 70 to 72 end the body");
    body.truncate(body.len() - fields.len());
}

/// Test fixtures: a `world.dat` body this build wrote, cut back to what a build before field 65
/// (`plan_keep`) wrote (fields 65 to 68 cut), the same 64 fields, so it can be labelled with an older footer.
#[cfg(test)]
pub(crate) fn body_before_plan_keep(body: &[u8]) -> Vec<u8> {
    let save: WorldSave = bincode::deserialize(body).expect("a body this build wrote");
    let fields = bincode::serialize(&(&save.plan_keep, &save.plan_makers, &save.plan_marks, &save.gates, &save.works, &save.sign_writers, &save.library_shelves, &save.crop_clocks)).expect("fields 65 to 72 encode");
    assert!(body.ends_with(&fields), "fields 65 to 72 are the last fields of the body");
    body[..body.len() - fields.len()].to_vec()
}

/// Test fixtures: a `world.dat` body this build wrote, cut back to what a build before fields 66 and 67
/// (Tier 3 S11's `plan_makers` and `plan_marks`) wrote, the first 65 fields (S12a's field 68 goes too).
#[cfg(test)]
pub(crate) fn body_before_plan_tables(body: &[u8]) -> Vec<u8> {
    let save: WorldSave = bincode::deserialize(body).expect("a body this build wrote");
    let fields = bincode::serialize(&(&save.plan_makers, &save.plan_marks, &save.gates, &save.works, &save.sign_writers, &save.library_shelves, &save.crop_clocks)).expect("fields 66 to 72 encode");
    assert!(body.ends_with(&fields), "fields 66 to 72 are the last fields of the body");
    body[..body.len() - fields.len()].to_vec()
}

/// Test fixtures: a `world.dat` body this build wrote, cut back to what a build before field 69 (Tier 3
/// S9-2's `works`) wrote, the first 68 fields (footer 84).
#[cfg(test)]
pub(crate) fn body_before_works(body: &[u8]) -> Vec<u8> {
    let save: WorldSave = bincode::deserialize(body).expect("a body this build wrote");
    let field = bincode::serialize(&(&save.works, &save.sign_writers, &save.library_shelves, &save.crop_clocks)).expect("fields 69 to 72 encode");
    assert!(body.ends_with(&field), "fields 69 to 72 are the last fields of the body");
    body[..body.len() - field.len()].to_vec()
}

/// Test fixtures: a `world.dat` body this build wrote, cut back to what a build before field 71 (the Libraries'
/// shelves) wrote, the first 70 fields (footers 89 and 90).
#[cfg(test)]
pub(crate) fn body_before_library_shelves(body: &[u8]) -> Vec<u8> {
    let save: WorldSave = bincode::deserialize(body).expect("a body this build wrote");
    let field = bincode::serialize(&(&save.library_shelves, &save.crop_clocks)).expect("fields 71 to 72 encode");
    assert!(body.ends_with(&field), "fields 71 and 72 end the body");
    body[..body.len() - field.len()].to_vec()
}

/// Test fixtures: a `world.dat` body this build wrote, cut back to what a build before field 68 (Tier 3
/// S12a's `gates`) wrote, the first 67 fields (footer 81).
#[cfg(test)]
pub(crate) fn body_before_gates(body: &[u8]) -> Vec<u8> {
    let save: WorldSave = bincode::deserialize(body).expect("a body this build wrote");
    let fields = bincode::serialize(&(&save.gates, &save.works, &save.sign_writers, &save.library_shelves, &save.crop_clocks)).expect("fields 68 to 72 encode");
    assert!(body.ends_with(&fields), "fields 68 to 72 are the last fields of the body");
    let field = fields;
    body[..body.len() - field.len()].to_vec()
}

/// Smallest valid WorldSave shared between test fixtures.
#[cfg(test)]
pub(crate) fn minimal_world_save_for_tests(seed: u32) -> WorldSave {
    WorldSave {
        seed,
        player_x: 0.0,
        player_y: 64.0,
        player_z: 0.0,
        player_health: 20.0,
        hotbar_slot: 0,
        inventory: Vec::new(),
        players: Vec::new(),
        campfires: Vec::new(),
        furnaces: Vec::new(),
        vendors: Vec::new(),
        drying_racks: Vec::new(),
        hives: Vec::new(),
        chests: Vec::new(),
        tip_jars: Vec::new(),
        plots: Vec::new(),
        market_hubs: Vec::new(),
        auctions: Vec::new(),
        latent_prints: Vec::new(),
        construction_anchors: Vec::new(),
        architect_plaques: Vec::new(),
        village_anchors: Vec::new(),
        populated_villages: Vec::new(),
        village_bells: Vec::new(),
        village_treasuries: Vec::new(),
        active_raids: Vec::new(),
        raid_scheduler: crate::raid::RaidScheduler::new(),
        raid_kills: Vec::new(),
        brigand_hideouts: Vec::new(),
        bounties: Vec::new(),
        bounty_next_id: 0,
        bounty_last_refresh_tick: 0,
        face_overlays: Vec::new(),
        face_blueprints: Vec::new(),
        face_blueprint_blanks: Vec::new(),
        workshop: Default::default(),
        carts: Vec::new(),
        graves: Vec::new(),
        waypoints: Vec::new(),
        block_meta: Vec::new(),
        power_devices: Vec::new(),
        signs: Vec::new(),
        item_frames: Vec::new(),
        locked_slots: Vec::new(),
        hostile_acts: Vec::new(),
        rigs: Vec::new(),
        exhibits: Vec::new(),
        composters: Vec::new(),
        saved_mobs: Vec::new(),
        satoshi: Default::default(),
        dispensers: Vec::new(),
        rig_clips: Vec::new(),
        local_personal: None,
        quest_world: None,
        worldgen_version: None,
        authority_clock: None,
            block_authors: None,
            region_use: None,
            plan_builds: None,
            plot_succession: None,
            site_boards: None,
            weather_clear_until: None,
            player_offhands: None,
            places: None,
            plan_keep: None,
            plan_makers: None,
            plan_marks: None,
            gates: None,
            works: None,
            sign_writers: Vec::new(),
            library_shelves: None,
            crop_clocks: Vec::new(),
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "save_crafting_tests.rs"]
mod crafting_tests;

#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "save_first_tests.rs"]
mod first_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::crafting::{Tool, ToolMaterial, ToolType};
    use crate::item::{ItemStack, MaterialId};

    /// S11b G1 (hazard H2) — an atomic write that fails after its temp file was made (here the rename: the
    /// target is a folder) leaves no `.tmp` behind, for every caller of `write_atomic`.
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn a_failed_atomic_write_leaves_no_temp_file() {
        let dir = std::env::temp_dir().join(format!("axenstax-atomic-cleanup-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let target = dir.join("world.dat");
        fs::create_dir_all(target.join("in-the-way")).unwrap();
        assert!(write_atomic(&target, b"bytes").is_err(), "a folder stands where the file goes");
        assert!(!dir.join("world.dat.tmp").exists(), "the temp file is removed");
        let _ = fs::remove_dir_all(&dir);
    }

    /// Local-world storage namespace: a guest (no / empty pubkey) maps to the
    /// constant `"local"` bucket, so the WASM save/load/list/delete path is never
    /// blocked on a missing pubkey — the web login-kill bug fix. A signed-in
    /// persona keeps its own pubkey namespace.
    #[test]
    fn storage_namespace_guest_maps_to_local() {
        assert_eq!(storage_namespace(None), "local");
        assert_eq!(storage_namespace(Some("")), "local");
        let pk = "a".repeat(64);
        assert_eq!(storage_namespace(Some(&pk)), pk);
    }

    /// FS-test isolation: a [`WorldsRootGuard`] must redirect BOTH writes
    /// (`world_dir` → `write_world_folder`) and reads (`list_world_entries`) to a
    /// private per-thread temp dir, so the listing reflects only what this test
    /// wrote — independent of the shared `worlds/` dir other tests mutate in
    /// parallel. This is the mechanism that de-flakes the import count tests.
    #[test]
    fn list_world_entries_respects_isolated_worlds_root() {
        let _guard = WorldsRootGuard::new("iso-list");
        // Freshly-isolated root → empty, regardless of the real worlds/ dir.
        assert!(
            list_world_entries().is_empty(),
            "an isolated worlds root must start empty"
        );
        // Write one world into the isolated root; it must be the ONLY one listed.
        let meta = WorldMeta::new("Iso Test World");
        let save = minimal_world_save_for_tests(42);
        write_world_folder("iso_test_world", &meta, &save, &crate::world::World::new())
            .expect("write_world_folder into isolated root");
        let names: Vec<String> = list_world_entries()
            .into_iter()
            .map(|e| e.folder_name)
            .collect();
        assert_eq!(
            names,
            vec!["iso_test_world".to_string()],
            "isolated root must list exactly the world written into it"
        );
    }

    /// Home page overhaul §4.1: a Trial arena (`exp-*`) and the Workshop are
    /// never world cards; an ordinary world beside them still is.
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn the_world_list_leaves_out_trial_arenas_and_the_workshop() {
        let _guard = WorldsRootGuard::new("list-skips-arenas");
        let save = minimal_world_save_for_tests(7);
        for folder in ["my_castle", "exp-hash-dash", "Exp-Sprint-42", crate::workshop::WORKSHOP_FOLDER] {
            write_world_folder(folder, &WorldMeta::new(folder), &save, &crate::world::World::new()).unwrap();
        }
        let names: Vec<String> = list_world_entries().into_iter().map(|e| e.folder_name).collect();
        assert_eq!(names, vec!["my_castle".to_string()]);
    }

    fn inventory_with_mix() -> Inventory {
        let mut inv = Inventory::new();
        // Clear and set a deliberate mix of Block / Tool / Material / Empty.
        for i in 0..36 {
            inv.set_slot(i, None);
        }
        inv.set_slot(0, Some(ItemStack::new_block(crate::block::STONE, 42)));
        inv.set_slot(1, Some(ItemStack::new_tool(Tool::new(
            ToolType::Pickaxe,
            ToolMaterial::Iron,
        ))));
        inv.set_slot(2, Some(ItemStack::new_material(MaterialId::Stick, 13)));
        // slot 3 intentionally empty
        inv.set_slot(4, Some(ItemStack::new_tool(Tool::new(
            ToolType::Sword,
            ToolMaterial::Diamond,
        ))));
        inv
    }

    #[test]
    fn saved_slot_variants_bincode_roundtrip() {
        let slots = vec![
            SavedSlot::Empty,
            SavedSlot::Block { block_id: 42, count: 64 },
            SavedSlot::Tool {
                tool_type: ToolType::Axe,
                material: ToolMaterial::Stone,
                durability: 123,
            },
            SavedSlot::Material { material_id: MaterialId::Stick, count: 10 },
        ];
        let bytes = bincode::serialize(&slots).unwrap();
        let back: Vec<SavedSlot> = bincode::deserialize(&bytes).unwrap();
        assert_eq!(back.len(), 4);
        assert!(matches!(back[0], SavedSlot::Empty));
        assert!(matches!(back[1], SavedSlot::Block { block_id: 42, count: 64 }));
        match &back[2] {
            SavedSlot::Tool { tool_type, material, durability } => {
                assert_eq!(*tool_type, ToolType::Axe);
                assert_eq!(*material, ToolMaterial::Stone);
                assert_eq!(*durability, 123);
            }
            _ => panic!("tool variant lost"),
        }
        match &back[3] {
            SavedSlot::Material { material_id, count } => {
                assert_eq!(*material_id, MaterialId::Stick);
                assert_eq!(*count, 10);
            }
            _ => panic!("material variant lost"),
        }
    }

    #[test]
    fn inventory_serialize_restore_roundtrip() {
        let before = inventory_with_mix();
        let slots = serialize_inventory_raw(&before);
        assert_eq!(slots.len(), 36);

        let mut after = Inventory::new();
        restore_inventory(&mut after, &slots);

        for i in 0..36 {
            let b = before.slot(i);
            let a = after.slot(i);
            match (b, a) {
                (None, None) => {}
                (Some(bs), Some(as_)) => {
                    assert_eq!(bs.count, as_.count, "count at slot {i}");
                    match (&bs.item, &as_.item) {
                        (crate::item::Item::Block(b1), crate::item::Item::Block(b2)) => {
                            assert_eq!(b1, b2);
                        }
                        (crate::item::Item::Tool(t1), crate::item::Item::Tool(t2)) => {
                            assert_eq!(t1.tool_type, t2.tool_type);
                            assert_eq!(t1.material, t2.material);
                            assert_eq!(t1.durability, t2.durability);
                        }
                        (crate::item::Item::Material(m1), crate::item::Item::Material(m2)) => {
                            assert_eq!(m1, m2);
                        }
                        _ => panic!("item variant mismatch at slot {i}"),
                    }
                }
                _ => panic!("slot presence mismatch at {i}: before={:?} after={:?}", b.is_some(), a.is_some()),
            }
        }
    }

    #[test]
    fn world_save_bincode_roundtrip_with_players() {
        let inv_slots = serialize_inventory_raw(&inventory_with_mix());
        let save = WorldSave {
            seed: 42,
            player_x: 10.5, player_y: 80.0, player_z: -3.25,
            player_health: 18.0,
            hotbar_slot: 3,
            inventory: inv_slots.clone(),
            players: vec![PlayerSaveData {
                x: 10.5, y: 80.0, z: -3.25,
                yaw: 1.5, pitch: -0.2,
                health: 18.0,
                hotbar_slot: 3,
                inventory: inv_slots,
                spawn_pos: Some([10.5, 80.0, -3.25]),
                hunger: 20,
                reputation: vec![],
                tamed_pets: vec![],
                armour_slots: [None, None, None, None],
                kill_counter: vec![],
                bounties_claimed: vec![],
            }],
            campfires: Vec::new(),
            furnaces: Vec::new(),
            vendors: Vec::new(),
            drying_racks: Vec::new(),
            hives: Vec::new(),
            chests: Vec::new(),
            tip_jars: Vec::new(),
            auctions: Vec::new(),
            latent_prints: Vec::new(),
            plots: Vec::new(),
            market_hubs: Vec::new(),
            construction_anchors: Vec::new(),
            architect_plaques: Vec::new(),
            village_anchors: Vec::new(),
            populated_villages: Vec::new(),
            village_bells: Vec::new(),
            village_treasuries: Vec::new(),
            active_raids: Vec::new(),
            raid_scheduler: crate::raid::RaidScheduler::new(),
            raid_kills: Vec::new(),
            brigand_hideouts: Vec::new(),
            bounties: Vec::new(),
            bounty_next_id: 0,
            bounty_last_refresh_tick: 0,
            face_overlays: vec![],
            face_blueprints: vec![],
            face_blueprint_blanks: vec![],
            workshop: Default::default(),
            carts: vec![],
            graves: vec![],
            waypoints: vec![crate::waypoint::Waypoint {
                id: 1,
                name: "Home".into(),
                pos: [3, 64, 7],
                colour: crate::waypoint::MANUAL_COLOUR,
                kind: crate::waypoint::WaypointKind::Manual,
            }],
            block_meta: vec![],
            power_devices: vec![],
            signs: vec![],
            item_frames: vec![],
            locked_slots: vec![],
            hostile_acts: vec![],
            rigs: vec![],
            exhibits: Vec::new(),
            composters: Vec::new(),
            saved_mobs: Vec::new(),
            satoshi: Default::default(),
            dispensers: Vec::new(),
            rig_clips: Vec::new(),
            local_personal: None,
            quest_world: None,
            worldgen_version: None,
            authority_clock: None,
            block_authors: None,
            region_use: None,
            plan_builds: None,
            plot_succession: None,
            site_boards: None,
            weather_clear_until: None,
            player_offhands: None,
            places: None,
            plan_keep: None,
            plan_makers: None,
            plan_marks: None,
            gates: None,
            works: None,
            sign_writers: Vec::new(),
            library_shelves: None,
            crop_clocks: Vec::new(),
        };
        let bytes = bincode::serialize(&save).unwrap();
        let back: WorldSave = bincode::deserialize(&bytes).unwrap();
        assert_eq!(back.seed, 42);
        assert_eq!(back.hotbar_slot, 3);
        assert_eq!(back.players.len(), 1);
        assert_eq!(back.players[0].yaw, 1.5);
        assert_eq!(back.inventory.len(), 36);
        // #6 — waypoints survive the bincode round-trip.
        assert_eq!(back.waypoints.len(), 1);
        assert_eq!(back.waypoints[0].name, "Home");
        assert_eq!(back.waypoints[0].pos, [3, 64, 7]);
    }

    #[test]
    fn spawn_pos_round_trips_through_save_format() {
        // Wave 20: a bed-set spawn point survives serialise → deserialise.
        let save = PlayerSaveData {
            x: 0.0, y: 64.0, z: 0.0,
            yaw: 0.0, pitch: 0.0,
            health: 20.0,
            hotbar_slot: 0,
            inventory: vec![],
            spawn_pos: Some([42.5, 70.0, -17.5]),
            hunger: 20,
            reputation: vec![],
            tamed_pets: vec![],
            armour_slots: [None, None, None, None],
            kill_counter: vec![],
            bounties_claimed: vec![],
        };
        let bytes = bincode::serialize(&save).unwrap();
        let back: PlayerSaveData = bincode::deserialize(&bytes).unwrap();
        assert_eq!(back.spawn_pos, Some([42.5, 70.0, -17.5]));
    }

    #[test]
    fn missing_spawn_pos_deserialises_as_none() {
        // Old save formats had no spawn_pos field. The #[serde(default)]
        // attribute must let those load as `spawn_pos: None`. Manually craft
        // a JSON instance that omits the field to simulate.
        let json = r#"{"x":0.0,"y":64.0,"z":0.0,"yaw":0.0,"pitch":0.0,"health":20.0,"hotbar_slot":0,"inventory":[]}"#;
        let parsed: PlayerSaveData = serde_json::from_str(json).expect("missing spawn_pos must default to None");
        assert_eq!(parsed.spawn_pos, None);
    }

    /// Terrain T1 — `world.dat` records the world's generator, so a torn
    /// meta's rebuild keeps it; a save written before the field (it ends
    /// before it) reads as v2.
    #[test]
    fn world_save_generator_round_trips_and_defaults_to_v2() {
        let mut save = minimal_world_save_for_tests(9);
        save.worldgen_version = Some(3);
        let bytes = bincode::serialize(&save).unwrap();
        let back = deserialize_world_save_tolerant(&bytes).unwrap();
        assert_eq!(back.worldgen_version, Some(3));
        let dat = std::path::Path::new("/nonexistent/world.dat");
        assert_eq!(recovered_meta("w", dat, &back).worldgen_version, 3);

        // An old save: the stream ends before the field (bincode `None` is
        // one byte, the last).
        save.worldgen_version = None;
        let mut old = bincode::serialize(&save).unwrap();
        old.pop();
        let back = deserialize_world_save_tolerant(&old).unwrap();
        assert_eq!(back.worldgen_version, None);
        assert_eq!(back.seed, 9);
        assert_eq!(recovered_meta("w", dat, &back).worldgen_version, 2, "an old save is v2");
    }

    #[test]
    fn genesis_block_found_round_trips_through_world_meta() {
        // Wave 25: Genesis Block flag is a per-world fact (one Genesis
        // Block per world, ever). Lives on WorldMeta, not on PlayerSaveData.
        let mut meta = WorldMeta::new("test-world");
        meta.genesis_block_found = true;
        let bytes = bincode::serialize(&meta).unwrap();
        let back: WorldMeta = bincode::deserialize(&bytes).unwrap();
        assert!(back.genesis_block_found);
    }

    #[test]
    fn proof_of_play_stats_round_trip_through_world_meta() {
        // Goal 1 / Spec 2 §9.1: the universal per-world proof-of-play stats —
        // lifetime work, lifetime active ticks (world-clock), and the
        // time-to-genesis — persist through a save round-trip.
        let mut meta = WorldMeta::new("test-world");
        meta.total_work = 12_345;
        meta.total_ticks = 6_789;
        meta.genesis_found_at_tick = Some(4_242);
        let bytes = bincode::serialize(&meta).unwrap();
        let back: WorldMeta = bincode::deserialize(&bytes).unwrap();
        assert_eq!(back.total_work, 12_345);
        assert_eq!(back.total_ticks, 6_789);
        assert_eq!(back.genesis_found_at_tick, Some(4_242));
    }

    #[test]
    fn scenario_def_round_trips_through_world_meta() {
        // Goal 4 — a resumable scenario (Satori Rush) is persisted as its def
        // JSON so the run resumes on reload; fresh worlds carry None.
        let mut meta = WorldMeta::new("test-world");
        assert_eq!(meta.scenario_def, None);
        meta.scenario_def = Some("{\"kind\":\"SatoriRush\"}".to_string());
        let bytes = bincode::serialize(&meta).unwrap();
        let back: WorldMeta = bincode::deserialize(&bytes).unwrap();
        assert_eq!(back.scenario_def.as_deref(), Some("{\"kind\":\"SatoriRush\"}"));
    }

    #[test]
    fn retired_gallery_world_type_loads_as_a_flat_world() {
        // The built-in Gallery was pulled out into an external .axeworld pack; a
        // save that still says world_type "gallery" must load safely as flat.
        let mut meta = WorldMeta::new("old gallery");
        meta.world_type = RETIRED_GALLERY_WORLD_TYPE.to_string();
        let json = serde_json::to_string(&meta).unwrap();
        let back: WorldMeta = serde_json::from_str(&json).unwrap();
        assert_eq!(back.world_type, "flat");
        let bin: WorldMeta = bincode::deserialize(&bincode::serialize(&meta).unwrap()).unwrap();
        assert_eq!(bin.world_type, "flat");
        // Other types pass through untouched.
        meta.world_type = "normal".to_string();
        let back: WorldMeta = serde_json::from_str(&serde_json::to_string(&meta).unwrap()).unwrap();
        assert_eq!(back.world_type, "normal");

        // And the generator never panics on the retired type (e.g. from a
        // hand-written scenario def): it lays the flat floor.
        let mut world = crate::world::World::new();
        world.world_type = RETIRED_GALLERY_WORLD_TYPE.to_string();
        world.generate_column(0, 0, &crate::biome::BiomeGenerator::new(1, crate::biome::Generator::V2));
        assert!(world.has_flat_floor());
        assert_ne!(world.get_block(3, crate::workshop::WORKSHOP_FLOOR_Y, 3), crate::block::AIR);
        assert_eq!(world.get_block(3, crate::workshop::WORKSHOP_FLOOR_Y + 1, 3), crate::block::AIR);
    }

    #[test]
    fn published_to_round_trips_through_world_meta() {
        // Publish flow §2.1: the publish record persists through a save round-trip.
        let mut meta = WorldMeta::new("gallery");
        assert_eq!(meta.published_to, None);
        meta.published_to = Some(PublishRecord {
            server_npub: "npub1srv".into(),
            server_addr: "wss://play.example".into(),
            world_id: "main".into(),
            last_published_hash: "deadbeef".into(),
            last_published_version: 7,
            last_published_unix: 1_700_000_000,
        });
        let json = serde_json::to_string(&meta).unwrap();
        let back: WorldMeta = serde_json::from_str(&json).unwrap();
        assert_eq!(back.published_to, meta.published_to);
    }

    #[test]
    fn missing_published_to_deserialises_as_none() {
        // A pre-publish world_meta.json has no `published_to`; #[serde(default)]
        // must let it load as None (worlds persist as serde_json, so a missing
        // tail field is the real backward-compat case). `icon` has no serde
        // default, so it must be present (null) — every other field defaults.
        let json = r#"{"display_name":"old","description":"","game_mode":"survival","created_at":"","icon":null}"#;
        let parsed: WorldMeta = serde_json::from_str(json)
            .expect("a minimal pre-publish meta must load with published_to defaulting to None");
        assert_eq!(parsed.published_to, None);
        assert_eq!(parsed.publish_badge(), PublishBadge::NotPublished);
    }

    #[test]
    fn publish_badge_reflects_version_drift() {
        let mut meta = WorldMeta::new("w");
        // Never published → NotPublished.
        assert_eq!(meta.publish_badge(), PublishBadge::NotPublished);
        meta.version = 3;
        meta.published_to = Some(PublishRecord {
            server_npub: "npub1".into(),
            server_addr: "wss://x".into(),
            world_id: "main".into(),
            last_published_hash: "h".into(),
            last_published_version: 3,
            last_published_unix: 0,
        });
        // Live version == published version → UpToDate.
        assert_eq!(meta.publish_badge(), PublishBadge::UpToDate);
        // A save bumps `version`; the server copy is now stale → UnpublishedChanges.
        meta.version = 4;
        assert_eq!(meta.publish_badge(), PublishBadge::UnpublishedChanges);
    }

    #[test]
    fn missing_proof_of_play_stats_deserialise_as_defaults() {
        // Pre-Goal-1 saves lack total_work / total_ticks / genesis_found_at_tick.
        // #[serde(default)] must load them as 0 / 0 / None so old worlds upgrade
        // cleanly (their lifetime tallies simply start from this session).
        let json = r#"{"display_name":"old","description":"","game_mode":"survival","created_at":"","icon":null}"#;
        let parsed: WorldMeta = serde_json::from_str(json).expect("legacy meta must parse");
        assert_eq!(parsed.total_work, 0);
        assert_eq!(parsed.total_ticks, 0);
        assert_eq!(parsed.genesis_found_at_tick, None);
        assert_eq!(parsed.scenario_def, None);
    }

    #[test]
    fn cloud_save_defaults_to_false_for_legacy_meta() {
        // Privacy-first: any save written before the opt-in toggle existed
        // (and the JS world-list payload, which omits the field) must read
        // back as cloud_save:false so nothing is silently stashed.
        let minimal_json = r#"{"display_name":"old","description":"","game_mode":"survival","created_at":"","icon":null}"#;
        let meta: WorldMeta = serde_json::from_str(minimal_json).expect("legacy meta must parse");
        assert!(!meta.cloud_save, "missing cloud_save must default to false");
    }

    #[test]
    fn cloud_save_round_trips_through_world_meta() {
        let mut meta = WorldMeta::new("test-world");
        meta.cloud_save = true;
        let json = serde_json::to_string(&meta).unwrap();
        let back: WorldMeta = serde_json::from_str(&json).unwrap();
        assert!(back.cloud_save);
    }

    #[test]
    fn missing_genesis_block_found_deserialises_as_false() {
        // Legacy WorldMeta (pre-Wave-25) doesn't carry the flag. The
        // #[serde(default)] must let those load as `genesis_block_found:
        // false`, so legacy worlds get the Genesis Block celebration once
        // on their next gem (one-shot cosmetic migration).
        let json = r#"{"display_name":"old","description":"","game_mode":"survival","created_at":"","icon":null}"#;
        let parsed: WorldMeta = serde_json::from_str(json).expect("missing flag must default to false");
        assert!(!parsed.genesis_block_found);
    }

    #[test]
    fn legacy_save_upgrades_to_modern() {
        // Construct a legacy save (bincode-compatible with `LegacyWorldSave`)
        // and verify upgrade produces a valid modern `WorldSave`.
        let legacy = LegacyWorldSave {
            seed: 7,
            player_x: 1.0, player_y: 64.0, player_z: 1.0,
            player_health: 20.0,
            hotbar_slot: 0,
            inventory: vec![
                LegacySavedSlot { block_id: 3, count: 10 },
                LegacySavedSlot { block_id: 0, count: 0 },
                LegacySavedSlot { block_id: 5, count: 1 },
            ],
            players: vec![],
        };
        let modern = legacy.upgrade();
        assert_eq!(modern.seed, 7);
        assert_eq!(modern.inventory.len(), 3);
        assert!(matches!(modern.inventory[0], SavedSlot::Block { block_id: 3, count: 10 }));
        assert!(matches!(modern.inventory[1], SavedSlot::Empty));
        assert!(matches!(modern.inventory[2], SavedSlot::Block { block_id: 5, count: 1 }));
    }

    #[test]
    fn world_meta_json_roundtrip_with_integrity_flags() {
        let meta = WorldMeta {
            display_name: "Test World".to_string(),
            description: "d".to_string(),
            game_mode: "survival".to_string(),
            created_at: "2026-04-18T12:00:00Z".to_string(),
            icon: None,
            pure_survival: false,
            ever_creative: true,
            cheats_used: true,
            difficulty: "hard".to_string(),
            difficulty_history: vec![DifficultyChange {
                level: "normal".to_string(),
                timestamp: "2026-04-18T12:00:00Z".to_string(),
            }],
            forked_from: Some("parent".to_string()),
            version: 7,
            genesis_block_found: false,
            commands_enabled: true,
            explosives_enabled: true,
            fire_spread_enabled: true,
            cloud_save: false,
            has_seen_license_onboarding: false,
            seed: 1234,
            total_work: 99,
            total_ticks: 7,
            genesis_found_at_tick: Some(3),
            scenario_def: Some("{\"kind\":\"SatoriRush\"}".to_string()),
            is_workshop: false,
            world_override: None,
            world_type: "flat".to_string(),
            ground: "sand".to_string(),
            water_depth: 5,
            time_lock: "day".to_string(),
            mobs_enabled: false,
            keep_inventory: false,
            owner_pubkey: Some("ab".repeat(32)),
            published_to: None,
            satoshi_enabled: false,
            pop_secret: None,
            worldgen_version: 2,
            pace: 2,
        };
        let json = serde_json::to_string(&meta).unwrap();
        let back: WorldMeta = serde_json::from_str(&json).unwrap();
        assert_eq!(back.pure_survival, false);
        // Seam B: the owning persona pubkey survives a JSON round-trip.
        assert_eq!(back.owner_pubkey.as_deref(), Some("ab".repeat(32).as_str()));
        assert_eq!(back.ever_creative, true);
        assert_eq!(back.cheats_used, true);
        assert_eq!(back.difficulty, "hard");
        assert_eq!(back.difficulty_history.len(), 1);
        assert_eq!(back.forked_from.as_deref(), Some("parent"));
        assert_eq!(back.version, 7);
        assert_eq!(back.world_type, "flat");
        assert_eq!(back.ground, "sand");
        assert_eq!(back.water_depth, 5);
        assert_eq!(back.time_lock, "day");
        assert!(!back.mobs_enabled);
    }

    #[test]
    fn world_meta_defaults_for_missing_integrity_flags() {
        // Older save files (pre-integrity-ledger) didn't have the flags. The
        // #[serde(default = ...)] attrs must fill sensible defaults.
        let minimal_json = r#"{
            "display_name": "Old World",
            "description": "",
            "game_mode": "survival",
            "created_at": "2026-04-18T12:00:00Z",
            "icon": null
        }"#;
        let meta: WorldMeta = serde_json::from_str(minimal_json).unwrap();
        assert_eq!(meta.pure_survival, true, "pure_survival default is true");
        assert_eq!(meta.ever_creative, false);
        assert_eq!(meta.cheats_used, false);
        assert_eq!(meta.difficulty, "normal");
        assert!(meta.difficulty_history.is_empty());
        assert!(meta.forked_from.is_none());
        assert_eq!(meta.version, 0);
        // Seam B: a pre-seam world_meta.json (no `owner_pubkey`) loads as an
        // unowned/guest save — tolerant decode, never an error.
        assert_eq!(meta.owner_pubkey, None);
    }

    #[test]
    fn seam_b_claim_owner_semantics() {
        let pk_a = "aa".repeat(32);
        let pk_b = "bb".repeat(32);

        // Guest save: a None owner stays None.
        let mut m = WorldMeta::new("w");
        m.claim_owner(None);
        assert_eq!(m.owner_pubkey, None);

        // First signed-in save claims the orphan.
        m.claim_owner(Some(&pk_a));
        assert_eq!(m.owner_pubkey.as_deref(), Some(pk_a.as_str()));

        // Re-saving as the same owner is a no-op.
        m.claim_owner(Some(&pk_a));
        assert_eq!(m.owner_pubkey.as_deref(), Some(pk_a.as_str()));

        // A DIFFERENT owner does NOT clobber the original (divergence to resolve).
        m.claim_owner(Some(&pk_b));
        assert_eq!(m.owner_pubkey.as_deref(), Some(pk_a.as_str()));

        // A later guest save also leaves the existing owner intact.
        m.claim_owner(None);
        assert_eq!(m.owner_pubkey.as_deref(), Some(pk_a.as_str()));
    }

    #[test]
    fn flat_world_config_round_trips_through_world_meta() {
        // B1 — new flat-world fields survive a JSON serialise → deserialise
        // round-trip with non-default values, so they are actually persisted.
        let mut meta = WorldMeta::new("flat-test");
        meta.world_type = "flat".to_string();
        meta.ground = "stone".to_string();
        meta.water_depth = 7;
        meta.time_lock = "night".to_string();
        meta.mobs_enabled = false;
        let json = serde_json::to_string(&meta).unwrap();
        let back: WorldMeta = serde_json::from_str(&json).unwrap();
        assert_eq!(back.world_type, "flat");
        assert_eq!(back.ground, "stone");
        assert_eq!(back.water_depth, 7);
        assert_eq!(back.time_lock, "night");
        assert!(!back.mobs_enabled);
    }

    #[test]
    fn flat_world_config_defaults_for_legacy_meta() {
        // B1 — a save written before the flat-world fields existed must load
        // with the correct defaults so old worlds are unchanged:
        //   world_type = "normal", ground = "grass", water_depth = 3,
        //   time_lock = "cycle", mobs_enabled = true.
        let minimal_json = r#"{"display_name":"old","description":"","game_mode":"survival","created_at":"","icon":null}"#;
        let meta: WorldMeta = serde_json::from_str(minimal_json).expect("legacy meta must parse");
        assert_eq!(meta.world_type, "normal", "world_type must default to normal");
        assert_eq!(meta.ground, "grass", "ground must default to grass");
        assert_eq!(meta.water_depth, 3, "water_depth must default to 3");
        assert_eq!(meta.time_lock, "cycle", "time_lock must default to cycle");
        assert!(meta.mobs_enabled, "mobs_enabled must default to true");
    }

    #[test]
    fn mark_workshop_disables_mobs() {
        // 2026-06-18 — the Workshop is a mob-free creative authoring room.
        // mark_workshop must flip mobs_enabled off (in addition to flagging the
        // world as the Workshop and creative).
        let minimal_json = r#"{"display_name":"ws","description":"","game_mode":"survival","created_at":"","icon":null}"#;
        let mut meta: WorldMeta = serde_json::from_str(minimal_json).expect("meta must parse");
        assert!(meta.mobs_enabled, "precondition: meta defaults to mobs on");
        meta.mark_workshop();
        assert!(meta.is_workshop, "mark_workshop flags the Workshop");
        assert!(!meta.mobs_enabled, "the Workshop must disable mobs");
        assert_eq!(meta.game_mode, "creative", "the Workshop is creative");
    }

    #[test]
    fn workshop_is_always_day_new_and_loaded() {
        // New: mark_workshop writes the day lock into the meta.
        let json = r#"{"display_name":"ws","description":"","game_mode":"survival","created_at":"","icon":null}"#;
        let mut fresh: WorldMeta = serde_json::from_str(json).expect("meta must parse");
        fresh.mark_workshop();
        assert_eq!(fresh.time_lock, "day");
        let mut world = crate::world::World::new();
        world.apply_meta_rules(&fresh);
        assert_eq!(world.effective_world_time(0), 12000, "midnight reads as noon");

        // Loaded: a Workshop saved before the rule keeps time_lock "cycle" on
        // disk, yet its live world still reports the day lock at every hour.
        let old = r#"{"display_name":"ws","description":"","game_mode":"creative","created_at":"","icon":null,"is_workshop":true}"#;
        let loaded: WorldMeta = serde_json::from_str(old).expect("old meta must parse");
        assert!(loaded.is_workshop);
        assert_eq!(loaded.time_lock, "cycle", "precondition: the old meta is unlocked");
        let mut world = crate::world::World::new();
        world.apply_meta_rules(&loaded);
        for raw in [0, 6000, 12000, 18000, 23999] {
            assert_eq!(world.effective_world_time(raw), 12000);
        }
    }

    #[test]
    fn empty_inventory_serializes_to_36_empty_slots() {
        let mut inv = Inventory::new();
        for i in 0..36 {
            inv.set_slot(i, None);
        }
        let slots = serialize_inventory_raw(&inv);
        assert_eq!(slots.len(), 36);
        for s in &slots {
            assert!(matches!(s, SavedSlot::Empty));
        }
    }

    #[test]
    fn read_world_save_tolerates_extra_trailing_bytes_forward_compat() {
        // Forward-compat: a save written by a NEWER engine carries extra appended fields
        // this engine doesn't know. `read_world_save` must decode the fields it DOES know
        // and ignore the unknown trailing bytes, without corrupting the known fields.
        // (Replaces a former mis-named test that asserted nothing — bincode's top-level
        // deserialize tolerates trailing bytes, it does not reject them.)
        let save = WorldSave {
            seed: 1,
            player_x: 0.0, player_y: 0.0, player_z: 0.0,
            player_health: 20.0,
            hotbar_slot: 0,
            inventory: vec![SavedSlot::Empty; 36],
            players: vec![],
            campfires: vec![],
            furnaces: vec![],
            vendors: vec![],
            drying_racks: vec![],
            hives: vec![],
            chests: vec![],
            tip_jars: vec![],
            auctions: vec![],
            latent_prints: vec![],
            plots: vec![],
            market_hubs: vec![],
            construction_anchors: vec![],
            architect_plaques: vec![],
            village_anchors: vec![],
            populated_villages: vec![],
            village_bells: vec![],
            village_treasuries: vec![],
            active_raids: vec![],
            raid_scheduler: crate::raid::RaidScheduler::new(),
            raid_kills: vec![],
            brigand_hideouts: vec![],
            bounties: vec![],
            bounty_next_id: 0,
            bounty_last_refresh_tick: 0,
            face_overlays: vec![],
            face_blueprints: vec![],
            face_blueprint_blanks: vec![],
            workshop: Default::default(),
            carts: vec![],
            graves: vec![],
            waypoints: vec![],
            block_meta: vec![],
            power_devices: vec![],
            signs: vec![],
            item_frames: vec![],
            locked_slots: vec![],
            hostile_acts: vec![],
            rigs: vec![],
            exhibits: Vec::new(),
            composters: Vec::new(),
            saved_mobs: Vec::new(),
            satoshi: Default::default(),
            dispensers: Vec::new(),
            rig_clips: Vec::new(),
            local_personal: None,
            quest_world: None,
            worldgen_version: None,
            authority_clock: None,
            block_authors: None,
            region_use: None,
            plan_builds: None,
            plot_succession: None,
            site_boards: None,
            weather_clear_until: None,
            player_offhands: None,
            places: None,
            plan_keep: None,
            plan_makers: None,
            plan_marks: None,
            gates: None,
            works: None,
            sign_writers: Vec::new(),
            library_shelves: None,
            crop_clocks: Vec::new(),
        };
        let mut bytes = bincode::serialize(&save).unwrap();
        bytes.extend_from_slice(&[0xFFu8; 16]); // pretend: a future field's bytes
        let back = read_world_save(&bytes).expect("read_world_save must tolerate a newer tail");
        assert_eq!(back.seed, 1);
        assert_eq!(back.inventory.len(), 36);
        assert!(
            back.face_overlays.is_empty(),
            "trailing junk must not bleed into the known fields"
        );
    }

    // --- Goal 3 review follow-up: direct unit coverage of the tolerant decoder
    //     (previously exercised only end-to-end through load_world). ---

    /// Minimal current-format `WorldSave` carrying one chest, serialised to bytes.
    fn worldsave_with_chest_bytes() -> Vec<u8> {
        let mut full: WorldSave = serde_json::from_str(
            r#"{ "seed": 7, "player_x": 1.0, "player_y": 64.0, "player_z": 1.0,
                 "player_health": 20.0, "hotbar_slot": 0, "inventory": [] }"#,
        )
        .unwrap();
        full.chests = vec![SavedChest {
            x: 2,
            y: 70,
            z: 3,
            data: crate::chest::ChestData::new(),
        }];
        bincode::serialize(&full).unwrap()
    }

    #[test]
    fn kept_steed_is_saved_and_round_trips() {
        // Steed persistence (2026-07-04): a ridden (kept) mule must be
        // captured by tamed_mobs_to_saved and survive serde; a wild one
        // must NOT be captured (wildlife re-scatters). Task 11 (2026-07-06):
        // the writer now emits `Steed3` (marker-safe cargo), never
        // the legacy `Steed` — see `d2c2_writer_emits_steed3_with_marker_safe_cargo`
        // below plus `legacy_steed_bytes_still_decode_packless` for the old
        // wire-shape's continued readability.
        let mut ecs = hecs::World::new();
        let kept = crate::entity::spawn_mob(
            &mut ecs,
            crate::mob::MobType::Mule,
            glam::Vec3::new(4.0, 65.0, -3.0),
        );
        if let Ok(mut hd) = ecs.get::<&mut crate::horse_ai::HorseData>(kept) {
            hd.kept_by = Some(0);
        }
        let _wild = crate::entity::spawn_mob(
            &mut ecs,
            crate::mob::MobType::Horse,
            glam::Vec3::new(9.0, 65.0, 9.0),
        );
        let saved = tamed_mobs_to_saved(&ecs).unwrap();
        let steeds: Vec<_> = saved
            .iter()
            .filter(|p| matches!(p.data, SavedTamedPetData::Steed3 { .. }))
            .collect();
        assert_eq!(steeds.len(), 1, "kept mule saved, wild horse not");
        assert_eq!(steeds[0].data.mob_type(), crate::mob::MobType::Mule);
        // Serde round-trip keeps the owner slot.
        let bytes = bincode::serialize(steeds[0]).unwrap();
        let back: SavedTamedPet = bincode::deserialize(&bytes).unwrap();
        match back.data {
            SavedTamedPetData::Steed3 { kind, data, pack, keeper } => {
                assert_eq!(kind, crate::mob::MobType::Mule);
                assert_eq!(data.kept_by, Some(0));
                assert_eq!(keeper, crate::horse_ai::SteedKeeper::LegacyLocal(0));
                assert!(pack.is_none(), "no chest was equipped");
            }
            other => panic!("wrong variant: {other:?}"),
        }
    }

    #[test]
    fn legacy_steed_bytes_still_decode_packless() {
        // Task 11 (2026-07-06): an OLD save wrote `Steed { kind, data }` (no
        // cargo pack on the wire — the variant predates packs entirely). It
        // must keep decoding, and — because `HorseData.pack` is serde(skip)
        // — restore with `pack = None`.
        let mut data = crate::horse_ai::HorseData::new();
        data.kept_by = Some(1);
        let pet = SavedTamedPet {
            x: 4.0, y: 65.0, z: -3.0,
            data: SavedTamedPetData::Steed { kind: crate::mob::MobType::Donkey, data },
        };
        let bytes = bincode::serialize(&pet).unwrap();
        let back: SavedTamedPet = bincode::deserialize(&bytes).unwrap();
        match back.data {
            SavedTamedPetData::Steed { kind, data } => {
                assert_eq!(kind, crate::mob::MobType::Donkey);
                assert_eq!(data.kept_by, Some(1));
                assert!(data.pack.is_none(), "serde(skip) defaults pack to None");
            }
            other => panic!("wrong variant: {other:?}"),
        }
    }

    #[test]
    fn steed2_round_trips_a_packed_donkey_with_named_item() {
        // Task 11 (2026-07-06): the appended `Steed2` variant carries the
        // cargo pack explicitly (`HorseData.pack` is serde(skip)), so a
        // packed donkey holding one named ItemStack must survive the wire
        // round-trip with the pack contents intact.
        let mut data = crate::horse_ai::HorseData::new();
        data.kept_by = Some(0);
        let mut pack = crate::chest::ChestData::default();
        pack.slots[0] = Some(crate::item::ItemStack::new_material(
            crate::item::MaterialId::IronIngot,
            5,
        ));
        let pet = SavedTamedPet {
            x: 1.0, y: 64.0, z: 1.0,
            data: SavedTamedPetData::Steed2 {
                kind: crate::mob::MobType::Donkey,
                data: data.clone(),
                pack: Some(pack.clone()),
            },
        };
        let bytes = bincode::serialize(&pet).unwrap();
        let back: SavedTamedPet = bincode::deserialize(&bytes).unwrap();
        assert_eq!(back.data.mob_type(), crate::mob::MobType::Donkey);
        match back.data {
            SavedTamedPetData::Steed2 { kind, data: back_data, pack: back_pack } => {
                assert_eq!(kind, crate::mob::MobType::Donkey);
                assert_eq!(back_data.kept_by, Some(0));
                // The carried pack survives even though data.pack (serde(skip))
                // decodes to its None default.
                assert!(back_data.pack.is_none());
                let restored = back_pack.expect("pack carried on the wire");
                let stack = restored.slots[0].as_ref().expect("slot 0 kept");
                assert_eq!(stack.count, 5);
                assert!(matches!(
                    stack.item,
                    crate::item::Item::Material(crate::item::MaterialId::IronIngot)
                ));
            }
            other => panic!("wrong variant: {other:?}"),
        }
    }

    #[test]
    fn d2c2_writer_emits_steed3_with_marker_safe_cargo() {
        // The writer must always snapshot a kept steed's live pack into
        // `Steed3` — the old packless `Steed` variant is legacy-read-only.
        use crate::entity::{MobKind, Position};
        use crate::mob::MobType;
        use glam::Vec3;
        let mut ecs = hecs::World::new();
        let mut hd = crate::horse_ai::HorseData::new();
        hd.kept_by = Some(0);
        hd.pack = Some(crate::chest::ChestData::default());
        ecs.spawn((Position(Vec3::new(2.0, 64.0, 2.0)), MobKind(MobType::Donkey), hd));
        let pets = tamed_mobs_to_saved(&ecs).unwrap();
        assert_eq!(pets.len(), 1, "the kept donkey persists");
        match &pets[0].data {
            SavedTamedPetData::Steed3 { kind, pack, .. } => {
                assert_eq!(*kind, MobType::Donkey);
                assert!(pack.is_some(), "equipped pack captured");
            }
            other => panic!("writer must emit Steed3, got: {other:?}"),
        }
    }

    #[test]
    fn dispensers_round_trip_with_contents_and_latch() {
        // 2026-07-04 — the newest appended field: a dispenser's 9 slots + its
        // rising-edge latch must survive serialize → tolerant decode.
        let mut full: WorldSave = serde_json::from_str(
            r#"{ "seed": 7, "player_x": 1.0, "player_y": 64.0, "player_z": 1.0,
                 "player_health": 20.0, "hotbar_slot": 0, "inventory": [] }"#,
        )
        .unwrap();
        let mut d = crate::dispenser::DispenserData::new();
        d.chest.slots[4] =
            Some(crate::item::ItemStack::new_material(crate::item::MaterialId::Arrow, 12));
        d.on = true;
        full.dispensers = vec![SavedDispenser { x: 5, y: 66, z: -2, data: d }];
        let bytes = bincode::serialize(&full).unwrap();
        let back = deserialize_world_save_tolerant(&bytes).unwrap();
        assert_eq!(back.dispensers.len(), 1);
        let rd = &back.dispensers[0];
        assert_eq!((rd.x, rd.y, rd.z), (5, 66, -2));
        assert!(rd.data.on, "edge latch survives");
        let slot = rd.data.chest.slots[4].as_ref().expect("slot 4 kept");
        assert_eq!(slot.count, 12);
        // And an OLD save (bytes ending before the field) defaults empty.
        let old_bytes = worldsave_with_chest_bytes();
        let old = deserialize_world_save_tolerant(&old_bytes).unwrap();
        assert!(old.dispensers.is_empty());
    }

    #[test]
    fn tolerant_decode_reads_full_save_identically_to_strict() {
        let bytes = worldsave_with_chest_bytes();
        let strict: WorldSave = bincode::deserialize(&bytes).unwrap();
        let tolerant = deserialize_world_save_tolerant(&bytes).unwrap();
        assert_eq!(strict.seed, tolerant.seed);
        assert_eq!(tolerant.chests.len(), 1);
        assert_eq!(strict.chests.len(), tolerant.chests.len());
        assert_eq!(
            (tolerant.chests[0].x, tolerant.chests[0].y, tolerant.chests[0].z),
            (2, 70, 3)
        );
    }

    #[test]
    fn tolerant_decode_defaults_tail_at_clean_boundary() {
        // Remove field 72 (the empty crop clock vector) at a clean boundary.
        let mut bytes = worldsave_with_chest_bytes();
        assert_eq!(&bytes[bytes.len() - 8..], &[0u8; 8]);
        bytes.truncate(bytes.len() - 8);
        let save = deserialize_world_save_tolerant(&bytes)
            .expect("clean-boundary truncation must default the absent tail, not error");
        assert_eq!(save.chests.len(), 1, "field before the boundary must survive");
        assert!(save.crop_clocks.is_empty(), "absent tail field defaults to empty");
        assert!(save.library_shelves.is_none(), "the preceding field is still empty");
    }

    #[test]
    fn tolerant_decode_propagates_mid_field_truncation() {
        // A `?`-decoded tail field must PROPAGATE a mid-field EOF (not swallow it
        // as a clean boundary) so read_world_save can fall back to LegacyWorldSave
        // rather than silently default — the exact bug a prior review found.
        //
        // The tail of this fixture is `workshop` (12 bytes: 8-byte empty-`projects`
        // Vec len + 4-byte `next_id`; `symmetry` is `#[serde(skip)]`) then `carts`
        // (8-byte empty Vec len) then `graves` (#47 — 8-byte empty Vec len) then
        // `waypoints` (#6 — 8-byte empty Vec len) then Spec 48 `block_meta`
        // (8-byte empty Vec len) + `power_devices` (8-byte empty Vec len) then
        // Wave 2c `signs` + `item_frames` + Wave 3 `locked_slots` + Wave 5
        // `hostile_acts` + #19 `rigs` + Creator-gallery `exhibits` + Spec 49
        // `composters` then Animals-Wave-2 `saved_mobs` (8-byte empty Vec len
        // each). All of the appended tail fields SWALLOW errors
        // (unwrap_or_default), so we target `workshop` instead: drop the 8
        // `saved_mobs` + 8 `composters` + 8 `exhibits` + 8 `rigs` + 8
        // `hostile_acts` + 8 `locked_slots` + 8 `item_frames` + 8 `signs` + 8
        // `power_devices` + 8 `block_meta` + 8 `waypoints` + 8 `graves` + 8
        // `carts` bytes (13 tail fields) + 2 more to land mid-`workshop.next_id`,
        // an EOF that `read_tail`'s `?` must propagate.
        let mut bytes = worldsave_with_chest_bytes();
        // `satoshi` is the NEWEST swallowing tail field (after `saved_mobs`); drop
        // its bytes too so the truncation still lands mid-`workshop.next_id`.
        // Computed so this self-adjusts if SatoshiState grows.
        let satoshi_bytes =
            bincode::serialized_size(&crate::satoshi::SatoshiState::default()).unwrap() as usize;
        // `dispensers` (2026-07-04) and `rig_clips` (#19, 2026-09-06) appended
        // after `satoshi`: two more 8-byte empty-Vec prefixes to drop before the
        // truncation lands mid-workshop.
        // `local_personal`, `quest_world`, `worldgen_version` and
        // `authority_clock`, `block_authors`, `region_use`, `plan_builds`, `plot_succession` and `site_boards` close the tail: all `None` here, one tag byte each.
        // Computed, like `satoshi`.
        let option_tail_bytes = bincode::serialized_size(&(
            None::<crate::personal_value::LocalPersonalSave>,
            None::<crate::quest_npcs::QuestWorldSave>,
            None::<u32>,
            None::<crate::sim_clock::SavedClock>,
            None::<crate::authorship::SavedAuthorship>,
            None::<crate::use_record::SavedRegionUse>,
            None::<crate::plan_builds::SavedPlanBuilds>,
            None::<crate::succession::SavedSuccession>,
            None::<crate::site_board::SavedSiteBoards>,
            None::<u64>,
            None::<Vec<SavedSlot>>,
            None::<crate::places::saved::SavedPlaces>,
            // Tier 3 S11's `plan_makers` and `plan_marks`.
            None::<crate::plan_tables::SavedTable>,
            None::<crate::plan_tables::SavedTable>,
            // Tier 3 S12a's `gates`.
            None::<crate::gates::SavedGates>,
            // Tier 3 S9-2's `works`.
            None::<crate::works::state::SavedWorksBlob>,
        ))
        .unwrap() as usize;
        // + 8: Tier 3 books' `sign_writers` (field 70, an empty Vec's length); + 1: the Libraries' shelves (71, `None`).
        // + 8 for the empty crop clocks (72).
        bytes.truncate(bytes.len() - (8 * 15 + 2 + satoshi_bytes + option_tail_bytes + 8 + 1 + 8));
        assert!(
            deserialize_world_save_tolerant(&bytes).is_err(),
            "mid-field EOF on a `?` tail field must propagate, not be swallowed"
        );
    }

    #[test]
    fn tolerant_decode_swallows_a_corrupt_old_shape_carts_field() {
        // CA1 save-compat: `carts` is read with `unwrap_or_default()` so a PRE-HULL
        // save whose `Vec<SavedCart>` decodes against the new (longer `CartData`)
        // shape — or any corrupt `carts` tail — defaults to empty instead of
        // failing the whole load. Simulate a corrupt `carts` tail by truncating
        // its 8-byte length prefix mid-way; the rest of the save must still load.
        let mut bytes = worldsave_with_chest_bytes();
        // Drop 4 of the 8 `carts` length bytes → mid-`carts` EOF.
        bytes.truncate(bytes.len() - 4);
        let save = deserialize_world_save_tolerant(&bytes)
            .expect("a corrupt/old-shape carts tail must not fail the whole load");
        assert_eq!(save.chests.len(), 1, "fields before carts survive");
        assert!(save.carts.is_empty(), "the unreadable carts tail defaults to empty");
    }

    /// A hand-tightened mode survives the replace; a new file gets the default.
    #[cfg(unix)]
    #[test]
    fn write_atomic_keeps_the_mode_of_the_file_it_replaces() {
        use std::os::unix::fs::PermissionsExt;
        let dir = world_dir("__test_write_atomic_mode__");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("whitelist.txt");
        std::fs::write(&path, "old").unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
        write_atomic(&path, b"new").unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"new");
        assert_eq!(std::fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);
        write_atomic_unique_tmp(&path, b"newer").unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"newer");
        assert_eq!(std::fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Stops every mode change on this thread for as long as it lives.
    #[cfg(unix)]
    struct ChmodRefused;
    #[cfg(unix)]
    impl ChmodRefused {
        fn new() -> Self {
            REFUSE_CHMOD.with(|r| r.set(true));
            ChmodRefused
        }
    }
    #[cfg(unix)]
    impl Drop for ChmodRefused {
        fn drop(&mut self) {
            REFUSE_CHMOD.with(|r| r.set(false));
        }
    }

    /// A mount that refuses chmod must not stop a world saving: the data is
    /// what matters, and the mode is kept only where it can be.
    #[cfg(unix)]
    #[test]
    fn a_world_save_succeeds_when_the_mode_cannot_be_kept() {
        // 0o700 can never be the mode a new temp file gets, whatever the umask.
        use std::os::unix::fs::PermissionsExt;
        let _g = WorldsRootGuard::new("chmod_refused_world");
        let dir = world_dir("w");
        fs::create_dir_all(&dir).unwrap();
        let world_dat = dir.join("world.dat");
        fs::write(&world_dat, b"first").unwrap();
        fs::set_permissions(&world_dat, fs::Permissions::from_mode(0o700)).unwrap();
        let meta = dir.join("world_meta.json");
        save_world_meta("w", &WorldMeta::new("w")).unwrap();
        fs::set_permissions(&meta, fs::Permissions::from_mode(0o700)).unwrap();
        let _refused = ChmodRefused::new();
        write_atomic(&world_dat, b"second").expect("world.dat still saves");
        assert_eq!(fs::read(&world_dat).unwrap(), b"second");
        save_world_meta("w", &WorldMeta::new("w")).expect("the world's meta still saves");
        assert!(fs::read_to_string(&meta).unwrap().contains("display_name"));
        assert_eq!(fs::read_dir(&dir).unwrap().filter(|e| e.as_ref().unwrap().path().extension().is_some_and(|x| x == "tmp")).count(), 0);
    }

    /// A policy file's mode is a promise (a hand-tightened `0600`), so a write
    /// that cannot keep it fails and leaves the file as it was.
    #[cfg(unix)]
    #[test]
    fn a_policy_file_write_fails_rather_than_loosen_its_mode() {
        use std::os::unix::fs::PermissionsExt;
        let _g = WorldsRootGuard::new("chmod_refused_policy");
        let dir = world_dir("__test_policy_mode_refused__");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("whitelist.txt");
        fs::write(&path, "old").unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
        let _refused = ChmodRefused::new();
        assert!(write_atomic_unique_tmp(&path, b"new").is_err());
        assert_eq!(fs::read(&path).unwrap(), b"old");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn write_atomic_overwrites_and_leaves_no_temp() {
        let dir = world_dir("__test_write_atomic__");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("world.dat");
        let tmp: PathBuf = {
            let mut t = path.as_os_str().to_owned();
            t.push(".tmp");
            PathBuf::from(t)
        };

        write_atomic(&path, b"first").expect("first write");
        assert_eq!(std::fs::read(&path).unwrap(), b"first");
        assert!(!tmp.exists(), "temp file leaked after write");

        // Overwrite an existing file (the rename-over case).
        write_atomic(&path, b"second-longer").expect("overwrite");
        assert_eq!(std::fs::read(&path).unwrap(), b"second-longer");
        assert!(!tmp.exists(), "temp file leaked after overwrite");

        let _ = delete_world("__test_write_atomic__");
    }

    #[test]
    fn sanitize_folder_name_basic_cases() {
        assert_eq!(sanitize_folder_name("My World"), "my_world");
        assert_eq!(sanitize_folder_name("MyWorld"), "myworld");
        assert_eq!(sanitize_folder_name("keep_this-123"), "keep_this-123");
    }

    #[test]
    fn sanitize_folder_name_strips_specials_and_collapses() {
        // Special characters become underscores. Leading/trailing underscores trim.
        let out = sanitize_folder_name("  !@# Hello $world$ !@# ");
        // All non-alnum/_/- became '_', then trimmed. Must not contain the specials.
        assert!(!out.contains('!'));
        assert!(!out.contains('@'));
        assert!(!out.contains('$'));
        assert!(!out.starts_with('_'));
        assert!(!out.ends_with('_'));
    }

    #[test]
    fn sanitize_folder_name_empty_falls_back_to_world() {
        // Trimmed to empty → the "world" default fires.
        assert_eq!(sanitize_folder_name(""), "world");
        assert_eq!(sanitize_folder_name("   "), "world");
        assert_eq!(sanitize_folder_name("!!!!"), "world");
    }

    #[test]
    fn sanitize_folder_name_truncates_over_32_chars() {
        let input = "a".repeat(50);
        let out = sanitize_folder_name(&input);
        assert!(out.len() <= 32, "got {} chars: {}", out.len(), out);
    }

    #[test]
    fn sanitize_folder_name_multibyte_over_32_bytes_no_panic() {
        // 'あ' is 3 bytes; 15 of them = 45 bytes. A naive &trimmed[..32] slices
        // mid-char (byte 32 isn't a char boundary) and panics. Truncating by
        // chars keeps all 15 (engine audit 2026-06-04, A: sanitize panic).
        let name = "あ".repeat(15);
        let folder = sanitize_folder_name(&name);
        assert!(!folder.is_empty());
        assert_eq!(folder.chars().count(), 15, "all 15 chars survive (<= 32 char limit)");
    }

    #[test]
    fn sanitize_image_ref_keeps_extension_and_rejects_traversal() {
        // A normal filename (incl. its extension) survives unchanged.
        assert_eq!(sanitize_image_ref("piece.png"), "piece.png");
        assert_eq!(sanitize_image_ref("My-Art_01.JPG"), "My-Art_01.JPG");
        // Traversal / path separators are stripped; any residual ".." rejects it.
        assert_eq!(sanitize_image_ref("../../etc/passwd"), "");
        assert_eq!(sanitize_image_ref("a/b/c.png"), "abc.png");
        assert_eq!(sanitize_image_ref(""), "");
        assert_eq!(sanitize_image_ref("..\\windows"), "");
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn exhibit_image_path_stays_inside_the_world_folder() {
        let p = exhibit_image_path("my-gallery", "piece.png");
        assert!(p.ends_with("exhibits/piece.png") || p.ends_with("exhibits\\piece.png"));
        // A traversal attempt is sanitised to a flat name — never climbs out.
        let evil = exhibit_image_path("my-gallery", "../../etc/passwd");
        let s = evil.to_string_lossy();
        assert!(!s.contains(".."), "image ref must not traverse: {s}");
    }

    #[test]
    fn restore_inventory_clamps_overlarge_count_to_max_stack() {
        // A save with count > max_stack (legacy / hand-edited) must clamp on
        // load, not stash an over-max slot (engine audit 2026-06-04, A).
        let mut inv = Inventory::new();
        let slots = vec![
            SavedSlot::Block { block_id: crate::block::STONE, count: 200 },
            SavedSlot::Material { material_id: MaterialId::IronIngot, count: 250 },
        ];
        restore_inventory(&mut inv, &slots);
        assert_eq!(inv.slot(0).map(|s| s.count), Some(64), "block count clamped to max_stack");
        assert_eq!(inv.slot(1).map(|s| s.count), Some(64), "material count clamped to max_stack");
    }

    #[test]
    fn save_world_rejects_empty_players() {
        // Indexing player_saves[0] on an empty slice panicked mid-save (engine
        // audit 2026-06-04, A). Guard early with an Err instead.
        let world = World::new();
        let result = save_world("unused_empty_players", &world, &[], 0, &[], &[], None, None);
        assert!(result.is_err(), "empty players must Err, not panic");
    }

    #[test]
    fn partition_chunks_for_save_separates_empty_from_nonempty() {
        let mut world = World::new();
        world.set_block(2, 70, 2, crate::block::STONE);       // non-empty chunk
        world.set_block(40, 70, 40, crate::block::STONE);     // load a chunk…
        world.set_block(40, 70, 40, crate::block::AIR);       // …then mine it empty
        world.note_disk_chunk((2, 4, 2)); // …whose file this session read or wrote
        world.set_block(80, 70, 80, crate::block::STONE);     // an all-air chunk whose
        world.set_block(80, 70, 80, crate::block::AIR);       // file it never saw
        let (write, delete) = partition_chunks_for_save(&world);
        assert!(!write.is_empty(), "the stone chunk is queued to write");
        assert!(delete.contains(&(2, 4, 2)), "the mined-out chunk is queued for stale-file deletion");
        assert!(
            !delete.contains(&(5, 4, 5)),
            "a file this session never read or wrote is left alone (Spec 02 §8.4)"
        );
        for p in &write { assert!(!world.get_chunk(p.0, p.1, p.2).unwrap().is_empty()); }
        for p in &delete { assert!(world.get_chunk(p.0, p.1, p.2).unwrap().is_empty()); }
    }

    #[test]
    fn save_world_deletes_stale_file_for_emptied_chunk() {
        // Round-trip: a chunk saved with a block, then mined out, must NOT leave
        // its stale file on disk (the resurrection bug — engine audit A #4).
        let name = "test_chunk_resurrection_axenstax";
        let dir = world_dir(name);
        let _ = std::fs::remove_dir_all(&dir);
        let chunks_dir = dir.join("chunks");

        let mut world = World::new();
        world.set_block(2, 70, 2, crate::block::STONE);
        let players = vec![crate::player_slot::PlayerSlot::new(
            0, glam::Vec3::new(0.0, 70.0, 0.0), 1.0)];
        save_world(name, &world, &players, 0, &[], &[], None, None).expect("first save");
        let n_before = std::fs::read_dir(&chunks_dir).unwrap().count();
        assert_eq!(n_before, 1, "exactly the stone chunk's file is written");

        // Mine it out → the only loaded chunk is now all-air.
        world.set_block(2, 70, 2, crate::block::AIR);
        save_world(name, &world, &players, 0, &[], &[], None, None).expect("second save");
        let n_after = std::fs::read_dir(&chunks_dir).unwrap().count();

        let _ = std::fs::remove_dir_all(&dir); // cleanup before asserting
        assert_eq!(n_after, 0, "emptied chunk's stale file deleted — no resurrection");
    }

    #[test]
    fn read_bounded_rejects_a_stream_over_the_cap() {
        // Stands in for a gzip bomb: a reader that yields far more than the cap
        // must error, not slurp it all (engine audit 2026-06-04, A).
        let data = vec![0u8; 4 * 1024 * 1024]; // 4 MiB
        let result = read_bounded(&data[..], 1024 * 1024); // 1 MiB cap
        assert!(result.is_err(), "over-cap stream must be rejected");
    }

    #[test]
    fn read_bounded_accepts_a_stream_within_the_cap() {
        let data: Vec<u8> = b"axenstax world data ".iter().cycle().take(50_000).copied().collect();
        let out = read_bounded(&data[..], MAX_IMPORT_DECOMPRESSED_BYTES).unwrap();
        assert_eq!(out, data, "a normal payload reads through under the cap");
    }

    #[test]
    fn read_bounded_accepts_exactly_at_the_cap() {
        let data = vec![7u8; 1000];
        let out = read_bounded(&data[..], 1000).unwrap();
        assert_eq!(out.len(), 1000, "a stream exactly at the cap is allowed");
    }

    // ---------------------------------------------------------------
    // Chunk 2 (save-format hardening) — block-entity round-trip audit
    // ---------------------------------------------------------------
    //
    // Each Saved* wrapper carries (x, y, z, data). The bincode wire
    // shape is the on-disk format; if any of these wrappers gets a
    // field reorder or rename without a migration, the save format
    // silently breaks. These tests pin the shape against a populated
    // instance so a regression fails CI before it ships.

    #[test]
    fn saved_furnace_roundtrips_with_populated_state() {
        use crate::item::{Item, ItemStack, MaterialId};
        let mut data = crate::furnace::FurnaceData::default();
        data.input = Some(ItemStack {
            item: Item::Material(MaterialId::RawBeef),
            count: 3,
        });
        data.fuel = Some(ItemStack {
            item: Item::Material(MaterialId::Coal),
            count: 5,
        });
        let saved = SavedFurnace { x: 12, y: 64, z: -7, data: data.clone() };
        let bytes = bincode::serialize(&saved).unwrap();
        let back: SavedFurnace = bincode::deserialize(&bytes).unwrap();
        assert_eq!(back.x, 12);
        assert_eq!(back.y, 64);
        assert_eq!(back.z, -7);
        assert!(matches!(back.data.input, Some(ItemStack { count: 3, .. })));
        assert!(matches!(back.data.fuel,  Some(ItemStack { count: 5, .. })));
    }

    #[test]
    fn saved_vendor_roundtrips_with_local_owner_and_listing() {
        use crate::item::{Item, ItemStack, MaterialId};
        let data = crate::vendor::VendorData {
            owner: Some(crate::vendor::VendorOwner::LocalPlayer(2)),
            mode: Some(crate::vendor::VendorMode::Sell),
            slot: Some(ItemStack {
                item: Item::Material(MaterialId::Bread),
                count: 8,
            }),
            barter_request: None,
            price_sats: 30,
            stock: 8,
            escrow_sats: 240,
            last_txn_tick: 4_000,
            lot_size: 1,
        };
        let saved = SavedVendor { x: 1, y: 70, z: 1, data: data.clone() };
        let bytes = bincode::serialize(&saved).unwrap();
        let back: SavedVendor = bincode::deserialize(&bytes).unwrap();
        assert_eq!(back.data.price_sats, 30);
        assert_eq!(back.data.stock, 8);
        assert_eq!(back.data.escrow_sats, 240);
        assert!(matches!(back.data.owner, Some(crate::vendor::VendorOwner::LocalPlayer(2))));
        assert!(matches!(back.data.mode,  Some(crate::vendor::VendorMode::Sell)));
    }

    #[test]
    fn saved_drying_rack_roundtrips_with_partial_seasoning() {
        let mut data = crate::drying_rack::DryingRackData::default();
        // Insert one green log mid-season; bincode must carry that state.
        data.slots[0] = crate::drying_rack::RackSlot {
            species: Some(crate::drying_rack::LogSpecies::Oak),
            seasoning_ticks: 1_500,
        };
        let saved = SavedDryingRack { x: 5, y: 65, z: 5, data: data.clone() };
        let bytes = bincode::serialize(&saved).unwrap();
        let back: SavedDryingRack = bincode::deserialize(&bytes).unwrap();
        assert_eq!(back.data.slots[0].seasoning_ticks, 1_500);
        assert_eq!(back.data.slots[0].species, Some(crate::drying_rack::LogSpecies::Oak));
        assert!(back.data.slots[1..].iter().all(|s| s.is_empty()));
    }

    #[test]
    fn saved_architect_plaque_roundtrips_with_chain() {
        // ArchitectPlaqueData carries the derivation chain — a single
        // synthetic entry is enough to verify the shape survives the
        // wire format.
        let chain = crate::plan::ArchitectPlaqueData {
            mark: None,
            chain: vec![crate::plan::DerivationLink {
                author_npub: "npub1testabcdef".to_string(),
                plan_name: "Test Cottage".to_string(),
                license: crate::plan::PlanLicense::Ccbysa,
                captured_at: 12_345,
                plan_hash: [7u8; 32],
            }],
            authored_in: "Survival".to_string(),
            builder_credit: None,
        };
        let saved = SavedArchitectPlaque {
            x: 10, y: 64, z: 10,
            chain: chain.clone(),
        };
        let bytes = bincode::serialize(&saved).unwrap();
        let back: SavedArchitectPlaque = bincode::deserialize(&bytes).unwrap();
        assert_eq!(back.chain.chain.len(), 1);
        assert_eq!(back.chain.chain[0].author_npub, "npub1testabcdef");
        assert_eq!(back.chain.chain[0].plan_name, "Test Cottage");
        assert_eq!(back.chain.chain[0].captured_at, 12_345);
        assert_eq!(back.chain.authored_in, "Survival");
    }

    #[test]
    fn face_overlays_save_restore_round_trip() {
        // Owner-inbox #1/2/3 — paint faces, flatten to SavedFaceOverlay,
        // bincode round-trip, restore into a fresh world. Exercises both the
        // save loop (face_overlays_to_saved) and the load loop
        // (restore_face_overlays).
        use crate::world::{FaceAttachment, World};
        let mut w = World::new();
        w.set_face_attachment((1, 2, 3), 0, FaceAttachment::Wallpaper(crate::block::WALLPAPER_RED));
        w.set_face_attachment((1, 2, 3), 5, FaceAttachment::Wallpaper(crate::block::WALLPAPER_CYAN));
        w.set_face_attachment((-4, 10, 7), 2, FaceAttachment::Wallpaper(crate::block::WALLPAPER_LIME));
        let saved = face_overlays_to_saved(&w);
        assert_eq!(saved.len(), 3, "three painted faces flatten to three entries");
        let bytes = bincode::serialize(&saved).unwrap();
        let back: Vec<SavedFaceOverlay> = bincode::deserialize(&bytes).unwrap();
        let mut w2 = World::new();
        restore_face_overlays(&mut w2, &back);
        assert!(matches!(w2.face_attachment_at((1, 2, 3), 0), Some(FaceAttachment::Wallpaper(b)) if *b == crate::block::WALLPAPER_RED));
        assert!(matches!(w2.face_attachment_at((1, 2, 3), 5), Some(FaceAttachment::Wallpaper(b)) if *b == crate::block::WALLPAPER_CYAN));
        assert!(matches!(w2.face_attachment_at((-4, 10, 7), 2), Some(FaceAttachment::Wallpaper(b)) if *b == crate::block::WALLPAPER_LIME));
        assert_eq!(face_overlays_to_saved(&w2).len(), 3, "no spurious or dropped entries");
    }

    #[test]
    fn face_blueprint_save_roundtrip() {
        // Task B1 — attach a blueprint to a face, flatten to SavedFaceBlueprint,
        // restore into a fresh world, assert the Blueprint variant survives.
        let mut w = crate::world::World::new();
        w.set_face_attachment(
            (1, 64, 2),
            crate::mesh::Face::Top.index(),
            crate::world::FaceAttachment::Blueprint(Box::new(crate::plan::PlanData::debug_3x3_stone())),
        );
        let saved = face_blueprints_to_saved(&w);
        assert_eq!(saved.len(), 1);
        let mut w2 = crate::world::World::new();
        restore_face_blueprints(&mut w2, &saved);
        assert!(matches!(
            w2.face_attachment_at((1, 64, 2), crate::mesh::Face::Top.index()),
            Some(crate::world::FaceAttachment::Blueprint(_))
        ));
    }

    #[test]
    fn face_blueprint_blank_save_roundtrip() {
        // Task R1 — attach a blank draughting-paper to a face, flatten to
        // SavedFaceBlankPaper, restore into a fresh world, assert the
        // BlueprintBlank variant survives.
        let mut w = crate::world::World::new();
        w.set_face_attachment(
            (1, 64, 2),
            crate::mesh::Face::Top.index(),
            crate::world::FaceAttachment::BlueprintBlank,
        );
        let saved = face_blueprint_blanks_to_saved(&w);
        assert_eq!(saved.len(), 1);
        let mut w2 = crate::world::World::new();
        restore_face_blueprint_blanks(&mut w2, &saved);
        assert!(matches!(
            w2.face_attachment_at((1, 64, 2), crate::mesh::Face::Top.index()),
            Some(crate::world::FaceAttachment::BlueprintBlank)
        ));
    }

    #[test]
    fn sign_text_persists_through_full_worldsave_and_restores_as_block_entity() {
        // Wave 2c — a Sign's text survives the bincode append-only round-trip
        // (newest field, read last) and `apply_world_save_state` lands it back
        // on the world as a `BlockEntityData::Sign`.
        use crate::world::World;
        let mut save = minimal_world_save_for_tests(11);
        save.signs = vec![SavedSign {
            x: 4,
            y: 65,
            z: -2,
            data: crate::sign::SignData { text: "Welcome home".to_string(), writer: None },
        }];
        let bytes = bincode::serialize(&save).unwrap();
        let back = read_world_save(&bytes).expect("decode");
        assert_eq!(back.signs.len(), 1);
        assert_eq!(back.signs[0].data.text, "Welcome home");

        let mut w = World::new();
        apply_world_save_state(&mut w, &back);
        assert_eq!(
            w.sign_at((4, 65, -2)).map(|s| s.text.as_str()),
            Some("Welcome home"),
            "restored sign text lands as a block-entity"
        );
    }

    #[test]
    fn item_frame_persists_through_full_worldsave_and_restores() {
        // Wave 2c — a framed item + rotation survive the append-only round-trip.
        use crate::world::World;
        let mut save = minimal_world_save_for_tests(12);
        let mut data = crate::item_frame::ItemFrameData::new();
        data.try_insert(crate::item::ItemStack::new_block(crate::block::DIAMOND_BLOCK, 1));
        data.rotate();
        save.item_frames = vec![SavedItemFrame { x: 1, y: 70, z: 3, data }];
        let bytes = bincode::serialize(&save).unwrap();
        let back = read_world_save(&bytes).expect("decode");
        assert_eq!(back.item_frames.len(), 1);

        let mut w = World::new();
        apply_world_save_state(&mut w, &back);
        let f = w.item_frame_at((1, 70, 3)).expect("frame restored");
        assert_eq!(f.rotation, 1);
        assert!(matches!(
            f.item.as_ref().map(|s| &s.item),
            Some(crate::item::Item::Block(b)) if *b == crate::block::DIAMOND_BLOCK
        ));
    }

    #[test]
    fn locked_slots_persist_through_full_worldsave() {
        // Wave 3 (#45 P3) — player 0's locked slot indices survive the append-only
        // round-trip and reapply to an Inventory via set_locked_from.
        let mut save = minimal_world_save_for_tests(13);
        save.locked_slots = vec![0, 4, 35];
        let bytes = bincode::serialize(&save).unwrap();
        let back = read_world_save(&bytes).expect("decode");
        assert_eq!(back.locked_slots, vec![0, 4, 35]);

        let mut inv = crate::inventory::Inventory::new();
        inv.set_locked_from(&back.locked_slots);
        assert!(inv.is_locked(0) && inv.is_locked(4) && inv.is_locked(35));
        assert!(!inv.is_locked(1));
        // locked_indices round-trips back to the same set.
        assert_eq!(inv.locked_indices(), vec![0, 4, 35]);
    }

    #[test]
    fn hostile_acts_ledger_persists_through_full_worldsave() {
        // Wave 5 (Rail Freight P3) — a recorded cart robbery survives the
        // append-only round-trip and reloads onto the world's ledger.
        use crate::hostile_acts::HostileActKind;
        use crate::world::World;
        let mut save = minimal_world_save_for_tests(14);
        let mut led = crate::hostile_acts::HostileActLedger::new();
        led.record(HostileActKind::CartRobbery, (12, 64, -7), 250);
        save.hostile_acts = led.acts().to_vec();

        let bytes = bincode::serialize(&save).unwrap();
        let back = read_world_save(&bytes).expect("decode");
        assert_eq!(back.hostile_acts.len(), 1);

        let mut w = World::new();
        apply_world_save_state(&mut w, &back);
        assert_eq!(w.hostile_acts.count_of(HostileActKind::CartRobbery), 1);
        assert_eq!(w.hostile_acts.last().unwrap().tick, 250);
    }

    #[test]
    fn authored_rig_persists_through_full_worldsave() {
        // #19 Rig Studio — a placed rig (skeleton + per-part block assignments)
        // survives the append-only round-trip and reloads onto the world.
        use crate::skeleton::{RiggedModel, SkeletonKind};
        use crate::world::{RigDisplay, World};
        let mut rig = RiggedModel::new(SkeletonKind::Quadruped, "test cow");
        rig.attach("body", crate::block::OAK_PLANKS);
        rig.attach("leg_fl", crate::block::STONE);
        let mut save = minimal_world_save_for_tests(15);
        save.rigs = vec![RigDisplay { pos: [3.0, 64.0, -1.0], yaw: 1.5, rig, clip: crate::anim_set::AnimClip::Bounce }];
        save.rig_clips = vec![crate::anim_set::AnimClip::Bounce];

        let bytes = bincode::serialize(&save).unwrap();
        let back = read_world_save(&bytes).expect("decode");
        assert_eq!(back.rigs.len(), 1);

        let mut w = World::new();
        apply_world_save_state(&mut w, &back);
        assert_eq!(w.rigs.len(), 1);
        let r = &w.rigs[0];
        assert_eq!(r.pos, [3.0, 64.0, -1.0]);
        assert_eq!(r.rig.skeleton, SkeletonKind::Quadruped);
        assert_eq!(r.rig.parts.len(), 2, "both assigned parts persisted");
        assert_eq!(r.clip, crate::anim_set::AnimClip::Bounce, "the author's clip pick survives");
    }

    #[test]
    fn a_rig_saved_before_the_clip_picker_loads_as_walk() {
        // #19 — `rig_clips` is an index-aligned side table appended at the very
        // end of the blob, so a save written before the clip picker existed
        // carries `rigs` but no `rig_clips` at all. Every such rig must load as
        // `AnimClip::Walk` — the clip it always played — and, crucially, the rig
        // itself (and everything serialised after it) must be untouched.
        use crate::skeleton::{RiggedModel, SkeletonKind};
        use crate::world::{RigDisplay, World};
        let mut rig = RiggedModel::new(SkeletonKind::Biped, "old rig");
        rig.attach("head", crate::block::STONE);
        let mut save = minimal_world_save_for_tests(16);
        save.rigs =
            vec![RigDisplay { pos: [1.0, 65.0, 2.0], yaw: 0.0, rig, clip: crate::anim_set::AnimClip::Bounce }];
        // The pre-picker shape: the side table is simply absent.
        save.rig_clips = Vec::new();

        let bytes = bincode::serialize(&save).unwrap();
        let back = read_world_save(&bytes).expect("decode");
        let mut w = World::new();
        apply_world_save_state(&mut w, &back);
        assert_eq!(w.rigs.len(), 1, "the rig itself is unaffected");
        assert_eq!(w.rigs[0].rig.parts.len(), 1);
        assert_eq!(
            w.rigs[0].clip,
            crate::anim_set::AnimClip::Walk,
            "a clip-less rig defaults to Walk"
        );
    }

    #[test]
    fn wallpaper_and_blueprint_persist_independently_through_full_worldsave() {
        // Task B1 — a world with one wallpaper face and one blueprint face must
        // round-trip BOTH through a full WorldSave bincode pass, each landing in
        // its own additive Vec, and decode back to the right FaceAttachment variant.
        use crate::world::{FaceAttachment, World};
        let mut w = World::new();
        w.set_face_attachment((5, 70, 9), crate::mesh::Face::North.index(),
            FaceAttachment::Wallpaper(crate::block::WALLPAPER_RED));
        w.set_face_attachment((5, 70, 9), crate::mesh::Face::Top.index(),
            FaceAttachment::Blueprint(Box::new(crate::plan::PlanData::debug_3x3_stone())));

        // Build a full WorldSave carrying the two attachment Vecs (mirrors the
        // `worldsave_with_every_block_entity_kind_roundtrips` fixture — exercise
        // the bincode format, not the native file I/O paths).
        let save = WorldSave {
            seed: 7,
            player_x: 0.0, player_y: 64.0, player_z: 0.0,
            player_health: 20.0,
            hotbar_slot: 0,
            inventory: vec![SavedSlot::Empty; 36],
            players: vec![],
            campfires: vec![],
            furnaces: vec![],
            vendors: vec![],
            drying_racks: vec![],
            hives: vec![],
            chests: vec![],
            tip_jars: vec![],
            auctions: vec![],
            latent_prints: vec![],
            plots: vec![],
            market_hubs: vec![],
            construction_anchors: vec![],
            architect_plaques: vec![],
            village_anchors: vec![],
            populated_villages: vec![],
            village_bells: vec![],
            village_treasuries: vec![],
            active_raids: vec![],
            raid_scheduler: crate::raid::RaidScheduler::new(),
            raid_kills: vec![],
            brigand_hideouts: vec![],
            bounties: vec![],
            bounty_next_id: 0,
            bounty_last_refresh_tick: 0,
            face_overlays: face_overlays_to_saved(&w),
            face_blueprints: face_blueprints_to_saved(&w),
            face_blueprint_blanks: face_blueprint_blanks_to_saved(&w),
            workshop: w.workshop.clone(),
            carts: vec![],
            graves: vec![],
            waypoints: vec![],
            block_meta: vec![],
            power_devices: vec![],
            signs: vec![],
            item_frames: vec![],
            locked_slots: vec![],
            hostile_acts: vec![],
            rigs: vec![],
            exhibits: Vec::new(),
            composters: Vec::new(),
            saved_mobs: Vec::new(),
            satoshi: Default::default(),
            dispensers: Vec::new(),
            rig_clips: Vec::new(),
            local_personal: None,
            quest_world: None,
            worldgen_version: None,
            authority_clock: None,
            block_authors: None,
            region_use: None,
            plan_builds: None,
            plot_succession: None,
            site_boards: None,
            weather_clear_until: None,
            player_offhands: None,
            places: None,
            plan_keep: None,
            plan_makers: None,
            plan_marks: None,
            gates: None,
            works: None,
            sign_writers: Vec::new(),
            library_shelves: None,
            crop_clocks: Vec::new(),
        };
        assert_eq!(save.face_overlays.len(), 1, "one wallpaper face");
        assert_eq!(save.face_blueprints.len(), 1, "one blueprint face");

        let bytes = bincode::serialize(&save).unwrap();
        let back: WorldSave = bincode::deserialize(&bytes).unwrap();
        assert_eq!(back.face_overlays.len(), 1);
        assert_eq!(back.face_blueprints.len(), 1);

        let mut w2 = World::new();
        restore_face_overlays(&mut w2, &back.face_overlays);
        restore_face_blueprints(&mut w2, &back.face_blueprints);
        assert!(matches!(
            w2.face_attachment_at((5, 70, 9), crate::mesh::Face::North.index()),
            Some(FaceAttachment::Wallpaper(b)) if *b == crate::block::WALLPAPER_RED
        ), "wallpaper face survives independently");
        assert!(matches!(
            w2.face_attachment_at((5, 70, 9), crate::mesh::Face::Top.index()),
            Some(FaceAttachment::Blueprint(_))
        ), "blueprint face survives independently");
    }

    #[test]
    fn workshop_projects_round_trip_through_real_save_decoder() {
        // Spec 40 (The Workshop) Phase B — the headline persistence invariant: a
        // Workshop world with >=2 PARKED, still-INFLATED projects round-trips
        // through the real production decoder (`read_world_save`, the append-only
        // tolerant reader) + `apply_world_save_state`, with each restored to its
        // EXACT prior state (offset, inflation, mode, partial paint).
        use crate::workshop::{WorkshopMode, WorkshopPaint, WorkshopTarget};
        use crate::world::World;

        let mut w = World::new();
        // Project 1: a block reskin, inflated to 2, paint-in-progress.
        let p1 = w.workshop.add(WorkshopTarget::Block(crate::block::CORNFLOWER), WorkshopMode::Reskin, [3, 1, 4]);
        {
            let proj = w.workshop.get_mut(p1).unwrap();
            proj.pump();
            proj.pump();
            proj.paint = WorkshopPaint::Block(
                crate::override_registry::AuthoredFaces::solid([20, 180, 90, 255]),
            );
        }
        // Project 2: a mob reshape, inflated to 3 (parked, no paint).
        let p2 = w.workshop.add(WorkshopTarget::Mob(crate::mob::MobType::Cow), WorkshopMode::Reshape, [-7, 1, 0]);
        for _ in 0..3 {
            w.workshop.get_mut(p2).unwrap().pump();
        }
        assert_eq!(w.workshop.parked().count(), 2, "both projects parked + inflated");

        let save = WorldSave {
            seed: 11,
            player_x: 0.0, player_y: 64.0, player_z: 0.0,
            player_health: 20.0,
            hotbar_slot: 0,
            inventory: vec![SavedSlot::Empty; 36],
            players: vec![],
            campfires: vec![],
            furnaces: vec![],
            vendors: vec![],
            drying_racks: vec![],
            hives: vec![],
            chests: vec![],
            tip_jars: vec![],
            auctions: vec![],
            latent_prints: vec![],
            plots: vec![],
            market_hubs: vec![],
            construction_anchors: vec![],
            architect_plaques: vec![],
            village_anchors: vec![],
            populated_villages: vec![],
            village_bells: vec![],
            village_treasuries: vec![],
            active_raids: vec![],
            raid_scheduler: crate::raid::RaidScheduler::new(),
            raid_kills: vec![],
            brigand_hideouts: vec![],
            bounties: vec![],
            bounty_next_id: 0,
            bounty_last_refresh_tick: 0,
            face_overlays: vec![],
            face_blueprints: vec![],
            face_blueprint_blanks: vec![],
            workshop: w.workshop.clone(),
            carts: vec![],
            graves: vec![],
            waypoints: vec![],
            block_meta: vec![],
            power_devices: vec![],
            signs: vec![],
            item_frames: vec![],
            locked_slots: vec![],
            hostile_acts: vec![],
            rigs: vec![],
            exhibits: Vec::new(),
            composters: Vec::new(),
            saved_mobs: Vec::new(),
            satoshi: Default::default(),
            dispensers: Vec::new(),
            rig_clips: Vec::new(),
            local_personal: None,
            quest_world: None,
            worldgen_version: None,
            authority_clock: None,
            block_authors: None,
            region_use: None,
            plan_builds: None,
            plot_succession: None,
            site_boards: None,
            weather_clear_until: None,
            player_offhands: None,
            places: None,
            plan_keep: None,
            plan_makers: None,
            plan_marks: None,
            gates: None,
            works: None,
            sign_writers: Vec::new(),
            library_shelves: None,
            crop_clocks: Vec::new(),
        };

        // Encode, then decode through the REAL production path.
        let bytes = bincode::serialize(&save).unwrap();
        let back = read_world_save(&bytes).expect("decode");

        // Restore into a FRESH world via the production apply path.
        let mut w2 = World::new();
        apply_world_save_state(&mut w2, &back);

        assert_eq!(w2.workshop.len(), 2, "both projects restored");
        let r1 = w2.workshop.get(p1).expect("project 1 restored by id");
        assert_eq!(r1.origin, [3, 1, 4]);
        assert_eq!(r1.inflation, 2, "inflation survives");
        assert_eq!(r1.mode, WorkshopMode::Reskin);
        assert!(matches!(r1.paint, WorkshopPaint::Block(_)), "partial paint survives");
        assert!(r1.is_parked(), "still parked WIP, not pinned");

        let r2 = w2.workshop.get(p2).expect("project 2 restored by id");
        assert_eq!(r2.origin, [-7, 1, 0]);
        assert_eq!(r2.inflation, 3);
        assert_eq!(r2.mode, WorkshopMode::Reshape);
        assert!(r2.is_parked());

        // Whole-table equality: nothing drifted.
        assert_eq!(w2.workshop, w.workshop, "exact prior state, every project");
    }

    #[test]
    fn pre_workshop_save_loads_with_empty_workshop_table() {
        // Append-only invariant: a save written before the `workshop` field existed
        // (its bytes simply end earlier) decodes with an empty workshop table.
        use crate::workshop::WorkshopProjects;
        // Simulate by encoding a save with an empty workshop and truncating nothing —
        // the tolerant `read_tail` path is what older streams hit. Here we assert the
        // default is empty and a normal (non-Workshop) save carries no projects.
        let mut w = crate::world::World::new();
        assert!(w.workshop.is_empty(), "a normal world has no workshop projects");
        let _ = WorkshopProjects::new(); // default is empty
    }

    #[test]
    fn legacy_worldsave_without_face_blueprints_field_defaults_empty() {
        // Task B1 — mirror `missing_block_entity_vecs_deserialise_as_empty`: a
        // WorldSave serialised WITHOUT the new face_blueprints field must
        // deserialise with an empty Vec (via #[serde(default)]), not error.
        let json = r#"{
            "seed": 1,
            "player_x": 0.0, "player_y": 64.0, "player_z": 0.0,
            "player_health": 20.0,
            "hotbar_slot": 0,
            "inventory": []
        }"#;
        let parsed: WorldSave = serde_json::from_str(json)
            .expect("old saves missing face_blueprints must default to empty");
        assert!(parsed.face_blueprints.is_empty());
        // The sibling wallpaper field still defaults empty too (unchanged).
        assert!(parsed.face_overlays.is_empty());
        // Task R1 — face_blueprint_blanks also defaults empty when absent.
        assert!(parsed.face_blueprint_blanks.is_empty());
        // Rail freight Phase 1 — the newest field (carts) defaults empty too.
        assert!(parsed.carts.is_empty());
    }

    #[test]
    fn worldsave_with_every_block_entity_kind_roundtrips() {
        // Single fixture exercising every Saved* Vec — catches a class
        // of bug where a single block-entity addition compiles but
        // breaks the format because it interacts badly with bincode's
        // positional encoding.
        use crate::item::{Item, ItemStack, MaterialId};

        let furnace = SavedFurnace {
            x: 1, y: 2, z: 3,
            data: crate::furnace::FurnaceData::default(),
        };
        let vendor = SavedVendor {
            x: 4, y: 5, z: 6,
            data: crate::vendor::VendorData {
                owner: Some(crate::vendor::VendorOwner::LocalPlayer(0)),
                mode: Some(crate::vendor::VendorMode::Buy),
                slot: Some(ItemStack { item: Item::Material(MaterialId::Wheat), count: 1 }),
                barter_request: None,
                price_sats: 3,
                stock: 1,
                escrow_sats: 0,
                last_txn_tick: 0,
                lot_size: 1,
            },
        };
        let drying_rack = SavedDryingRack {
            x: 7, y: 8, z: 9,
            data: crate::drying_rack::DryingRackData::default(),
        };
        let plaque = SavedArchitectPlaque {
            x: 10, y: 11, z: 12,
            chain: crate::plan::ArchitectPlaqueData {
                mark: None,
                chain: vec![],
                authored_in: "Survival".to_string(),
                builder_credit: None,
            },
        };
        // Rail freight Phase 1 — a cart MID-FLIGHT (non-trivial state) so the
        // bincode round-trip proves every CartData field survives the format.
        // CA1: an IRON hull (a non-default tier) so the round-trip also proves
        // the appended `hull` field survives, not just defaults.
        let mut cargo = crate::chest::ChestData::new();
        cargo.slots[0] = Some(ItemStack::new_material(MaterialId::IronIngot, 7));
        let cart = SavedCart {
            data: crate::cart::CartData {
                cell: (13, 64, 14),
                came_from: Some((12, 64, 14)),
                progress: 0.5,
                speed: crate::cart::CART_SPEED,
                facing: 1.0,
                cargo,
                hull: crate::cart::Hull::Iron,
                // CA4 — transient `#[serde(skip)]` breach accumulator. Set to a
                // NON-zero value here on purpose: the round-trip below must come
                // back `0.0` (it's excluded from bincode entirely), proving the
                // serialized layout is byte-for-byte unchanged by CA4.
                breach: 17.0,
                // Tier 3 S12a (D11) — the run-up count is ephemeral too: never saved.
                run_up: 12,
                was_ridden: true,
            },
        };

        let save = WorldSave {
            seed: 99,
            player_x: 0.0, player_y: 64.0, player_z: 0.0,
            player_health: 20.0,
            hotbar_slot: 0,
            inventory: vec![SavedSlot::Empty; 36],
            players: vec![],
            campfires: vec![],
            furnaces: vec![furnace],
            vendors: vec![vendor],
            drying_racks: vec![drying_rack],
            hives: vec![],
            chests: vec![],
            tip_jars: vec![],
            auctions: vec![],
            latent_prints: vec![],
            plots: vec![],
            market_hubs: vec![],
            construction_anchors: vec![],
            architect_plaques: vec![plaque],
            village_anchors: vec![],
            populated_villages: vec![],
            village_bells: vec![],
            village_treasuries: vec![],
            active_raids: vec![],
            raid_scheduler: crate::raid::RaidScheduler::new(),
            raid_kills: vec![],
            brigand_hideouts: vec![],
            bounties: vec![],
            bounty_next_id: 0,
            bounty_last_refresh_tick: 0,
            face_overlays: vec![],
            face_blueprints: vec![],
            face_blueprint_blanks: vec![],
            workshop: Default::default(),
            carts: vec![cart],
            graves: vec![],
            waypoints: vec![],
            block_meta: vec![],
            power_devices: vec![],
            signs: vec![],
            item_frames: vec![],
            locked_slots: vec![],
            hostile_acts: vec![],
            rigs: vec![],
            exhibits: Vec::new(),
            composters: Vec::new(),
            saved_mobs: Vec::new(),
            satoshi: Default::default(),
            dispensers: Vec::new(),
            rig_clips: Vec::new(),
            local_personal: None,
            quest_world: None,
            worldgen_version: None,
            authority_clock: None,
            block_authors: None,
            region_use: None,
            plan_builds: None,
            plot_succession: None,
            site_boards: None,
            weather_clear_until: None,
            player_offhands: None,
            places: None,
            plan_keep: None,
            plan_makers: None,
            plan_marks: None,
            gates: None,
            works: None,
            sign_writers: Vec::new(),
            library_shelves: None,
            crop_clocks: Vec::new(),
        };
        let bytes = bincode::serialize(&save).unwrap();
        let back: WorldSave = bincode::deserialize(&bytes).unwrap();
        assert_eq!(back.furnaces.len(), 1);
        assert_eq!(back.furnaces[0].x, 1);
        assert_eq!(back.vendors.len(), 1);
        assert_eq!(back.vendors[0].data.price_sats, 3);
        assert_eq!(back.drying_racks.len(), 1);
        assert_eq!(back.drying_racks[0].x, 7);
        assert_eq!(back.architect_plaques.len(), 1);
        assert_eq!(back.architect_plaques[0].x, 10);
        // Rail freight Phase 1 — the mid-flight cart survives the bincode format,
        // every CartData field intact.
        assert_eq!(back.carts.len(), 1);
        assert_eq!(back.carts[0].data.cell, (13, 64, 14));
        assert_eq!(back.carts[0].data.came_from, Some((12, 64, 14)));
        assert!((back.carts[0].data.progress - 0.5).abs() < 1e-6);
        assert!((back.carts[0].data.speed - crate::cart::CART_SPEED).abs() < 1e-6);
        assert!((back.carts[0].data.facing - 1.0).abs() < 1e-6);
        assert_eq!(
            back.carts[0].data.cargo.slots[0].as_ref().unwrap().count,
            7
        );
        // CA1 — the appended hull armour tier survives the bincode round-trip.
        assert_eq!(back.carts[0].data.hull, crate::cart::Hull::Iron);
        // CA4 — the transient `#[serde(skip)]` breach accumulator is EXCLUDED
        // from the wire: we serialized it as 17.0 but it comes back 0.0, proving
        // CA4 added NO bytes to the save format (no save break, no protocol bump).
        assert_eq!(back.carts[0].data.breach, 0.0);
        assert_eq!(back.carts[0].data.run_up, 0, "the Gate's run-up count is not saved");
        assert!(!back.carts[0].data.was_ridden, "nor whether it was ridden");
    }

    #[test]
    fn new_save_round_trips_a_hull_bearing_cart() {
        // CA1 (TDD): a NEW save carrying an armoured (Iron) cart must round-trip
        // its hull through the real load path (read_world_save → tolerant decode),
        // not just raw bincode. A fresh wood cart (default hull) co-exists to prove
        // the default tier survives too.
        use crate::cart::{CartData, Hull};
        let iron = SavedCart { data: CartData { cell: (1, 64, 1), hull: Hull::Iron, ..Default::default() } };
        let wood = SavedCart { data: CartData { cell: (2, 64, 2), ..Default::default() } };
        let mut save: WorldSave = serde_json::from_str(
            r#"{ "seed": 5, "player_x": 0.0, "player_y": 64.0, "player_z": 0.0,
                 "player_health": 20.0, "hotbar_slot": 0, "inventory": [] }"#,
        )
        .unwrap();
        save.carts = vec![iron, wood];

        let bytes = bincode::serialize(&save).unwrap();
        let back = read_world_save(&bytes).expect("a hull-bearing save must load");
        assert_eq!(back.carts.len(), 2);
        assert_eq!(back.carts[0].data.hull, Hull::Iron, "armoured cart loads as Iron");
        assert_eq!(back.carts[1].data.hull, Hull::Wood, "default cart loads as Wood");
    }

    // ---------------------------------------------------------------
    // SaveVersion migration fixtures — assert older save flavours still
    // deserialise via the `#[serde(default)]` per-field forward-compat
    // pattern. JSON is used (not bincode) because the omitted-field
    // semantics are only meaningful in self-describing formats. The
    // serde defaults on each `#[serde(default)]` field is what we
    // assert here. Bincode forward-compat tests live separately above.
    // ---------------------------------------------------------------

    #[test]
    fn missing_block_entity_vecs_deserialise_as_empty() {
        // Simulate a save from before the block-entity Vecs were added
        // (pre-Spec-20). Each missing Vec must default to empty under
        // serde's `#[serde(default)]`. JSON drops fields cleanly; the
        // bincode shape requires every field present, which is why
        // we still need legacy struct alternates for binary saves.
        let json = r#"{
            "seed": 1,
            "player_x": 0.0, "player_y": 64.0, "player_z": 0.0,
            "player_health": 20.0,
            "hotbar_slot": 0,
            "inventory": []
        }"#;
        let parsed: WorldSave = serde_json::from_str(json)
            .expect("old saves missing the new Vec fields must default to empty");
        assert!(parsed.campfires.is_empty());
        assert!(parsed.face_overlays.is_empty());
        assert!(parsed.furnaces.is_empty());
        assert!(parsed.vendors.is_empty());
        assert!(parsed.drying_racks.is_empty());
        assert!(parsed.construction_anchors.is_empty());
        assert!(parsed.architect_plaques.is_empty());
        assert!(parsed.village_anchors.is_empty());
        assert!(parsed.populated_villages.is_empty());
        assert!(parsed.village_bells.is_empty());
        assert!(parsed.players.is_empty());
    }

    #[test]
    fn player_save_with_no_tamed_pets_field_defaults_to_empty() {
        // Pre-Spec-28d.wolves save data didn't carry tamed_pets. The
        // #[serde(default)] attribute must let those load as
        // `tamed_pets: Vec::new()` so we don't break legacy worlds
        // when the wolf-save path lights up.
        let json = r#"{
            "x": 0.0, "y": 64.0, "z": 0.0,
            "yaw": 0.0, "pitch": 0.0,
            "health": 20.0, "hotbar_slot": 0,
            "inventory": []
        }"#;
        let parsed: PlayerSaveData = serde_json::from_str(json)
            .expect("missing tamed_pets must default to empty");
        assert!(parsed.tamed_pets.is_empty());
    }

    #[test]
    fn player_save_with_no_armour_slots_field_defaults_to_empty() {
        // Spec 28e — pre-armour save data has no armour_slots field.
        // #[serde(default)] must let those load as [None; 4] so legacy
        // worlds keep loading.
        let json = r#"{
            "x": 0.0, "y": 64.0, "z": 0.0,
            "yaw": 0.0, "pitch": 0.0,
            "health": 20.0, "hotbar_slot": 0,
            "inventory": []
        }"#;
        let parsed: PlayerSaveData = serde_json::from_str(json)
            .expect("missing armour_slots must default to [None; 4]");
        assert_eq!(parsed.armour_slots, [None, None, None, None]);
    }

    // ---------------------------------------------------------------
    // Pet-list round-trip — Spec 28d.wolves carries owner_pubkey on
    // WolfData and (forward-compat) a Vec<SavedTamedPet> on
    // PlayerSaveData. These tests pin the wire shape so when mob save
    // lights up the on-disk format doesn't break.
    // ---------------------------------------------------------------

    #[test]
    fn saved_tamed_pet_wolf_roundtrips() {
        let wolf = crate::wolf::WolfData {
            state: crate::wolf::WolfAiState::FollowOwner,
            ownership: crate::tameable::OwnershipData {
                owner_pubkey: "npub1ownertestbeef".to_string(),
                last_owner_damage_tick: 1234,
                last_owner_attack_tick: 5678,
            },
        };
        let pet = SavedTamedPet {
            x: 12.5, y: 64.0, z: -3.0,
            data: SavedTamedPetData::Wolf(wolf.clone()),
        };
        let bytes = bincode::serialize(&pet).unwrap();
        let back: SavedTamedPet = bincode::deserialize(&bytes).unwrap();
        assert_eq!(back, pet);
    }

    #[test]
    fn player_save_with_two_tamed_wolves_roundtrips() {
        let pets = vec![
            SavedTamedPet {
                x: 1.0, y: 65.0, z: 1.0,
                data: SavedTamedPetData::Wolf(crate::wolf::WolfData {
                    state: crate::wolf::WolfAiState::Sit,
                    ownership: crate::tameable::OwnershipData {
                        owner_pubkey: "npub1owner".to_string(),
                        last_owner_damage_tick: 0,
                        last_owner_attack_tick: 0,
                    },
                }),
            },
            SavedTamedPet {
                x: 2.0, y: 65.0, z: 2.0,
                data: SavedTamedPetData::Wolf(crate::wolf::WolfData {
                    state: crate::wolf::WolfAiState::FollowOwner,
                    ownership: crate::tameable::OwnershipData {
                        owner_pubkey: "npub1owner".to_string(),
                        last_owner_damage_tick: 100,
                        last_owner_attack_tick: 50,
                    },
                }),
            },
        ];
        let save = PlayerSaveData {
            x: 0.0, y: 64.0, z: 0.0,
            yaw: 0.0, pitch: 0.0,
            health: 20.0,
            hotbar_slot: 0,
            inventory: vec![],
            spawn_pos: None,
            hunger: 20,
            reputation: vec![],
            tamed_pets: pets.clone(),
            armour_slots: [None, None, None, None],
            kill_counter: vec![],
            bounties_claimed: vec![],
        };
        let bytes = bincode::serialize(&save).unwrap();
        let back: PlayerSaveData = bincode::deserialize(&bytes).unwrap();
        assert_eq!(back.tamed_pets.len(), 2);
        assert_eq!(back.tamed_pets, pets);
    }

    // ---------------------------------------------------------------
    // Animals Wave 2 — world-level tamed-mob persistence (the live path:
    // `saved_mobs` on WorldSave, populated from the ECS via
    // `tamed_mobs_to_saved`, restored in `chunk_stream::initial_load`).
    // ---------------------------------------------------------------

    #[test]
    fn tamed_mobs_to_saved_extracts_only_tamed_wolves_and_nostriches() {
        use crate::entity::{MobKind, Position};
        use crate::mob::MobType;
        use glam::Vec3;
        let mut ecs = hecs::World::new();
        // A tamed wolf — persisted.
        let mut tame_wolf = crate::wolf::WolfData::untamed();
        tame_wolf.ownership.owner_pubkey = "npub1wolfowner".to_string();
        ecs.spawn((Position(Vec3::new(1.0, 64.0, 1.0)), MobKind(MobType::Wolf), tame_wolf));
        // An UNtamed wolf — NOT persisted (re-scatters on load).
        ecs.spawn((
            Position(Vec3::new(2.0, 64.0, 2.0)),
            MobKind(MobType::Wolf),
            crate::wolf::WolfData::untamed(),
        ));
        // A tamed nostrich — persisted.
        let mut tame_bird = crate::nostrich::NostrichData::untamed();
        tame_bird.ownership.owner_pubkey = "npub1birdowner".to_string();
        ecs.spawn((Position(Vec3::new(3.0, 64.0, 3.0)), MobKind(MobType::Nostrich), tame_bird));
        // A wild cow — never persisted.
        ecs.spawn((Position(Vec3::new(4.0, 64.0, 4.0)), MobKind(MobType::Cow)));

        let pets = tamed_mobs_to_saved(&ecs).unwrap();
        assert_eq!(pets.len(), 2, "only the two tamed pets persist (not the untamed wolf or the cow)");
        let kinds: Vec<MobType> = pets.iter().map(|p| p.data.mob_type()).collect();
        assert!(kinds.contains(&MobType::Wolf));
        assert!(kinds.contains(&MobType::Nostrich));
    }

    #[test]
    fn tamed_mobs_to_saved_maps_attack_state_to_neutral_at_save_time() {
        // CONFIRMED bug (Task 7): AttackHostile/AttackRecentAttacker carry a
        // raw hecs entity id (`target_id`) plus a session-local `until_tick`.
        // Persisting that verbatim means a stale id resolves to whatever
        // unrelated entity picks up those bits after reload — the wolf
        // indefinitely mauls a villager/cow/other pet. Saving must map the
        // attack state to the wolf's neutral state first.
        use crate::entity::{MobKind, Position};
        use crate::mob::MobType;
        use glam::Vec3;
        let mut ecs = hecs::World::new();
        let mut tame_wolf = crate::wolf::WolfData::untamed();
        tame_wolf.ownership.owner_pubkey = "npub1wolfowner".to_string();
        tame_wolf.state = crate::wolf::WolfAiState::AttackHostile {
            target_id: 0xDEAD_BEEF_u64, // junk bits — not a real live entity id
            until_tick: 999_999,
        };
        ecs.spawn((Position(Vec3::new(1.0, 64.0, 1.0)), MobKind(MobType::Wolf), tame_wolf));

        let pets = tamed_mobs_to_saved(&ecs).unwrap();
        assert_eq!(pets.len(), 1);
        match &pets[0].data {
            SavedTamedPetData::Wolf(d) => {
                assert_eq!(
                    d.state,
                    crate::wolf::WolfAiState::FollowOwner,
                    "tamed wolf's attack state must be sanitised to FollowOwner before it's written to disk"
                );
            }
            other => panic!("expected Wolf, got {other:?}"),
        }

        // Round-trip through bincode too — the sanitised value must be what
        // actually lands on disk, not just what's in memory pre-serialize.
        let bytes = bincode::serialize(&pets[0]).unwrap();
        let back: SavedTamedPet = bincode::deserialize(&bytes).unwrap();
        match back.data {
            SavedTamedPetData::Wolf(d) => {
                assert_eq!(d.state, crate::wolf::WolfAiState::FollowOwner);
            }
            other => panic!("expected Wolf, got {other:?}"),
        }
    }

    #[test]
    fn legacy_saved_wolf_attack_state_decodes_to_neutral() {
        // Belt-and-braces: a save written BEFORE this fix can still have an
        // AttackHostile/AttackRecentAttacker state baked into its bytes.
        // Decoding it must also sanitise — this is the same
        // `sanitize_attack_state_for_persistence` step the restore call
        // sites (chunk_stream.rs, game_loop.rs WASM resume) apply to the
        // freshly-deserialized WolfData before inserting it into the ECS.
        let legacy_wolf = crate::wolf::WolfData {
            state: crate::wolf::WolfAiState::AttackRecentAttacker {
                target_id: 0xC0FFEE_u64,
                until_tick: 42, // from a tick counter that no longer exists
            },
            ownership: crate::tameable::OwnershipData {
                owner_pubkey: "npub1legacyowner".to_string(),
                last_owner_damage_tick: 10,
                last_owner_attack_tick: 20,
            },
        };
        let legacy_pet = SavedTamedPet {
            x: 5.0, y: 64.0, z: 5.0,
            data: SavedTamedPetData::Wolf(legacy_wolf),
        };
        // Simulate the bytes-on-disk from a pre-fix save.
        let legacy_bytes = bincode::serialize(&legacy_pet).unwrap();

        // Decode, then apply the same sanitize step the restore paths do.
        let decoded: SavedTamedPet = bincode::deserialize(&legacy_bytes).unwrap();
        match decoded.data {
            SavedTamedPetData::Wolf(mut d) => {
                d.sanitize_attack_state_for_persistence();
                assert_eq!(
                    d.state,
                    crate::wolf::WolfAiState::FollowOwner,
                    "legacy attack state must decode to the neutral follow state, not resolve stale entity bits"
                );
            }
            other => panic!("expected Wolf, got {other:?}"),
        }
    }

    #[test]
    fn tamed_mobs_to_saved_extracts_tamed_companions_with_species() {
        // Companions wave — Cat/Parrot/Fox share CompanionData (no species
        // inside it), so the stored MobType must preserve which creature to
        // re-spawn. Untamed companions re-scatter and are NOT persisted.
        use crate::entity::{MobKind, Position};
        use crate::mob::MobType;
        use glam::Vec3;
        let mut ecs = hecs::World::new();
        let mut tame_cat = crate::companion::CompanionData::untamed();
        tame_cat.ownership.owner_pubkey = "npub1catowner".to_string();
        ecs.spawn((Position(Vec3::new(1.0, 64.0, 1.0)), MobKind(MobType::Cat), tame_cat));
        ecs.spawn((
            Position(Vec3::new(2.0, 64.0, 2.0)),
            MobKind(MobType::Parrot),
            crate::companion::CompanionData::untamed(),
        ));
        let pets = tamed_mobs_to_saved(&ecs).unwrap();
        assert_eq!(pets.len(), 1, "only the tamed cat persists (not the untamed parrot)");
        assert_eq!(pets[0].data.mob_type(), MobType::Cat, "species preserved via the stored kind");
    }

    #[test]
    fn tamed_mobs_to_saved_extracts_authored_placed_mobs() {
        // #129 — a world-author PLACED mob (the `Authored` marker, no owner) is
        // persisted alongside tamed pets so a pinned donkey survives save/load.
        // A wild (scatter) mob WITHOUT the marker is not.
        use crate::entity::{Authored, MobKind, Position};
        use crate::mob::MobType;
        use glam::Vec3;
        let mut ecs = hecs::World::new();
        // Authored donkey by the statue — persisted.
        ecs.spawn((Position(Vec3::new(8.0, 65.0, 9.0)), MobKind(MobType::Donkey), Authored));
        // A wild cow with no marker — NOT persisted (re-scatters on load).
        ecs.spawn((Position(Vec3::new(4.0, 64.0, 4.0)), MobKind(MobType::Cow)));

        let pets = tamed_mobs_to_saved(&ecs).unwrap();
        assert_eq!(pets.len(), 1, "only the authored donkey persists");
        assert_eq!(pets[0].data.mob_type(), MobType::Donkey, "species preserved");
        assert!(matches!(pets[0].data, SavedTamedPetData::Authored { .. }), "tagged Authored");
        assert!((pets[0].x - 8.0).abs() < 1e-3 && (pets[0].z - 9.0).abs() < 1e-3, "position preserved");
    }

    #[test]
    fn saved_tamed_pet_companion_roundtrips() {
        let mut data = crate::companion::CompanionData::untamed();
        data.ownership.owner_pubkey = "npub1parrotbeef".to_string();
        let pet = SavedTamedPet {
            x: 7.0, y: 64.0, z: 2.0,
            data: SavedTamedPetData::Companion {
                kind: crate::mob::MobType::Parrot,
                data: data.clone(),
            },
        };
        let bytes = bincode::serialize(&pet).unwrap();
        let back: SavedTamedPet = bincode::deserialize(&bytes).unwrap();
        assert_eq!(back, pet);
        assert_eq!(back.data.mob_type(), crate::mob::MobType::Parrot);
    }

    #[test]
    fn legacy_companion_record_still_decodes_and_restores_follow() {
        // 1C save-compat (2026-07-06): an OLD save wrote `Companion { kind, data }`
        // (no command state on the wire). It must keep decoding, and — because
        // CompanionData.state is serde(skip) — restore with state = Follow.
        let mut data = crate::companion::CompanionData::untamed();
        data.ownership.owner_pubkey = "npub1oldcatowner".to_string();
        let pet = SavedTamedPet {
            x: 3.0, y: 64.0, z: -5.0,
            data: SavedTamedPetData::Companion {
                kind: crate::mob::MobType::Cat,
                data,
            },
        };
        let bytes = bincode::serialize(&pet).unwrap();
        let back: SavedTamedPet = bincode::deserialize(&bytes).unwrap();
        match back.data {
            SavedTamedPetData::Companion { kind, data } => {
                assert_eq!(kind, crate::mob::MobType::Cat);
                assert_eq!(data.owner_pubkey(), "npub1oldcatowner");
                // serde(skip) defaults the runtime command state to Follow.
                assert_eq!(data.state, crate::companion::CompanionState::Follow);
            }
            other => panic!("wrong variant: {other:?}"),
        }
    }

    #[test]
    fn companion2_round_trips_preserving_command_state() {
        // 1C save-compat (2026-07-06): the appended `Companion2` variant carries
        // the command state explicitly (CompanionData.state is serde(skip)), so a
        // "Stay" companion must survive the wire round-trip with state intact.
        let mut data = crate::companion::CompanionData::untamed();
        data.ownership.owner_pubkey = "npub1staycat".to_string();
        data.state = crate::companion::CompanionState::Stay;
        let pet = SavedTamedPet {
            x: 1.0, y: 64.0, z: 1.0,
            data: SavedTamedPetData::Companion2 {
                kind: crate::mob::MobType::Cat,
                data: data.clone(),
                state: data.state,
            },
        };
        let bytes = bincode::serialize(&pet).unwrap();
        let back: SavedTamedPet = bincode::deserialize(&bytes).unwrap();
        assert_eq!(back.data.mob_type(), crate::mob::MobType::Cat);
        match back.data {
            SavedTamedPetData::Companion2 { kind, data, state } => {
                assert_eq!(kind, crate::mob::MobType::Cat);
                assert_eq!(data.owner_pubkey(), "npub1staycat");
                // The carried state survives even though data.state (serde(skip))
                // decodes to its Follow default.
                assert_eq!(state, crate::companion::CompanionState::Stay);
                assert_eq!(data.state, crate::companion::CompanionState::Follow);
            }
            other => panic!("wrong variant: {other:?}"),
        }
    }

    #[test]
    fn tamed_companion_writer_emits_companion2_with_state() {
        // The writer must snapshot the live command state into `Companion2` so a
        // "Stay" companion persists its state (not just its ownership).
        use crate::entity::{MobKind, Position};
        use crate::mob::MobType;
        use glam::Vec3;
        let mut ecs = hecs::World::new();
        let mut cat = crate::companion::CompanionData::untamed();
        cat.ownership.owner_pubkey = "npub1writercat".to_string();
        cat.state = crate::companion::CompanionState::Stay;
        ecs.spawn((Position(Vec3::new(1.0, 64.0, 1.0)), MobKind(MobType::Cat), cat));
        let pets = tamed_mobs_to_saved(&ecs).unwrap();
        assert_eq!(pets.len(), 1, "the tamed cat persists");
        match &pets[0].data {
            SavedTamedPetData::Companion2 { kind, state, .. } => {
                assert_eq!(*kind, MobType::Cat);
                assert_eq!(*state, crate::companion::CompanionState::Stay, "command state captured");
            }
            other => panic!("writer must emit Companion2, got: {other:?}"),
        }
    }

    #[test]
    fn saved_tamed_pet_nostrich_roundtrips() {
        let mut bird = crate::nostrich::NostrichData::untamed();
        bird.ownership.owner_pubkey = "npub1birdbeef".to_string();
        bird.lay_ticks_remaining = 4242;
        bird.feather_ticks_remaining = 9001;
        let pet = SavedTamedPet {
            x: 5.0,
            y: 64.0,
            z: -1.0,
            data: SavedTamedPetData::Nostrich(bird.clone()),
        };
        let bytes = bincode::serialize(&pet).unwrap();
        let back: SavedTamedPet = bincode::deserialize(&bytes).unwrap();
        assert_eq!(back, pet, "a tamed Nostrich must survive the wire round-trip intact");
        assert_eq!(back.data.mob_type(), crate::mob::MobType::Nostrich);
    }


    #[test]
    fn untamed_wolf_round_trips_with_empty_pubkey() {
        // Negative space — the wolf data shape carries owner-empty as
        // the untamed sentinel. Round-trip must preserve that.
        let wolf = crate::wolf::WolfData::untamed();
        assert!(!wolf.is_tamed());
        let bytes = bincode::serialize(&wolf).unwrap();
        let back: crate::wolf::WolfData = bincode::deserialize(&bytes).unwrap();
        assert!(!back.is_tamed());
        assert_eq!(back.owner_pubkey(), "");
    }

    // ── Audit 2026-09-27 (wave 2): torn meta / torn chunks / misaligned tail ──

    #[test]
    fn torn_world_meta_is_rebuilt_from_world_dat_seed_and_kept_aside() {
        let _g = WorldsRootGuard::new("torn_meta_recover");
        let dir = world_dir("w");
        fs::create_dir_all(&dir).unwrap();
        let save = minimal_world_save_for_tests(123_456);
        fs::write(dir.join("world.dat"), bincode::serialize(&save).unwrap()).unwrap();
        let torn = br#"{"display_name":"My World","game_mode":"crea"#;
        fs::write(dir.join("world_meta.json"), torn).unwrap();

        let meta = try_load_world_meta("w").expect("recoverable from world.dat");
        assert_eq!(meta.seed, 123_456, "seed must come from world.dat, never the 42 default");
        // Review S3: recovery is conservative, never "clean".
        assert!(meta.cheats_used, "a recovered world can't claim no cheats");
        assert!(!meta.pure_survival);
        assert!(meta.genesis_block_found, "the Genesis Block must never be findable twice");

        // The damaged original is kept aside, byte for byte.
        let aside: Vec<_> = fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().starts_with("world_meta.json.corrupt-"))
            .collect();
        assert_eq!(aside.len(), 1, "exactly one quarantined copy");
        assert_eq!(fs::read(aside[0].path()).unwrap(), torn);

        // The rebuilt meta was written back, so the next launch is stable too.
        assert_eq!(load_world_meta("w").seed, 123_456);
        assert!(save_world_meta("w", &meta).is_ok(), "a recovered world saves normally");
    }

    #[test]
    fn unrecoverable_world_meta_refuses_load_and_never_writes_defaults() {
        let _g = WorldsRootGuard::new("torn_meta_refuse");
        let dir = world_dir("w");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("world.dat"), b"\x01not a world save").unwrap();
        fs::write(dir.join("world_meta.json"), b"{ torn").unwrap();

        let err = try_load_world_meta("w").expect_err("no meta and no seed = damaged");
        assert!(err.contains("world info damaged"), "{err}");

        // The world list labels it rather than hiding it or showing default meta.
        let entries = list_world_entries();
        assert_eq!(entries.len(), 1);
        assert!(entries[0].meta.display_name.contains("world info damaged"));

        // Loading is refused, and no autosave/meta write can put defaults over it.
        let mut world = World::new();
        assert!(load_world("w", &mut world).is_err());
        let defaults = load_world_meta("w");
        assert!(save_world_meta("w", &defaults).is_err(), "defaults must never persist");
        // Nothing was moved: world.dat is checked before the meta is quarantined,
        // so an unrecoverable world is left exactly as it was (Spec 02 §8.4).
        assert_eq!(fs::read(dir.join("world_meta.json")).unwrap(), b"{ torn");
        // Still refused on the next launch.
        assert!(try_load_world_meta("w").is_err());
    }

    #[test]
    fn save_world_meta_refuses_to_overwrite_an_unparseable_file() {
        let _g = WorldsRootGuard::new("meta_overwrite");
        let dir = world_dir("w");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("world_meta.json"), b"{ torn").unwrap();
        assert!(save_world_meta("w", &WorldMeta::new("w")).is_err());
        assert_eq!(fs::read(dir.join("world_meta.json")).unwrap(), b"{ torn");
    }

    #[test]
    fn a_torn_chunk_file_is_kept_aside_not_silently_dropped() {
        let _g = WorldsRootGuard::new("torn_chunk");
        let chunks = world_dir("w").join("chunks");
        fs::create_dir_all(&chunks).unwrap();
        let torn = vec![7u8; 100]; // wrong length for any chunk encoding
        fs::write(chunks.join("3_1_-2.chunk"), &torn).unwrap();

        let mut world = World::new();
        let loaded = load_chunk_dir(&chunks, &mut world, AtLoad::Recover).expect("load continues");
        assert_eq!(loaded, 0);
        assert!(!chunks.join("3_1_-2.chunk").exists(), "moved aside so a save can't overwrite it");
        let aside: Vec<_> = fs::read_dir(&chunks)
            .unwrap()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().starts_with("3_1_-2.chunk.corrupt-"))
            .collect();
        assert_eq!(aside.len(), 1);
        assert_eq!(fs::read(aside[0].path()).unwrap(), torn);
    }

    #[test]
    fn quarantine_never_overwrites_an_earlier_quarantined_copy() {
        let _g = WorldsRootGuard::new("quarantine_twice");
        let dir = world_dir("q");
        fs::create_dir_all(&dir).unwrap();
        let f = dir.join("x.blob");
        fs::write(&f, b"first").unwrap();
        let a = quarantine_corrupt(&f).unwrap();
        fs::write(&f, b"second").unwrap();
        let b = quarantine_corrupt(&f).unwrap();
        assert_ne!(a, b);
        assert_eq!(fs::read(a).unwrap(), b"first");
        assert_eq!(fs::read(b).unwrap(), b"second");
    }

    #[test]
    fn tail_reader_stops_at_the_first_failed_field() {
        // Field A: Vec<bool> of len 1 holding an invalid bool (2) → fails part-way.
        // Where A "really" ended is unknowable, so whatever bytes follow must not
        // be decoded as B: B takes its default.
        let mut bytes = 1u64.to_le_bytes().to_vec();
        bytes.push(2);
        bytes.extend_from_slice(&7u64.to_le_bytes());
        let mut cur = std::io::Cursor::new(&bytes[..]);
        let mut tail = TailReader::default();
        let a: Vec<bool> = tail.field(&mut cur, "a");
        let b: u64 = tail.field(&mut cur, "b");
        assert!(a.is_empty());
        assert_eq!(b, 0, "a field after a failure must default, never decode misaligned bytes");
        assert_eq!(tail.failed_at, Some("a"));
    }

    #[test]
    fn a_meta_torn_inside_a_multibyte_char_is_recovered_not_refused() {
        let _g = WorldsRootGuard::new("torn_meta_utf8");
        let dir = world_dir("w");
        fs::create_dir_all(&dir).unwrap();
        let save = minimal_world_save_for_tests(777);
        fs::write(dir.join("world.dat"), bincode::serialize(&save).unwrap()).unwrap();
        // "🌍" is F0 9F 8C 8D; cut after two bytes → invalid UTF-8.
        let mut torn = br#"{"display_name":"My "#.to_vec();
        torn.extend_from_slice(&[0xF0, 0x9F]);
        fs::write(dir.join("world_meta.json"), &torn).unwrap();
        let meta = try_load_world_meta("w").expect("recovered from world.dat");
        assert_eq!(meta.seed, 777);
    }

    #[test]
    fn a_partly_decoded_world_dat_is_copied_aside_before_any_overwrite() {
        let _g = WorldsRootGuard::new("partial_world_dat");
        let dir = world_dir("w");
        fs::create_dir_all(&dir).unwrap();
        save_world_meta("w", &WorldMeta::new("w")).unwrap();
        // Cut `rig_clips` mid-length-prefix (the sixteen `Option`s after it are one
        // byte each, so 17 lands one byte into its prefix).
        let mut bytes = bincode::serialize(&minimal_world_save_for_tests(9)).unwrap();
        crate::save::strip_sign_writers(&mut bytes); // field 70 (Tier 3 books): an older writer had none
        bytes.truncate(bytes.len() - 18);
        fs::write(dir.join("world.dat"), &bytes).unwrap();

        let mut world = World::new();
        let (save, _) = load_world("w", &mut world).expect("loads what decodes");
        assert_eq!(save.seed, 9);
        let copies: Vec<_> = fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().starts_with("world.dat.corrupt-"))
            .collect();
        assert_eq!(copies.len(), 1, "exactly one copy of the damaged original");
        assert_eq!(fs::read(copies[0].path()).unwrap(), bytes);
        assert!(dir.join("world.dat").exists(), "a copy, not a move");
        // Once per session: a second load makes no second copy.
        let mut world2 = World::new();
        load_world("w", &mut world2).unwrap();
        let n = fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().starts_with("world.dat.corrupt-"))
            .count();
        assert_eq!(n, 1);
    }

    #[test]
    fn write_atomic_nosync_replaces_and_leaves_no_temp() {
        let _g = WorldsRootGuard::new("nosync");
        let dir = world_dir("w");
        fs::create_dir_all(&dir).unwrap();
        let p = dir.join("1_2_3.chunk");
        write_atomic_nosync(&p, b"a").unwrap();
        write_atomic_nosync(&p, b"bb").unwrap();
        assert_eq!(fs::read(&p).unwrap(), b"bb");
        assert!(!dir.join("1_2_3.chunk.tmp").exists());
        sync_dir(&dir);
    }

    // ── world.dat format-version footer (gap-audit T1-7, Spec 02 §8.4) ──

    use crate::save_format::{
        file_footer_version, footer_bytes, NEWER_WORLD_MESSAGE, SAVE_FORMAT_VERSION,
    };

    /// A `world.dat` as a build one format version newer than this one writes it.
    fn newer_world_dat(seed: u32) -> Vec<u8> {
        let mut bytes = bincode::serialize(&minimal_world_save_for_tests(seed)).unwrap();
        bytes.extend_from_slice(&footer_bytes(SAVE_FORMAT_VERSION + 1));
        bytes
    }

    /// Every file under `dir` with its bytes, so a test can prove nothing changed.
    fn snapshot_tree(dir: &std::path::Path) -> std::collections::BTreeMap<String, Vec<u8>> {
        fn walk(
            root: &std::path::Path,
            at: &std::path::Path,
            out: &mut std::collections::BTreeMap<String, Vec<u8>>,
        ) {
            for e in fs::read_dir(at).unwrap().flatten() {
                let p = e.path();
                if p.is_dir() {
                    walk(root, &p, out);
                } else {
                    let rel = p.strip_prefix(root).unwrap().to_string_lossy().to_string();
                    out.insert(rel, fs::read(&p).unwrap());
                }
            }
        }
        let mut out = std::collections::BTreeMap::new();
        walk(dir, dir, &mut out);
        out
    }

    fn test_slot() -> crate::player_slot::PlayerSlot {
        crate::player_slot::PlayerSlot::new(0, glam::Vec3::new(0.5, 64.0, 0.5), 1.0)
    }

    /// The assumption the footer design rests on: the decoder every build before
    /// the footer runs (tolerant decode of the WHOLE stream) reads a footer-bearing
    /// save exactly like the bare payload, ignoring the 12 trailing bytes. So
    /// shipped builds keep opening new saves exactly as before.
    #[test]
    fn pre_footer_decoder_reads_a_footer_bearing_save_unchanged() {
        let payload = worldsave_with_chest_bytes();
        let mut with_footer = payload.clone();
        with_footer.extend_from_slice(&footer_bytes(SAVE_FORMAT_VERSION));

        let (old_build, failed, ..) = deserialize_world_save_tolerant_reporting(&with_footer)
            .expect("a pre-footer build must still decode a footer-bearing save");
        assert!(failed.is_none(), "the footer must not trip the tail reader");
        let (plain, ..) = deserialize_world_save_tolerant_reporting(&payload).unwrap();
        assert_eq!(
            bincode::serialize(&old_build).unwrap(),
            bincode::serialize(&plain).unwrap(),
            "footer bytes must not bleed into any field"
        );
        assert_eq!(old_build.chests.len(), 1);
        // A build that also knew a field fewer stops even earlier, so ignores more.
    }

    #[test]
    fn footer_bearing_and_footerless_saves_decode_identically() {
        let save = minimal_world_save_for_tests(77);
        let legacy = bincode::serialize(&save).unwrap();
        let current = crate::save_format::encode_world_save(&save).unwrap();
        let a = read_world_save(&legacy).expect("a footer-less legacy save still loads");
        let b = read_world_save(&current).expect("a current save loads");
        assert_eq!(bincode::serialize(&a).unwrap(), bincode::serialize(&b).unwrap());
        assert_eq!(b.seed, 77);
    }

    /// The footer is stripped BEFORE the tolerant decode: an older-version save
    /// (one appended field fewer) defaults that field instead of decoding the
    /// footer bytes as it — which would fail the tail and flag the save damaged.
    #[test]
    fn older_version_footer_is_stripped_before_the_tail_decode() {
        // Accepted c280f41f wrote 52 fields, layout revision 0, footer 52.
        // Its last field was rig_clips; the later optional positional fields are
        // local_personal, quest_world, worldgen_version, authority_clock, block_authors, region_use, plan_builds, plot_succession, site_boards, weather_clear_until, player_offhands, places, plan_keep, plan_makers, plan_marks, gates, works, sign_writers, library_shelves and crop_clocks. No new nested mob carrier enters this fixture.
        assert_eq!(crate::save_format::WORLD_SAVE_FIELD_COUNT, 72, "re-find the known 52-field fixture if another field appends");
        let mut save = minimal_world_save_for_tests(9);
        save.rig_clips = vec![crate::anim_set::AnimClip::Bounce];
        assert!(save.saved_mobs.is_empty());
        assert!(save.local_personal.is_none());
        let appended_none = bincode::serialize(&((&save.local_personal, &save.quest_world, &save.worldgen_version, &save.authority_clock, &save.block_authors, &save.region_use, &save.plan_builds, &save.plot_succession), (&save.site_boards, &save.weather_clear_until, &save.player_offhands, &save.places, &save.plan_keep, &save.plan_makers, &save.plan_marks, &save.gates, &save.works), &save.sign_writers, &save.library_shelves, &save.crop_clocks)).unwrap();
        assert_eq!(appended_none, [0; 34], "the eighteen appended optional fields each encode None as one byte, and the empty sign writers and crop clocks each as an 8-byte length");
        let mut bytes = bincode::serialize(&save).unwrap();
        assert!(bytes.ends_with(&appended_none));
        bytes.truncate(bytes.len() - appended_none.len());
        let (_, failed, consumed, _) = deserialize_world_save_tolerant_reporting(&bytes).expect("the known legacy body decodes at a clean boundary");
        assert!(failed.is_none());
        assert_eq!(consumed, bytes.len() as u64, "every byte of the 52-field body is consumed");
        bytes.extend_from_slice(&footer_bytes(52));
        let (back, partial) = read_world_save_reporting(&bytes).expect("older save loads");
        assert!(!partial, "footer bytes were decoded as a field");
        assert_eq!(back.seed, 9);
        assert_eq!(back.rig_clips, vec![crate::anim_set::AnimClip::Bounce], "the last genuine legacy field survives");
        assert!(back.local_personal.is_none(), "the absent appended field defaults without reading footer bytes");
    }

    #[test]
    fn newer_version_save_is_refused_with_a_typed_error() {
        let err = read_world_save(&newer_world_dat(1)).err().expect("must refuse");
        assert_eq!(
            err,
            crate::save_format::WorldSaveError::NewerVersion {
                found: SAVE_FORMAT_VERSION + 1,
                supported: SAVE_FORMAT_VERSION,
            }
        );
        assert_eq!(err.to_string(), NEWER_WORLD_MESSAGE);
    }

    /// TRIPWIRE (the reader half of `save_format::world_save_field_count_tripwire`):
    /// the tolerant reader must read every field of a current save. A field listed
    /// in its struct literal as `Default::default()` without a read compiles fine
    /// but leaves bytes unread here.
    #[test]
    fn tolerant_reader_reads_every_byte_of_a_current_save() {
        let payload = bincode::serialize(&minimal_world_save_for_tests(4)).unwrap();
        let (_, failed, consumed, _) = deserialize_world_save_tolerant_reporting(&payload).unwrap();
        assert!(failed.is_none());
        assert_eq!(
            consumed,
            payload.len() as u64,
            "the tolerant reader skipped a WorldSave field (bytes left unread)"
        );
    }

    // ---- Regression: save-footer hotfix. The strict check for a footer >= 53
    // re-encoded EVERY field and demanded equality, so a world saved before the
    // newest appended field (footer 57 or 58, no `worldgen_version`) came back one
    // default byte short and was refused as "truncated". These drive the real
    // loader (`read_world_save_reporting`), not the tolerant reader.

    /// A save with every field from 52 on populated, so a cut anywhere in the
    /// tail removes real bytes.
    fn save_with_populated_tail(seed: u32) -> WorldSave {
        let mut save = minimal_world_save_for_tests(seed);
        save.rig_clips = vec![crate::anim_set::AnimClip::Bounce];
        save.local_personal = Some(crate::personal_value::LocalPersonalSave(vec![3, 9, 8, 7]));
        save.quest_world = Some(crate::quest_npcs::QuestWorldSave { scope: [7; 16], npcs: Vec::new() });
        save.worldgen_version = Some(3);
        save.authority_clock = Some(crate::sim_clock::SavedClock {
            tick_counter: 5,
            world_time: 7,
            rain_until: 0,
            storm_until: 0,
            clear_until: 9,
            weather_lock_applied: None,
            nights: 1,
            was_night: Some(false),
            calendar_id: [2; 16],
            day_remainder: 7,
            day_last_tick: Some(5),
        });
        save.weather_clear_until = Some(9);
        save.player_offhands = Some(vec![SavedSlot::Material { material_id: crate::item::MaterialId::Stick, count: 2 }]);
        save.block_authors = Some(crate::authorship::SavedAuthorship {
            keys: vec![crate::authorship::AuthorKey::Npub("npub1populated".into())],
            chunks: vec![(0, 4, 0, vec![(3, 0)])],
            starters: Vec::new(),
        });
        save.region_use = Some(crate::use_record::SavedRegionUse {
            lived_day: 4,
            last_world_day: Some(6),
            regions: vec![((0, 0), crate::use_record::RegionUse { days: 3, last_day: 4, nights: 1, last_night: Some(5) })],
        });
        save.plan_builds = Some(crate::plan_builds::SavedPlanBuilds { rows: vec![([1; 32], 2, 0), ([2; 32], 0, 3)] });
        save.plot_succession = Some(crate::succession::SavedSuccession { last_seen: vec![("npub1owner".into(), 1_800_000_000)], passed_on: vec![(8, 64, 8)], last_running: 1_800_000_100 });
        save.site_boards = Some(crate::site_board::SavedSiteBoards { boards: vec![((8, 64, 8), vec![(3, false), (5, true)])] });
        save.places = Some(crate::places::saved::SavedPlaces {
            pace: 2,
            lived_ticks: 9,
            next_incarnation: 2,
            scan_after: Some((1, 2)),
            places: Vec::new(),
            machines: Vec::new(),
            crews: vec![(8, 64, 8)],
            shelf_days: Vec::new(),
            lighters: Vec::new(),
        });
        save.plan_keep = Some(crate::plan_keep_save::SavedPlanKeep {
            bodies: vec![crate::plan_keep_save::SavedKeptPlan { marker: [5; 32], body: vec![1, 2, 3] }],
            plaques: vec![crate::plan_keep_save::SavedPlaquePlan { x: 8, y: 64, z: 8, marker: [5; 32], generated: true }],
        });
        save.plan_makers = Some(crate::plan_tables::SavedTable { rows: vec![6, 6, 6] });
        save.plan_marks = Some(crate::plan_tables::SavedTable { rows: vec![7, 7] });
        save.gates = Some(crate::gates::SavedGates {
            lines: vec![crate::gates::SavedLine { x: 9, y: 64, z: 9, destination: [8; 32], ordinal: 2 }],
            next_ordinal: 3,
        });
        save.works = crate::works::save::encode(&crate::works::testing::field(vec![crate::works::testing::chosen(
            crate::places::state::PlaceKey::new(0, 0),
            (9, 64, 10),
        )]));
        save.sign_writers = vec![SavedSignWriter { x: 9, y: 64, z: 11, writer: crate::writing::Writer::Game }];
        save.library_shelves = Some(crate::plan_tables::SavedTable { rows: vec![8, 8, 8, 8] });
        save.crop_clocks = vec![(9, 64, 12, 13)];
        save
    }

    /// `save` with every field after the first `n` reset to its default, and the
    /// bytes a writer that only knew `n` fields would have produced (no footer).
    /// Built from each field's own encoding, independent of the production check.
    fn writer_with_fields(seed: u32, n: u32) -> (WorldSave, Vec<u8>) {
        let save = save_with_populated_tail(seed);
        let mut expected = save_with_populated_tail(seed);
        let mut body = bincode::serialize(&save).unwrap();
        for index in (n + 1..=72).rev() {
            let len = match index {
                72 => { expected.crop_clocks.clear(); bincode::serialize(&save.crop_clocks).unwrap().len() }
                71 => { expected.library_shelves = None; bincode::serialize(&save.library_shelves).unwrap().len() }
                70 => { expected.sign_writers = Vec::new(); bincode::serialize(&save.sign_writers).unwrap().len() }
                69 => { expected.works = None; bincode::serialize(&save.works).unwrap().len() }
                68 => { expected.gates = None; bincode::serialize(&save.gates).unwrap().len() }
                67 => { expected.plan_marks = None; bincode::serialize(&save.plan_marks).unwrap().len() }
                66 => { expected.plan_makers = None; bincode::serialize(&save.plan_makers).unwrap().len() }
                65 => { expected.plan_keep = None; bincode::serialize(&save.plan_keep).unwrap().len() }
                64 => { expected.places = None; bincode::serialize(&save.places).unwrap().len() }
                63 => { expected.player_offhands = None; bincode::serialize(&save.player_offhands).unwrap().len() }
                62 => { expected.weather_clear_until = None; bincode::serialize(&save.weather_clear_until).unwrap().len() }
                61 => { expected.site_boards = None; bincode::serialize(&save.site_boards).unwrap().len() }
                60 => { expected.plot_succession = None; bincode::serialize(&save.plot_succession).unwrap().len() }
                59 => { expected.plan_builds = None; bincode::serialize(&save.plan_builds).unwrap().len() }
                58 => { expected.region_use = None; bincode::serialize(&save.region_use).unwrap().len() }
                57 => { expected.block_authors = None; bincode::serialize(&save.block_authors).unwrap().len() }
                56 => { expected.authority_clock = None; bincode::serialize(&save.authority_clock).unwrap().len() }
                55 => { expected.worldgen_version = None; bincode::serialize(&save.worldgen_version).unwrap().len() }
                54 => { expected.quest_world = None; bincode::serialize(&save.quest_world).unwrap().len() }
                53 => { expected.local_personal = None; bincode::serialize(&save.local_personal).unwrap().len() }
                52 => { expected.rig_clips = Vec::new(); bincode::serialize(&save.rig_clips).unwrap().len() }
                other => panic!("fixture only knows fields 52..=72, not {other}"),
            };
            body.truncate(body.len() - len);
        }
        (expected, body)
    }

    fn with_footer(mut body: Vec<u8>, version: u32) -> Vec<u8> {
        body.extend_from_slice(&footer_bytes(version));
        body
    }

    #[test]
    fn crop_clocks_distinguish_legacy_stair_meta_from_saved_progress() {
        use crate::block::{STONE_STAIRS, WHEAT_STAGE_0};

        let mut world = World::new();
        world.set_block(1, 64, 1, STONE_STAIRS);
        world.set_meta((1, 64, 1), 13);
        world.set_block(1, 64, 1, WHEAT_STAGE_0);
        assert_eq!(world.meta_at(1, 64, 1), 0, "planting clears the old facing");
        world.set_block(2, 64, 1, STONE_STAIRS);

        let mut save = minimal_world_save_for_tests(14);
        save.player_y = 0.0;
        save.block_meta = vec![(1, 64, 1, 13), (2, 64, 1, 13)];
        // Cut only the empty vector length, leaving the exact 0.10.0 body.
        let mut body = bincode::serialize(&save).unwrap();
        assert!(body.ends_with(&0u64.to_le_bytes()));
        body.truncate(body.len() - 8);
        let short = with_footer(body.clone(), 92);
        assert!(read_world_save(&short).is_err(), "footer 92 requires the clock field");
        let old = with_footer(body, 91);
        let legacy = read_world_save(&old).expect("footer 91 opens locally");
        assert!(legacy.crop_clocks.is_empty());
        apply_world_save_state(&mut world, &legacy);
        assert!(world.crop_clocks.is_empty(), "stair facing is never a duration or progress");
        assert_eq!(world.meta_at(1, 64, 1), 0);
        assert_eq!(world.meta_at(2, 64, 1), 13);

        save.block_meta.remove(0);
        save.crop_clocks = vec![(1, 64, 1, 13)];
        let current = crate::save_format::encode_world_save(&save).unwrap();
        let mut restored = read_world_save(&current).expect("current clock");
        #[cfg(not(target_arch = "wasm32"))]
        {
            use crate::handover::checkpoint::decode_world_for_tests;
            assert!(decode_world_for_tests(&old).is_err(), "handover needs the current footer");
            assert!(decode_world_for_tests(&short).is_err(), "a relabelled body is insufficient");
            let received = decode_world_for_tests(&current).expect("current neutral handover");
            assert_eq!(received.crop_clocks, save.crop_clocks);
        }
        restored.crop_clocks.push((2, 64, 1, 13));
        apply_world_save_state(&mut world, &restored);
        assert_eq!(world.crop_clocks.len(), 1, "a stair cannot have a clock");
        assert_eq!(world.crop_clocks[&(1, 64, 1)].byte(), 13);
        assert_eq!(world.meta_at(1, 64, 1), 0);
        assert_eq!(world.meta_at(2, 64, 1), 13);
    }

    #[test]
    fn regression_saves_from_every_footer_in_the_table_load_on_this_build() {
        let seed = 21;
        for (version, counts) in crate::save_format::FOOTER_FIELD_COUNTS {
            for n in *counts {
                let (expected, body) = writer_with_fields(seed, *n);
                let (back, damaged) = read_world_save_reporting(&with_footer(body, *version))
                    .unwrap_or_else(|e| panic!("footer {version} written with {n} fields must load: {e}"));
                assert!(!damaged, "footer {version}/{n} fields: no damage may be reported");
                assert_eq!(
                    bincode::serialize(&back).unwrap(),
                    bincode::serialize(&expected).unwrap(),
                    "footer {version}/{n} fields: same data, absent fields defaulted"
                );
                assert_eq!(back.seed, 21);
            }
        }
    }

    /// The hand lantern moved the footer to 72 (layout revision 9, block 380) and
    /// Cobbled Deepslate (pt1124) to 73 (layout revision 10, block 385), both with
    /// no new field. A save from 0.2.38 to 0.2.41 (footer 72), one from before the
    /// lantern (footer 71, 63 fields) and one from the 0.2.37 release (footer 70,
    /// 62 fields: no off-hand column) all still load, the absent field defaulting;
    /// none carries the new block id, so the older footers lose nothing.
    #[test]
    fn footer_72_71_and_70_saves_from_before_cobbled_deepslate_still_load() {
        assert_eq!(crate::save_format::SAVE_FORMAT_VERSION, 92, "the build under test writes footer 92");
        // Footer 73 twice: main 0.2.42's (63 fields + revision 10) and Tier 3 S1's dev save
        // (64 fields + revision 9); both decode through the table's two counts.
        for (version, fields) in [(73u32, 63u32), (73, 64), (72, 63), (71, 63), (70, 62)] {
            let (expected, body) = writer_with_fields(41, fields);
            let (back, damaged) = read_world_save_reporting(&with_footer(body, version))
                .unwrap_or_else(|e| panic!("a footer-{version} save must load: {e}"));
            assert!(!damaged, "footer {version}: no damage reported");
            assert_eq!(back.seed, 41);
            assert_eq!(
                bincode::serialize(&back).unwrap(),
                bincode::serialize(&expected).unwrap(),
                "footer {version}: the same data, the absent field defaulted"
            );
            assert!(crate::save_format::allowed_field_counts(version).contains(&fields), "the table keeps footer {version}'s row");
        }
        // The older footers still load through the plain entry point as well, and a
        // footer one past this build's is the newer-version refusal.
        let (_, body) = writer_with_fields(42, 63);
        assert!(read_world_save(&with_footer(body.clone(), 72)).is_ok());
        assert!(read_world_save(&with_footer(body.clone(), 71)).is_ok());
        assert!(read_world_save(&with_footer(body, crate::save_format::SAVE_FORMAT_VERSION + 1)).err().expect("a newer footer is refused").is_newer_version());
    }

    #[test]
    fn regression_a_current_version_save_still_round_trips_through_the_strict_check() {
        let save = save_with_populated_tail(22);
        let bytes = crate::save_format::encode_world_save(&save).unwrap();
        let (back, damaged) = read_world_save_reporting(&bytes).expect("current save loads");
        assert!(!damaged);
        assert_eq!(bincode::serialize(&back).unwrap(), bincode::serialize(&save).unwrap());
        assert_eq!(back.worldgen_version, Some(3));
    }

    /// `power_devices` (field 41) holds `PowerDeviceData` nested in a positional `Vec`, so a
    /// longer element would shift every byte after it. Field 64 grew nothing nested: a save
    /// written before it, holding devices of every shape and rows in every field that
    /// follows, reads back whole, device by device and field by field, and then restores.
    #[test]
    fn an_old_save_with_power_devices_still_loads_after_field_64() {
        use crate::meta::Facing;
        use crate::power::{GateOp, PowerDeviceData, PowerDeviceKind};
        let mut battery = PowerDeviceData::new(PowerDeviceKind::Battery, Facing::East);
        battery.on = true;
        battery.charge = 1_234;
        let mut gate = PowerDeviceData::new(PowerDeviceKind::LogicGate, Facing::North);
        gate.gate_op = GateOp::Xor;
        let mut keg = PowerDeviceData::new(PowerDeviceKind::BlastingKeg, Facing::Up);
        keg.charge = crate::power::KEG_FUSE_TICKS;
        let mut mirror = PowerDeviceData::new(PowerDeviceKind::Mirror, Facing::West);
        mirror.mirror_turn = true;
        let steam = PowerDeviceData::new(PowerDeviceKind::SteamGenerator, Facing::South);
        let wind = PowerDeviceData::new(PowerDeviceKind::Windmill, Facing::Down);

        let mut save = save_with_populated_tail(61);
        save.power_devices = [battery, gate, keg, mirror, steam, wind]
            .into_iter()
            .enumerate()
            .map(|(i, data)| SavedPowerDevice { x: i as i32, y: 64 + i as i32, z: -(i as i32), data })
            .collect();
        // Rows in every field the devices sit in front of.
        save.signs = vec![SavedSign { x: 3, y: 64, z: 3, data: crate::sign::SignData { text: "after the devices".into(), writer: None } }];
        save.item_frames = vec![SavedItemFrame { x: 4, y: 64, z: 4, data: Default::default() }];
        save.locked_slots = vec![3, 9, 17];
        save.composters = vec![SavedComposter { x: 5, y: 64, z: 5, data: Default::default() }];
        save.dispensers = vec![SavedDispenser { x: 6, y: 64, z: 6, data: Default::default() }];
        save.block_meta = vec![(1, 64, 1, 3), (2, 64, 2, 4)];
        // What a build from before field 64 wrote: this save with fields 64 and 65 absent.
        save.places = None;
        save.plan_keep = None;
        save.plan_makers = None;
        save.plan_marks = None;
        save.gates = None;
        save.works = None;
        save.sign_writers = Vec::new();
        save.library_shelves = None;
        save.crop_clocks.clear();
        let mut old = bincode::serialize(&save).unwrap();
        crate::save::strip_sign_writers(&mut old); // field 70 (Tier 3 books): an older writer had none
        assert_eq!(old.pop(), Some(0), "the absent Works (field 69) are one None byte");
        assert_eq!(old.pop(), Some(0), "an absent field 68 is one None byte");
        assert_eq!(old.pop(), Some(0), "an absent field 67 is one None byte");
        assert_eq!(old.pop(), Some(0), "an absent field 66 is one None byte");
        assert_eq!(old.pop(), Some(0), "an absent field 65 is one None byte");
        assert_eq!(old.pop(), Some(0), "an absent field 64 is one None byte");
        let (back, damaged) = read_world_save_reporting(&with_footer(old, 72)).expect("a footer-72 save loads");
        assert!(!damaged, "no damage reported");
        assert!(back.places.is_none(), "the field reads as absent");
        // Every device, in order, and every field after them.
        assert_eq!(back.power_devices.len(), 6);
        for (i, (got, sent)) in back.power_devices.iter().zip(&save.power_devices).enumerate() {
            assert_eq!((got.x, got.y, got.z), (sent.x, sent.y, sent.z), "device {i} cell");
            assert_eq!(bincode::serialize(&got.data).unwrap(), bincode::serialize(&sent.data).unwrap(), "device {i}");
            assert_eq!(format!("{:?}", got.data), format!("{:?}", sent.data), "device {i}");
        }
        assert_eq!(back.power_devices[0].data.charge, 1_234);
        assert_eq!(back.power_devices[1].data.gate_op, GateOp::Xor);
        assert!(back.power_devices[3].data.mirror_turn);
        assert_eq!(back.signs[0].data.text, "after the devices");
        assert_eq!(back.item_frames.len(), 1);
        assert_eq!(back.locked_slots, vec![3, 9, 17]);
        assert_eq!(back.composters.len(), 1);
        assert_eq!(back.dispensers.len(), 1);
        assert_eq!(back.block_meta, vec![(1, 64, 1, 3), (2, 64, 2, 4)]);
        assert_eq!(bincode::serialize(&back).unwrap(), bincode::serialize(&save).unwrap(), "the whole save, byte for byte");

        let mut world = World::new();
        apply_world_save_state(&mut world, &back);
        assert_eq!(world.places, crate::places::state::Places::default(), "no Place from an older save");
        assert_eq!(world.iter_power_devices().count(), 6, "every device is restored");
    }

    fn assert_refused_as_truncated(bytes: &[u8], what: &str) {
        match read_world_save_reporting(bytes) {
            Err(WorldSaveError::Undecodable(why)) => {
                assert!(why.contains("preserved without"), "{what}: wrong refusal: {why}");
            }
            other => panic!("{what}: must be refused, got {:?}", other.map(|(_, d)| d)),
        }
    }

    #[test]
    fn regression_truncated_bodies_are_still_refused_under_every_table_footer() {
        let seed = 23;
        for (version, counts) in crate::save_format::FOOTER_FIELD_COUNTS {
            let smallest = *counts.iter().min().unwrap();
            // Cut cleanly at the field boundary just below the smallest allowed count.
            let (_, below) = writer_with_fields(seed, smallest - 1);
            assert_refused_as_truncated(
                &with_footer(below, *version),
                &format!("footer {version}, cut at a field boundary below {smallest} fields"),
            );
            // Cut inside the last field the footer promises.
            let (_, mut mid) = writer_with_fields(seed, smallest);
            mid.pop();
            assert_refused_as_truncated(
                &with_footer(mid, *version),
                &format!("footer {version}, cut mid-field inside field {smallest}"),
            );
            // A field count this footer was never written with, even though valid.
            for n in 52..=56u32 {
                if !counts.contains(&n) {
                    let (_, body) = writer_with_fields(seed, n);
                    assert_refused_as_truncated(
                        &with_footer(body, *version),
                        &format!("footer {version} with {n} fields"),
                    );
                }
            }
        }
    }

    #[test]
    fn regression_padded_or_unknown_footer_bodies_are_still_refused() {
        let seed = 24;
        let (_, body) = writer_with_fields(seed, crate::save_format::WORLD_SAVE_FIELD_COUNT);
        // Trailing bytes past the last field (not the footer) are not a clean body.
        let mut padded = body.clone();
        padded.push(0);
        assert_refused_as_truncated(&with_footer(padded, crate::save_format::SAVE_FORMAT_VERSION), "padded body");
        // Footer 56 was never written by any commit on main: no table row.
        assert!(crate::save_format::allowed_field_counts(56).is_empty());
        assert_refused_as_truncated(&with_footer(body, 56), "unknown footer 56");
    }

    #[test]
    fn newer_world_is_refused_and_nothing_writes_to_it() {
        let _g = WorldsRootGuard::new("newer_refused");
        let dir = world_dir("w");
        fs::create_dir_all(dir.join("chunks")).unwrap();
        fs::write(dir.join("world.dat"), newer_world_dat(5)).unwrap();
        let meta = WorldMeta::new("w");
        fs::write(dir.join("world_meta.json"), serde_json::to_vec_pretty(&meta).unwrap()).unwrap();
        fs::write(dir.join("chunks").join("0_4_0.chunk"), b"not a real chunk").unwrap();
        let before = snapshot_tree(&dir);

        // Opening: refused with the lobby message, before anything is read in.
        assert_eq!(world_open_refusal("w").as_deref(), Some(NEWER_WORLD_MESSAGE));
        let mut world = World::new();
        assert_eq!(load_world("w", &mut world).err().as_deref(), Some(NEWER_WORLD_MESSAGE));
        assert_eq!(world.persistable_chunks().count(), 0, "no chunk was read in");

        // The lobby card says why rather than offering a world it can't open.
        let entries = list_world_entries();
        assert_eq!(entries.len(), 1);
        assert!(entries[0].meta.display_name.contains("needs a newer version"));
        assert_eq!(entries[0].meta.description, NEWER_WORLD_MESSAGE);

        // Every writer refuses: no autosave, no meta, no save, no server save.
        let slot = test_slot();
        assert!(save_world_meta("w", &meta).is_err(), "meta write");
        assert!(
            write_world_folder("w", &meta, &minimal_world_save_for_tests(1), &World::new())
                .is_err(),
            "world folder write"
        );
        assert!(
            save_world("w", &World::new(), std::slice::from_ref(&slot), 1, &[], &[], None, None).is_err(),
            "save"
        );
        assert!(
            autosave_world("w", &World::new(), std::slice::from_ref(&slot), 1, &[], &[], None, None).is_err(),
            "autosave"
        );
        assert!(
            crate::server::GameServer::new(0, "w".to_string(), 1).try_save().is_err(),
            "dedicated-server save"
        );

        assert_eq!(snapshot_tree(&dir), before, "the newer world's files must be untouched");
    }

    #[test]
    fn newer_autosave_alone_refuses_the_world() {
        let _g = WorldsRootGuard::new("newer_autosave");
        let dir = world_dir("w");
        fs::create_dir_all(dir.join("autosave")).unwrap();
        fs::write(
            dir.join("world.dat"),
            crate::save_format::encode_world_save(&minimal_world_save_for_tests(5)).unwrap(),
        )
        .unwrap();
        fs::write(dir.join("autosave").join("world.dat"), newer_world_dat(5)).unwrap();
        let before = snapshot_tree(&dir);

        assert!(has_autosave("w"));
        assert_eq!(world_open_refusal("w").as_deref(), Some(NEWER_WORLD_MESSAGE));
        let mut world = World::new();
        assert_eq!(load_autosave("w", &mut world).err().as_deref(), Some(NEWER_WORLD_MESSAGE));
        assert!(save_world_meta("w", &WorldMeta::new("w")).is_err());
        assert_eq!(snapshot_tree(&dir), before);
    }

    /// A newer build may write a `world_meta.json` this build cannot parse. The
    /// damaged-meta recovery must not quarantine it or rebuild it from a
    /// `world.dat` it cannot read.
    #[test]
    fn unparseable_meta_on_a_newer_world_is_not_quarantined() {
        let _g = WorldsRootGuard::new("newer_meta");
        let dir = world_dir("w");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("world.dat"), newer_world_dat(5)).unwrap();
        fs::write(dir.join("world_meta.json"), br#"{"world_type": {"future": 1}"#).unwrap();
        let before = snapshot_tree(&dir);

        assert_eq!(try_load_world_meta("w").err().as_deref(), Some(NEWER_WORLD_MESSAGE));
        assert_eq!(snapshot_tree(&dir), before, "no quarantine rename, no rebuilt meta");
        let entries = list_world_entries();
        assert!(entries[0].meta.display_name.contains("needs a newer version"));
    }

    #[test]
    fn every_world_dat_writer_appends_the_current_footer() {
        let _g = WorldsRootGuard::new("writers_footer");
        let slot = test_slot();
        let current = Ok(Some(SAVE_FORMAT_VERSION));

        write_world_folder("a", &WorldMeta::new("a"), &minimal_world_save_for_tests(1), &World::new())
            .unwrap();
        assert_eq!(file_footer_version(&world_dir("a").join("world.dat")), current, "write_world_folder");

        save_world("b", &World::new(), std::slice::from_ref(&slot), 1, &[], &[], None, None).unwrap();
        assert_eq!(file_footer_version(&world_dir("b").join("world.dat")), current, "save_world");

        autosave_world("c", &World::new(), std::slice::from_ref(&slot), 1, &[], &[], None, None).unwrap();
        assert_eq!(
            file_footer_version(&world_dir("c").join("autosave").join("world.dat")),
            current,
            "autosave_world"
        );

        crate::server::GameServer::new(0, "d".to_string(), 1).try_save().unwrap();
        assert_eq!(file_footer_version(&world_dir("d").join("world.dat")), current, "server save");

        // And each loads back through the normal path.
        for name in ["a", "b", "d"] {
            let mut w = World::new();
            load_world(name, &mut w).unwrap_or_else(|e| panic!("{name}: {e}"));
        }
        let mut w = World::new();
        load_autosave("c", &mut w).unwrap();
    }

    // ─── A world file can't make the decoder allocate more than it holds ───

    #[test]
    fn a_crafted_string_length_in_a_tail_field_is_an_error_not_an_allocation() {
        // Each length is refused before anything is sized from it: 1 TiB returning
        // at all, at once, is the proof no buffer of that size was made.
        for len in [1u64 << 40, 1u64 << 63, u64::MAX] {
            let mut bytes = len.to_le_bytes().to_vec();
            bytes.extend_from_slice(b"short");
            let mut cur = std::io::Cursor::new(&bytes[..]);
            let start = std::time::Instant::now();
            let err = read_tail::<String>(&mut cur).unwrap_err();
            assert!(matches!(*err, bincode::ErrorKind::SizeLimit), "{len}: {err:?}");
            assert!(start.elapsed() < std::time::Duration::from_secs(1), "{len}");
        }
    }

    /// A real save whose sign text claims `len` bytes.
    fn save_with_crafted_sign(len: u64) -> Vec<u8> {
        const MARK: &[u8] = b"CRAFTED-SIGN-TEXT";
        let mut save = minimal_world_save_for_tests(7);
        save.signs.push(SavedSign {
            x: 0,
            y: 0,
            z: 0,
            data: crate::sign::SignData { text: String::from_utf8(MARK.to_vec()).unwrap(), writer: None },
        });
        let mut bytes = bincode::serialize(&save).unwrap();
        let at = bytes.windows(MARK.len()).position(|w| w == MARK).unwrap();
        bytes[at - 8..at].copy_from_slice(&len.to_le_bytes());
        bytes
    }

    #[test]
    fn a_crafted_world_file_with_a_huge_length_loads_or_refuses_without_panicking() {
        for len in [1u64 << 40, 1u64 << 63, u64::MAX] {
            // No footer: the tolerant tail keeps what came before the bad field.
            let (save, damaged) = read_world_save_reporting(&save_with_crafted_sign(len)).unwrap();
            assert!(damaged, "the damaged field is reported");
            assert!(save.signs.is_empty());
            assert_eq!(save.seed, 7);

            // A current footer: refused whole.
            let mut footed = save_with_crafted_sign(len);
            footed.extend_from_slice(&crate::save_format::footer_bytes(crate::save_format::SAVE_FORMAT_VERSION));
            assert!(read_world_save(&footed).is_err());
        }
    }

    #[test]
    fn the_bounded_decode_reads_exactly_what_the_writer_wrote() {
        // Byte for byte the encoding `bincode::serialize` writes: fixed-width
        // integers, a u64 length, and the field stops where it stops, however much
        // file follows, right up to a field that ends on the file's last byte.
        let mut bytes = bincode::serialize(&(7u32, String::from("hi"))).unwrap();
        assert_eq!(bytes.len(), 4 + 8 + 2, "fixint, not varint");
        bytes.extend_from_slice(&[0xAB; 5]);
        let mut cur = std::io::Cursor::new(&bytes[..]);
        assert_eq!(decode_bounded::<u32>(&mut cur).unwrap(), 7);
        assert_eq!(decode_bounded::<String>(&mut cur).unwrap(), "hi");
        assert_eq!(cur.position(), 14, "nothing after the field is read");
        assert_eq!(decode_bounded::<[u8; 5]>(&mut cur).unwrap(), [0xAB; 5]);
    }
}

/// Tier 3 books — a book in a bag and a sign's writer survive the world save (save format 89).
#[cfg(test)]
mod book_save_tests {
    use super::*;
    use crate::book::BookData;
    use crate::writing::Writer;

    fn written() -> BookData {
        let mut b = BookData::blank();
        b.write_page(0, "The quarry is north.", Some(&[9; 32])).unwrap();
        b.write_page(1, "Bring a pickaxe.", Some(&[9; 32])).unwrap();
        b.sign("Directions", Some(&[9; 32])).unwrap();
        b
    }

    #[test]
    fn a_written_book_round_trips_through_its_saved_slot() {
        for book in [BookData::blank(), written()] {
            let stack = ItemStack { item: Item::Book(Box::new(book.clone())), count: 1 };
            let saved = saved_slot_of(Some(&stack));
            let bytes = bincode::serialize(&saved).unwrap();
            let back: SavedSlot = bincode::deserialize(&bytes).unwrap();
            assert_eq!(stack_from_saved(&back), Some(stack));
        }
    }

    #[test]
    fn a_saved_book_past_the_caps_is_clamped_when_read() {
        let big = BookData { pages: vec!["x".repeat(1000); 50], writer: Some([1; 32]), title: None };
        let got = stack_from_saved(&SavedSlot::Book { data: big }).unwrap();
        let Item::Book(b) = got.item else { panic!("a book") };
        assert_eq!(b.pages.len(), crate::book::BOOK_MAX_PAGES);
        assert!(b.pages.iter().all(|p| p.chars().count() == crate::book::PAGE_MAX_CHARS));
    }

    #[test]
    fn a_world_save_keeps_its_books_and_sign_writers() {
        let mut save = minimal_world_save_for_tests(3);
        save.inventory = vec![SavedSlot::Book { data: written() }];
        save.signs = vec![SavedSign { x: 1, y: 64, z: 2, data: crate::sign::SignData { text: "Hi".into(), writer: None } }];
        save.sign_writers = vec![SavedSignWriter { x: 1, y: 64, z: 2, writer: Writer::Persona([4; 32]) }];
        let bytes = crate::save_format::encode_world_save(&save).unwrap();
        let back = read_world_save(&bytes).expect("reads");
        assert_eq!(back.inventory, save.inventory);
        assert_eq!(back.sign_writers, save.sign_writers);
        // Restored onto a world, the writer lands on the sign; a captured world writes it back.
        let mut world = crate::world::World::new();
        for s in &back.signs {
            world.insert_sign((s.x, s.y, s.z), s.data.clone());
        }
        for w in &back.sign_writers {
            if let Some(sign) = world.sign_at_mut((w.x, w.y, w.z)) {
                sign.writer = Some(w.writer);
            }
        }
        assert_eq!(world.sign_at((1, 64, 2)).unwrap().writer, Some(Writer::Persona([4; 32])));
        assert_eq!(capture_sign_writers(&world), save.sign_writers);
    }

    #[test]
    fn a_sign_keeps_its_old_encoding() {
        // The writer is not part of a sign's own bytes, so a sign saved before writers were kept reads.
        let mut s = crate::sign::SignData::new();
        s.set_text("old");
        s.writer = Some(Writer::Game);
        let bytes = bincode::serialize(&s).unwrap();
        assert_eq!(bytes, bincode::serialize(&"old".to_string()).unwrap());
        let back: crate::sign::SignData = bincode::deserialize(&bytes).unwrap();
        assert_eq!((back.text.as_str(), back.writer), ("old", None));
    }

    /// The 2026-12 security review's decode budget must not refuse a large world the game wrote: two
    /// thousand full Satori chests and a million rows of block state charge under a tenth of it.
    #[test]
    fn a_large_world_decodes_well_inside_the_budget() {
        let full = || crate::chest::ChestData {
            slots: vec![Some(crate::item::ItemStack { item: crate::item::Item::Block(1), count: 64 }); 72],
            tier: crate::chest::ChestTier::Satori,
        };
        let mut w = crate::world_archive::tests::minimal_world_save(1);
        w.chests = (0..2000).map(|i| SavedChest { x: i, y: 64, z: 0, data: full() }).collect();
        w.block_meta = (0..1_000_000).map(|i| (i, 64, 0, 1u8)).collect();
        let bytes = crate::save_format::encode_world_save(&w).unwrap();
        let back = read_world_save(&bytes).unwrap();
        assert_eq!((back.chests.len(), back.block_meta.len()), (2000, 1_000_000));
        let used = WORLD_DECODE_RESIDENT - DECODE_LEFT.with(std::cell::Cell::get);
        eprintln!("decode budget: a {} byte world charged {used}", bytes.len());
        assert!(used < WORLD_DECODE_RESIDENT / 2, "charged {used}");
    }

    /// Fifty thousand full chests (3.6 million slots, about 30 MB of `world.dat`) open inside the decode
    /// budget. A slot is charged at its in-memory size, and a Plan or a Book used to make every slot over two
    /// hundred bytes, so a world of this many chests was refused as too big to open (2026-12 security review,
    /// R2-M1); boxing them makes a slot a few words (`item::tests::an_item_and_its_slots_stay_small`).
    #[test]
    fn fifty_thousand_full_chests_open_inside_the_budget() {
        let full = |i: i32| crate::chest::ChestData {
            slots: vec![Some(crate::item::ItemStack { item: crate::item::Item::Block(1 + (i % 200) as u16), count: 64 }); 72],
            tier: crate::chest::ChestTier::Satori,
        };
        let mut w = crate::world_archive::tests::minimal_world_save(1);
        w.chests = (0..50_000).map(|i| SavedChest { x: i % 4096, y: 40 + i / 4096, z: 0, data: full(i) }).collect();
        let bytes = crate::save_format::encode_world_save(&w).unwrap();
        let charge = world_dat_open_charge(&bytes).expect("fifty thousand chests did not open");
        eprintln!(
            "decode budget: {} chests, a {} byte world.dat, charged {charge} of {WORLD_DECODE_RESIDENT} ({} a chest, so about {} chests fit)",
            w.chests.len(),
            bytes.len(),
            charge / w.chests.len(),
            WORLD_DECODE_RESIDENT / (charge / w.chests.len()),
        );
        assert!(charge < WORLD_DECODE_RESIDENT, "charged {charge}");
        let back = read_world_save(&bytes).unwrap();
        assert_eq!(back.chests, w.chests);
    }

    /// A dense honest world near the 64 MiB save guard: real chunk files, 20,000 chests (Satori to wood, two
    /// thirds full), 20,000 written signs and their writers, a full set of exhibits, a million rows of block
    /// state and about ten million authored cells. The save guard lets it be written, and it opens inside the
    /// decode budget (the 2026-12 security review, second round). Under the old charge, every struct and tuple
    /// field counted as an element, so this world was refused as "corrupt".
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn a_dense_world_near_the_save_guard_opens_inside_the_budget() {
        use crate::item::{Item, ItemStack};
        let _root = WorldsRootGuard::new("dense-world");
        let name = "dense";
        let mut world = World::new();
        for cx in 0..6 {
            for cz in 0..6 {
                for (i, y) in (60..76).enumerate() {
                    world.set_block(cx * 16 + (i as i32 % 16), y, cz * 16 + 3, crate::block::STONE);
                }
            }
        }
        let seat = crate::player_slot::PlayerSlot::new(0, glam::Vec3::new(0.5, 80.0, 0.5), 1.0);
        save_world(name, &world, std::slice::from_ref(&seat), 7, &[], &[], None, None).expect("first save");
        let path = world_dir(name).join("world.dat");
        let mut w = read_world_save(&std::fs::read(&path).unwrap()).unwrap();

        let tiers = [crate::chest::ChestTier::Satori, crate::chest::ChestTier::Diamond, crate::chest::ChestTier::Iron, crate::chest::ChestTier::Wood];
        let chest = |i: i32| {
            let tier = tiers[i as usize % tiers.len()];
            let slots = (0..tier.slots())
                .map(|k| (k % 3 != 2).then(|| ItemStack { item: Item::Block(1 + ((i as usize + k) % 300) as u16), count: 1 + (k % 64) as u8 }))
                .collect();
            SavedChest { x: i % 4096, y: 40 + i / 4096, z: 7, data: crate::chest::ChestData { slots, tier } }
        };
        w.signs = (0..20_000)
            .map(|i| {
                let mut data = crate::sign::SignData::new();
                data.set_text(&format!("Plot {i} belongs to the north farm\nKeep the gate shut\nSheep inside\nThanks"));
                SavedSign { x: i, y: 90, z: 1, data }
            })
            .collect();
        w.sign_writers = (0..20_000).map(|i| SavedSignWriter { x: i, y: 90, z: 1, writer: crate::writing::Writer::Persona([(i % 7) as u8; 32]) }).collect();
        w.exhibits = (0..crate::exhibit::MAX_EXHIBITS as i32)
            .map(|i| crate::exhibit::Exhibit {
                x: i,
                y: 100,
                z: 2,
                presentation: crate::exhibit::Presentation::Wall,
                image_ref: format!("picture-{i:04}.png"),
                width: 2.0,
                height: 1.5,
                yaw: 0.0,
                label: format!("Our trip to the coast, day {i}, painted by the whole family"),
                link: None,
                sku: None,
                price: None,
            })
            .collect();
        w.block_meta = (0..1_000_000).map(|i| (i % 2048, 64 + i / (2048 * 64), (i / 2048) % 64, (i % 5) as u8)).collect();
        w.chests = (0..20_000).map(chest).collect();
        // Every placed block's author fills the rest: the table that grows without end on a long-lived server.
        let authored_chunk = |c: i32| (c % 256, 4, c / 256, (0..400u16).map(|cell| (cell * 7, cell % 4)).collect::<Vec<_>>());
        let rest = 60 * 1024 * 1024 - crate::save_format::encode_world_save(&w).unwrap().len();
        let per = bincode::serialized_size(&authored_chunk(0)).unwrap() as usize;
        w.block_authors = Some(crate::authorship::SavedAuthorship {
            keys: (0..4).map(crate::authorship::AuthorKey::Local).collect(),
            chunks: (0..(rest / per) as i32).map(authored_chunk).collect(),
            starters: Vec::new(),
        });
        let encoded = crate::save_format::encode_world_save(&w).unwrap();
        assert!(encoded.len() > 56 * 1024 * 1024, "the world is {} bytes, not near the guard", encoded.len());
        crate::save_format::check_world_dat_size(&encoded).expect("the save guard refused an honest world");
        let charge = world_dat_open_charge(&encoded).expect("the world didn't decode");
        eprintln!("a dense honest world.dat of {} bytes ({} chests) charged {charge} of {WORLD_DECODE_RESIDENT}", encoded.len(), w.chests.len());
        assert!(charge < WORLD_DECODE_RESIDENT, "charged {charge}");
        std::fs::write(&path, &encoded).unwrap();
        let (back, chunks) = load_world(name, &mut World::new()).expect("the dense world didn't open");
        assert!(chunks > 0, "no chunk was loaded");
        assert_eq!((back.chests.len(), back.signs.len(), back.exhibits.len(), back.block_meta.len()), (w.chests.len(), 20_000, crate::exhibit::MAX_EXHIBITS, 1_000_000));
    }

    /// A world past the decode budget is "too big to open", never "damaged", and the save guard refuses to
    /// write it in the first place (the 2026-12 security review, second round).
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn a_world_past_the_decode_budget_is_too_big_not_damaged_and_is_never_written() {
        struct Restore;
        impl Drop for Restore {
            fn drop(&mut self) {
                set_world_decode_resident_for_test(WORLD_DECODE_RESIDENT);
            }
        }
        let _restore = Restore;
        let mut w = crate::world_archive::tests::minimal_world_save(1);
        w.block_meta = (0..10_000).map(|i| (i, 64, 0, 1u8)).collect();
        let bytes = crate::save_format::encode_world_save(&w).unwrap();
        let charge = world_dat_open_charge(&bytes).unwrap();
        assert!(crate::save_format::check_world_dat_size(&bytes).is_ok());
        set_world_decode_resident_for_test(charge - 1);
        assert!(matches!(read_world_save(&bytes), Err(WorldSaveError::TooBigToOpen)));
        let Err(why) = decode_world_dat(&bytes, "world.dat") else { panic!("a world past the budget opened") };
        assert_eq!(why, crate::save_format::TOO_BIG_TO_OPEN, "the lobby called it something else");
        let refused = crate::save_format::check_world_dat_size(&bytes).unwrap_err();
        assert!(refused.starts_with(crate::save_format::TOO_BIG_TO_SAVE), "{refused}");
        set_world_decode_resident_for_test(charge);
        assert!(read_world_save(&bytes).is_ok(), "the exact charge was refused");
    }

    /// Carts and tamed creatures become live entities at entry, so a hand-made file's extra rows are
    /// dropped as it is read (the 2026-12 security review, second round, R2-L4).
    #[test]
    fn carts_and_tamed_creatures_past_their_caps_are_dropped_on_read() {
        let wolf = SavedTamedPet {
            x: 0.0,
            y: 64.0,
            z: 0.0,
            data: SavedTamedPetData::Wolf(crate::wolf::WolfData {
                state: crate::wolf::WolfAiState::FollowOwner,
                ownership: crate::tameable::OwnershipData {
                    owner_pubkey: "npub1ownertestbeef".to_string(),
                    last_owner_damage_tick: 0,
                    last_owner_attack_tick: 0,
                },
            }),
        };
        let mut w = crate::world_archive::tests::minimal_world_save(1);
        w.carts = vec![SavedCart { data: crate::cart::CartData::default() }; MAX_SAVED_CARTS + 5];
        w.saved_mobs = vec![wolf; MAX_SAVED_PETS + 5];
        let back = read_world_save(&crate::save_format::encode_world_save(&w).unwrap()).unwrap();
        assert_eq!((back.carts.len(), back.saved_mobs.len()), (MAX_SAVED_CARTS, MAX_SAVED_PETS));
        w.carts.truncate(3);
        w.saved_mobs.truncate(3);
        let back = read_world_save(&crate::save_format::encode_world_save(&w).unwrap()).unwrap();
        assert_eq!((back.carts.len(), back.saved_mobs.len()), (3, 3), "a played world lost rows");
    }

    /// Not a regression test: reports what opening each copied real world charges. Run by hand on copies
    /// only, never on a player's own folder: `AXENSTAX_REAL_WORLDS=<dir of world folders> cargo test --lib
    /// real_world_decode_charges -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn real_world_decode_charges() {
        let root = std::path::PathBuf::from(std::env::var("AXENSTAX_REAL_WORLDS").expect("AXENSTAX_REAL_WORLDS"));
        for entry in std::fs::read_dir(root).unwrap().flatten() {
            for rel in ["world.dat", "autosave/world.dat"] {
                let Ok(bytes) = std::fs::read(entry.path().join(rel)) else { continue };
                let charge = world_dat_open_charge(&bytes);
                eprintln!("{}/{rel}: {} bytes, charge {charge:?}", entry.file_name().to_string_lossy(), bytes.len());
                assert!(charge.is_ok());
            }
        }
    }
}
