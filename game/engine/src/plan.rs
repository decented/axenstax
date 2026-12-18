//! Build Schematics — Plan data structures + capture algorithm.
//!
//! Per Spec 24 / `docs/foundations/2026-05-19-build-schematics-core.md`.
//! This module owns the `PlanData` struct (captured-building blueprint)
//! plus the engine-generic primitives that operate on it: connectivity
//! flood-fill (capture), content-hash (Save-As detection), placement
//! rotation, and the animated-build state machine.
//!
//! UI lives in `plan_ui.rs`; this module is pure-function-testable + has
//! no egui dependency.

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::block::{self, BlockId};
use crate::world::World;

/// CC-licence enum on every captured plan. Default in the capture
/// dialog is CC-BY-SA per the vision doc §5.5 (platform philosophy).
///
/// Wire-stable — variants append-only; never renumber. World saves go through
/// bincode (positional, discriminant-indexed — a pure Rust-side rename is a
/// no-op there), but the bundled `assets/registered_plans/*.plan.json` files
/// (and potentially player-shared plan exports) are serde_json, which encodes
/// by variant NAME — so `Ccbysa`/`Ccbynd` (Phase 4b clippy `upper_case_acronyms`
/// fix) keep the original wire strings via `#[serde(rename)]` rather than
/// renaming the 15 bundled JSON files (or anything shared out in the wild).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum PlanLicense {
    AllRightsReserved,
    CC0,
    #[default]
    #[serde(rename = "CCBYSA")]
    Ccbysa,
    #[serde(rename = "CCBYND")]
    Ccbynd,
    /// A copy taken from a Library's shelf (Spec W §3.7a rule 3): its maker said anyone may copy, build and adapt
    /// it. Written only by `works::library_shelf::copy_source`, never shown or chosen. It makes the copy a parent
    /// for a new capture ([`PlanData::may_be_parent`]) and nothing more: the copy is still not a Master.
    LibraryCopy,
}

/// Spec 38 (Blueprint / Cyanotype, 2026-05-27) — captured-plan develop
/// state. Fresh captures start `Latent { exposure_ticks: 0 }` and accrue
/// progress while laid out in direct sunlight under open sky; once
/// `exposure_ticks` reaches `DEVELOP_THRESHOLD_TICKS`, the plan flips
/// to `Developed` and renders as blueprint-blue (white-on-blue per the
/// cyanotype design). Carried items pause accumulation — only laid-out
/// LATENT_PRINT blocks tick. Save-compat: legacy plans without this
/// field default to `Developed` (the conservative assumption — they're
/// already paint-blue in the inventory icon today and every pre-Spec-38
/// capture was effectively finished).
///
/// Wire-stable — variants append-only; never renumber.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum DevelopState {
    Developed,
    Latent { exposure_ticks: u16 },
}

/// 90 seconds of cumulative direct sunlight, at 20 TPS, per Spec 38
/// §"Develop". A `u16` field caps at 65 535 ticks (~55 min) — plenty
/// of headroom if playtest retunes the threshold upward.
pub const DEVELOP_THRESHOLD_TICKS: u16 = 1800;

impl DevelopState {
    /// Pure helper used by the LATENT_PRINT develop-tick driver: advance
    /// `exposure_ticks` by 1 if `Latent`, flipping to `Developed` once
    /// the threshold is reached. No-op when already `Developed`. Returns
    /// `true` if this tick transitioned `Latent → Developed`, so the
    /// caller can react (emit a particle, update the block icon).
    pub fn advance_sun_tick(&mut self) -> bool {
        match self {
            DevelopState::Developed => false,
            DevelopState::Latent { exposure_ticks } => {
                *exposure_ticks = exposure_ticks.saturating_add(1);
                if *exposure_ticks >= DEVELOP_THRESHOLD_TICKS {
                    *self = DevelopState::Developed;
                    return true;
                }
                false
            }
        }
    }

    pub fn is_developed(&self) -> bool {
        matches!(self, DevelopState::Developed)
    }
}

/// Serde default for `PlanData.develop_state` — pre-Spec-38 saves load
/// as `Developed` (already-finished blueprints, per the `DevelopState`
/// comment).
pub(crate) fn default_develop_state() -> DevelopState { DevelopState::Developed }

/// Spec 38 art-capture (2026-05-28) — what kind of thing this Plan
/// captures. `Building` is the original 3D-flood-fill capture (Spec 24);
/// `Art` is the 2D wall-slice capture that hangs as a Cyanotype Print
/// rather than building. The two share the same `PlanData` shell so
/// every downstream system (develop, plaque, derivation chain, save)
/// works for both — only the placement / render path differs.
///
/// Wire-stable — variants append-only; never renumber.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PlanKind {
    Building,
    Art,
}

/// Serde default — pre-Spec-38 captures load as `Building` (the only
/// kind that existed). Matches `develop_state`'s back-compat shape.
pub(crate) fn default_plan_kind() -> PlanKind { PlanKind::Building }

/// Spec 38 multi-stage develop (2026-05-28) — inventory-icon colour
/// for a captured plan, stepping through 4 visible Latent stages
/// before settling on the Developed Prussian blueprint blue.
///
/// The spec calls out a "visibly deepening pale → faint blue → blue →
/// deep blueprint-blue (~4 stages)" progression. We quantise the
/// `exposure_ticks` axis into 4 buckets so each step is a clear visual
/// jump, not a smooth gradient — the player should be able to glance
/// at the hotbar icon and immediately know roughly how far the print
/// has developed.
///
/// Pure function — easy to unit-test and re-use from rendering paths.
pub fn develop_state_color(state: DevelopState) -> [f32; 3] {
    match state {
        DevelopState::Developed => [0.16, 0.32, 0.62],
        DevelopState::Latent { exposure_ticks } => {
            // 4 stages: [0, 25%) / [25, 50%) / [50, 75%) / [75, 100%).
            // saturating cast on the multiply guards against accidental
            // overflow if exposure_ticks ever exceeds the threshold
            // before the develop-tick driver flips it to Developed.
            let denom = DEVELOP_THRESHOLD_TICKS as u32;
            let raw = (exposure_ticks as u32).saturating_mul(4) / denom.max(1);
            match raw {
                0 => [0.78, 0.82, 0.55], // pale yellow-green — sensitised, untouched by sun
                1 => [0.55, 0.65, 0.58], // faint blue-green — starting to develop
                2 => [0.38, 0.50, 0.62], // blue — half-developed, clearly cyanotype-blue
                _ => [0.24, 0.40, 0.62], // deep blue — almost finished, just shy of Developed
            }
        }
    }
}

/// One ancestor link in a derivation chain. Chains are immutable;
/// new entries can only append at capture time.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct DerivationLink {
    pub author_npub: String,
    pub plan_name: String,
    pub license: PlanLicense,
    pub captured_at: u64,
    pub plan_hash: [u8; 32],
}

/// Truncate an npub (or any string) to its first `max` characters for compact
/// display. Truncates by **characters**, not bytes — a byte slice
/// (`&s[..max]`) panics on a non-char boundary when the string holds multibyte
/// content, which a non-ASCII handle could carry once Phase 4 lands real
/// handles (engine audit 2026-06-04, E: npub byte-slice panic). Callers append
/// their own ellipsis.
pub fn short_npub(npub: &str, max: usize) -> String {
    npub.chars().take(max).collect()
}

/// One captured cell — relative position, block id and block state. Only non-air cells
/// are stored.
///
/// Serialised by hand (`plan_codec`): the binary form is the four position and block fields exactly as
/// before block state, and a Plan of [`META_PLAN_VERSION`] carries every cell's `meta` after its other fields;
/// the by-name form writes `meta` only when it is not 0.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CapturedCell {
    pub rx: u8,
    pub ry: u8,
    pub rz: u8,
    pub block_id: BlockId,
    /// The block's state, as `plan_meta::kept` keeps it from the world's meta byte (a stair's facing, a door's
    /// half and hinge): 0 for a block with none, and for every cell of a Plan older than
    /// [`META_PLAN_VERSION`].
    pub meta: u8,
}

/// A captured-building blueprint. Embedded in `Item::Plan(PlanData)`.
/// `PartialEq` lets `world::FaceAttachment` (which boxes a `PlanData` in its
/// `Blueprint` variant) derive `PartialEq` for test assertions + diffing.
///
/// Serialised by hand (`plan_codec`): bincode is positional, so the trailing `mark` (Tier 3 S11) is encoded
/// only when `version >= MARKED_PLAN_VERSION`, and a version-1 Plan encodes byte for byte as it did before
/// S11. The `#[serde(default)]`s that used to sit on `authored_in`, `develop_state` and `kind` live on the
/// by-name form there.
#[derive(Clone, Debug, PartialEq)]
pub struct PlanData {
    /// Forward-compat byte. Always 1 for v1 captures; bump on any
    /// breaking content change so older clients can detect "I don't
    /// know how to read this plan" rather than silently misinterpret.
    pub version: u8,
    pub name: String,
    /// Author's Nostr pubkey. Empty in v1 (Signet auth not yet
    /// mandatory on the engine side — Spec 1 Phase 4 cutover).
    pub author_npub: String,
    pub license: PlanLicense,
    /// Ordered ancestor chain `[original, v2, ..., self]`. v1 captures
    /// are length 1 with just self; Save-As (Phase 6) prepends parent.
    pub derivation_chain: Vec<DerivationLink>,
    /// `true` if this plan grants Master rights to the holder. v1
    /// captures are always Master; Licence vs Derivative-Master
    /// distinction lives behind Spec 25.
    pub is_master: bool,
    pub width: u8,
    pub depth: u8,
    pub height: u8,
    /// Non-air cells in the captured volume, ordered as written by
    /// the capture flood-fill. Relative coords: 0..width, 0..height,
    /// 0..depth, anchored to the lowest-XZ tile corner at y=base+1.
    pub cells: Vec<CapturedCell>,
    /// Game-mode the plan was authored in. `"survival"` or `"creative"`
    /// (matching `WorldMeta.game_mode`). Surfaced in the Plaque
    /// attribution dialog + Vendor Block listings (Spec 25). NOT used
    /// to gate trade/derivation — tag, don't gate. See spec §"Creative
    /// vs Survival". `#[serde(default)]` so pre-amendment saves
    /// (PROTOCOL_VERSION ≤ 17 captures) load as Survival, the
    /// conservative assumption.
    pub authored_in: String,
    /// Spec 38 (Blueprint / Cyanotype, 2026-05-27) — develop state.
    /// Fresh post-Spec-38 captures land as `Latent { exposure_ticks: 0 }`
    /// and only flip to `Developed` after `DEVELOP_THRESHOLD_TICKS` of
    /// laid-out direct-sunlight exposure. Pre-Spec-38 captures default
    /// to `Developed` (`default_develop_state`) so existing saves load
    /// as finished blueprints — see the `DevelopState` doc-comment.
    pub develop_state: DevelopState,
    /// Spec 38 art-capture (2026-05-28). `Building` = the original 3D
    /// build flood-fill (Spec 24); `Art` = a 2D wall-slice capture
    /// that hangs as a Cyanotype Print. Defaults to `Building` so
    /// pre-art-capture saves keep loading as buildable plans. Set by
    /// the capture path (`capture` → Building, `capture_art` → Art).
    pub kind: PlanKind,
    /// Tier 3 S11 (T1) — the maker's mark key this Plan item carries (`plan_mark`), or `None` (captured before
    /// S11, on the web, past the table cap, or arrived unmarked). Encoded last, and only from
    /// [`MARKED_PLAN_VERSION`]: set it with [`PlanData::set_mark`], which lifts the version, never on a
    /// version-1 Plan. Not text and not in the design hash; developing a Plan keeps it.
    pub mark: Option<crate::plan_mark::MarkKey>,
    /// C3c-3a (protocol v83) — `Some` only on the server's
    /// stand-in for a joiner's Plan ([`PlanData::marker_placeholder`]): the
    /// [`marker`] of the client's Plan, which the server never holds the body
    /// of. `None` on every real Plan. `#[serde(skip)]`, so no saved or wire
    /// encoding of a `PlanData` (or an `Item`) changes: a placeholder that is
    /// ever bincoded (a dedicated server's `WorldSave.players` rows,
    /// `save::serialize_inventory`) comes back WITHOUT its marker, as a
    /// body-less "Plan" — the sidecar lane stores Plans in
    /// `protocol::WireItem::Plan` form instead. Never encoded (`plan_codec`).
    pub marker: Option<[u8; 32]>,
}

/// Tier 3 S11 (T1) — the first [`PlanData::version`] whose encoding carries the trailing `mark`. Plans of an
/// earlier version are encoded (and their markers, content hashes and design hashes computed) exactly as
/// before S11.
pub const MARKED_PLAN_VERSION: u8 = 2;

/// The first [`PlanData::version`] whose encoding carries each cell's block state (`CapturedCell::meta`) after
/// the mark, and whose design hash reads it. A Plan is lifted to it only when a cell has a state
/// ([`PlanData::lift_for_state`]), so a Plan with none encodes and hashes exactly as before.
pub const META_PLAN_VERSION: u8 = 3;

/// The newest Plan version this build reads: a body above it is one this build cannot read.
pub const NEWEST_PLAN_VERSION: u8 = META_PLAN_VERSION;

impl PlanData {
    /// Tier 3 S11 (T1) — give this Plan the mark key `key`, lifting its version to [`MARKED_PLAN_VERSION`] so
    /// the key is encoded. The version is in the design hash, so a mark must sign the design hash computed
    /// AFTER this call (`plan_mark::mark_plan` does it in that order).
    pub fn set_mark(&mut self, key: crate::plan_mark::MarkKey) {
        self.version = self.version.max(MARKED_PLAN_VERSION);
        self.mark = Some(key);
    }

    /// Lift this Plan to [`META_PLAN_VERSION`] when any cell has a block state, so the states are encoded and
    /// hashed. A Plan with none keeps its version. Called wherever a Plan is made from cells; the version is in
    /// the design hash, so before any hash or mark.
    pub fn lift_for_state(&mut self) {
        if self.cells.iter().any(|c| c.meta != 0) {
            self.version = self.version.max(META_PLAN_VERSION);
        }
    }

    /// May a new capture name this Plan as the one it came after? A Master may, and so may a copy its maker left in
    /// a Library. A plaque copy, a bought licence and a Plan from a file may not.
    pub fn may_be_parent(&self) -> bool {
        self.is_master || self.license == PlanLicense::LibraryCopy
    }

    /// Does any cell carry a block state?
    pub fn has_state(&self) -> bool {
        self.cells.iter().any(|c| c.meta != 0)
    }
}

pub(crate) fn default_authored_in() -> String { "survival".to_string() }

/// C3c-3a — a Plan's identity on the wire and in the server's copy of a
/// joiner's inventory: SHA-256 of the bincode of the WHOLE `PlanData`, every
/// field included (`develop_state`, `kind`, `derivation_chain`,
/// `authored_in`), so two Plans that behave or read differently never share
/// one (unlike [`content_hash`], which leaves those four out). A marker
/// placeholder ([`PlanData::marker_placeholder`]) answers the marker it
/// stands for, never a hash of its own stub body.
pub fn marker(data: &PlanData) -> [u8; 32] {
    if let Some(m) = data.marker {
        return m;
    }
    #[cfg(test)]
    MARKER_HASHES.with(|c| c.set(c.get() + 1));
    struct HashWriter(Sha256);
    impl std::io::Write for HashWriter {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> { self.0.update(bytes); Ok(bytes.len()) }
        fn flush(&mut self) -> std::io::Result<()> { Ok(()) }
    }
    let mut writer = HashWriter(Sha256::new());
    bincode::serialize_into(&mut writer, data).expect("PlanData bincode");
    writer.0.finalize().into()
}

#[cfg(test)]
thread_local! {
    /// C3c-3-fix (L2) — how many times [`marker`] hashed a body on this
    /// thread: a test pins that a per-tick path (`block_views::views_in`)
    /// hashes none.
    pub(crate) static MARKER_HASHES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Bincode of a [`PlanData`] — `marker` is `#[serde(skip)]`, so this is the
/// same bytes a Plan always saved as.
#[cfg(test)]
fn plan_bytes(data: &PlanData) -> Vec<u8> {
    bincode::serialize(data).expect("PlanData bincode")
}

impl PlanData {
    /// What a joiner holds for a blueprint the host laid on a wall (Phase
    /// B2a chunk push): an empty plan with only the develop state the wall's
    /// texture shows. The plan itself stays the host's — a push carries the
    /// render stub alone (`protocol::PushedAttachment::Blueprint`).
    pub fn render_stub(developed: bool) -> Self {
        PlanData {
            mark: None,
            version: 1,
            name: "Blueprint".to_string(),
            author_npub: String::new(),
            license: PlanLicense::default(),
            derivation_chain: Vec::new(),
            is_master: false,
            width: 0,
            depth: 0,
            height: 0,
            cells: Vec::new(),
            authored_in: default_authored_in(),
            develop_state: if developed {
                DevelopState::Developed
            } else {
                DevelopState::Latent { exposure_ticks: 0 }
            },
            kind: PlanKind::Building,
            marker: None,
        }
    }

    /// C3c-3a — the server's stand-in for a joiner's Plan in its copy of the
    /// joiner's inventory: a body-less Plan carrying the client's Plan's
    /// [`marker`] (`protocol::WireItem::Plan`) and its develop state. It
    /// moves under window clicks and digests exactly as the client's Plan
    /// does (a Plan digests content-free, `window::digest_parts`), and an
    /// owed take matches it by marker (`joiner_actions::same_item`). Never in
    /// a client's own window, never spilled into the world.
    pub fn marker_placeholder(marker: [u8; 32], developed: bool) -> Self {
        PlanData { name: "Plan".to_string(), marker: Some(marker), ..PlanData::render_stub(developed) }
    }

    /// C3c-3a — the same Plan as `other`, by [`marker`]: two real Plans are
    /// the same when they are equal (which is the same thing, without
    /// hashing either); a marker placeholder is the Plan whose marker it
    /// carries.
    pub fn same_plan(&self, other: &PlanData) -> bool {
        if self.marker.is_none() && other.marker.is_none() {
            return self == other;
        }
        marker(self) == marker(other)
    }

    /// C3b-1 — what a joiner's mirror of a shared container holds for a
    /// Plan the host put in it (`protocol::item_kind::PLAN`): a body-less
    /// stand-in it can see but not take (`container_window`). A Plan
    /// digests content-free, so it digests like the real one.
    pub fn placeholder() -> Self {
        PlanData { name: "Plan".to_string(), ..PlanData::render_stub(true) }
    }

    /// Stub used by `/give debug_plan` (Phase 14) + tests. 3×3 footprint,
    /// 1 stone block in each cell at y=0.
    pub fn debug_3x3_stone() -> Self {
        let mut cells = Vec::new();
        for x in 0..3u8 {
            for z in 0..3u8 {
                cells.push(CapturedCell { rx: x, ry: 0, rz: z, block_id: block::STONE, meta: 0 });
            }
        }
        let mut data = PlanData {
            mark: None,
            version: 1,
            name: "Test Plan 3×3".to_string(),
            author_npub: String::new(),
            license: PlanLicense::Ccbysa,
            derivation_chain: Vec::new(),
            is_master: true,
            width: 3,
            depth: 3,
            height: 1,
            cells,
            authored_in: "survival".to_string(),
            // Debug plans bypass the develop loop — they're handed to a
            // player whole via `/give debug_plan`. Stay aligned with the
            // pre-Spec-38 default so existing tests keep their semantics.
            develop_state: DevelopState::Developed,
            // Spec 38 art-capture — debug plans are Building-kind (the
            // legacy 3D capture); art-kind plans only come from the
            // `capture_art` path.
            kind: PlanKind::Building,
            marker: None,
        };
        data.lift_for_state();
        let hash = content_hash(&data);
        data.derivation_chain.push(DerivationLink {
            author_npub: String::new(),
            plan_name: data.name.clone(),
            license: data.license,
            captured_at: 0,
            plan_hash: hash,
        });
        data
    }

    /// A small hut — the plan the "Follow the Plan" build-along Trial hands the
    /// player (Wind, Copper & Electricity wave §4). 3×3 footprint, two courses
    /// of oak planks with a doorway gap in the front wall and a glass window in
    /// each side wall, capped by a plank roof: 23 cells, so a build-along is a
    /// satisfying few minutes rather than an afternoon. Developed + Building-kind
    /// like every other handed-over plan, so it lays as a guide immediately.
    pub fn small_hut() -> Self {
        let mut cells = Vec::new();
        for ry in 0..3u8 {
            for rx in 0..3u8 {
                for rz in 0..3u8 {
                    let roof = ry == 2;
                    let wall = rx == 0 || rx == 2 || rz == 0 || rz == 2;
                    if !roof && !wall {
                        continue; // the room inside
                    }
                    // Doorway: the middle of the front (rz == 0) wall, both
                    // courses high, so you can actually walk in.
                    if !roof && rx == 1 && rz == 0 {
                        continue;
                    }
                    // A window in the middle of each side wall, upper course.
                    let window = !roof && ry == 1 && rz == 1 && (rx == 0 || rx == 2);
                    let block_id = if window { block::GLASS } else { block::OAK_PLANKS };
                    cells.push(CapturedCell { rx, ry, rz, block_id, meta: 0 });
                }
            }
        }
        let mut data = PlanData {
            mark: None,
            version: 1,
            name: "Little Hut".to_string(),
            author_npub: String::new(),
            license: PlanLicense::Ccbysa,
            derivation_chain: Vec::new(),
            is_master: true,
            width: 3,
            depth: 3,
            height: 3,
            cells,
            authored_in: "creative".to_string(),
            develop_state: DevelopState::Developed,
            kind: PlanKind::Building,
            marker: None,
        };
        data.lift_for_state();
        let hash = content_hash(&data);
        data.derivation_chain.push(DerivationLink {
            author_npub: String::new(),
            plan_name: data.name.clone(),
            license: data.license,
            captured_at: 0,
            plan_hash: hash,
        });
        data
    }

    /// #10 — build a finished, importable plan from raw cells + dimensions (the
    /// schematic-import path, `/import`). Same shape as a capture: Developed, Building-kind,
    /// Master, with a fresh content-hash derivation link. License is conservative
    /// (`AllRightsReserved`) since imported builds carry no original-author grant.
    ///
    /// Tier 3 S11 (R-H1a-1, R-H1b-1) — a new Plan built from cells, so version 2 (set before the chain's
    /// content hash is taken). Not a capture of this world: it is never marked.
    pub fn from_imported(
        name: String,
        width: u8,
        depth: u8,
        height: u8,
        cells: Vec<CapturedCell>,
    ) -> Self {
        Self::from_cells_at(MARKED_PLAN_VERSION, name, width, depth, height, cells)
    }

    /// A built-in Plan made in code from cells (the Satoshi starter hut): as [`from_imported`](Self::from_imported),
    /// but at version 1, as it has always been, so its hashes (and every hut already given) stay as they were.
    pub fn built_in_from_cells(name: String, width: u8, depth: u8, height: u8, cells: Vec<CapturedCell>) -> Self {
        Self::from_cells_at(1, name, width, depth, height, cells)
    }

    fn from_cells_at(version: u8, name: String, width: u8, depth: u8, height: u8, cells: Vec<CapturedCell>) -> Self {
        let mut data = PlanData {
            mark: None,
            version,
            name,
            author_npub: String::new(),
            license: PlanLicense::AllRightsReserved,
            derivation_chain: Vec::new(),
            is_master: true,
            width,
            depth,
            height,
            cells,
            authored_in: "creative".to_string(),
            develop_state: DevelopState::Developed,
            kind: PlanKind::Building,
            marker: None,
        };
        data.lift_for_state();
        let hash = content_hash(&data);
        data.derivation_chain.push(DerivationLink {
            author_npub: String::new(),
            plan_name: data.name.clone(),
            license: data.license,
            captured_at: 0,
            plan_hash: hash,
        });
        data
    }

    /// Rubber feature — wipe this Plan's captured cells back to the
    /// debug 3×3 stone footprint. Used by the Eraser tool's right-
    /// click-on-Plan-item path so a player can re-capture into the
    /// same Plan without having to craft a fresh Plan item from
    /// scratch. Preserves the Plan's `name` so the player's chosen
    /// label survives the wipe.
    /// No live caller found — despite the doc above, no Eraser/Plan
    /// interaction site calls this; tested directly instead.
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn wipe_captured_cells(&mut self) {
        let preserved_name = std::mem::take(&mut self.name);
        *self = PlanData::debug_3x3_stone();
        if !preserved_name.is_empty() {
            self.name = preserved_name;
        }
    }
}

/// Content-hash for Save-As detection (and the provenance links' `plan_hash`).
/// SHA-256 over the bincode of a copy of the PlanData with four fields
/// zeroed: `derivation_chain` (emptied), `authored_in` (emptied),
/// `develop_state` (forced `Developed`) and `kind` (forced `Building`). So it
/// HASHES `version`, `name`, `author_npub`, `license`, `is_master`, the size
/// (`width`, `depth`, `height`) and `cells` in their stored order (not
/// sorted: the same cells in another order hash differently), and two Plans
/// that differ only in those four zeroed fields share it — a derivative whose
/// cells match its parent is detected, and a Latent plan and the same plan
/// once Developed share a hash. It is NOT an identity for a Plan item: two
/// Plans with one hash can behave differently (a Latent one lays flat, a
/// Developed one hangs). The item's identity is [`marker`] (C3c-3a).
pub fn content_hash(data: &PlanData) -> [u8; 32] {
    // `authored_in` is zeroed alongside derivation_chain so that two
    // structurally identical plans match across modes — a survival
    // player should be able to detect a creative-authored parent and
    // vice-versa. Authorship is recorded in the derivation chain
    // itself once the link is built. Spec 38 — `develop_state` is also
    // zeroed (forced to `Developed`) so a Latent plan and the same
    // plan once Developed share a hash — develop progress is process
    // state, not content.
    let zeroed = PlanData {
        mark: None,
        version: data.version,
        name: data.name.clone(),
        author_npub: data.author_npub.clone(),
        license: data.license,
        derivation_chain: Vec::new(),
        is_master: data.is_master,
        width: data.width,
        depth: data.depth,
        height: data.height,
        cells: data.cells.clone(),
        authored_in: String::new(),
        develop_state: DevelopState::Developed,
        // Spec 38 art-capture — zero `kind` alongside derivation_chain
        // + authored_in + develop_state. A Building-kind plan and an
        // Art-kind plan with otherwise identical content share a content
        // hash; the kind is metadata.
        kind: PlanKind::Building,
        marker: None,
    };
    let bytes = bincode::serialize(&zeroed).expect("PlanData bincode");
    let mut hasher = Sha256::new();
    hasher.update(&bytes);
    hasher.finalize().into()
}

/// Returned by `commit_capture` to the caller. Tells `game_loop` what
/// to broadcast / rebuild and whether the inventory accepted the plan.
#[derive(Clone, Debug)]
pub struct CommitResult {
    /// The PlanData with its derivation chain finalised (parent-prepend
    /// applied if Save-As was selected, plus the new self-entry).
    pub committed_plan: PlanData,
    /// World-space tile positions whose BlueprintBlank attachment was
    /// selected by the commit (consumed locally only for solo/host;
    /// joined clients wait for authority). The floor block is UNCHANGED — only
    /// the attachment was removed. Caller rebuilds the chunks they live in
    /// to re-mesh away the decal. NOT broadcast as a BlockChange (the block
    /// didn't change, and attachments don't sync as block changes — same
    /// posture as wallpaper).
    pub tile_positions: Vec<(i32, i32, i32)>,
    /// A refused capture leaves the paper on the floor. The caller must
    /// only store, mark and announce a Plan that entered the bag.
    pub plan_inserted: bool,
}

/// Spec 24 Phase 5 — commit a captured plan after the Capture dialog
/// returns Confirmed. Pure-ish: mutates `world` (removes the
/// BlueprintBlank attachment from each tile, leaving the floor intact) +
/// `inventory` (inserts the Item::Plan). Returns the affected tile
/// positions so the caller can broadcast + rebuild chunks.
///
/// `parent_plan` is `Some(_)` only when the user has the "Mark as
/// derivative" checkbox ticked AND a parent was detected at capture
/// time. The caller checks the original Master against the bag again.
#[cfg(test)]
fn commit_capture(
    world: &mut World,
    inventory: &mut crate::inventory::Inventory,
    pending: &PendingCapture,
    parent_plan: Option<&PlanData>,
) -> CommitResult {
    commit_capture_with_paper(world, inventory, pending, parent_plan, true)
}

/// Prepare the same Plan for every client; joined clients leave paper to
/// the authoritative attachment stream rather than consuming their copy.
pub fn commit_capture_with_paper(
    world: &mut World,
    inventory: &mut crate::inventory::Inventory,
    pending: &PendingCapture,
    parent_plan: Option<&PlanData>,
    consume_paper: bool,
) -> CommitResult {
    let mut data = pending.candidate.data.clone();

    // Build derivation chain.
    if pending.mark_as_derivative
        && let Some(parent) = parent_plan {
            // Prepend the parent's chain so the new plan inherits the
            // full ancestry. The new self-entry gets pushed below.
            data.derivation_chain = parent.derivation_chain.clone();
        }

    // The content hash ignores the derivation_chain (it zeroes it, with
    // authored_in, develop_state and kind; `content_hash`), so setting the
    // parent's chain first changes nothing about it.
    let hash = content_hash(&data);
    data.derivation_chain.push(DerivationLink {
        author_npub: String::new(),
        plan_name: data.name.clone(),
        license: data.license,
        captured_at: 0,
        plan_hash: hash,
    });

    // A Plan occupies one slot. Only spend the laid paper once the bag
    // has accepted the whole item, even if a caller skipped the room check.
    let stack = crate::item::ItemStack {
        item: crate::item::Item::Plan(Box::new(data.clone())),
        count: 1,
    };
    let inserted = inventory.add_item(stack).is_none();
    if inserted && consume_paper {
        remove_capture_paper(world, &pending.candidate.tile_positions);
    }

    CommitResult {
        committed_plan: data,
        tile_positions: if inserted { pending.candidate.tile_positions.clone() } else { Vec::new() },
        plan_inserted: inserted,
    }
}

/// Remove the blank paper (`BlueprintBlank` on the Top face) from each of
/// `tiles`, leaving the floor blocks as they are: a capture's commit spends
/// it. Each removal is logged for a server's stream like every setter.
pub(crate) fn remove_capture_paper(world: &mut World, tiles: &[(i32, i32, i32)]) {
    let top = crate::mesh::Face::Top.index();
    for &pos in tiles {
        if matches!(world.face_attachment_at(pos, top), Some(crate::world::FaceAttachment::BlueprintBlank)) {
            world.remove_face_attachment(pos, top);
        }
    }
}

// ─── Capture flood-fill (Phase 4) ─────────────────────────────────────

/// Outcome of a capture attempt.
#[derive(Clone, Debug)]
pub struct PlanCaptureCandidate {
    pub data: PlanData,
    /// World-space positions of every blueprint tile (floor block carrying a
    /// BlueprintBlank top-attachment) consumed by this capture. On Confirm,
    /// the dialog removes the BlueprintBlank attachment from each tile,
    /// leaving the floor block intact (NOT refunded — paper locked into
    /// the plan per Spec 24 §"Paper economy"). If the dialog is Cancelled
    /// the attachments are left in place and the player can erase them if
    /// they want to recover the unused tiles.
    pub tile_positions: Vec<(i32, i32, i32)>,
}

/// The parent the player actually saw. A slot can change while a modal
/// is open, and even two Plans with the same design hash can have different
/// marks and ancestors. Keep one bounded snapshot until Confirm.
#[derive(Clone, Debug, PartialEq)]
pub struct CaptureParent {
    slot: usize,
    original: Box<PlanData>,
}

impl CaptureParent {
    pub fn drawing(&self) -> &PlanData {
        &self.original
    }

    fn still_held(&self, inventory: &crate::inventory::Inventory) -> bool {
        matches!(
            inventory.slot(self.slot).map(|s| &s.item),
            Some(crate::item::Item::Plan(plan)) if plan.may_be_parent() && **plan == *self.original.as_ref()
        )
    }
}

/// Spec 24 Phase 5 — transient state for the Capture egui dialog. Lives
/// on `PlayerSlot.pending_capture: Option<PendingCapture>` between the
/// right-click that triggers capture and the player's Confirm/Cancel on
/// the modal. Cleared on either outcome.
#[derive(Clone, Debug)]
pub struct PendingCapture {
    pub candidate: PlanCaptureCandidate,
    /// Save As parent matched once, when the naming dialog opened.
    pub parent_match: Option<CaptureParent>,
    /// Whether the player has the "Mark as derivative of «name»"
    /// checkbox checked. Defaults to `true` whenever `parent_match` is
    /// `Some`; ignored when no parent matched.
    pub mark_as_derivative: bool,
}

impl PendingCapture {
    pub fn begin(candidate: PlanCaptureCandidate, inventory: &crate::inventory::Inventory) -> Self {
        let plans = inventory.slots_iter().enumerate().filter_map(|(i, slot)| {
            match &slot?.item {
                crate::item::Item::Plan(plan) => Some((i, &**plan)),
                _ => None,
            }
        });
        let parent_match = detect_parent(&candidate.data, plans).and_then(|(slot, _)| {
            let crate::item::Item::Plan(plan) = &inventory.slot(slot)?.item else { return None };
            Some(CaptureParent { slot, original: Box::new(*plan.clone()) })
        });
        Self { candidate, mark_as_derivative: parent_match.is_some(), parent_match }
    }

    /// Once the choice disappears, putting the old Plan back cannot opt
    /// the author in again behind their back.
    pub fn parent_for_display(&mut self, inventory: &crate::inventory::Inventory) -> Option<String> {
        if let Some(parent) = &self.parent_match && parent.still_held(inventory) {
            return Some(parent.original.name.clone());
        }
        self.parent_match = None;
        self.mark_as_derivative = false;
        None
    }

    /// A slot can also change in the frame of the press, before a redraw.
    pub fn take_parent(&mut self, inventory: &crate::inventory::Inventory) -> Option<PlanData> {
        self.parent_match.take()
            .filter(|parent| self.mark_as_derivative && parent.still_held(inventory))
            .map(|parent| *parent.original)
    }
}

/// Why a capture refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CaptureRefusal {
    /// Tile cells form 2+ disconnected groups.
    Disconnected,
    /// `capture_art` only: the face_normal was vertical (horizontal paper),
    /// so the caller should route to the building `capture` path instead.
    NotFlat,
    /// Footprint > 32×32 OR captured height > 32.
    TooLarge,
    /// No non-air blocks in the build volume.
    EmptyVolume,
}

/// Max footprint dimensions + max captured height. Per vision §3.5
/// "house-scale envelope; megabuilds out of scope".
pub const MAX_FOOTPRINT: i32 = 32;
pub const MAX_HEIGHT: i32 = 32;

/// True when the floor block at `pos` carries a `BlueprintBlank` attachment
/// on its TOP face — the new-model marker for a laid blueprint tile (replaces
/// the old full `BLUEPRINT_PAPER` cube).
fn has_blank_paper(world: &World, pos: (i32, i32, i32)) -> bool {
    matches!(
        world.face_attachment_at(pos, crate::mesh::Face::Top.index()),
        Some(crate::world::FaceAttachment::BlueprintBlank)
    )
}

/// 4-connected flood-fill collecting every floor block carrying a
/// `BlueprintBlank` top-attachment reachable from `start` at the same Y.
/// Returns positions in BFS order (deterministic per start point).
pub fn flood_fill_tiles(world: &World, start: (i32, i32, i32)) -> Vec<(i32, i32, i32)> {
    use std::collections::VecDeque;
    if !has_blank_paper(world, start) {
        return Vec::new();
    }
    let mut visited = std::collections::HashSet::new();
    let mut queue: VecDeque<(i32, i32, i32)> = VecDeque::new();
    let mut result = Vec::new();
    queue.push_back(start);
    visited.insert(start);
    while let Some(pos) = queue.pop_front() {
        result.push(pos);
        for (dx, dz) in [(-1, 0), (1, 0), (0, -1), (0, 1)] {
            let nx = pos.0 + dx;
            let nz = pos.2 + dz;
            let npos = (nx, pos.1, nz);
            if visited.contains(&npos) {
                continue;
            }
            if has_blank_paper(world, (nx, pos.1, nz)) {
                visited.insert(npos);
                queue.push_back(npos);
            }
        }
    }
    result
}

/// Whole-component preflight for server capture spending. The footprint is
/// bounded by axis extent, never clipped into a permitted prefix.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CapturePaperRefusal { Empty, TooLarge, Forbidden }

pub fn checked_capture_tiles(
    world: &World,
    start: (i32, i32, i32),
    permitted: impl Fn((i32, i32, i32)) -> bool,
) -> Result<Vec<(i32, i32, i32)>, CapturePaperRefusal> {
    use std::collections::{HashSet, VecDeque};
    if !has_blank_paper(world, start) { return Err(CapturePaperRefusal::Empty); }
    let mut queue = VecDeque::from([start]);
    let mut visited = HashSet::from([start]);
    let mut tiles = Vec::new();
    let (mut min_x, mut max_x, mut min_z, mut max_z) = (start.0, start.0, start.2, start.2);
    while let Some(pos) = queue.pop_front() {
        if !permitted(pos) { return Err(CapturePaperRefusal::Forbidden); }
        tiles.push(pos);
        for (dx, dz) in [(-1, 0), (1, 0), (0, -1), (0, 1)] {
            let (Some(x), Some(z)) = (pos.0.checked_add(dx), pos.2.checked_add(dz)) else { continue };
            let next = (x, pos.1, z);
            if visited.contains(&next) || !has_blank_paper(world, next) { continue; }
            min_x = min_x.min(x); max_x = max_x.max(x);
            min_z = min_z.min(z); max_z = max_z.max(z);
            if i64::from(max_x) - i64::from(min_x) + 1 > i64::from(MAX_FOOTPRINT)
                || i64::from(max_z) - i64::from(min_z) + 1 > i64::from(MAX_FOOTPRINT) {
                return Err(CapturePaperRefusal::TooLarge);
            }
            visited.insert(next);
            queue.push_back(next);
        }
    }
    Ok(tiles)
}

// Connectivity flood: from every block sitting directly on a paper tile,
// flood through SOLID (non-air) blocks face-to-face (6-connected), staying
// in the columns above the paper footprint and under MAX_HEIGHT. Returns
// every reached non-air cell. Air breaks the flood (disconnected ceilings /
// overhangs excluded).
//
// # Panics
//
// Panics if `tiles` is empty. The caller (`capture`) already guards this;
// the assert is a defensive precondition for other callers.
//
// (The flood is `connected_volume_blocks`, below; S6b-2 removed the cells-only wrapper.)

// Tier 3 S6b-2 (plan final §R.4f) — test-only scan counters: cells visited (unique) and `get_block` reads, summed
// over every `connected_volume_blocks` since the last `take_scan_counts`.
#[cfg(test)]
thread_local! {
    static SCAN_COUNTS: std::cell::Cell<(u64, u64)> = const { std::cell::Cell::new((0, 0)) };
}

/// Test only: the (unique cells, block reads) counted since the last call, and reset.
#[cfg(test)]
pub(crate) fn take_scan_counts() -> (u64, u64) {
    SCAN_COUNTS.with(|c| c.replace((0, 0)))
}

/// The connectivity flood above, returning each reached cell with its block, read once (Tier 3 S6b-2, §R.4f): a scan reads each
/// seed once and each visited cell's six neighbours, so at most `tiles + 6 x 32³` reads, never re-reading a cell
/// it keeps. Same order as the flood always had.
fn connected_volume_blocks(world: &World, tiles: &[(i32, i32, i32)]) -> Vec<((i32, i32, i32), u16)> {
    assert!(!tiles.is_empty(), "connected_volume_blocks requires at least one tile");
    #[cfg(test)]
    let reads = std::cell::Cell::new(0u64);
    let read = |x: i32, y: i32, z: i32| {
        #[cfg(test)]
        reads.set(reads.get() + 1);
        world.get_block(x, y, z)
    };
    use std::collections::{HashSet, VecDeque};
    // Apex bugfix: the captured footprint is the BOUNDING BOX of the laid paper,
    // not only the exact paper cells. You lay paper around a build's base, but a
    // house's roof + apex sit over INTERIOR columns that have no paper directly
    // beneath them — restricting the flood to the exact paper cells dropped every
    // roof cell over the open interior (the "only builds ~5 high, no apex" bug).
    // The flood still requires solid, connected blocks, so it won't grab
    // unrelated builds; the bbox just lets it cross the interior to the roof.
    let min_x = tiles.iter().map(|&(x, _, _)| x).min().unwrap();
    let max_x = tiles.iter().map(|&(x, _, _)| x).max().unwrap();
    let min_z = tiles.iter().map(|&(_, _, z)| z).min().unwrap();
    let max_z = tiles.iter().map(|&(_, _, z)| z).max().unwrap();
    let base_y = tiles[0].1;
    let mut visited: HashSet<(i32, i32, i32)> = HashSet::new();
    let mut found = Vec::new();
    let mut q = VecDeque::new();
    for &(x, _, z) in tiles {
        let s = (x, base_y + 1, z);
        let b = read(s.0, s.1, s.2);
        if b != block::AIR && visited.insert(s) {
            q.push_back((s, b));
        }
    }
    while let Some(((x, y, z), b)) = q.pop_front() {
        found.push(((x, y, z), b));
        for (dx, dy, dz) in [(-1, 0, 0), (1, 0, 0), (0, 1, 0), (0, -1, 0), (0, 0, -1), (0, 0, 1)] {
            let (nx, ny, nz) = (x + dx, y + dy, z + dz);
            if ny < base_y + 1 || ny - base_y > MAX_HEIGHT { continue; }
            if nx < min_x || nx > max_x || nz < min_z || nz > max_z { continue; }
            if visited.contains(&(nx, ny, nz)) { continue; }
            let nb = read(nx, ny, nz);
            if nb == block::AIR { continue; }
            if visited.insert((nx, ny, nz)) { q.push_back(((nx, ny, nz), nb)); }
        }
    }
    #[cfg(test)]
    SCAN_COUNTS.with(|c| {
        let (u, r) = c.get();
        c.set((u + visited.len() as u64, r + reads.get()));
    });
    found
}

/// Entry point: attempt to capture a plan starting from a right-clicked
/// floor tile carrying a BlueprintBlank attachment. Returns a candidate
/// (caller commits via dialog) or a refusal kind.
pub fn capture(
    world: &World,
    click_pos: (i32, i32, i32),
    authored_in: &str,
) -> Result<PlanCaptureCandidate, CaptureRefusal> {
    let tiles = flood_fill_tiles(world, click_pos);
    capture_from_tiles(world, &tiles, authored_in)
}

/// The half of [`capture`] after the flood fill (Tier 3 S6b-2, a mechanical split): the Plan the volume
/// above `tiles` holds, read from exactly those tiles, so the host's capture of a joiner's paper
/// (`capture_and_take`) scans the same tiles it then removes. `capture` is `flood_fill_tiles` and this.
pub fn capture_from_tiles(
    world: &World,
    tiles: &[(i32, i32, i32)],
    authored_in: &str,
) -> Result<PlanCaptureCandidate, CaptureRefusal> {
    let tiles = tiles.to_vec();
    if tiles.is_empty() {
        return Err(CaptureRefusal::Disconnected);
    }
    // Footprint envelope guard.
    let min_x = tiles.iter().map(|p| p.0).min().unwrap();
    let max_x = tiles.iter().map(|p| p.0).max().unwrap();
    let min_z = tiles.iter().map(|p| p.2).min().unwrap();
    let max_z = tiles.iter().map(|p| p.2).max().unwrap();
    let width = max_x - min_x + 1;
    let depth = max_z - min_z + 1;
    if width > MAX_FOOTPRINT || depth > MAX_FOOTPRINT {
        return Err(CaptureRefusal::TooLarge);
    }
    let base_y = tiles[0].1;
    let captured = connected_volume_blocks(world, &tiles);
    if captured.is_empty() {
        return Err(CaptureRefusal::EmptyVolume);
    }
    // Compute height envelope.
    let min_y = base_y + 1;
    let max_y = captured.iter().map(|(p, _)| p.1).max().unwrap();
    let height = max_y - min_y + 1;
    if height > MAX_HEIGHT {
        return Err(CaptureRefusal::TooLarge);
    }
    // Build relative-coord cells. Tier 3 S9-1 — a Work Plaque or a Ribbon is captured as AIR (left out): it is
    // never an item, so no Plan carries one (`works::never_an_item`).
    // Each cell keeps its block state (`plan_meta::kept`). The second cell of a two-cell block (a door's top
    // half, a bed's head) is left out when its first cell is captured too: the stamp writes it from the first,
    // as a hand does, so one door item builds one door.
    let in_capture: std::collections::HashSet<(i32, i32, i32)> = captured.iter().map(|&(p, _)| p).collect();
    let cells: Vec<CapturedCell> = captured
        .iter()
        .filter(|&&((x, y, z), block_id)| {
            let m = world.meta_at(x, y, z);
            !(crate::plan_meta::is_second_cell(block_id, m)
                && crate::two_cell::companion(world, [x, y, z]).is_some_and(|f| in_capture.contains(&(f[0], f[1], f[2]))))
        })
        .map(|&((x, y, z), block_id)| CapturedCell {
            rx: (x - min_x) as u8,
            ry: (y - min_y) as u8,
            rz: (z - min_z) as u8,
            block_id,
            meta: crate::plan_meta::kept(block_id, world.meta_at(x, y, z)),
        })
        .filter(|c| !crate::works::never_an_item(c.block_id))
        .collect();
    // Tier 3 S9-1 fix round — nothing left once they are left out: empty, refused before any paper is spent.
    if cells.is_empty() {
        return Err(CaptureRefusal::EmptyVolume);
    }
    let data = PlanData {
        mark: None,
        // Tier 3 S11 (ruling R-H1a-1): every new capture is a version-2 Plan, marked or not, so its design
        // hash depends on its cells and this era, never on whether it got a mark.
        version: MARKED_PLAN_VERSION,
        name: format!("Plan: {width}×{depth}"),
        author_npub: String::new(),
        license: PlanLicense::Ccbysa,
        derivation_chain: Vec::new(),
        is_master: true,
        width: width as u8,
        depth: depth as u8,
        height: height as u8,
        cells,
        authored_in: authored_in.to_string(),
        // Spec 38 / R3b — creative captures are instantly Developed
        // (usable immediately, no sun needed); survival captures land as
        // Latent and only develop once the player re-lays the resulting
        // Plan back into the world as a LATENT_PRINT block, under open
        // sky, in daytime.
        develop_state: if authored_in == "creative" {
            DevelopState::Developed
        } else {
            DevelopState::Latent { exposure_ticks: 0 }
        },
        // The horizontal `capture` path is the legacy 3D building
        // flood-fill; `capture_art` (Spec 38 R5) is the vertical
        // 2D-wall-slice sibling that produces Art-kind plans.
        kind: PlanKind::Building,
        marker: None,
    };
    let mut data = data;
    data.lift_for_state();
    Ok(PlanCaptureCandidate { data, tile_positions: tiles })
}

/// Spec 38 art-capture (2026-05-28) — capture a 2D wall slice as an
/// Art-kind Plan. Sibling to [`capture`]: the building variant flood-
/// fills a 3D volume above horizontal paper tiles; the art variant
/// flood-fills a 2D rectangle on a vertical plane anchored at `anchor`
/// with the paper's `face_normal` pointing AWAY from the wall.
///
/// `face_normal` must be horizontal (±X or ±Z); vertical paper
/// placement (face_normal = ±Y) is the building path, not art. This
/// keeps the two capture flows cleanly partitioned by the player's
/// placement gesture: flat-on-floor → building, against-the-wall →
/// art.
///
/// The captured plane is at the wall-block coordinate (anchor itself —
/// the paper "wraps" the wall surface). Cells store relative
/// coordinates with `depth=1` and `ry` mapping the vertical axis;
/// `rx` maps the in-plane horizontal axis (Z when the wall faces ±X,
/// X when the wall faces ±Z).
///
/// 4-connected flood-fill on the wall plane, bounded to
/// `MAX_FOOTPRINT × MAX_HEIGHT`; refuses an empty wall (the player
/// has to build something on the wall before lifting the paper).
pub fn capture_art(
    world: &World,
    anchor: (i32, i32, i32),
    face_normal: [i32; 3],
    authored_in: &str,
) -> Result<PlanCaptureCandidate, CaptureRefusal> {
    // Reject horizontal placement — that's the building path.
    if face_normal[1] != 0 {
        return Err(CaptureRefusal::NotFlat);
    }
    // Determine in-plane axes. The wall is perpendicular to face_normal;
    // its plane is the two axes other than the face_normal's non-zero
    // axis. We always vary Y (vertical) and either X or Z (in-plane
    // horizontal), keeping the third axis fixed at `anchor`.
    let (fixed_axis, horiz_idx): (usize, usize) =
        if face_normal[0] != 0 { (0, 2) } else { (2, 0) };

    // 4-connected flood-fill on the wall plane. Seed = anchor itself
    // (the wall block under the paper). Expand to neighbours that
    // share the fixed axis + carry a non-AIR block.
    use std::collections::{HashSet, VecDeque};
    let mut visited: HashSet<(i32, i32, i32)> = HashSet::new();
    let mut queue: VecDeque<(i32, i32, i32)> = VecDeque::new();
    let mut found: Vec<(i32, i32, i32)> = Vec::new();
    if world.get_block(anchor.0, anchor.1, anchor.2) == block::AIR {
        return Err(CaptureRefusal::EmptyVolume);
    }
    queue.push_back(anchor);
    visited.insert(anchor);
    found.push(anchor);

    // In-plane neighbour offsets — vary horiz_idx + y, leave fixed_axis at 0.
    let offsets: [(i32, i32); 4] = [(-1, 0), (1, 0), (0, -1), (0, 1)];
    while let Some(p) = queue.pop_front() {
        for (dh, dy) in offsets {
            let mut np = p;
            // horiz_idx component
            if horiz_idx == 0 { np.0 += dh; } else { np.2 += dh; }
            np.1 += dy;
            if visited.contains(&np) {
                continue;
            }
            // Same fixed_axis as anchor (we stay on the wall plane).
            if (fixed_axis == 0 && np.0 != anchor.0)
                || (fixed_axis == 2 && np.2 != anchor.2)
            {
                continue;
            }
            visited.insert(np);
            if world.get_block(np.0, np.1, np.2) != block::AIR {
                found.push(np);
                queue.push_back(np);
            }
        }
    }
    if found.is_empty() {
        return Err(CaptureRefusal::EmptyVolume);
    }
    // Compute envelope in the two varying axes.
    let (h_min, h_max, y_min, y_max) = if horiz_idx == 0 {
        (
            found.iter().map(|p| p.0).min().unwrap(),
            found.iter().map(|p| p.0).max().unwrap(),
            found.iter().map(|p| p.1).min().unwrap(),
            found.iter().map(|p| p.1).max().unwrap(),
        )
    } else {
        (
            found.iter().map(|p| p.2).min().unwrap(),
            found.iter().map(|p| p.2).max().unwrap(),
            found.iter().map(|p| p.1).min().unwrap(),
            found.iter().map(|p| p.1).max().unwrap(),
        )
    };
    let width = h_max - h_min + 1;
    let height = y_max - y_min + 1;
    if width > MAX_FOOTPRINT || height > MAX_HEIGHT {
        return Err(CaptureRefusal::TooLarge);
    }
    // Build relative-coord cells. rx = in-plane horizontal, ry =
    // vertical, rz = 0 (single-plane).
    let cells: Vec<CapturedCell> = found
        .iter()
        .map(|&(x, y, z)| {
            let h = if horiz_idx == 0 { x - h_min } else { z - h_min };
            CapturedCell {
                rx: h as u8,
                ry: (y - y_min) as u8,
                rz: 0,
                block_id: world.get_block(x, y, z),
                meta: 0,
            }
        })
        // Tier 3 S9-1 — never a Work Plaque or a Ribbon (`works::never_an_item`).
        .filter(|c| !crate::works::never_an_item(c.block_id))
        .collect();
    // Tier 3 S9-1 fix round — nothing left once they are left out: empty, refused before any paper is spent.
    if cells.is_empty() {
        return Err(CaptureRefusal::EmptyVolume);
    }
    let data = PlanData {
        mark: None,
        // Tier 3 S11 (R-H1a-1): a version-2 Plan, as `capture`'s.
        version: MARKED_PLAN_VERSION,
        name: format!("Cyanotype: {width}×{height}"),
        author_npub: String::new(),
        license: PlanLicense::Ccbysa,
        derivation_chain: Vec::new(),
        is_master: true,
        width: width as u8,
        depth: 1,
        height: height as u8,
        cells,
        authored_in: authored_in.to_string(),
        develop_state: DevelopState::Latent { exposure_ticks: 0 },
        kind: PlanKind::Art,
        marker: None,
    };
    Ok(PlanCaptureCandidate {
        data,
        tile_positions: vec![anchor],
    })
}

/// Spec 24 Phase 8 — transient placement preview for a player who has
/// clicked Place in the Inspect dialog. Tracks which inventory plan is
/// being placed, the current rotation, and the world-space anchor the
/// ghost wireframe is following.
///
/// Lives on `PlayerSlot.ghost_state`. Cleared on confirm (left-click on
/// a valid placement) or cancel (right-click / Esc / inventory change).
/// Recomputed each frame from the raycast hit so the player can sweep
/// the cursor across the world to scout sites.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GhostState {
    /// Inventory slot the plan is held in. The plan_data is fetched
    /// from this slot every frame — if the player swaps hotbar mid-
    /// preview, the ghost survives as long as the slot still holds a
    /// plan. If the slot is empty or holds a non-plan item the ghost
    /// is dismissed by the game-loop handler.
    pub plan_hotbar_slot: usize,
    /// 0..4 step counter for 90° clockwise rotations.
    pub rotations: u8,
    /// World-space anchor — `min_corner` of the plan's footprint after
    /// rotation. The plan's bottom layer sits at `anchor.y`; cells fill
    /// XZ outward from `(anchor.x, anchor.z)`.
    pub anchor: (i32, i32, i32),
    /// Task 17 — rate-limit bookkeeping for the blocked-placement toast.
    /// Defaults fresh whenever the ghost is (re-)seeded (e.g. a new Place
    /// or a commission pick-site); see `placement_toast_decision`.
    pub toast_state: GhostToastState,
}

/// Spec 24 Phase 8 — colour-coding bucket for the ghost wireframe.
/// Computed each frame from the current placement check + materials
/// sufficiency. Distinct from `PlacementCheck` because Yellow requires
/// both "placement is valid" AND "materials insufficient", which
/// PlacementCheck alone doesn't express.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GhostTint {
    /// Valid placement and (creative OR materials sufficient).
    Green,
    /// Valid placement but survival inventory short.
    Yellow,
    /// Invalid placement (terrain / volume / chunks / player in volume).
    Red,
}

impl GhostTint {
    /// RGB triple used by the line renderer. Alpha is set by the caller.
    pub fn rgb(self) -> [f32; 3] {
        match self {
            GhostTint::Green => [0.2, 0.95, 0.35],
            GhostTint::Yellow => [0.95, 0.85, 0.15],
            GhostTint::Red => [0.95, 0.2, 0.2],
        }
    }
}

/// Pure helper: pick the ghost tint from a placement check + survival
/// material sufficiency. `is_creative` short-circuits the material
/// check (creative builds always have materials).
pub fn ghost_tint(check: PlacementCheck, materials_sufficient: bool, is_creative: bool) -> GhostTint {
    match check {
        PlacementCheck::Valid => {
            if is_creative || materials_sufficient {
                GhostTint::Green
            } else {
                GhostTint::Yellow
            }
        }
        _ => GhostTint::Red,
    }
}

/// What the ghost quotes for placing `plan` with its foundation cell at `anchor` (turned `rotations`) [D] (S3,
/// review of C3b, 2026-11-18): the cells whose destination is not free (`places::paid_cells`, the list
/// `start_build` locks), so the tint, the quote and the confirmation ask for what THIS place costs, not for the
/// Plan's contents. Picking a site for a Builder commission quotes the commission's own list (every cell: the
/// commission pays for all of them, outside the anchor).
pub fn ghost_price(
    world: &World,
    plan: &PlanData,
    anchor: (i32, i32, i32),
    rotations: u8,
    commissioning: bool,
) -> ahash::AHashMap<BlockId, u32> {
    if commissioning {
        crate::builder::cell_block_counts(plan).into_iter().collect()
    } else {
        crate::places::paid_cells(world, plan, anchor, rotations)
    }
}

/// What a left-click on a ghost that is not red does [D] (S3, review of C3b, 2026-11-18). A commission's site
/// pick keeps the site; otherwise a Survival player who does not hold the destination's price is shown a build
/// guide, and one who does (or Creative) is offered the Auto / Guided choice. `sufficient` is the check of
/// [`ghost_price`] against the bag, never of the Plan's contents.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GhostConfirm {
    CommissionSite,
    BuildGuide,
    Choose,
}

pub fn ghost_confirm(commissioning: bool, creative: bool, sufficient: bool) -> GhostConfirm {
    if commissioning {
        GhostConfirm::CommissionSite
    } else if !creative && !sufficient {
        GhostConfirm::BuildGuide
    } else {
        GhostConfirm::Choose
    }
}

/// A quote as rows: the price's non-zero `(block, count)` pairs in block-id order [D] (S3, review of C3c,
/// 2026-11-19), the one canonical form the ghost shows, the Auto panel keeps and the debit compares.
pub fn quote_rows(price: &ahash::AHashMap<BlockId, u32>) -> Vec<(BlockId, u32)> {
    let mut rows: Vec<(BlockId, u32)> = price.iter().filter(|&(_, &n)| n > 0).map(|(&b, &n)| (b, n)).collect();
    rows.sort_unstable_by_key(|&(b, _)| b);
    rows
}

/// Everything one frame of a seat's ghost shows [D] (S3, review of C3c, 2026-11-19): the placement check, the
/// quote (the INITIAL LOCK this site would take: stamp-time changes and protected skips can lower what is finally
/// used), whether the bag holds it, and the tint. All four come from ONE call per frame, for every seat, so the
/// price on screen can never be older than the tint beside it: a Place that slips while the ghost is held still
/// changes the quote with the tint.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GhostFrame {
    pub check: PlacementCheck,
    pub quote: Vec<(BlockId, u32)>,
    pub sufficient: bool,
    pub tint: GhostTint,
}

#[allow(clippy::too_many_arguments)]
pub fn ghost_frame(
    world: &World,
    registry: &crate::block::BlockRegistry,
    plan: &PlanData,
    anchor: (i32, i32, i32),
    rotations: u8,
    player_positions: &[(i32, i32, i32)],
    commissioning: bool,
    inventory: &crate::inventory::Inventory,
    creative: bool,
) -> GhostFrame {
    let check = validate_placement(world, registry, plan, anchor, rotations, player_positions);
    let price = ghost_price(world, plan, anchor, rotations, commissioning);
    let sufficient = inventory_has_materials(&price, inventory);
    GhostFrame { check, quote: quote_rows(&price), sufficient, tint: ghost_tint(check, sufficient, creative) }
}

/// The Auto choice's debit, held to the price it showed [D] (S3, review of C3c, 2026-11-19): in Survival the
/// lock the start would take is compared with `quoted` (the rows the panel displayed) BEFORE anything is taken,
/// and a list that has changed since (a Place slipped, a cell was filled) is refused with the new quote
/// (`BuildStartError::PriceChanged`), the bag and the world untouched, so the panel can ask again. Creative locks
/// nothing and is never refused for a price.
#[allow(clippy::too_many_arguments)]
pub fn start_quoted_build(
    world: &mut World,
    registry: &crate::block::BlockRegistry,
    mode: &str,
    plan: PlanData,
    rotations: u8,
    anchor: (i32, i32, i32),
    inventory: &mut crate::inventory::Inventory,
    player_positions: &[(i32, i32, i32)],
    quoted: &[(BlockId, u32)],
) -> Result<(i32, i32, i32), BuildStartError> {
    start_quoted_build_for(world, registry, mode, plan, rotations, anchor, inventory, player_positions, quoted, PlacementRule::Flat)
}

/// [`start_quoted_build`] under a placement `rule` (Tier 3 S9-4): the quote it compares, the placement check and
/// the lock all read the same rule, so the `PriceChanged` refusal and the lock are unchanged in form.
#[allow(clippy::too_many_arguments)]
pub fn start_quoted_build_for(
    world: &mut World,
    registry: &crate::block::BlockRegistry,
    mode: &str,
    plan: PlanData,
    rotations: u8,
    anchor: (i32, i32, i32),
    inventory: &mut crate::inventory::Inventory,
    player_positions: &[(i32, i32, i32)],
    quoted: &[(BlockId, u32)],
    rule: PlacementRule,
) -> Result<(i32, i32, i32), BuildStartError> {
    if mode != "creative" {
        let current = quote_rows(&crate::places::paid_cells_for(world, &plan, anchor, rotations, rule));
        if current != quoted {
            return Err(BuildStartError::PriceChanged(current));
        }
    }
    start_build_for(world, registry, mode, plan, rotations, anchor, inventory, player_positions, rule)
}

/// Tier 3 S6a (decision 5) — the Auto choice's start (`GameState::choose_auto_build`): the keep's admission
/// (`plan_keep::would_fit`, which needs the ECS for the commissions under way) is asked first, before any
/// price check, lock or anchor; a refusal takes nothing. Then [`start_quoted_build`]. `start_build` itself
/// does not ask (it has no ECS).
#[allow(clippy::too_many_arguments)]
pub fn start_admitted_build(
    world: &mut World,
    ecs: &hecs::World,
    registry: &crate::block::BlockRegistry,
    mode: &str,
    plan: PlanData,
    rotations: u8,
    anchor: (i32, i32, i32),
    inventory: &mut crate::inventory::Inventory,
    player_positions: &[(i32, i32, i32)],
    quoted: &[(BlockId, u32)],
) -> Result<(i32, i32, i32), BuildStartError> {
    crate::plan_keep::would_fit(world, ecs, &plan)?;
    start_quoted_build(world, registry, mode, plan, rotations, anchor, inventory, player_positions, quoted)
}

/// Where a guide's first layer stands: the stamp's own destination of the Plan's `(0, 0, 0)` cell, one above
/// the anchor's foundation [D] (S3, review of C3c, 2026-11-19), so a guide opened by the ghost's confirmation
/// checks every cell where the stamp would write it (`stamp_destination`) and not one block lower.
pub fn stamp_origin(anchor: [i32; 3]) -> [i32; 3] {
    let at = stamp_destination((anchor[0], anchor[1], anchor[2]), &CapturedCell { rx: 0, ry: 0, rz: 0, block_id: block::AIR, meta: 0 });
    [at.0, at.1, at.2]
}

/// 90°-step rotation of `cells` about the centre of the W×D footprint.
/// `rotations ∈ {0, 1, 2, 3}` for 0° / 90° / 180° / 270° clockwise.
pub fn rotate_cells(cells: &[CapturedCell], rotations: u8, width: u8, depth: u8) -> Vec<CapturedCell> {
    let n = rotations % 4;
    if n == 0 {
        return cells.to_vec();
    }
    cells
        .iter()
        .map(|c| {
            let (nx, nz, _new_w, _new_d) = match n {
                1 => (depth - 1 - c.rz, c.rx, depth, width),
                2 => (width - 1 - c.rx, depth - 1 - c.rz, width, depth),
                _ => (c.rz, width - 1 - c.rx, depth, width),
            };
            CapturedCell { rx: nx, ry: c.ry, rz: nz, block_id: c.block_id, meta: crate::plan_meta::rotate(c.block_id, c.meta, n) }
        })
        .collect()
}

/// Save-As detection: scan the player's inventory for a Plan that may be a parent
/// ([`PlanData::may_be_parent`]: a Master, or a copy from a Library's shelf)
/// whose content-hash matches OR whose cells overlap the candidate's
/// at ≥50%. Returns the index of the matching slot + match kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParentMatchKind {
    ContentHash,
    BlockMatch50,
}

pub fn detect_parent<'a>(
    candidate: &PlanData,
    inventory_plans: impl IntoIterator<Item = (usize, &'a PlanData)>,
) -> Option<(usize, ParentMatchKind)> {
    let candidate_hash = content_hash(candidate);
    // Build a candidate-cell lookup for the 50% match path.
    let candidate_cells: std::collections::HashSet<(u8, u8, u8, BlockId)> = candidate
        .cells
        .iter()
        .map(|c| (c.rx, c.ry, c.rz, c.block_id))
        .collect();
    let total = candidate.cells.len() as u32;
    let mut best: Option<(usize, ParentMatchKind)> = None;
    for (slot, parent) in inventory_plans {
        if !parent.may_be_parent() {
            // Vision §5.3: Licence-tier holders can't Save-As, nor can the
            // holder of a plaque copy. A Library copy can (Spec W §3.7a).
            continue;
        }
        if content_hash(parent) == candidate_hash {
            return Some((slot, ParentMatchKind::ContentHash));
        }
        if total > 0 {
            let matched: u32 = parent
                .cells
                .iter()
                .filter(|c| candidate_cells.contains(&(c.rx, c.ry, c.rz, c.block_id)))
                .count() as u32;
            // Spec §6 threshold: matched_cells * 2 >= total_cells_in_candidate.
            if matched * 2 >= total {
                best = Some((slot, ParentMatchKind::BlockMatch50));
            }
        }
    }
    best
}

/// Order cells for the animated builder: Y-ascending, then X-then-Z
/// within each Y-layer. Floors first, walls next, roof last — reads
/// visually as construction.
pub fn order_cells_for_build(cells: &[CapturedCell]) -> Vec<CapturedCell> {
    let mut out = cells.to_vec();
    out.sort_by_key(|c| (c.ry, c.rx, c.rz));
    out
}

// ─── ConstructionAnchor (Phase 10) ────────────────────────────────────

/// State stored per-active-build in `World::construction_anchors`.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ConstructionAnchorData {
    pub plan: PlanData,
    /// 0..=3 quarter-turns clockwise applied at placement.
    pub rotations: u8,
    /// World-space lowest-XZ corner of the build (the anchor block
    /// itself sits at this position).
    pub anchor: (i32, i32, i32),
    /// Number of cells already placed in `order_cells_for_build` order.
    pub placed_index: usize,
    /// Materials locked from the player's inventory at build-start.
    /// Consumed as cells are placed. Refunded on cancel. Empty in
    /// creative mode (see `is_creative_build`).
    pub locked_materials: Vec<crate::item::ItemStack>,
    /// Spec 24 §"Creative vs Survival" amendment — if true, the build
    /// places blocks from thin air without consuming from
    /// `locked_materials`. Set at `start_build` time from
    /// `world.is_creative` (cached on GameState). `#[serde(default)]`
    /// → false = survival, the conservative default for legacy saves.
    #[serde(default)]
    pub is_creative_build: bool,
    /// Spec 26 — pace divider for animated builds. 1 = player-driven
    /// (default; places BLOCKS_PER_BUILD_TICK cells every tick). 2 =
    /// NPC commission (one tick on, one tick off). `#[serde(default)]`
    /// with `default_pace_divider` so legacy saves keep the player-rate
    /// pacing they had pre-Spec-26.
    #[serde(default = "default_pace_divider")]
    pub pace_divider: u8,
    /// Spec 26 — engine-tick counter local to this anchor, incremented
    /// once per `tick_build` call. `current_tick % pace_divider == 0`
    /// gates whether this tick places blocks.
    #[serde(default)]
    pub pace_counter: u64,
    /// Spec 26 — Builder NPC credit. `Some` when the build was
    /// commissioned via a Builder villager; the plaque dropped on
    /// completion carries the credit into `ArchitectPlaqueData`.
    /// `None` for player-driven builds.
    #[serde(default)]
    pub builder_credit: Option<crate::builder::BuilderCredit>,
}

fn default_pace_divider() -> u8 { 1 }

/// One cell a restore found standing exactly as its Plan designed it, ahead of the build's cursor
/// (`presettle_on_restore`) [D] (S3, review of C3c, 2026-11-19).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Presettled {
    /// The block the Plan stamps there (a lit twin standing there counts as it, `settles_as`).
    pub planned: BlockId,
    /// The standing block's free bit when it was presettled.
    pub free: bool,
    /// Did presettling it take one unit of `planned` from the build's lock? (Never for a free block; not
    /// for a paid one when no unit remained.)
    pub debited: bool,
    /// Its place in the build's stamp order: a save adds a debit back only for a cell still ahead of the cursor.
    pub index: usize,
    /// The block state the Plan designs there (its turned `CapturedCell::meta`), or `None` for a Plan that
    /// holds no state (before `META_PLAN_VERSION`): the cell must still stand in it ([`stands_as_designed`]).
    pub state: Option<u8>,
}

/// A build's presettled cells, by destination (`World::presettled`, keyed by the build's anchor). Runtime
/// only: a save adds the debits of the cells still standing back to the lock it writes instead.
pub type PresettledCells = std::collections::BTreeMap<(i32, i32, i32), Presettled>;

/// Plaque attribution stored per-block in `World::architect_plaques`.
/// Holds the plan's derivation chain plus the root plan's `authored_in`
/// game-mode so the dialog can render the badge without re-looking up
/// the original Plan item.
///
/// Serialised by hand (`plan_codec`): `builder_credit` and the Tier 3 S11 `mark` share one tag byte whose
/// values 0 and 1 are the old `Option` tag, so a row with no mark encodes byte for byte as before S11.
#[derive(Clone, Debug)]
pub struct ArchitectPlaqueData {
    pub chain: Vec<DerivationLink>,
    /// Mode the root plan was authored in. Defaults (by name) for the
    /// same reason as `PlanData::authored_in` — legacy plaques in
    /// pre-amendment saves load as Survival.
    pub authored_in: String,
    /// Spec 26 — Builder NPC credit. `Some` when the plaque was placed
    /// at the end of an NPC commission; renders an extra "Built by
    /// {villager} of {village} for {commissioner}" line in the dialog.
    /// `None` for player-driven builds + legacy plaques.
    pub builder_credit: Option<crate::builder::BuilderCredit>,
    /// Tier 3 S11 (T2) — the mark key of the Plan this plaque was built from, or `None`.
    pub mark: Option<crate::plan_mark::MarkKey>,
}

impl ArchitectPlaqueData {
    pub fn from_plan(plan: &PlanData) -> Self {
        ArchitectPlaqueData {
            chain: plan.derivation_chain.clone(),
            authored_in: plan.authored_in.clone(),
            builder_credit: None,
            mark: plan.mark,
        }
    }

    /// Spec 26 — variant carrying a Builder credit line. Used by
    /// `complete_build` when the anchor's `builder_credit` is `Some`.
    pub fn from_plan_with_credit(
        plan: &PlanData,
        builder_credit: Option<crate::builder::BuilderCredit>,
    ) -> Self {
        ArchitectPlaqueData {
            chain: plan.derivation_chain.clone(),
            authored_in: plan.authored_in.clone(),
            builder_credit,
            mark: plan.mark,
        }
    }
}

/// Backwards-compat alias used by older code-paths. Prefer
/// `ArchitectPlaqueData` going forward.
pub type PlaqueChain = ArchitectPlaqueData;

// ─── Build tick (Phase 11) ────────────────────────────────────────────

/// Cells placed per tick by the animated builder.
pub const BLOCKS_PER_BUILD_TICK: usize = 2;

/// Reasons `start_build` may refuse — used by the caller to surface
/// the correct toast.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BuildStartError {
    Placement(PlacementCheck),
    /// Survival-only: the player's inventory lacks one or more
    /// required blocks. Caller should send the player back to the
    /// Inspect dialog.
    MissingMaterials(BlockId, u32, u32), // (block, needed, owned)
    /// The price the player was shown is not the price now [D] (S3, review of C3c, 2026-11-19): carries the
    /// current quote; nothing was taken (`start_quoted_build`).
    PriceChanged(Vec<(BlockId, u32)>),
    /// Tier 3 S6a (decision 5) — the build would take the world's keep past its share; nothing was taken
    /// (`start_admitted_build`).
    KeepFull,
    /// Tier 3 S6a (decision 5) — the design is not keepable by itself, whatever the room; nothing was taken.
    DesignTooLong,
    /// The 2026-12 security review: the world's construction sites would together pass
    /// `save::MAX_ANCHOR_CELLS` ([`sites_have_room`]); nothing was taken.
    SitesFull,
}

/// What a start refused with [`BuildStartError::SitesFull`] tells the player.
pub const SITES_FULL: &str = "This world has as many builds going as it can hold. Let one finish first.";

/// Whether `world`'s construction sites have room for a build of `cells` more Plan cells: together they never
/// pass `save::MAX_ANCHOR_CELLS`, the most the restore keeps (the 2026-12 security review). Every start asks
/// it before anything is taken: a local or Work start (`start_build_for`), a joined auto-build and a Builder's
/// commission.
pub fn sites_have_room(world: &World, cells: usize) -> bool {
    let held: usize = world.construction_anchors.values().map(|d| d.plan.cells.len()).sum();
    held.saturating_add(cells) <= crate::save::MAX_ANCHOR_CELLS
}

/// Put down, at its anchor, the paid materials of every site the restore set aside (`World::site_spills`):
/// the machine sweep, on every path, on the first tick the world is live.
pub fn drain_site_spills(world: &mut World, ecs: &mut hecs::World) {
    for (anchor, lock) in std::mem::take(&mut world.site_spills) {
        spill_leftovers(ecs, anchor, lock);
    }
}

impl From<crate::plan_keep::KeepRefusal> for BuildStartError {
    fn from(r: crate::plan_keep::KeepRefusal) -> Self {
        match r {
            crate::plan_keep::KeepRefusal::KeepFull => BuildStartError::KeepFull,
            crate::plan_keep::KeepRefusal::DesignTooLong => BuildStartError::DesignTooLong,
        }
    }
}

impl BuildStartError {
    /// The keep's words for an admission refusal (`plan_keep::KeepRefusal::words`), and [`SITES_FULL`] for a
    /// world with no room for another site; `None` for any other.
    pub fn keep_words(&self) -> Option<&'static str> {
        match self {
            BuildStartError::KeepFull => Some(crate::plan_keep::KeepRefusal::KeepFull.words()),
            BuildStartError::DesignTooLong => Some(crate::plan_keep::KeepRefusal::DesignTooLong.words()),
            BuildStartError::SitesFull => Some(SITES_FULL),
            _ => None,
        }
    }
}

/// Aggregate the cells of a plan into a `(block_id, count)` shopping
/// list of EVERY cell. A Plan build asks `places::paid_cells` instead (only the cells whose
/// destination is not free); this one is the NPC Builder commission's (`builder.rs`), which pays for
/// every cell at the start. Pure.
pub fn cell_block_counts(cells: &[CapturedCell]) -> ahash::AHashMap<BlockId, u32> {
    let mut counts = ahash::AHashMap::new();
    for c in cells {
        *counts.entry(c.block_id).or_insert(0u32) += 1;
    }
    counts
}

/// Spec 24 Phase 8 — read-only sufficiency check used by the ghost
/// preview to decide between Green and Yellow tints. Mirrors the
/// verify pass at the top of `lock_materials_for_mode` without
/// mutating the inventory. Returns `true` if every block in `counts`
/// is present in `inventory` in sufficient quantity.
///
/// Tier 3 S3 (T §6.2, C3b) — `counts` is the PAID cells' list, `places::paid_cells`: a cell whose
/// destination is free costs nothing, so the check, the lock and the tint all ask for the same list.
pub fn inventory_has_materials(
    counts: &ahash::AHashMap<BlockId, u32>,
    inventory: &crate::inventory::Inventory,
) -> bool {
    for (&block_id, &needed) in counts {
        if inventory_block_count(inventory, block_id) < needed {
            return false;
        }
    }
    true
}

/// How many of `block_id` the player is carrying, across every inventory slot.
/// The single counter shared by the material check, the survival material lock
/// and the build-guide's "go and gather this" shortfall (`build_steps::shortfall`).
pub fn inventory_block_count(
    inventory: &crate::inventory::Inventory,
    block_id: BlockId,
) -> u32 {
    (0..36)
        .filter_map(|i| inventory.slot(i))
        .filter_map(|s| match s.item {
            crate::item::Item::Block(b) if b == block_id => Some(s.count as u32),
            _ => None,
        })
        .sum()
}

/// Spec 24 §"Creative vs Survival" amendment — single chokepoint for
/// the survival/creative material-lock branch. In creative this
/// returns `Ok(vec![])` without touching the inventory; in survival
/// it verifies + decrements the inventory and returns the locked
/// stack snapshot.
///
/// Tier 3 S3 (T §6.2, C3b) — it locks the `counts` it is given, which `start_build` takes from
/// `places::paid_cells` (only the cells whose destination is not free at the start).
pub fn lock_materials_for_mode(
    mode: &str,
    counts: &ahash::AHashMap<BlockId, u32>,
    inventory: &mut crate::inventory::Inventory,
) -> Result<Vec<crate::item::ItemStack>, BuildStartError> {
    if mode == "creative" {
        // Creative — no inventory touched, no locking.
        return Ok(Vec::new());
    }
    // Survival — verify the requirements.
    // [D] (S3, review of C2g, 2026-11-18) — in block-id order, whatever the map's order: the locked stacks
    // are refunded and spilled in the order they are held, so a hash order here would decide which
    // material a refund throws where (and which short material a refusal names first).
    let mut ordered: Vec<(BlockId, u32)> = counts.iter().map(|(&b, &n)| (b, n)).collect();
    ordered.sort_unstable_by_key(|&(b, _)| b);
    lock_rows(&ordered, inventory)
}

/// The survival half of [`lock_materials_for_mode`] (Tier 3 S6b-2, a mechanical split): verify, then take
/// `rows` (already sorted by block id) from slots 0..36 of `inventory`, and return the locked stacks
/// (at most 255 a stack). Nothing is taken when any row is short. The joined auto-build's host commit and
/// its client `BuildRecord` call this with the quoted rows, in the same order a local start takes them.
pub fn lock_rows(
    ordered: &[(BlockId, u32)],
    inventory: &mut crate::inventory::Inventory,
) -> Result<Vec<crate::item::ItemStack>, BuildStartError> {
    // Verify before mutating so a partial decrement can't leak.
    for &(block_id, needed) in ordered {
        let owned = inventory_block_count(inventory, block_id);
        if owned < needed {
            return Err(BuildStartError::MissingMaterials(block_id, needed, owned));
        }
    }
    // Decrement + build snapshot.
    let mut locked = Vec::new();
    for &(block_id, needed) in ordered {
        let mut remaining = needed;
        // Walk slots until decrement satisfied.
        for i in 0..36 {
            if remaining == 0 { break; }
            let mut slot = match inventory.slot(i).cloned() {
                Some(s) => s,
                None => continue,
            };
            if !matches!(slot.item, crate::item::Item::Block(b) if b == block_id) {
                continue;
            }
            let take = (slot.count as u32).min(remaining);
            slot.count -= take as u8;
            remaining -= take;
            if slot.count == 0 {
                inventory.set_slot(i, None);
            } else {
                inventory.set_slot(i, Some(slot));
            }
        }
        debug_assert_eq!(remaining, 0, "verify pass should have caught this");
        // `ItemStack.count` is u8, so a per-block-id total above 255 must be
        // split across multiple stacks — `needed as u8` truncated it (e.g.
        // 300 → 44), under-refunding big survival builds on cancel (engine
        // audit 2026-06-04, A). The consume + refund paths already iterate
        // every stack, so multiple entries are transparent to them.
        let mut rem = needed;
        while rem > 0 {
            let chunk = rem.min(u8::MAX as u32) as u8;
            locked.push(crate::item::ItemStack::new_block(block_id, chunk));
            rem -= chunk as u32;
        }
    }
    Ok(locked)
}

/// Spec 24 Phase 10 — set up a ConstructionAnchor at the player's
/// chosen position. Validates placement first; locks materials per
/// the mode chokepoint; writes the CONSTRUCTION_ANCHOR block + anchor
/// data entry. Returns the anchor position on success. Production starts go through
/// [`start_quoted_build`] (and so [`start_build_for`]); tests call this directly.
#[cfg_attr(not(test), allow(dead_code))]
pub fn start_build(
    world: &mut World,
    registry: &crate::block::BlockRegistry,
    mode: &str,
    plan: PlanData,
    rotations: u8,
    anchor: (i32, i32, i32),
    inventory: &mut crate::inventory::Inventory,
    player_positions: &[(i32, i32, i32)],
) -> Result<(i32, i32, i32), BuildStartError> {
    start_build_for(world, registry, mode, plan, rotations, anchor, inventory, player_positions, PlacementRule::Flat)
}

/// [`start_build`] under a placement `rule` (Tier 3 S9-4: a Great Work's stage build passes
/// [`PlacementRule::Work`]; every other build is [`PlacementRule::Flat`]).
#[allow(clippy::too_many_arguments)]
pub fn start_build_for(
    world: &mut World,
    registry: &crate::block::BlockRegistry,
    mode: &str,
    plan: PlanData,
    rotations: u8,
    anchor: (i32, i32, i32),
    inventory: &mut crate::inventory::Inventory,
    player_positions: &[(i32, i32, i32)],
    rule: PlacementRule,
) -> Result<(i32, i32, i32), BuildStartError> {
    let check = validate_placement_for(world, registry, &plan, anchor, rotations, player_positions, rule);
    if check != PlacementCheck::Valid {
        return Err(BuildStartError::Placement(check));
    }
    if !sites_have_room(world, plan.cells.len()) {
        return Err(BuildStartError::SitesFull);
    }
    // Lock materials before placing the anchor — if locking fails the
    // anchor block doesn't get placed.
    // Tier 3 S3 (T §6.2, C3b) — only the cells whose destination is not free now are paid for at the
    // start; each cell is decided again when the stamp reaches it (`tick_build_reporting`).
    // Tier 3 S9-4 — under the Work rule a cell that already settles as its planned block is not paid for either.
    let paid = crate::places::paid_cells_for(world, &plan, anchor, rotations, rule);
    let locked_materials = lock_materials_for_mode(mode, &paid, inventory)?;
    insert_build(world, plan, rotations, anchor, locked_materials, mode == "creative");
    Ok(anchor)
}

/// The half of [`start_build_for`] after the lock (Tier 3 S6b-2, a mechanical split): write the
/// construction anchor at `anchor` holding `locked`, with nothing presettled and no crew. Judges
/// nothing; the caller has validated the placement and taken the lock.
pub fn insert_build(
    world: &mut World,
    plan: PlanData,
    rotations: u8,
    anchor: (i32, i32, i32),
    locked_materials: Vec<crate::item::ItemStack>,
    is_creative_build: bool,
) {
    // Place the anchor block at (anchor.x, anchor.y, anchor.z) — but
    // the foundation cell at anchor.y is already solid (Phase 9 confirmed).
    // Spec 24 §10 puts the anchor on top of the foundation. So the
    // anchor block sits at anchor.y+1... wait, that conflicts with the
    // build volume which also occupies anchor.y+1.. anchor.y+1+height.
    //
    // Resolution: the anchor block-id is stored in the cell at (ax, ay,
    // az), REPLACING the foundation cell at that position. The build
    // volume above is unaffected. On completion the foundation cell is
    // restored to its original block via the placed Plaque.
    //
    // Simpler v1: store anchor data in World::construction_anchors but
    // don't place a literal CONSTRUCTION_ANCHOR block — the world
    // state already knows there's an in-progress build at this
    // position via the AHashMap. Reduces complexity at the cost of a
    // visible "marker block" (which Spec 8 ghost-preview would
    // replace anyway).
    // [D] (S3, review of C3c, 2026-11-19) — a new build at this anchor starts with nothing presettled.
    world.presettled.remove(&anchor);
    world.authors.clear_starter(anchor);
    // Tier 3 S7 (T §8) — and with no crew: a row left at this anchor by an earlier build is not this one's.
    crate::places::crews::scrub(world, anchor);
    world.construction_anchors.insert(
        anchor,
        ConstructionAnchorData {
            plan,
            rotations,
            anchor,
            placed_index: 0,
            locked_materials,
            is_creative_build,
            pace_divider: 1,
            pace_counter: 0,
            builder_credit: None,
        },
    );
}

/// Advance one ConstructionAnchor by BLOCKS_PER_BUILD_TICK cells (a crew's build: `CREW_CELLS_PER_BEAT`).
/// Returns world-space positions newly placed this tick so the caller
/// can broadcast block-changes + rebuild affected chunks.
///
/// Returns an empty Vec when the build is complete or stalled.
#[cfg(test)]
pub fn tick_build(
    world: &mut World,
    anchor_pos: (i32, i32, i32),
) -> Vec<(i32, i32, i32, BlockId)> {
    tick_build_reporting(world, anchor_pos).placed
}

/// What one [`tick_build_reporting`] step did: the cells it stamped, and the
/// blocks of the cells it skipped (a claim the placement arm would refuse, or a
/// block someone else built in a Commons), so a caller that holds the build's
/// materials outside the anchor (an NPC commission) can hand those back.
#[derive(Debug, Default)]
pub struct BuildStep {
    pub placed: Vec<(i32, i32, i32, BlockId)>,
    pub skipped: Vec<BlockId>,
    /// What the stamps took off the cells they replaced [D] (S3, review of C2g, 2026-11-18): every
    /// recoverable face attachment (a laid captured Plan as the `Item::Plan` with its design, a wallpaper
    /// or a blank sheet as its block), once each, with the cell it came off. The caller spills them
    /// there ([`spill_recovered`]); nothing is discarded.
    pub recovered: Vec<((i32, i32, i32), crate::item::ItemStack)>,
    /// Tier 3 S7 (T §8) — this beat ran at the crew's pace (`places::crews::boosted`).
    pub crew: bool,
}

/// The recoverable attachments of the cell `at` as stacks (one each), taken off it: the one rule a
/// stamp and the plaque both use when they replace a block (`blueprint_attach::take_recoverable_attachments`).
fn take_recovered(world: &mut World, at: (i32, i32, i32)) -> Vec<((i32, i32, i32), crate::item::ItemStack)> {
    crate::blueprint_attach::take_recoverable_attachments(world, at)
        .into_iter()
        .map(|item| (at, crate::item::ItemStack { item, count: 1 }))
        .collect()
}

/// [`tick_build`], also reporting the skipped cells.
pub fn tick_build_reporting(
    world: &mut World,
    anchor_pos: (i32, i32, i32),
) -> BuildStep {
    let Some(data) = world.construction_anchors.get(&anchor_pos).cloned() else {
        return BuildStep::default();
    };
    // Spec 26 pace gate. Always increment the counter; only place blocks
    // when the counter is on-beat. `pace_divider == 0` would divide by
    // zero — treat it as 1 (player pace) for safety against malformed
    // legacy data.
    let divider = data.pace_divider.max(1);
    let next_counter = data.pace_counter.wrapping_add(1);
    let on_beat = data.pace_counter % divider as u64 == 0;
    if !on_beat {
        if let Some(d) = world.construction_anchors.get_mut(&anchor_pos) {
            d.pace_counter = next_counter;
        }
        return BuildStep::default();
    }
    let ordered = order_cells_for_build(&rotate_cells(&data.plan.cells, data.rotations, data.plan.width, data.plan.depth));
    // Living world S2 — who started this build (kept beside the anchor and saved
    // with the world's authorship), so its blocks are theirs and a Commons can
    // tell when it would stamp over someone else's.
    let starter = world.authors.starter(anchor_pos).cloned();
    let mut placed = Vec::new();
    let mut skipped = Vec::new();
    let mut recovered = Vec::new();
    let mut next_index = data.placed_index;
    let mut new_locked = data.locked_materials.clone();
    // Tier 3 S7 (T §8) — a crew's build stamps `CREW_CELLS_PER_BEAT` cells a beat; every cell is still
    // decided below exactly as at the ordinary pace (only the loop bound changes).
    let crew = crate::places::crews::boosted(world, anchor_pos, &data);
    // Tier 3 S9-4 — a Great Work's stage anchor: a cell that already stands as designed is settled at no cost,
    // whatever its bit says (`settle_by_standing_bit`), so a hand-laid block never spends the starter's lock.
    let work = crate::works::build::is_work_anchor(world, anchor_pos);
    let per_beat = if crew { crate::places::crews::CREW_CELLS_PER_BEAT } else { BLOCKS_PER_BUILD_TICK };
    for _ in 0..per_beat {
        if next_index >= ordered.len() {
            break;
        }
        let cell = ordered[next_index];
        let (wx, wy, wz) = stamp_destination(data.anchor, &cell);
        // Tier 3 S3 (T §6.2, C3r) [D] (S3, review of C3c, 2026-11-19) — a cell the restore presettled is settled
        // here, FIRST, with no further debit: its unit (if it took one) was debited from the lock at the restore,
        // before any guard, edit, cancel or stamp could spend or return it. It leaves the set either way. One
        // that no longer stands as it was presettled (broken, replaced, or its bit changed) keeps its debit for
        // good and is decided below as any other cell.
        if let Some(entry) = world.presettled.get_mut(&anchor_pos).and_then(|cells| cells.remove(&(wx, wy, wz)))
            && presettled_stands(world, (wx, wy, wz), &entry)
        {
            if crate::places::works::is_works_block(cell.block_id) {
                crate::places::works::ensure_device_and_record(world, (wx, wy, wz));
            }
            next_index += 1;
            continue;
        }
        // Tier 3 S3 (T §6.2, T §11.2, review of C2, C2g, C3b) [D] (S3, review of C3b, 2026-11-18) — a cell that
        // already holds exactly the block this stamp would write is SETTLED, never written again, and what
        // it consumed is read off the standing block's own free bit, not off the decision made now: a free
        // block (stamped free) consumes nothing, a paid one consumes one locked unit when a unit remains.
        // The bit says what was paid for that block, whatever the Place says today (a build resumed after an
        // interrupted save may find a cell free that was paid at the start, or the reverse), so no unit is
        // spent twice and none is refunded for a block that stands. One rule, three settlement points:
        //   (1) a Works block, before any guard for a new write is asked (the skip, Commons, guest and Plot
        //       guards have nothing to protect where nothing is written);
        //   (2) a container (`holds_stored_items`), before the container guard would skip it and refund it;
        //   (3) any other block, at the point the stamp would have written it, after every guard.
        // A lit twin counts as its unlit block (`settles_as`).
        let standing = world.get_block(wx, wy, wz);
        if crate::places::works::is_works_block(cell.block_id) && standing == cell.block_id {
            crate::places::works::ensure_device_and_record(world, (wx, wy, wz));
            settle_by_standing_bit(world, (wx, wy, wz), &mut new_locked, cell.block_id, data.is_creative_build, data.builder_credit.is_some(), work, &mut skipped);
            next_index += 1;
            continue;
        }
        if settles_as(standing, cell.block_id) && crate::places::protect::holds_stored_items(world, (wx, wy, wz), standing) {
            // A matching container someone else placed there also consumes the Plan's locked one (the Works
            // trade-off, T §11.2); nothing in it is touched.
            settle_by_standing_bit(world, (wx, wy, wz), &mut new_locked, cell.block_id, data.is_creative_build, data.builder_credit.is_some(), work, &mut skipped);
            next_index += 1;
            continue;
        }
        // Living world S3 (review L1) — a Plan may not stamp a claim that the
        // placement arm would refuse (a Commons Stone over a Plot, a Plot
        // Marker over a Commons, a Feast Marker): the cell is left as it is
        // and costs no material.
        if crate::commons::placement_refused(world, cell.block_id, wx, wz) {
            skipped.push(cell.block_id);
            next_index += 1;
            continue;
        }
        // Tier 3 §7.5 — a Hearth is founded by hand only: a Plan's Hearth cell is always
        // skipped, and a cell already holding a standing Place's Hearth is skipped as a
        // Commons-protected one is. Both cost no material (the item comes back with the
        // leftovers).
        if crate::places::protect::plan_skips(world, cell.block_id, (wx, wy, wz), world.get_block(wx, wy, wz)) {
            skipped.push(cell.block_id);
            next_index += 1;
            continue;
        }
        // Tier 3 S9-5 — nor into a Great Work's socket (in its Keystones step) or its lamp or plaque cell (while it
        // is under way): skipped at no cost, on a direct and a resumed build alike (`works::sockets::socket_refuses`).
        if crate::works::sockets::socket_refuses(world, (wx, wy, wz)) {
            skipped.push(cell.block_id);
            next_index += 1;
            continue;
        }
        // Living world S2 (Tier 2 §2.1) — nor may it stamp over a block someone
        // else built inside a Commons: skipped the same way, at no material cost
        // (the items come back with the other leftovers).
        if world.commons_protects(wx, wy, wz, starter.as_ref()) {
            skipped.push(cell.block_id);
            next_index += 1;
            continue;
        }
        // Tier 3 S3 (T §6.2, C3b) [D] (S3, C3b, 2026-11-18) — the cell's cost is decided HERE, again, whatever
        // the start said (a resumed build decides every cell it has left again, so nothing is paid or
        // refunded twice). Only a Survival build that holds its own materials has a cost to decide:
        // a build started in Creative spent nothing, and a commission paid for every cell outside the anchor
        // (`builder_credit`), so neither places free or skips for want of a lock.
        //   - free now: placed free (takes nothing, takes the free bit); anything locked for it stays locked;
        //   - paid now, with its block locked: takes the locked unit below;
        //   - paid now with none locked (the Place slipped since the start): skipped, costing nothing.
        let own_materials = !data.is_creative_build && data.builder_credit.is_none();
        let free = own_materials && crate::places::free_here(world, (wx, wy, wz), cell.block_id);
        // [D] (S3, review of C3b, 2026-11-18) — a cell that already holds its block is settled by the block's own
        // bit below, so the decision made now (and a lock that may be spent) does not skip it.
        // A Plan with block state settles a cell only in its designed state (`stands_as_designed`): the right block
        // standing the wrong way (a stair a hand turned elsewhere) is written again like any other block in the
        // way, under every guard below, and pays as one.
        let exact = stands_as_designed(world, (wx, wy, wz), cell.block_id, cell.meta, data.plan.version);
        if own_materials && !free && !exact && !has_locked(&new_locked, cell.block_id) {
            skipped.push(cell.block_id);
            next_index += 1;
            continue;
        }
        // Tier 3 S2 (T §7.5, the guest rule) — nor over a block another player placed in a place the
        // starter is not of: the build's starter is its actor, so a stamp is skipped unless the
        // starter is that block's author, the place's founder or one of its members. Same cost: none.
        if crate::places::protect::guest_may_not_break(world, (wx, wy, wz), starter.as_ref(), false) {
            skipped.push(cell.block_id);
            next_index += 1;
            continue;
        }
        // Living world Tier 2 S5 (review fix S4) — nor inside a Plot that is not
        // its starter's own (a seat's Plan into a joiner's Plot, or into another
        // seat's): skipped the same way, its item back with the leftovers. A
        // build whose starter is unknown (an older save, a commission with no
        // commissioner) keeps the old behaviour: no Plot gate.
        if let Some(key) = starter.as_ref()
            && stamp_plot_refuses(world, wx, wz, key)
        {
            skipped.push(cell.block_id);
            next_index += 1;
            continue;
        }
        // Spec 06 §2.2 — builder-stamped blocks are player-placed, so mining
        // the finished structure earns no proof-of-play work.
        // Tier 3 S2 (T §7.2) — a stamp is no hand edit: a seen cell it stamps over leaves every set
        // with no kept credit (the cell's eligibility ends), and the build's starter is the
        // placement's actor, so the stamped block is noted for them like a hand placement (no
        // roster name here: a stamp may land after its starter has left).
        if exact {
            // Settled (3): nothing is written, so nothing is forgotten, released, recovered or noted here.
            // [D] (S3, review of C3c, 2026-11-19) — a settlement changes no authorship and never touches the
            // seen set: it is not a placement. A reload clears the session's seen set, so a replay that
            // re-noted the starter's hand-placed paid blocks would hand out a Built deed this run never
            // observed (sixteen such cells satisfy it); a live entry survives by itself, and another
            // player's replacement keeps its own author.
            settle_by_standing_bit(world, (wx, wy, wz), &mut new_locked, cell.block_id, data.is_creative_build, data.builder_credit.is_some(), work, &mut skipped);
            next_index += 1;
            continue;
        }
        crate::places::standing::forget_cells(world, &[(wx, wy, wz)]);
        // The planned block standing in another state is written again: its power device (which faces the way
        // the old state said) goes too, and the write makes it afresh below, facing the designed way.
        let standing = if settles_as(standing, cell.block_id) {
            if matches!(world.block_entities.get(&(wx, wy, wz)), Some(crate::world::BlockEntityData::PowerDevice(_))) {
                world.block_entities.remove(&(wx, wy, wz));
            }
            block::AIR
        } else {
            standing
        };
        // The old device goes before the new block is written, so the cleanup cannot delete a block
        // entity that the write itself makes (a hive's), and the new one follows the write.
        release_power_device(world, (wx, wy, wz), standing, cell.block_id);
        world.place_player_block_as_deciding(wx, wy, wz, cell.block_id, starter.as_ref(), free);
        // The cell's block state (its facing, a door's half and hinge), turned with the Plan. Written for every
        // stamped cell, so a Plan with none leaves no stale byte under a block it writes.
        world.set_meta((wx, wy, wz), cell.meta);
        // Tier 3 S3 (T §5.6) — a stamp makes a power device for every power block it places, by the
        // same call a joiner's accepted edit uses (the device follows the block kind), and a Works
        // block's machine record with it. Before this a Plan-built Water Wheel or lamp had no device.
        stamp_power_device(world, (wx, wy, wz), standing, cell.block_id, cell.meta);
        // Owner-inbox #1/2/3 — a build stamping over a painted block clears its
        // wallpaper overlays so none orphan beneath the newly-placed block. What they recover is handed
        // back (a laid captured Plan is a real item with its design), once, for the caller to spill.
        recovered.extend(take_recovered(world, (wx, wy, wz)));
        placed.push((wx, wy, wz, cell.block_id));
        // A door's top half or a bed's head comes with its first cell, as from a hand: the one item pays for both.
        if let Some((cx, cy, cz)) = stamp_companion(world, (wx, wy, wz), &cell, starter.as_ref(), free) {
            placed.push((cx, cy, cz, cell.block_id));
        }
        // Survival: consume from locked_materials. Creative: skip.
        // Tier 3 S2 (T §7.2, review of B4a) — only a cell whose material was paid for can earn the
        // starter a deed: a Survival cell took its block from the locked materials; a commission
        // holds its materials outside the anchor (`builder_credit`), so its cells are paid for too;
        // a build started in Creative spent nothing and never earns, whatever the mode is by now.
        let mut paid = data.builder_credit.is_some();
        if !free && !data.is_creative_build && consume_locked(&mut new_locked, cell.block_id) {
            paid = true;
        }
        // The starter is the placement's actor, so a paid stamp is noted for them like a hand
        // placement, under the name the roster shows now (empty for a starter who is not connected,
        // or a seat with no roster name: a stamp may land after its starter has left). A free cell
        // makes no Built deed row, as a free hand placement makes none (`free` is never paid).
        if paid && !free && let Some(key) = starter.as_ref() {
            let name = world.places.roster.name_of(key).to_string();
            crate::places::standing::note_author(world, (wx, wy, wz), key, &name, free);
        }
        next_index += 1;
    }
    if world.presettled.get(&anchor_pos).is_some_and(|cells| cells.is_empty()) {
        world.presettled.remove(&anchor_pos);
    }
    // Update placed_index + locked_materials + pace_counter in-place.
    if let Some(d) = world.construction_anchors.get_mut(&anchor_pos) {
        d.placed_index = next_index;
        d.locked_materials = new_locked;
        d.pace_counter = next_counter;
    }
    BuildStep { placed, skipped, recovered, crew }
}

/// Tier 3 S3 (T §5.6, review of C2) — the old block's power device goes BEFORE the new block is
/// written at `cell` when the device kind changes, so the cleanup can never delete a block entity that
/// the write itself makes (a hive's). Keyed on the kind changing, as it was when the cleanup followed the
/// write; the entity it removes is a power device and nothing else.
fn release_power_device(world: &mut World, cell: (i32, i32, i32), old: BlockId, new: BlockId) {
    // [D] (S3, review of C2, 2026-11-18) — only a POWER DEVICE goes, never a container's data: a chest's
    // items under a block a stamp replaces are not this function's to delete (a stamp skips a container
    // cell and the plaque never goes over one, so none should be here; this is the second guard).
    if crate::power::device_kind_for_block(old) != crate::power::device_kind_for_block(new)
        && matches!(world.block_entities.get(&cell), Some(crate::world::BlockEntityData::PowerDevice(_)))
    {
        world.block_entities.remove(&cell);
    }
}

/// Does the build still hold a locked unit of `block`? (A stamp reads it before it writes.)
fn has_locked(locked: &[crate::item::ItemStack], block: BlockId) -> bool {
    locked.iter().any(|s| s.count > 0 && matches!(s.item, crate::item::Item::Block(b) if b == block))
}

/// Take one unit of `block` from the build's locked materials (Survival), dropping emptied stacks.
/// True when a unit was found: that cell was paid for from the locked materials.
fn consume_locked(locked: &mut Vec<crate::item::ItemStack>, block: BlockId) -> bool {
    let mut paid = false;
    for stack in locked.iter_mut() {
        if matches!(stack.item, crate::item::Item::Block(b) if b == block) && stack.count > 0 {
            stack.count -= 1;
            paid = true;
            break;
        }
    }
    locked.retain(|s| s.count > 0);
    paid
}

/// The destination of a Plan cell: the anchor plus the rotated offset, one above the foundation (the
/// anchor is the foundation's own cell). The one place a stamp, the price of a build (`places::paid_cells`)
/// and the ghost's wireframe all take a cell's position from [D] (S3, review of C3b, 2026-11-18).
pub fn stamp_destination(anchor: (i32, i32, i32), cell: &CapturedCell) -> (i32, i32, i32) {
    (anchor.0 + i32::from(cell.rx), anchor.1 + 1 + i32::from(cell.ry), anchor.2 + i32::from(cell.rz))
}

/// The second cells a stamp of the turned cells `rotated` at `anchor` writes itself (a door's top half, a bed's
/// head: [`crate::plan_meta::companion`] of each cell's [`stamp_destination`]), with their block. The placement
/// check and the joined build's Plot rule judge these with the Plan's own cells.
pub fn companion_destinations(rotated: &[CapturedCell], anchor: (i32, i32, i32)) -> Vec<((i32, i32, i32), BlockId)> {
    rotated
        .iter()
        .filter_map(|c| {
            let (x, y, z) = stamp_destination(anchor, c);
            let (to, _) = crate::plan_meta::companion(c.block_id, [x, y, z], c.meta)?;
            Some(((to[0], to[1], to[2]), c.block_id))
        })
        .collect()
}

/// The distinct `(x, z)` columns of every [`stamp_destination`] of `plan` turned `rot` at `anchor`, sorted
/// (Tier 3 S6b-2: a joined build's Plot and Commons rule is asked once per column). `None` on any
/// overflow, a `rot` above 3, a footprint over [`MAX_FOOTPRINT`] or a cell outside the Plan's own
/// footprint (which [`rotate_cells`] cannot turn), all checked before any arithmetic that could wrap.
#[cfg_attr(target_arch = "wasm32", allow(dead_code))] // native only: the joined build's judge (the web build hosts no joiner)
pub fn footprint_columns(plan: &PlanData, anchor: (i32, i32, i32), rot: u8) -> Option<Vec<(i32, i32)>> {
    if rot > 3 || i32::from(plan.width) > MAX_FOOTPRINT || i32::from(plan.depth) > MAX_FOOTPRINT {
        return None;
    }
    if plan.cells.iter().any(|c| c.rx >= plan.width || c.rz >= plan.depth) {
        return None;
    }
    let mut cols: Vec<(i32, i32)> = Vec::new();
    for c in rotate_cells(&plan.cells, rot, plan.width, plan.depth) {
        let x = anchor.0.checked_add(i32::from(c.rx))?;
        let z = anchor.2.checked_add(i32::from(c.rz))?;
        let y = anchor.1.checked_add(1)?.checked_add(i32::from(c.ry))?;
        cols.push((x, z));
        // A door's top or a bed's head the stamp writes itself is held to the same Plot rule.
        if let Some((to, _)) = crate::plan_meta::companion(c.block_id, [x, y, z], c.meta) {
            cols.push((to[0], to[2]));
        }
    }
    cols.sort_unstable();
    cols.dedup();
    Some(cols)
}

/// Does a cell holding `standing` already hold what the Plan would stamp for `planned` [D] (S3, review of
/// C3b, 2026-11-18)? The same block, or its lit twin (`block::unlit_base`): a lit furnace standing where the
/// Plan stamps a furnace is that furnace. Air is never a match.
pub fn settles_as(standing: BlockId, planned: BlockId) -> bool {
    planned != block::AIR && block::unlit_base(standing) == block::unlit_base(planned)
}

/// Does the cell `at` stand as a Plan of `plan_version` designs it: its planned block (or the lit twin,
/// [`settles_as`]) and, for a Plan that holds block state (`plan_meta::plan_has_state`), in the state a hand
/// chooses (`plan_meta::guide_matches`: the facing, a stair's or a door's half; not a door's hinge or whether a
/// door or gate is open)? The one test the stamp's settlement and the restore's presettlement share, so a stair
/// turned the wrong way is neither settled nor presettled.
pub fn stands_as_designed(world: &World, at: (i32, i32, i32), planned: BlockId, planned_meta: u8, plan_version: u8) -> bool {
    settles_as(world.get_block(at.0, at.1, at.2), planned)
        && (!crate::plan_meta::plan_has_state(plan_version)
            || crate::plan_meta::guide_matches(planned, planned_meta, world.meta_at(at.0, at.1, at.2)))
}

/// Settle a cell that already holds the block the Plan would stamp [D] (S3, review of C3b, 2026-11-18): read
/// what was paid off the standing block's own free bit. A free block consumes nothing; a paid one consumes one
/// locked unit of `planned` when a unit remains. A build started in Creative locked nothing. True when a unit was
/// consumed.
///
/// [D] (S3, review of C3c, 2026-11-19) — a commission holds its materials outside the anchor and paid for every
/// cell, so a FREE block standing at one of its cells (a hand placement that cost nothing) took none of them: its
/// unit is reported once in `skipped`, the list the commission refunds to its commissioner, and nothing is
/// consumed. A paid block standing there keeps the commission's unit (the self-build rule).
#[allow(clippy::too_many_arguments)]
fn settle_by_standing_bit(
    world: &World,
    at: (i32, i32, i32),
    locked: &mut Vec<crate::item::ItemStack>,
    planned: BlockId,
    creative_build: bool,
    commission: bool,
    work: bool,
    skipped: &mut Vec<BlockId>,
) -> bool {
    // Tier 3 S9-4 — a Great Work's stage anchor (`works::build::is_work_anchor`) consumes nothing for a cell that
    // stands as designed: the block was laid by someone's own hand, and the unit locked for it stays in the lock
    // and comes back with the leftovers.
    if work {
        return false;
    }
    if commission {
        if world.is_free_cell(at.0, at.1, at.2) {
            skipped.push(planned);
        }
        return false;
    }
    if creative_build || world.is_free_cell(at.0, at.1, at.2) {
        return false;
    }
    consume_locked(locked, planned)
}

/// Does the presettled cell `at` still stand exactly as it was presettled [D] (S3, review of C3c, 2026-11-19):
/// its planned block (or the lit twin) with the same free bit? Read where it matters (the stamp that reaches
/// it, a save that writes the lock), so a cell broken or replaced since, or one whose bit changed, has left
/// the set and keeps its debit for good.
fn presettled_stands(world: &World, at: (i32, i32, i32), entry: &Presettled) -> bool {
    let state_ok = entry.state.is_none_or(|m| crate::plan_meta::guide_matches(entry.planned, m, world.meta_at(at.0, at.1, at.2)));
    settles_as(world.get_block(at.0, at.1, at.2), entry.planned) && state_ok && world.is_free_cell(at.0, at.1, at.2) == entry.free
}

/// Tier 3 S3 (T §6.2, T §11.2, C3r) [D] (S3, review of C3c, 2026-11-19) — the restore's reconciliation of every
/// build with the world it finds. Run at the end of every restore (`save::apply_world_save_state`: the native
/// load, the autosave, a server's open, the web unpack and a handover's import all pass there), after the
/// chunks and the record are in and before any tick, edit or cancel. For each build that holds its own
/// materials (not one started in Creative, not a commission, whose materials are held outside the anchor),
/// in anchor order, every remaining cell (the cursor to the end, in stamp order) whose destination stands
/// exactly as designed (`settles_as`: a lit twin counts as its base) is PRESETTLED: with no free bit it debits
/// one unit of its material from the lock when a unit remains; with the free bit it debits nothing. Each is
/// recorded in `World::presettled`, which is not saved. Nothing is written, and no guard (Plot, Commons,
/// `plan_skips`, Hearth, stored items) is asked: they protect a write, and none happens. So an earlier cell
/// that a mixed cut left as air can no longer spend the unit a later paid block already stands for, and a
/// guard can no longer refund a paid block that stands. Only the standing block and its bit are read, never
/// the decision `free_here` would make now.
pub fn presettle_on_restore(world: &mut World) {
    world.presettled.clear();
    let mut anchors: Vec<(i32, i32, i32)> = world.construction_anchors.keys().copied().collect();
    anchors.sort_unstable();
    for pos in anchors {
        let Some(data) = world.construction_anchors.get(&pos) else { continue };
        if data.is_creative_build || data.builder_credit.is_some() {
            continue;
        }
        let ordered = order_cells_for_build(&rotate_cells(&data.plan.cells, data.rotations, data.plan.width, data.plan.depth));
        // Tier 3 S9-4 — a Great Work's stage anchor presettles its standing cells with no debit (the live stamp's
        // rule, `settle_by_standing_bit`).
        let work = crate::works::build::is_work_anchor(world, pos);
        let mut locked = data.locked_materials.clone();
        let mut cells = PresettledCells::new();
        for (index, cell) in ordered.iter().enumerate().skip(data.placed_index) {
            let at = stamp_destination(data.anchor, cell);
            if !stands_as_designed(world, at, cell.block_id, cell.meta, data.plan.version) {
                continue;
            }
            let free = world.is_free_cell(at.0, at.1, at.2);
            let debited = !work && !free && consume_locked(&mut locked, cell.block_id);
            let state = crate::plan_meta::plan_has_state(data.plan.version).then_some(cell.meta);
            cells.insert(at, Presettled { planned: cell.block_id, free, debited, index, state });
        }
        if cells.is_empty() {
            continue;
        }
        if let Some(d) = world.construction_anchors.get_mut(&pos) {
            d.locked_materials = locked;
        }
        world.presettled.insert(pos, cells);
    }
}

/// Undo a restore's presettlement [D] (S3, review of C3r, 2026-11-19): every debit it took goes back into its
/// build's lock and the set is emptied, so the locks are the saved ones again. A Keep restore calls it right
/// after the load and before it drops the chunk sections the checkpoint does not bind, then reconciles once
/// more (`presettle_on_restore`) over the sections that remain: presettlement must never see a block that
/// section removal then takes away, which would leave its unit debited for a block that is not there.
pub fn unpresettle(world: &mut World) {
    for (pos, cells) in std::mem::take(&mut world.presettled) {
        if let Some(data) = world.construction_anchors.get_mut(&pos) {
            for entry in cells.values().filter(|entry| entry.debited) {
                add_locked(&mut data.locked_materials, entry.planned);
            }
        }
    }
}

/// The anchor record a save writes for the build at `pos` [D] (S3, review of C3c, 2026-11-19): `data` with the
/// debits of its presettled cells that still stand as presettled, ahead of the cursor, added back to the lock, so the next restore
/// derives them again and nothing is debited twice across restores. No field is added to the record. Every
/// save builder writes its anchors through this (`save::build_world_save`, `save::save_world`,
/// `save::autosave_world_with`, `GameServer::encode_world_dat`).
pub fn anchor_for_save(world: &World, pos: (i32, i32, i32), data: &ConstructionAnchorData) -> ConstructionAnchorData {
    let mut out = data.clone();
    if let Some(cells) = world.presettled.get(&pos) {
        for (at, entry) in cells {
            if entry.debited && entry.index >= data.placed_index && presettled_stands(world, *at, entry) {
                add_locked(&mut out.locked_materials, entry.planned);
            }
        }
    }
    out
}

/// Put one unit of `block` back into a lock (the stack of that block, or a new one).
fn add_locked(locked: &mut Vec<crate::item::ItemStack>, block: BlockId) {
    match locked.iter_mut().find(|s| matches!(s.item, crate::item::Item::Block(b) if b == block) && s.count < u8::MAX) {
        Some(stack) => stack.count += 1,
        None => locked.push(crate::item::ItemStack::new_block(block, 1)),
    }
}

/// Tier 3 S3 (T §5.6) — the power device (and a Works block's machine record) a stamped block gets once
/// it is written, keyed on the kind changing as `finish_edit_world` keys it (the old device was already
/// released by [`release_power_device`]), then the dirty and neighbour nudge that seeds the network so
/// the next power tick sees it.
fn stamp_power_device(world: &mut World, cell: (i32, i32, i32), old: BlockId, new: BlockId, meta: u8) {
    let (old_kind, new_kind) = (crate::power::device_kind_for_block(old), crate::power::device_kind_for_block(new));
    if old_kind != new_kind
        && let Some(kind) = new_kind
    {
        // The device faces the way the Plan's block state says (0, Down, for a Plan with none, as before).
        world.insert_power_device(cell, crate::power::PowerDeviceData::new(kind, crate::meta::facing(meta)));
    }
    crate::places::works::follow_block(world, cell, old, new);
    if block::is_power_block(new) || block::is_power_block(old) {
        world.mark_dirty(cell);
        world.notify_neighbours(cell);
    }
}

/// The second cell of a two-cell block the stamp just wrote at `at` (a door's top half, a bed's head:
/// `plan_meta::companion`), written as a hand placement writes it: the same block, author and free bit, its
/// own half's state, and no cost (the first cell's unit pays for both). Written only into air (or over the old
/// second half of the same block, when its first cell was written again in its designed state) that no guard
/// keeps (a Great Work's socket, someone else's Plot or Commons work); otherwise the first cell stands alone,
/// as a stamped door always did. The cell written, or `None`.
fn stamp_companion(
    world: &mut World,
    at: (i32, i32, i32),
    cell: &CapturedCell,
    starter: Option<&crate::authorship::AuthorKey>,
    free: bool,
) -> Option<(i32, i32, i32)> {
    let (to, m) = crate::plan_meta::companion(cell.block_id, [at.0, at.1, at.2], cell.meta)?;
    let to = (to[0], to[1], to[2]);
    // Air, or the old second half of the same block when the stamp just wrote its first cell again in its
    // designed state (a door turned the wrong way: its top half turns with it).
    let there = world.get_block(to.0, to.1, to.2);
    let old_half = settles_as(there, cell.block_id) && crate::plan_meta::is_second_cell(there, world.meta_at(to.0, to.1, to.2));
    if (there != block::AIR && !old_half)
        || crate::works::sockets::socket_refuses(world, to)
        || world.commons_protects(to.0, to.1, to.2, starter)
        || starter.is_some_and(|key| stamp_plot_refuses(world, to.0, to.2, key))
    {
        return None;
    }
    world.place_player_block_as_deciding(to.0, to.1, to.2, cell.block_id, starter, free);
    world.set_meta(to, m);
    Some(to)
}

/// Retire a cancelled job. An unused paid block belongs to the lock until a
/// caller has room for it. A presettled cell was already debited on restore.
pub(crate) fn retire_cancelled(world: &mut World, anchor: (i32, i32, i32)) -> Option<ConstructionAnchorData> {
    let data = world.construction_anchors.remove(&anchor)?;
    world.authors.clear_starter(anchor);
    crate::places::crews::scrub(world, anchor);
    world.presettled.remove(&anchor);
    Some(data)
}

/// Spec 24 Phase 11 — cancel an in-progress build. Refunds any
/// remaining `locked_materials` to the inventory (already-placed
/// blocks remain in the world) + removes the anchor data.
///
/// [D] (S3, review of C3b, 2026-11-18) — what does not fit the bag is returned, never discarded: the caller
/// puts it on the ground with [`spill_leftovers`], the one path every finished build's leftovers take. The
/// anchor is gone after this call, so the remainder is handed out exactly once.
///
/// In creative `locked_materials` is empty, so the refund is a
/// no-op. The player's Stop uses `plan_stop` and an ordinary chest so
/// the whole return survives a save without any dropped items.
#[must_use = "what did not fit the bag is spilled with spill_leftovers"]
pub fn cancel_build(
    world: &mut World,
    anchor_pos: (i32, i32, i32),
    inventory: &mut crate::inventory::Inventory,
) -> Vec<crate::item::ItemStack> {
    let mut remainder = Vec::new();
    if let Some(data) = retire_cancelled(world, anchor_pos) {
        // [D] (S3, review of C3c, 2026-11-19) — in block-id order BEFORE the bag is filled: which material takes
        // the bag's last empty slot (and which is left over) must not depend on the order an older anchor saved
        // its locked stacks in; sorting the remainder afterwards cannot change what fitted. A stable sort.
        let mut locked = data.locked_materials;
        locked.sort_by_key(spill_order_key);
        for stack in locked {
            if stack.count > 0
                && let Some(rest) = inventory.add_item(stack)
                && rest.count > 0
            {
                remainder.push(rest);
            }
        }
    }
    remainder
}

/// What [`complete_build`] settled: where the plaque went, and the materials
/// the build locked but never used (living world S1).
#[derive(Clone, Debug, PartialEq)]
pub struct CompletedBuild {
    /// The Architect's Plaque cell, for the caller to broadcast + rebuild.
    /// `None` when every cell the plaque could take (the eight above the
    /// build's centre) holds a block someone else built in a Commons: the
    /// plaque is then left out rather than put over their work.
    pub plaque: Option<(i32, i32, i32)>,
    /// Locked materials left when the last cell was done: the items for the
    /// cells `tick_build` skipped because `commons::placement_refused` refused
    /// them (a Commons Stone over a Plot, a Plot Marker over a Commons). The
    /// caller hands them back with [`spill_leftovers`]. Empty in creative.
    pub leftovers: Vec<crate::item::ItemStack>,
    /// What the plaque took off the cell it replaced (see [`BuildStep::recovered`]); the caller
    /// spills it with [`spill_recovered`]. Empty when no plaque was placed.
    pub recovered: Vec<((i32, i32, i32), crate::item::ItemStack)>,
}

/// Put a finished build's `leftovers` on the ground, just outside the build's
/// lowest-XZ corner (one block out, on the build's floor level), where the
/// player who started it can pick them up. Stacks are split to their stack
/// limit. Pure about the world: it only spawns item entities in `ecs`, so
/// every path (standalone, lending host, dedicated) shares it.
pub fn spill_leftovers(
    ecs: &mut hecs::World,
    anchor: (i32, i32, i32),
    mut leftovers: Vec<crate::item::ItemStack>,
) {
    let at = glam::Vec3::new(anchor.0 as f32 - 0.5, anchor.1 as f32 + 1.0, anchor.2 as f32 - 0.5);
    // [D] (S3, review of C2g, 2026-11-18) — in block-id order (a stable sort: stacks of one block keep their
    // order): each stack gets its own throw, so the order decides which material lands where, and an anchor
    // saved before the locked stacks were built in id order must spill the same way.
    leftovers.sort_by_key(spill_order_key);
    spill_stacks_at(ecs, at, leftovers);
}

/// Where a stack sorts when a build's items are spilled: blocks by id, then everything else.
pub(crate) fn spill_order_key(stack: &crate::item::ItemStack) -> (u8, u32) {
    match stack.item {
        crate::item::Item::Block(b) => (0, u32::from(b)),
        _ => (1, 0),
    }
}

/// Put what a stamp or the plaque took off the cells it replaced on the ground at those cells [D] (S3,
/// review of C2g, 2026-11-18): a laid captured Plan comes back as the item, with its design.
pub fn spill_recovered(ecs: &mut hecs::World, recovered: Vec<((i32, i32, i32), crate::item::ItemStack)>) {
    for (cell, stack) in recovered {
        let at = glam::Vec3::new(cell.0 as f32 + 0.5, cell.1 as f32 + 0.5, cell.2 as f32 + 0.5);
        spill_stacks_at(ecs, at, vec![stack]);
    }
}

fn spill_stacks_at(ecs: &mut hecs::World, at: glam::Vec3, stacks: Vec<crate::item::ItemStack>) {
    let mut k = 0u32;
    for stack in stacks {
        let limit = stack.item.max_stack().max(1);
        let mut left = stack.count;
        while left > 0 {
            let n = left.min(limit);
            left -= n;
            crate::entity::spawn_item(
                ecs,
                at,
                crate::item::ItemStack { item: stack.item.clone(), count: n },
                0x5B1D_0000u32.wrapping_add(k.wrapping_mul(7919)),
            );
            k += 1;
        }
    }
}

/// Spec 24 Phase 12 — finalise a completed build. Removes the anchor,
/// places the Architect's Plaque at the most-central XZ tile cell on
/// the build's floor (y = anchor.y + 1). Returns the plaque position
/// so the caller can broadcast + rebuild, and the locked materials the
/// build never used (see [`CompletedBuild`]).
/// Tier 3 S6b-2 (plan final §R.4c) — where [`complete_build`] would put the completion plaque of `plan` stamped at
/// `anchor` with `rot`: its column and its candidate heights.
#[cfg_attr(target_arch = "wasm32", allow(dead_code))] // native only: the joined build's judge (the web build hosts no joiner)
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlaqueReach {
    /// The (x, z) of the plaque's column: the most-central floor cell, rotation-aware (`complete_build`'s rule).
    pub column: (i32, i32),
    /// The heights `complete_build` tries, lowest first: `anchor.y + 1 ..= anchor.y + 8`.
    pub heights: std::ops::RangeInclusive<i32>,
}

/// [`PlaqueReach`] for `plan` at `anchor` with `rot`, with `checked_add` throughout; `None` on `rot > 3` or any
/// overflow (the caller's `Malformed`). Judged at the quote like a footprint column (a sparse rotated Plan's
/// plaque column may lie outside every stamp column).
#[cfg_attr(target_arch = "wasm32", allow(dead_code))] // native only: the joined build's judge (the web build hosts no joiner)
pub fn plaque_columns(plan: &PlanData, anchor: (i32, i32, i32), rot: u8) -> Option<PlaqueReach> {
    if rot > 3 {
        return None;
    }
    let (w, d) = if rot % 2 == 1 { (plan.depth, plan.width) } else { (plan.width, plan.depth) };
    let x = anchor.0.checked_add(i32::from(w / 2))?;
    let z = anchor.2.checked_add(i32::from(d / 2))?;
    let low = anchor.1.checked_add(1)?;
    let high = anchor.1.checked_add(8)?;
    Some(PlaqueReach { column: (x, z), heights: low..=high })
}

/// Tier 3 S6b-2 (plan final §R.4d) — the stamp's own Plot predicate: does a Plot foreign to `key` hold column
/// `(x, z)`? The stamp and `complete_build` skip such a column; the joined build's quote refuses it
/// (`ForeignPlot`), in Creative as in Survival.
pub fn stamp_plot_refuses(world: &World, x: i32, z: i32, key: &crate::authorship::AuthorKey) -> bool {
    crate::plot::is_in_plot_foreign_to_author(&world.plots, x, z, key)
}

pub fn complete_build(
    world: &mut World,
    anchor_pos: (i32, i32, i32),
) -> Option<CompletedBuild> {
    // Tier 3 S9-4 — a Great Work's stage anchor ends here with no plaque, no design count and no keep binding:
    // its leftovers come back and its Work records the stage (`works::build::finish_stage_anchor`).
    if let Some(done) = crate::works::build::finish_stage_anchor(world, anchor_pos) {
        return Some(done);
    }
    let data = world.construction_anchors.remove(&anchor_pos)?;
    world.presettled.remove(&anchor_pos);
    // Tier 3 S7 (T §8) — the build is done, and its crew with it.
    crate::places::crews::scrub(world, anchor_pos);
    // Living world Tier 2 S4 — a finished build counts for its design and, once
    // each, for the designs it descends from. Every completion (a player's build,
    // a creative one, an NPC commission) passes here; a cancelled or refunded
    // build never does, so it counts nothing. Nor does one that skipped every
    // cell (all in a Commons block, a foreign Plot or a refused claim): it built
    // nothing.
    // [D] (S3, review of C3b, 2026-11-18) — read off the world, not a counter: a build counts when at least
    // one of its cells holds its planned block now (a stamp, or a resumed build's settled cell), so a build
    // resumed after a reload is judged by what stands, not by a count the reload lost.
    let stands = |c: &CapturedCell| {
        let (x, y, z) = stamp_destination(data.anchor, c);
        settles_as(world.get_block(x, y, z), c.block_id)
    };
    if data.plan.cells.is_empty()
        || rotate_cells(&data.plan.cells, data.rotations, data.plan.width, data.plan.depth).iter().any(stands)
    {
        // S11b, ruling R12 — a copy's build counts for the original plaque's design (`plan_keep::counted_as`).
        let (key, ancestors) = crate::plan_keep::counted_as(world, &data.plan);
        world.plan_builds.note_completed(key, &ancestors);
    }
    let starter = world.authors.starter(anchor_pos).cloned();
    world.authors.clear_starter(anchor_pos);
    let (ax, ay, az) = data.anchor;
    // Most-central XZ cell on the floor — pick the cell at (rx, 0, rz)
    // with rx = width/2, rz = depth/2 (rotation-aware).
    let (rotated_w, rotated_d) = match data.rotations % 4 {
        1 | 3 => (data.plan.depth, data.plan.width),
        _ => (data.plan.width, data.plan.depth),
    };
    let plaque_x = ax + (rotated_w / 2) as i32;
    let plaque_z = az + (rotated_d / 2) as i32;
    let leftovers: Vec<crate::item::ItemStack> = data.locked_materials.into_iter().filter(|s| s.count > 0).collect();
    // Living world S2 — the plaque overrides its cell, so in a Commons it goes
    // above a block someone else built (the first free cell up, within a few).
    // If all of them are someone else's, there is no plaque: it never replaces
    // another builder's work.
    // Nor does it go into a Plot that is not the starter's own (the build skipped
    // every cell there too; a plaque would overwrite whatever the Plot's owner
    // built on that cell). A build whose starter is unknown keeps the old behaviour.
    if let Some(key) = starter.as_ref()
        && stamp_plot_refuses(world, plaque_x, plaque_z, key)
    {
        return Some(CompletedBuild { plaque: None, leftovers, recovered: Vec::new() });
    }
    let Some(plaque_y) = (0..8)
        .map(|dy| ay + 1 + dy)
        // [D] (S3, review of C2g, 2026-11-18) — only a legal height is a candidate: a chest at the build
        // ceiling must not send the plaque (its record and its broadcast) outside the world.
        .filter(|&y| (0..crate::world::WORLD_HEIGHT).contains(&y))
        .find(|&y| {
            !world.commons_protects(plaque_x, y, plaque_z, starter.as_ref())
                && !crate::places::protect::guest_may_not_break(world, (plaque_x, y, plaque_z), starter.as_ref(), false)
                // Nor does it replace a Hearth or a Works block, any block keyed by its cell (Tier 3 §7.5).
                && !crate::places::protect::is_cell_keyed(world.get_block(plaque_x, y, plaque_z))
                // Nor into a Great Work's socket, lamp or plaque cell (Tier 3 S9-5).
                && !crate::works::sockets::socket_refuses(world, (plaque_x, y, plaque_z))
                // Nor does it go over a container: the same rule, a cell the plaque passes over for the
                // next one up, and no plaque when all eight are taken (C2g, [D] review of C2, 2026-11-18).
                && !crate::places::protect::holds_stored_items(world, (plaque_x, y, plaque_z), world.get_block(plaque_x, y, plaque_z))
        })
    else {
        return Some(CompletedBuild { plaque: None, leftovers, recovered: Vec::new() });
    };
    // Place plaque block. Note that this OVERRIDES whatever cell from
    // the plan sits at the central position. v1 accepts this; v2 could
    // pick a non-overlapping cell or set the plaque next to the build.
    // Spec 06 §2.2 — the plaque is player-placed (part of the built structure).
    // (Tier 3 S2: a stamp, so a seen cell it takes leaves every set, T §7.2; the plaque earns no deed.)
    crate::places::standing::forget_cells(world, &[(plaque_x, plaque_y, plaque_z)]);
    // Tier 3 S3 (review of C2) — the plaque write runs the same power-device cleanup as any block
    // replacement: a stamped Electric Lamp's device must not outlive its block and turn the plaque
    // back into a lamp.
    let plaque_cell = (plaque_x, plaque_y, plaque_z);
    let under = world.get_block(plaque_x, plaque_y, plaque_z);
    release_power_device(world, plaque_cell, under, block::ARCHITECT_PLAQUE);
    // [D] (S3, review of C3c, 2026-11-19) — the plaque is written by the PAID writer, whatever the build cost
    // (Tier 2 again): it drops one Mason's Mark when broken. It converts to nothing (no recipe, fuel or Barter
    // names it) and there is one per completed build, so a wholly free build's plaque is no way to farm
    // anything; this closes the review of C3b's "free build plaque" finding. The free bit of the cell it
    // replaces is cleared by the write, like any block written paid.
    world.place_player_block_as_deciding(plaque_x, plaque_y, plaque_z, block::ARCHITECT_PLAQUE, starter.as_ref(), false);
    // The plaque has no state: the replaced cell's (a stair's facing) does not stay under it.
    world.set_meta(plaque_cell, 0);
    stamp_power_device(world, plaque_cell, under, block::ARCHITECT_PLAQUE, 0);
    // Owner-inbox #1/2/3 — the plaque overrides whatever cell sat here; clear any
    // wallpaper overlays so none orphan beneath it.
    let recovered = take_recovered(world, (plaque_x, plaque_y, plaque_z));
    world.architect_plaques.insert(
        (plaque_x, plaque_y, plaque_z),
        ArchitectPlaqueData::from_plan_with_credit(&data.plan, data.builder_credit.clone()),
    );
    // Tier 3 S6a (decision 3) — the cell the plaque was actually written to is bound to the build's washed
    // body (none when that is not keepable), replacing whatever was bound there; its generated flag goes.
    crate::plan_keep::install_built(world, plaque_cell, &data.plan);
    Some(CompletedBuild {
        plaque: Some((plaque_x, plaque_y, plaque_z)),
        leftovers,
        recovered,
    })
}

// ─── Placement validation (Phase 9) ───────────────────────────────────

/// Result of `validate_placement`. Each variant maps to a specific
/// toast message + Ghost-preview colour (Phase 8, deferred):
/// - `Valid` → green wireframe + Place button enabled
/// - `NotFlat` / `VolumeOccupied` / `PlayerInside` / `ChunksMissing` →
///   red wireframe + tooltip
/// - `MaterialsShort` is computed alongside but is handled separately
///   in survival (the Inspect dialog already gates on it before reaching
///   placement). Kept here for unified call-site logic post-Phase 8.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlacementCheck {
    Valid,
    /// One of the cells immediately above the anchor base isn't air —
    /// the player must clear obstructions before placing.
    VolumeOccupied,
    /// The cells in the world that would receive the build aren't all
    /// supported by solid ground at anchor.y. Build site needs a flat
    /// foundation (Spec 24 §3.3 — same rule as capture).
    NotFlat,
    /// One of the player slots is standing in the captured volume's
    /// world-space cells — placing would extrude a player out of the
    /// world. Bail.
    PlayerInside,
    /// Some chunks the build would span are not loaded — can't place
    /// across a chunk boundary if we haven't seen the far side yet.
    ChunksMissing,
    /// A build is already under way at this anchor [D] (S3, review of C3b, 2026-11-18).
    BuildUnderway,
}

/// Pure function — validates whether a plan can be placed with its
/// lowest-XZ corner anchored at `(anchor.x, anchor.y, anchor.z)` and
/// rotated by `rotations` 90° steps clockwise. The build occupies
/// `[anchor.x..anchor.x+width)` × `[anchor.y+1..anchor.y+1+height)` ×
/// `[anchor.z..anchor.z+depth)` in world space after rotation.
///
/// `player_positions` is the list of every PlayerSlot's current world-
/// space block-position (`player.pos.floor() as i32`) — used to check
/// no player is standing inside the build volume.
pub fn validate_placement(
    world: &World,
    registry: &crate::block::BlockRegistry,
    data: &PlanData,
    anchor: (i32, i32, i32),
    rotations: u8,
    player_positions: &[(i32, i32, i32)],
) -> PlacementCheck {
    validate_placement_for(world, registry, data, anchor, rotations, player_positions, PlacementRule::Flat)
}

/// Which placement rule a build is checked by (Tier 3 S9-4).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlacementRule {
    /// Every Plan build: a flat foundation and an empty volume.
    Flat,
    /// A Great Work's stage build: no flat check (the stage stands on the last one), and a cell that already holds
    /// its planned block (`settles_as`) may stand. Every other check is [`PlacementRule::Flat`]'s.
    Work,
}

/// [`validate_placement`] under `rule`.
pub fn validate_placement_for(
    world: &World,
    registry: &crate::block::BlockRegistry,
    data: &PlanData,
    anchor: (i32, i32, i32),
    rotations: u8,
    player_positions: &[(i32, i32, i32)],
    rule: PlacementRule,
) -> PlacementCheck {
    // [D] (S3, review of C3b, 2026-11-18) — a build already under way at this anchor is refused BEFORE any
    // material is taken: its cells are still air, so two seats confirming the same anchor before the first
    // stamp would both validate, both pay, and the second record would replace the first's locked materials.
    if world.construction_anchors.contains_key(&anchor) {
        return PlacementCheck::BuildUnderway;
    }
    let rotated = rotate_cells(&data.cells, rotations, data.width, data.depth);
    let (rotated_w, rotated_d) = match rotations % 4 {
        1 | 3 => (data.depth, data.width),
        _ => (data.width, data.depth),
    };
    let (ax, ay, az) = anchor;

    // 0. Chunks loaded — must run FIRST so the other checks don't
    //    silently treat "unloaded chunk returns AIR" as "site is open
    //    air". Without this, an empty World with no chunks would
    //    appear infinitely flat-free AND infinitely-clear.
    let min_chunk = (ax.div_euclid(16), ay.div_euclid(16), az.div_euclid(16));
    let max_chunk = (
        (ax + rotated_w as i32 - 1).div_euclid(16),
        (ay + 1 + data.height as i32 - 1).div_euclid(16),
        (az + rotated_d as i32 - 1).div_euclid(16),
    );
    for cx in min_chunk.0..=max_chunk.0 {
        for cy in min_chunk.1..=max_chunk.1 {
            for cz in min_chunk.2..=max_chunk.2 {
                if !section_loaded(world, cx, cy, cz) {
                    return PlacementCheck::ChunksMissing;
                }
            }
        }
    }

    // 1. Flat ground — every (rx, rz) column must have a solid block
    //    at world (ax+rx, ay, az+rz). This mirrors the capture-time
    //    flat-ground check. Not asked under the Work rule (S9-4).
    for rx in (0..rotated_w).filter(|_| rule == PlacementRule::Flat) {
        for rz in 0..rotated_d {
            let wx = ax + rx as i32;
            let wz = az + rz as i32;
            // Skip columns the plan doesn't actually occupy at y=0
            // (e.g., L-shapes leave some columns empty). The footprint
            // mask is "any cell in this column" — same as ascii_footprint.
            let column_used = rotated
                .iter()
                .any(|c| c.rx == rx && c.rz == rz);
            if !column_used {
                continue;
            }
            if !world.is_solid(wx, ay, wz, registry) {
                return PlacementCheck::NotFlat;
            }
        }
    }

    // The second halves the stamp writes itself (a door's top, a bed's head: `plan_meta::companion`), turned
    // with the Plan. They are judged with the cells: their chunks loaded, their cells clear, nobody in them, so
    // a build never passes with someone standing where a bed's head goes, nor pays for a pair it can only half
    // build.
    let companions = companion_destinations(&rotated, anchor);
    for &((wx, wy, wz), _) in &companions {
        if !section_loaded(world, wx.div_euclid(16), wy.div_euclid(16), wz.div_euclid(16)) {
            return PlacementCheck::ChunksMissing;
        }
    }

    // 2. Empty volume — every captured cell's world position must be AIR.
    for c in &rotated {
        let wx = ax + c.rx as i32;
        let wy = ay + 1 + c.ry as i32;
        let wz = az + c.rz as i32;
        let standing = world.get_block(wx, wy, wz);
        // Under the Work rule a cell already laid as designed may stand (S9-4).
        if standing != block::AIR && !(rule == PlacementRule::Work && settles_as(standing, c.block_id)) {
            return PlacementCheck::VolumeOccupied;
        }
    }
    for &((wx, wy, wz), id) in &companions {
        let standing = world.get_block(wx, wy, wz);
        if standing != block::AIR && !(rule == PlacementRule::Work && settles_as(standing, id)) {
            return PlacementCheck::VolumeOccupied;
        }
    }

    // 3. No player inside.
    let cells = rotated.iter().map(|c| stamp_destination(anchor, c)).chain(companions.iter().map(|&(at, _)| at));
    let cells: Vec<(i32, i32, i32)> = cells.collect();
    for &(px, py, pz) in player_positions {
        for &(wx, wy, wz) in &cells {
            if (wx, wy, wz) == (px, py, pz)
                || (wx, wy + 1, wz) == (px, py, pz) // accommodate 2-block-tall player hitbox
            {
                return PlacementCheck::PlayerInside;
            }
        }
    }

    PlacementCheck::Valid
}

/// Is section `(cx, cy, cz)` known, for placement: held live, or an all-air section of a column that is
/// loaded. A loaded column stores no section above its terrain (open air is never kept), so a site high
/// over the ground read as unloaded: a Railway Station on a flat pad at y=95 was refused "Too close to
/// unloaded chunks" because its top reached into section 6, which nothing had stored (device check
/// 2026-12-11). A column that is not loaded (never generated, streamed out or evicted) still refuses,
/// as does a section outside the world's height.
fn section_loaded(world: &World, cx: i32, cy: i32, cz: i32) -> bool {
    world.get_chunk(cx, cy, cz).is_some()
        || ((0..=crate::world::MAX_CHUNK_Y).contains(&cy) && world.column_holds_blocks(cx, cz))
}

/// Human-readable toast for a placement check refusal. `Valid` returns
/// an empty string (caller shouldn't be calling this on success).
/// Surfaced by the game_loop ghost handler via `placement_toast_decision`
/// below — the red/yellow/green tint alone didn't say *why* (Task 17,
/// bug-hardening wave).
pub fn placement_check_message(check: PlacementCheck) -> &'static str {
    match check {
        PlacementCheck::Valid => "",
        PlacementCheck::NotFlat => "Foundation isn't flat — clear or fill underneath",
        PlacementCheck::VolumeOccupied => "Something's in the way — clear the build site first",
        PlacementCheck::PlayerInside => "A player is standing where the build would go",
        PlacementCheck::ChunksMissing => "Too close to unloaded chunks — move closer to a loaded area",
        PlacementCheck::BuildUnderway => "A build is already under way here",
    }
}

/// Task 17 — per-ghost rate-limit bookkeeping for the blocked-placement
/// toast. Lives on `GhostState` so it survives frame-to-frame while the
/// ghost preview is up.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct GhostToastState {
    /// The check a toast was last shown for (`None` = nothing shown yet,
    /// or the ghost was last `Valid`).
    last_shown: Option<PlacementCheck>,
    /// Raw place-attempt input state from the previous frame — lets
    /// `placement_toast_decision` detect the rising edge of a click
    /// without the caller needing its own held-state bookkeeping.
    attempt_down_prev: bool,
}

/// Pure decision: should the blocked-placement message (re-)fire this
/// frame, and what should the caller remember for next frame?
///
/// Fires on:
/// - the RISING EDGE of an explicit place attempt while blocked (so a
///   held mouse button doesn't retrigger every tick at ~20/s), or
/// - the instant the blocking reason changes (e.g. scrubbing the ghost
///   from a not-flat spot to an occupied one) — even without a click, so
///   the player learns why *this* spot is bad as they move the cursor.
///
/// Never fires merely because the same reason persists across frames —
/// that's the "shows red with no explanation" bug's mirror image (an
/// explanation that never shuts up).
pub fn placement_toast_decision(
    check: PlacementCheck,
    attempt_down: bool,
    state: GhostToastState,
) -> (Option<PlacementCheck>, GhostToastState) {
    if check == PlacementCheck::Valid {
        return (None, GhostToastState { last_shown: None, attempt_down_prev: attempt_down });
    }
    let attempt_edge = attempt_down && !state.attempt_down_prev;
    let reason_changed = state.last_shown != Some(check);
    if attempt_edge || reason_changed {
        (Some(check), GhostToastState { last_shown: Some(check), attempt_down_prev: attempt_down })
    } else {
        (None, GhostToastState { last_shown: state.last_shown, attempt_down_prev: attempt_down })
    }
}

/// Whether a build at this anchor has finished. The caller is
/// responsible for placing the Plaque + removing the anchor block
/// once true.
pub fn build_is_complete(world: &World, anchor_pos: (i32, i32, i32)) -> bool {
    match world.construction_anchors.get(&anchor_pos) {
        Some(d) => d.placed_index >= d.plan.cells.len(),
        None => true,
    }
}

#[cfg(test)]
mod tests {
    /// [D] (S3, review of C2, 2026-11-18): `release_power_device` removes a power device and nothing else,
    /// never a container's data, even when the device kind changes across the cell.
    #[test]
    fn release_power_device_removes_only_a_power_device_never_a_containers_data() {
        let cell = (5, 64, 5);
        let mut world = World::new();
        let mut chest = crate::chest::ChestData::new();
        chest.slots[0] = Some(crate::item::ItemStack::new_block(block::DIAMOND_BLOCK, 4));
        world.set_block(cell.0, cell.1, cell.2, block::CHEST);
        world.insert_chest(cell, chest);
        release_power_device(&mut world, cell, block::CHEST, block::ELECTRIC_LAMP);
        assert!(world.chest_at(cell).is_some_and(|c| c.slots[0].is_some()), "the chest's items stay");
        // The control: a lamp's device does go when a different kind is written there.
        world.insert_power_device(cell, crate::power::PowerDeviceData::new(crate::power::PowerDeviceKind::ElectricLamp, crate::meta::Facing::North));
        release_power_device(&mut world, cell, block::ELECTRIC_LAMP, block::STONE);
        assert!(world.power_device_at(cell).is_none(), "the lamp's device is released");
    }

    use super::*;
    use crate::world::World;

    fn cell(rx: u8, ry: u8, rz: u8, b: BlockId) -> CapturedCell {
        CapturedCell { rx, ry, rz, block_id: b, meta: 0 }
    }

    /// The "Follow the Plan" Trial hands this plan over as a build-along guide,
    /// so its shape IS the trial: a hut you can walk into, with a roof, in few
    /// enough blocks to finish in one sitting.
    #[test]
    fn the_little_hut_plan_is_a_hut_you_can_walk_into() {
        let p = PlanData::small_hut();
        assert_eq!((p.width, p.depth, p.height), (3, 3, 3));
        assert_eq!(p.develop_state, DevelopState::Developed, "handed over ready to lay");
        assert_eq!(p.kind, PlanKind::Building);

        let at = |rx: u8, ry: u8, rz: u8| {
            p.cells.iter().find(|c| c.rx == rx && c.ry == ry && c.rz == rz).map(|c| c.block_id)
        };
        // A doorway you can actually walk through, both courses high.
        assert_eq!(at(1, 0, 0), None, "the front wall has a doorway");
        assert_eq!(at(1, 1, 0), None, "…two blocks tall");
        // A hollow room, not a solid lump.
        assert_eq!(at(1, 0, 1), None, "the inside is empty");
        assert_eq!(at(1, 1, 1), None);
        // A window in each side wall, and a roof over the lot.
        assert_eq!(at(0, 1, 1), Some(block::GLASS));
        assert_eq!(at(2, 1, 1), Some(block::GLASS));
        for rx in 0..3 {
            for rz in 0..3 {
                assert_eq!(at(rx, 2, rz), Some(block::OAK_PLANKS), "roofed at ({rx}, {rz})");
            }
        }
        assert_eq!(p.cells.len(), 23, "a build-along you can finish in one sitting");
        assert!(!p.derivation_chain.is_empty(), "every handed-over plan carries its provenance");
    }

    /// Module-level helper: lay a blueprint tile at (x,y,z) — a solid DIRT
    /// floor block carrying a BlueprintBlank top-attachment.
    fn lay_tile(w: &mut World, x: i32, y: i32, z: i32) {
        w.set_block(x, y, z, block::DIRT);
        w.set_face_attachment(
            (x, y, z),
            crate::mesh::Face::Top.index(),
            crate::world::FaceAttachment::BlueprintBlank,
        );
    }

    // ─── Task 1.1 — connectivity-flood capture (build-on-paper model) ──

    // connected build over paper → captured
    #[test]
    fn column_capture_grabs_connected_build() {
        let mut w = World::new();
        lay_tile(&mut w, 0, 70, 0); lay_tile(&mut w, 1, 70, 0);
        w.set_block(0, 71, 0, block::STONE);  // wall sitting ON the paper
        w.set_block(0, 72, 0, block::STONE);  // connected upward
        let c = capture(&w, (0, 70, 0), "creative").expect("capture");
        assert_eq!(c.data.cells.len(), 2);
        assert!(c.data.cells.iter().all(|cell| cell.block_id == block::STONE));
    }

    // cave ceiling above an AIR GAP → excluded
    #[test]
    fn column_capture_excludes_ceiling_across_air_gap() {
        let mut w = World::new();
        lay_tile(&mut w, 0, 70, 0);
        w.set_block(0, 71, 0, block::STONE);   // 1-tall pillar on the paper
        w.set_block(0, 74, 0, block::STONE);   // ceiling, 2-block air gap below
        let c = capture(&w, (0, 70, 0), "creative").expect("capture");
        assert_eq!(c.data.cells.len(), 1, "only the connected pillar, not the ceiling");
    }

    // block outside the footprint (no paper under it) → excluded even if adjacent
    #[test]
    fn column_capture_excludes_block_outside_footprint() {
        let mut w = World::new();
        lay_tile(&mut w, 0, 70, 0);
        w.set_block(0, 71, 0, block::STONE);   // on paper
        w.set_block(1, 71, 0, block::STONE);   // hard against it, but (1,_,0) has NO paper
        let c = capture(&w, (0, 70, 0), "creative").expect("capture");
        assert_eq!(c.data.cells.len(), 1, "neighbour wall over non-papered ground excluded");
    }

    // gazebo: open floor (no floor blocks), pillars + roof → captured WITHOUT a filled floor
    #[test]
    fn column_capture_gazebo_open_floor() {
        let mut w = World::new();
        for x in 0..3 { for z in 0..3 { lay_tile(&mut w, x, 70, z); } }
        for &(px, pz) in &[(0i32,0i32),(2,0),(0,2),(2,2)] {
            w.set_block(px, 71, pz, block::OAK_LOG); w.set_block(px, 72, pz, block::OAK_LOG);
        }
        for x in 0..3i32 { for z in 0..3i32 { w.set_block(x, 73, z, block::OAK_PLANKS); } }
        let c = capture(&w, (0, 70, 0), "creative").expect("capture");
        // 4 pillars*2 + 9 roof = 17 cells.
        assert_eq!(c.data.cells.len(), 17);
        // OPEN FLOOR: the bottom layer (ry==0, the cells sitting on the paper) holds
        // ONLY the 4 pillar feet — NOT a filled 9-cell floor.
        assert_eq!(c.data.cells.iter().filter(|cell| cell.ry == 0).count(), 4,
            "open floor: only the 4 pillar feet sit on the paper, no filled floor layer");
    }

    // nothing built on the paper → EmptyVolume
    #[test]
    fn column_capture_empty_volume_refusal() {
        let mut w = World::new();
        lay_tile(&mut w, 0, 70, 0);
        assert_eq!(capture(&w, (0, 70, 0), "creative").unwrap_err(), CaptureRefusal::EmptyVolume);
    }

    // footprint wider than MAX_FOOTPRINT (32) → TooLarge
    #[test]
    fn column_capture_refuses_oversized_footprint() {
        let mut w = World::new();
        for x in 0..=32 { lay_tile(&mut w, x, 70, 0); }   // 33 wide > MAX_FOOTPRINT
        w.set_block(0, 71, 0, block::STONE);
        assert_eq!(capture(&w, (0, 70, 0), "creative").unwrap_err(), CaptureRefusal::TooLarge);
    }

    #[test]
    fn plan_data_bincode_round_trip() {
        let data = PlanData::debug_3x3_stone();
        let bytes = bincode::serialize(&data).unwrap();
        let back: PlanData = bincode::deserialize(&bytes).unwrap();
        assert_eq!(back.version, 1);
        assert_eq!(back.width, 3);
        assert_eq!(back.depth, 3);
        assert_eq!(back.cells.len(), 9);
        assert_eq!(back.derivation_chain.len(), 1);
        assert!(back.is_master);
    }

    #[test]
    fn plan_with_long_chain_round_trips() {
        let mut data = PlanData::debug_3x3_stone();
        let h = content_hash(&data);
        for i in 1..10 {
            data.derivation_chain.push(DerivationLink {
                author_npub: format!("npub-{i}"),
                plan_name: format!("v{i}"),
                license: PlanLicense::Ccbysa,
                captured_at: i as u64,
                plan_hash: h,
            });
        }
        let bytes = bincode::serialize(&data).unwrap();
        let back: PlanData = bincode::deserialize(&bytes).unwrap();
        assert_eq!(back.derivation_chain.len(), 10);
        assert_eq!(back.derivation_chain[9].plan_name, "v9");
    }

    #[test]
    fn content_hash_independent_of_derivation_chain() {
        let mut a = PlanData::debug_3x3_stone();
        let mut b = a.clone();
        b.derivation_chain.push(DerivationLink {
            author_npub: "different".to_string(),
            plan_name: "different".to_string(),
            license: PlanLicense::CC0,
            captured_at: 999,
            plan_hash: [9; 32],
        });
        // Also vary author_npub + license at the top-level — those ARE
        // part of the hash since they identify the plan itself.
        a.author_npub = "x".to_string();
        b.author_npub = "x".to_string();
        assert_eq!(content_hash(&a), content_hash(&b));
    }

    #[test]
    fn content_hash_changes_when_cells_change() {
        let a = PlanData::debug_3x3_stone();
        let mut b = a.clone();
        b.cells[0].block_id = block::DIRT;
        assert_ne!(content_hash(&a), content_hash(&b));
    }

    // ─── C3c-3a — the marker ─────────────────────────────────────────────

    /// The marker covers EVERY field: two Plans that differ only in what the
    /// content hash leaves out (develop state, derivation chain, kind,
    /// authored-in) have different markers; the same Plan cloned has the same.
    #[test]
    fn a_plans_marker_covers_every_field_the_content_hash_leaves_out() {
        let a = PlanData::debug_3x3_stone();
        assert_eq!(marker(&a), marker(&a.clone()), "the same Plan cloned");
        let latent = PlanData { develop_state: DevelopState::Latent { exposure_ticks: 0 }, ..a.clone() };
        let mut chain = a.clone();
        chain.derivation_chain.push(DerivationLink {
            author_npub: String::new(),
            plan_name: "parent".to_string(),
            license: PlanLicense::CC0,
            captured_at: 0,
            plan_hash: [7; 32],
        });
        let art = PlanData { kind: PlanKind::Art, ..a.clone() };
        let creative = PlanData { authored_in: "creative".to_string(), ..a.clone() };
        for (what, b) in [("develop_state", &latent), ("derivation_chain", &chain), ("kind", &art), ("authored_in", &creative)] {
            assert_eq!(content_hash(&a), content_hash(b), "{what}: the content hash leaves it out");
            assert_ne!(marker(&a), marker(b), "{what}: the marker does not");
            assert!(!a.same_plan(b) && !b.same_plan(&a), "{what}: not the same Plan");
        }
        let other_cells = PlanData { cells: a.cells[1..].to_vec(), ..a.clone() };
        assert_ne!(marker(&a), marker(&other_cells));
    }

    /// A marker placeholder answers the marker it stands for (never a hash
    /// of its stub body), carries the develop state, and is the same Plan as
    /// the real one by marker.
    #[test]
    fn a_marker_placeholder_is_the_plan_whose_marker_it_carries() {
        let real = PlanData { develop_state: DevelopState::Latent { exposure_ticks: 0 }, ..PlanData::debug_3x3_stone() };
        let m = marker(&real);
        let p = PlanData::marker_placeholder(m, false);
        assert!(p.marker.is_some() && real.marker.is_none());
        assert_eq!(marker(&p), m);
        assert_eq!(p.develop_state, DevelopState::Latent { exposure_ticks: 0 });
        assert!(p.cells.is_empty(), "body-less");
        assert!(p.same_plan(&real) && real.same_plan(&p));
        assert!(p.same_plan(&p.clone()));
        let other = PlanData::marker_placeholder([1; 32], false);
        assert!(!other.same_plan(&real) && !other.same_plan(&p));
        assert_eq!(
            PlanData::marker_placeholder(m, true).develop_state,
            DevelopState::Developed
        );
    }

    /// The carrier changes no encoding: the marker is `#[serde(skip)]`, so a
    /// placeholder bincodes exactly as the same stub without it, and a real
    /// Plan as it always did — and a placeholder that is bincoded comes back
    /// without its marker (the open question the sidecar lane closes).
    #[test]
    fn the_marker_changes_no_encoding_and_is_lost_through_bincode() {
        let p = PlanData::marker_placeholder([3; 32], true);
        let bare = PlanData { marker: None, ..p.clone() };
        assert_eq!(plan_bytes(&p), plan_bytes(&bare));
        let back: PlanData = bincode::deserialize(&plan_bytes(&p)).unwrap();
        assert_eq!(back.marker, None, "lost through bincode");
        let real = PlanData::debug_3x3_stone();
        let back: PlanData = bincode::deserialize(&plan_bytes(&real)).unwrap();
        assert_eq!(back, real);
    }

    fn build_test_world_with_tiles(positions: &[(i32, i32, i32)]) -> World {
        let mut w = World::new();
        // New model: each tile cell is itself a solid floor block carrying a
        // BlueprintBlank attachment on its TOP face (foundation = the tile cell).
        for &(x, y, z) in positions {
            w.set_block(x, y, z, block::DIRT);
            w.set_face_attachment(
                (x, y, z),
                crate::mesh::Face::Top.index(),
                crate::world::FaceAttachment::BlueprintBlank,
            );
        }
        w
    }

    #[test]
    fn flood_fill_tiles_returns_single_for_isolated_tile() {
        let world = build_test_world_with_tiles(&[(0, 70, 0)]);
        let tiles = flood_fill_tiles(&world, (0, 70, 0));
        assert_eq!(tiles.len(), 1);
    }

    #[test]
    fn flood_fill_tiles_returns_all_connected() {
        let positions: Vec<(i32, i32, i32)> = (0..3).flat_map(|x| (0..3).map(move |z| (x, 70, z))).collect();
        let world = build_test_world_with_tiles(&positions);
        let tiles = flood_fill_tiles(&world, (1, 70, 1));
        assert_eq!(tiles.len(), 9);
    }

    /// C3c-3b — the server's half of a commit: the flood from the stamped
    /// tile finds the capture's paper, takes it (logged), and a second take
    /// over that spot finds none.
    #[test]
    fn take_capture_paper_spends_the_flooded_tiles_once() {
        let positions: Vec<(i32, i32, i32)> = (0..3).flat_map(|x| (0..2).map(move |z| (x, 70, z))).collect();
        let mut world = build_test_world_with_tiles(&positions);
        world.set_face_attachment((9, 70, 9), crate::mesh::Face::Top.index(), crate::world::FaceAttachment::BlueprintBlank);
        world.track_attachment_changes();
        let taken = checked_capture_tiles(&world, (2, 70, 1), |_| true).unwrap();
        remove_capture_paper(&mut world, &taken);
        assert_eq!(taken.len(), 6);
        for p in &positions {
            assert!(world.face_attachment_at(*p, crate::mesh::Face::Top.index()).is_none(), "{p:?} spent");
            assert_ne!(world.get_block(p.0, p.1, p.2), block::AIR, "the floor stays");
        }
        assert!(world.face_attachment_at((9, 70, 9), crate::mesh::Face::Top.index()).is_some(), "unconnected paper stays");
        assert_eq!(world.take_attachment_changes().len(), 6, "each removal logged");
        assert_eq!(checked_capture_tiles(&world, (2, 70, 1), |_| true), Err(CapturePaperRefusal::Empty), "nothing to capture twice");
    }

    #[test]
    fn flood_fill_tiles_does_not_cross_y_levels() {
        // Two clusters of tiles, one at y=70 and one at y=75; they
        // must not merge.
        let mut world = World::new();
        for x in 0..3 {
            for z in 0..3 {
                lay_tile(&mut world, x, 70, z);
                lay_tile(&mut world, x, 75, z);
            }
        }
        let tiles = flood_fill_tiles(&world, (0, 70, 0));
        assert_eq!(tiles.len(), 9, "found {:?}", tiles);
    }

    #[test]
    fn flood_fill_tiles_returns_empty_for_non_tile() {
        let world = World::new();
        let tiles = flood_fill_tiles(&world, (0, 70, 0));
        assert!(tiles.is_empty());
    }


    #[test]
    fn capture_refuses_isolated_non_tile() {
        let world = World::new();
        let res = capture(&world, (0, 70, 0), "survival");
        assert!(matches!(res, Err(CaptureRefusal::Disconnected)));
    }

    #[test]
    fn capture_refuses_empty_volume() {
        // Tile + foundation, but nothing built on top.
        let world = build_test_world_with_tiles(&[(0, 70, 0)]);
        let res = capture(&world, (0, 70, 0), "survival");
        assert!(matches!(res, Err(CaptureRefusal::EmptyVolume)));
    }


    #[test]
    fn capture_captures_simple_pillar() {
        // 2-tile footprint with a 2-block stone pillar sitting directly on
        // one of the paper tiles. New build-on-paper model: block at y=71
        // (base_y+1) is the seed; connected block at y=72 is reached by flood.
        let mut world = World::new();
        lay_tile(&mut world, 0, 70, 0);
        lay_tile(&mut world, 1, 70, 0);
        world.set_block(0, 71, 0, block::STONE);  // sits on tile (0,70,0)
        world.set_block(0, 72, 0, block::STONE);  // connected upward
        let candidate = capture(&world, (0, 70, 0), "survival").expect("capture should succeed");
        assert_eq!(candidate.tile_positions.len(), 2);
        assert!(!candidate.data.cells.is_empty());
        assert!(candidate.data.cells.iter().all(|c| c.block_id == block::STONE));
        assert_eq!(candidate.data.width, 2);
        assert_eq!(candidate.data.depth, 1);
    }

    // ─── Spec 24 2026-05-20 amendment — authored_in + no refund ─────

    #[test]
    fn capture_records_authored_in_from_argument() {
        let mut world = World::new();
        lay_tile(&mut world, 0, 70, 0);
        lay_tile(&mut world, 1, 70, 0);
        world.set_block(0, 71, 0, block::STONE);  // build sits ON the paper

        let surv = capture(&world, (0, 70, 0), "survival").unwrap();
        let creat = capture(&world, (0, 70, 0), "creative").unwrap();
        assert_eq!(surv.data.authored_in, "survival");
        assert_eq!(creat.data.authored_in, "creative");
    }

    #[test]
    fn plan_data_authored_in_round_trips_through_bincode() {
        let mut data = PlanData::debug_3x3_stone();
        data.authored_in = "creative".to_string();
        let bytes = bincode::serialize(&data).unwrap();
        let back: PlanData = bincode::deserialize(&bytes).unwrap();
        assert_eq!(back.authored_in, "creative");
    }

    #[test]
    fn content_hash_independent_of_authored_in() {
        // A survival-authored plan and a creative-authored plan with
        // identical cells must share a content hash — otherwise cross-
        // mode derivation detection (Spec 24 §6 Save-As) breaks.
        let mut a = PlanData::debug_3x3_stone();
        a.authored_in = "survival".to_string();
        let mut b = a.clone();
        b.authored_in = "creative".to_string();
        assert_eq!(content_hash(&a), content_hash(&b));
    }

    #[test]
    fn architect_plaque_data_from_plan_carries_authored_in() {
        let mut data = PlanData::debug_3x3_stone();
        data.authored_in = "creative".to_string();
        let plaque = ArchitectPlaqueData::from_plan(&data);
        assert_eq!(plaque.authored_in, "creative");
        assert_eq!(plaque.chain.len(), data.derivation_chain.len());
    }

    // ─── Spec 24 Phase 5 — commit_capture ────────────────────────────

    fn make_pending(world: &mut World) -> PendingCapture {
        lay_tile(world, 0, 70, 0);
        lay_tile(world, 1, 70, 0);
        world.set_block(0, 71, 0, block::STONE);  // build sits ON the paper
        world.set_block(1, 71, 0, block::STONE);
        let candidate = capture(world, (0, 70, 0), "survival").expect("capture");
        PendingCapture { candidate, parent_match: None, mark_as_derivative: false }
    }

    #[test]
    fn capture_parent_is_the_master_shown_even_with_an_identical_design_hash() {
        let candidate = make_pending(&mut World::new()).candidate;
        let mut master = candidate.data.clone();
        master.name = "Old crossing".into();
        master.derivation_chain = PlanData::debug_3x3_stone().derivation_chain;
        let mut other = master.clone();
        other.derivation_chain[0].plan_name = "Another bridge".into();
        assert_eq!(content_hash(&master), content_hash(&other));
        let stack = |plan: &PlanData| Some(crate::item::ItemStack { item: crate::item::Item::Plan(Box::new(plan.clone())), count: 1 });
        let mut bag = crate::inventory::Inventory::new();
        bag.set_slot(32, stack(&master));
        let mut shown = PendingCapture::begin(candidate, &bag);
        assert_eq!(shown.parent_for_display(&bag).as_deref(), Some("Old crossing"));
        assert!(shown.mark_as_derivative);
        assert_eq!(shown.clone().take_parent(&bag), Some(master.clone()));
        let mut declined = shown.clone();
        declined.mark_as_derivative = false;
        assert!(declined.take_parent(&bag).is_none());

        bag.set_slot(32, stack(&other));
        bag.set_slot(1, stack(&master));
        assert!(shown.clone().take_parent(&bag).is_none(), "a swap on the Confirm frame");
        assert!(shown.parent_for_display(&bag).is_none(), "a swap before the next redraw");
        assert!(!shown.mark_as_derivative);
        bag.set_slot(32, stack(&master));
        assert!(shown.parent_for_display(&bag).is_none());
        assert!(shown.take_parent(&bag).is_none());
    }

    /// Tier 3 S6a (decision 11) — a new capture carries `PlanLicense::default()` whatever the slot last chose:
    /// the naming dialog has no picker any more (two frames of it are drawn here) and nothing reads the slot's
    /// old choice.
    #[test]
    fn a_new_capture_carries_the_default_licence_whatever_the_slot_last_chose() {
        let mut world = World::new();
        let mut slot = crate::player_slot::PlayerSlot::new(0, glam::Vec3::ZERO, 1.0);
        slot.last_chosen_license = Some(PlanLicense::AllRightsReserved);
        let mut pending = make_pending(&mut world);
        assert_eq!(pending.candidate.data.license, PlanLicense::default());
        let ctx = egui::Context::default();
        let viewport = crate::screen::ViewportRect { x: 0, y: 0, width: 1280, height: 720 };
        let registry = crate::block::BlockRegistry::new();
        for _ in 0..2 {
            let _ = ctx.run(egui::RawInput::default(), |ctx| {
                crate::plan_ui::show_capture_dialog(ctx, &viewport, 0, &mut pending, None, None, &registry);
            });
        }
        let result = commit_capture_with_paper(&mut world, &mut slot.inventory, &pending, None, true);
        assert!(result.plan_inserted);
        assert_eq!(result.committed_plan.license, PlanLicense::default());
        assert!(result.committed_plan.derivation_chain.iter().all(|l| l.license == PlanLicense::default()));
    }

    #[test]
    fn commit_capture_consumes_attachments_leaving_floor() {
        let mut world = World::new();
        let pending = make_pending(&mut world);
        let mut inventory = crate::inventory::Inventory::new();
        // Pre-capture: tile cells are solid floor blocks carrying the
        // BlueprintBlank attachment.
        assert_eq!(world.get_block(0, 70, 0), block::DIRT);
        assert_eq!(world.get_block(1, 70, 0), block::DIRT);
        assert!(matches!(
            world.face_attachment_at((0, 70, 0), crate::mesh::Face::Top.index()),
            Some(crate::world::FaceAttachment::BlueprintBlank)
        ));

        let result = commit_capture(&mut world, &mut inventory, &pending, None);

        // Post-capture: the player's FLOOR survives (R3b floor fix) —
        // still DIRT, NOT AIR.
        assert_eq!(world.get_block(0, 70, 0), block::DIRT);
        assert_eq!(world.get_block(1, 70, 0), block::DIRT);
        // ...but the BlueprintBlank attachment is consumed.
        assert_eq!(
            world.face_attachment_at((0, 70, 0), crate::mesh::Face::Top.index()),
            None
        );
        assert_eq!(
            world.face_attachment_at((1, 70, 0), crate::mesh::Face::Top.index()),
            None
        );
        // tile_positions reports both affected tiles (attachment consumed).
        assert_eq!(result.tile_positions.len(), 2);
        // No refund — inventory has zero BLUEPRINT_PAPER blocks.
        let tile_count: u32 = (0..36)
            .filter_map(|i| inventory.slot(i))
            .filter(|s| matches!(s.item, crate::item::Item::Block(b) if b == block::BLUEPRINT_PAPER))
            .map(|s| s.count as u32)
            .sum();
        assert_eq!(tile_count, 0, "paper-locked-in rule: tiles must not be refunded");
        // Plan was inserted.
        assert!(result.plan_inserted);
    }

    #[test]
    fn commit_capture_inserts_plan_into_inventory() {
        let mut world = World::new();
        let pending = make_pending(&mut world);
        let mut inventory = crate::inventory::Inventory::new();
        let result = commit_capture(&mut world, &mut inventory, &pending, None);

        let plan_slot = (0..36)
            .filter_map(|i| inventory.slot(i))
            .find(|s| matches!(s.item, crate::item::Item::Plan(_)))
            .expect("Item::Plan must be in inventory after commit");
        if let crate::item::Item::Plan(pd) = &plan_slot.item {
            assert_eq!(pd.name, result.committed_plan.name);
            // The new derivation link was pushed.
            assert_eq!(pd.derivation_chain.len(), 1);
            assert_eq!(pd.derivation_chain[0].plan_name, pd.name);
        } else {
            panic!("slot must be Item::Plan");
        }
    }

    #[test]
    fn commit_capture_prepends_parent_chain_when_mark_as_derivative() {
        let mut world = World::new();
        let mut pending = make_pending(&mut world);
        pending.mark_as_derivative = true;

        // Parent has two chain links — when derivative is committed,
        // the new plan should have 3 chain entries.
        let mut parent = PlanData::debug_3x3_stone();
        parent.derivation_chain.push(DerivationLink {
            author_npub: "ancestor".to_string(),
            plan_name: "Original Hut".to_string(),
            license: PlanLicense::Ccbysa,
            captured_at: 100,
            plan_hash: [1; 32],
        });
        // parent.derivation_chain now has 2 entries (debug_3x3_stone's
        // self-entry + the ancestor we just pushed).
        assert_eq!(parent.derivation_chain.len(), 2);

        let mut inventory = crate::inventory::Inventory::new();
        let result = commit_capture(&mut world, &mut inventory, &pending, Some(&parent));
        assert_eq!(
            result.committed_plan.derivation_chain.len(),
            3,
            "parent chain prepended + new self-entry pushed"
        );
        // Verify ancestor link still present.
        assert!(result
            .committed_plan
            .derivation_chain
            .iter()
            .any(|l| l.plan_name == "Original Hut"));
    }

    #[test]
    fn commit_capture_ignores_parent_when_mark_as_derivative_is_false() {
        let mut world = World::new();
        let mut pending = make_pending(&mut world);
        pending.mark_as_derivative = false;
        let parent = PlanData::debug_3x3_stone();
        let mut inventory = crate::inventory::Inventory::new();
        let result = commit_capture(&mut world, &mut inventory, &pending, Some(&parent));
        // Despite parent being available, chain is just the new self-entry.
        assert_eq!(result.committed_plan.derivation_chain.len(), 1);
    }

    #[test]
    fn commit_capture_reports_full_inventory_via_plan_inserted_false() {
        let mut world = World::new();
        let pending = make_pending(&mut world);
        let mut inventory = crate::inventory::Inventory::new();
        // Pack inventory full so add_item fails on the plan.
        for i in 0..36 {
            inventory.set_slot(
                i,
                Some(crate::item::ItemStack::new_block(block::STONE, 64)),
            );
        }
        let result = commit_capture(&mut world, &mut inventory, &pending, None);
        assert!(!result.plan_inserted);
        assert!(result.tile_positions.is_empty());
        let top = crate::mesh::Face::Top.index();
        for &pos in &pending.candidate.tile_positions {
            assert_eq!(world.get_block(pos.0, pos.1, pos.2), block::DIRT);
            assert!(matches!(world.face_attachment_at(pos, top), Some(crate::world::FaceAttachment::BlueprintBlank)));
        }
        inventory.set_slot(35, None);
        let candidate = capture(&world, (0, 70, 0), "survival").expect("paper can still be stamped");
        let retry = PendingCapture { candidate, ..pending };
        let saved = commit_capture(&mut world, &mut inventory, &retry, None);
        assert!(saved.plan_inserted);
        assert_eq!(saved.tile_positions.len(), 2);
        for &pos in &saved.tile_positions {
            assert_eq!(world.face_attachment_at(pos, top), None);
            assert_eq!(world.get_block(pos.0, pos.1, pos.2), block::DIRT);
        }
        assert_eq!(inventory.slot(35).unwrap().item, crate::item::Item::Plan(Box::new(saved.committed_plan)));
        assert!(capture(&world, (0, 70, 0), "survival").is_err());
    }

    // ─── Spec 24 Phase 9 — placement validation ──────────────────────

    fn plain_3x3_plan() -> PlanData {
        let mut data = PlanData::debug_3x3_stone();
        data.cells = (0..3u8)
            .flat_map(|rx| (0..3u8).map(move |rz| CapturedCell { rx, ry: 0, rz, block_id: block::STONE, meta: 0 }))
            .collect();
        data.width = 3;
        data.depth = 3;
        data.height = 1;
        data
    }

    fn world_with_solid_floor(min: (i32, i32, i32), max: (i32, i32, i32)) -> World {
        let mut w = World::new();
        for x in min.0..=max.0 {
            for z in min.2..=max.2 {
                w.set_block(x, min.1, z, block::DIRT);
            }
        }
        w
    }

    #[test]
    fn validate_placement_returns_valid_for_flat_clear_site() {
        let reg = crate::block::BlockRegistry::new();
        let world = world_with_solid_floor((0, 60, 0), (3, 60, 3));
        let plan = plain_3x3_plan();
        let check = validate_placement(&world, &reg, &plan, (0, 60, 0), 0, &[]);
        assert_eq!(check, PlacementCheck::Valid);
    }

    #[test]
    fn validate_placement_refuses_non_flat_foundation() {
        let reg = crate::block::BlockRegistry::new();
        let mut world = world_with_solid_floor((0, 60, 0), (3, 60, 3));
        // Punch a hole under one of the plan cells.
        world.set_block(1, 60, 1, block::AIR);
        let plan = plain_3x3_plan();
        let check = validate_placement(&world, &reg, &plan, (0, 60, 0), 0, &[]);
        assert_eq!(check, PlacementCheck::NotFlat);
    }

    #[test]
    fn validate_placement_refuses_occupied_volume() {
        let reg = crate::block::BlockRegistry::new();
        let mut world = world_with_solid_floor((0, 60, 0), (3, 60, 3));
        // Place an obstruction inside the build volume (y=61 = anchor+1).
        world.set_block(1, 61, 1, block::OAK_LOG);
        let plan = plain_3x3_plan();
        let check = validate_placement(&world, &reg, &plan, (0, 60, 0), 0, &[]);
        assert_eq!(check, PlacementCheck::VolumeOccupied);
    }

    #[test]
    fn validate_placement_refuses_player_inside() {
        let reg = crate::block::BlockRegistry::new();
        let world = world_with_solid_floor((0, 60, 0), (3, 60, 3));
        let plan = plain_3x3_plan();
        // Player standing at (1, 61, 1) — middle of build site.
        let check = validate_placement(&world, &reg, &plan, (0, 60, 0), 0, &[(1, 61, 1)]);
        assert_eq!(check, PlacementCheck::PlayerInside);
    }

    #[test]
    fn validate_placement_returns_valid_when_player_far_away() {
        let reg = crate::block::BlockRegistry::new();
        let world = world_with_solid_floor((0, 60, 0), (3, 60, 3));
        let plan = plain_3x3_plan();
        let check = validate_placement(&world, &reg, &plan, (0, 60, 0), 0, &[(100, 60, 100)]);
        assert_eq!(check, PlacementCheck::Valid);
    }

    #[test]
    fn validate_placement_refuses_unloaded_chunk() {
        let reg = crate::block::BlockRegistry::new();
        // Empty world — no chunks. validate_placement at anchor (0,60,0)
        // will check (0..1, 3..4, 0..1) for chunk presence — none of which
        // exist.
        let world = World::new();
        let plan = plain_3x3_plan();
        let check = validate_placement(&world, &reg, &plan, (0, 60, 0), 0, &[]);
        assert_eq!(check, PlacementCheck::ChunksMissing);
    }

    /// Device check 2026-12-11: a flat pad high up (y=95) refused a tall Plan as "unloaded chunks",
    /// because the open air above it (section 6) is never stored. Air over a loaded column is loaded.
    #[test]
    fn validate_placement_takes_unstored_air_above_a_loaded_column_as_loaded() {
        let reg = crate::block::BlockRegistry::new();
        let world = world_with_solid_floor((0, 95, 0), (3, 95, 3));
        assert!(world.get_chunk(0, 6, 0).is_none(), "nothing stores the air above the pad");
        let mut plan = plain_3x3_plan();
        plan.height = 10;
        assert_eq!(validate_placement(&world, &reg, &plan, (0, 95, 0), 0, &[]), PlacementCheck::Valid);
        // A column nobody loaded still refuses, and so does a site over the world's top.
        assert_eq!(validate_placement(&world, &reg, &plan, (64, 95, 64), 0, &[]), PlacementCheck::ChunksMissing);
        let top = crate::world::WORLD_HEIGHT - 1;
        let world = world_with_solid_floor((0, top - 4, 0), (3, top - 4, 3));
        assert_eq!(validate_placement(&world, &reg, &plan, (0, top - 4, 0), 0, &[]), PlacementCheck::ChunksMissing);
    }

    #[test]
    fn placement_check_messages_are_non_empty_for_all_refusals() {
        for c in [
            PlacementCheck::NotFlat,
            PlacementCheck::VolumeOccupied,
            PlacementCheck::PlayerInside,
            PlacementCheck::ChunksMissing,
            PlacementCheck::BuildUnderway,
        ] {
            assert!(!placement_check_message(c).is_empty());
        }
        assert_eq!(placement_check_message(PlacementCheck::Valid), "");
    }

    // ─── Task 17 — blocked-placement toast rate-limit ───────────────

    #[test]
    fn toast_fires_on_first_blocked_frame_with_no_attempt() {
        // Reason "changed" from None (nothing shown yet) — fires even
        // without a click, so scrubbing the ghost tells you why.
        let (shown, state) = placement_toast_decision(
            PlacementCheck::NotFlat,
            false,
            GhostToastState::default(),
        );
        assert_eq!(shown, Some(PlacementCheck::NotFlat));
        assert_eq!(state.last_shown, Some(PlacementCheck::NotFlat));
    }

    #[test]
    fn toast_does_not_repeat_every_frame_for_the_same_reason() {
        let (_, state) = placement_toast_decision(
            PlacementCheck::NotFlat,
            false,
            GhostToastState::default(),
        );
        // Same reason, no new attempt, many subsequent frames — silent.
        let mut state = state;
        for _ in 0..10 {
            let (shown, next) = placement_toast_decision(PlacementCheck::NotFlat, false, state);
            assert_eq!(shown, None, "must not spam every frame while the reason is unchanged");
            state = next;
        }
    }

    #[test]
    fn toast_refires_when_the_reason_changes() {
        let (_, state) = placement_toast_decision(
            PlacementCheck::NotFlat,
            false,
            GhostToastState::default(),
        );
        let (shown, _) = placement_toast_decision(PlacementCheck::VolumeOccupied, false, state);
        assert_eq!(shown, Some(PlacementCheck::VolumeOccupied));
    }

    #[test]
    fn toast_refires_on_explicit_attempt_even_for_the_same_reason() {
        let (_, state) = placement_toast_decision(
            PlacementCheck::NotFlat,
            false,
            GhostToastState::default(),
        );
        // Same reason as already shown, but the player explicitly tried
        // to place (rising edge) — re-explain why.
        let (shown, _) = placement_toast_decision(PlacementCheck::NotFlat, true, state);
        assert_eq!(shown, Some(PlacementCheck::NotFlat));
    }

    #[test]
    fn toast_attempt_is_edge_triggered_not_level_triggered() {
        // A held mouse button (attempt_down true for many consecutive
        // frames) must only fire once, on the rising edge — otherwise a
        // held click while blocked would spam a toast every tick.
        let (shown1, state) = placement_toast_decision(
            PlacementCheck::VolumeOccupied,
            true,
            GhostToastState::default(),
        );
        assert_eq!(shown1, Some(PlacementCheck::VolumeOccupied));
        let (shown2, state) = placement_toast_decision(PlacementCheck::VolumeOccupied, true, state);
        assert_eq!(shown2, None, "held button must not retrigger every frame");
        let (shown3, _) = placement_toast_decision(PlacementCheck::VolumeOccupied, true, state);
        assert_eq!(shown3, None);
    }

    #[test]
    fn toast_state_resets_when_placement_becomes_valid() {
        let (_, state) = placement_toast_decision(
            PlacementCheck::NotFlat,
            false,
            GhostToastState::default(),
        );
        let (shown, reset_state) = placement_toast_decision(PlacementCheck::Valid, false, state);
        assert_eq!(shown, None);
        assert_eq!(reset_state, GhostToastState::default());
        // Blocked again for the SAME reason as before the reset — should
        // fire again (not suppressed as "unchanged"), since Valid cleared it.
        let (shown_again, _) = placement_toast_decision(PlacementCheck::NotFlat, false, reset_state);
        assert_eq!(shown_again, Some(PlacementCheck::NotFlat));
    }

    // ─── Spec 24 Phase 11 — mode-aware material lock ────────────────

    fn inv_with_blocks(pairs: &[(BlockId, u32)]) -> crate::inventory::Inventory {
        let mut inv = crate::inventory::Inventory::new();
        for &(bid, n) in pairs {
            let mut remaining = n;
            while remaining > 0 {
                let take = remaining.min(64) as u8;
                let _ = inv.add_item(crate::item::ItemStack::new_block(bid, take));
                remaining -= take as u32;
            }
        }
        inv
    }

    #[test]
    fn lock_materials_for_mode_returns_empty_in_creative_without_touching_inventory() {
        let plan = PlanData::debug_3x3_stone();
        let mut inv = crate::inventory::Inventory::new();
        // Empty inventory — survival would fail; creative succeeds with no lock.
        let locked = lock_materials_for_mode("creative", &cell_block_counts(&plan.cells), &mut inv).unwrap();
        assert!(locked.is_empty());
        // Inventory wasn't touched.
        assert!(inv.slot(0).is_none());
    }

    #[test]
    fn lock_materials_for_mode_decrements_inventory_in_survival() {
        let plan = PlanData::debug_3x3_stone();
        let mut inv = inv_with_blocks(&[(block::STONE, 12)]);
        let locked = lock_materials_for_mode("survival", &cell_block_counts(&plan.cells), &mut inv).unwrap();
        // Snapshot has 9 stone (the plan's requirement).
        assert_eq!(locked.len(), 1);
        assert!(matches!(locked[0].item, crate::item::Item::Block(b) if b == block::STONE));
        assert_eq!(locked[0].count, 9);
        // Inventory has 3 stone remaining (12 - 9).
        let remaining: u32 = (0..36)
            .filter_map(|i| inv.slot(i))
            .filter_map(|s| match s.item {
                crate::item::Item::Block(b) if b == block::STONE => Some(s.count as u32),
                _ => None,
            })
            .sum();
        assert_eq!(remaining, 3);
    }

    #[test]
    fn lock_materials_for_mode_refuses_when_survival_inventory_short() {
        let plan = PlanData::debug_3x3_stone();
        let mut inv = inv_with_blocks(&[(block::STONE, 5)]);
        let res = lock_materials_for_mode("survival", &cell_block_counts(&plan.cells), &mut inv);
        assert!(matches!(
            res,
            Err(BuildStartError::MissingMaterials(b, needed, owned))
                if b == block::STONE && needed == 9 && owned == 5
        ));
        // Inventory unchanged.
        let remaining: u32 = (0..36)
            .filter_map(|i| inv.slot(i))
            .filter_map(|s| match s.item {
                crate::item::Item::Block(b) if b == block::STONE => Some(s.count as u32),
                _ => None,
            })
            .sum();
        assert_eq!(remaining, 5, "no partial decrement on failure");
    }

    fn world_with_3x3_solid_at(min: (i32, i32, i32), max: (i32, i32, i32)) -> World {
        let mut w = World::new();
        for x in min.0..=max.0 {
            for z in min.2..=max.2 {
                w.set_block(x, min.1, z, block::DIRT);
            }
        }
        w
    }

    #[test]
    fn start_build_in_survival_creates_anchor_with_locked_materials() {
        let reg = crate::block::BlockRegistry::new();
        let mut world = world_with_3x3_solid_at((0, 60, 0), (2, 60, 2));
        let mut plan = PlanData::debug_3x3_stone();
        plan.width = 3;
        plan.depth = 3;
        let mut inv = inv_with_blocks(&[(block::STONE, 20)]);
        let res = start_build(
            &mut world,
            &reg,
            "survival",
            plan,
            0,
            (0, 60, 0),
            &mut inv,
            &[(100, 100, 100)], // player not in build site
        );
        assert!(res.is_ok());
        let anchor = world.construction_anchors.get(&(0, 60, 0)).unwrap();
        assert!(!anchor.is_creative_build);
        assert_eq!(anchor.locked_materials.len(), 1);
        assert_eq!(anchor.locked_materials[0].count, 9);
    }

    #[test]
    fn start_build_in_creative_creates_anchor_without_locking_inventory() {
        let reg = crate::block::BlockRegistry::new();
        let mut world = world_with_3x3_solid_at((0, 60, 0), (2, 60, 2));
        let mut plan = PlanData::debug_3x3_stone();
        plan.width = 3;
        plan.depth = 3;
        let mut inv = crate::inventory::Inventory::new(); // empty
        let res = start_build(
            &mut world,
            &reg,
            "creative",
            plan,
            0,
            (0, 60, 0),
            &mut inv,
            &[(100, 100, 100)],
        );
        assert!(res.is_ok());
        let anchor = world.construction_anchors.get(&(0, 60, 0)).unwrap();
        assert!(anchor.is_creative_build);
        assert!(anchor.locked_materials.is_empty());
    }

    #[test]
    fn build_stamped_blocks_are_flagged_player_placed() {
        // Spec 06 §2.2 — the auto-builder stamps a player's plan into the
        // world; those blocks are player-placed, so mining the built structure
        // earns no proof-of-play work (closes the build->mine farming loop).
        let reg = crate::block::BlockRegistry::new();
        let mut world = world_with_3x3_solid_at((0, 60, 0), (2, 60, 2));
        let mut plan = PlanData::debug_3x3_stone();
        plan.width = 3;
        plan.depth = 3;
        let mut inv = inv_with_blocks(&[(block::STONE, 20)]);
        start_build(
            &mut world,
            &reg,
            "survival",
            plan,
            0,
            (0, 60, 0),
            &mut inv,
            &[(100, 100, 100)],
        )
        .unwrap();

        // Drive the builder to completion, collecting every stamped cell.
        let mut built = Vec::new();
        for _ in 0..200 {
            built.extend(tick_build(&mut world, (0, 60, 0)));
        }
        assert!(!built.is_empty(), "builder must place at least one block");
        for (x, y, z, _b) in &built {
            assert!(
                world.is_placed(*x, *y, *z),
                "built block at ({x},{y},{z}) must be flagged player-placed"
            );
        }
    }

    #[test]
    fn start_build_refuses_on_placement_failure() {
        let reg = crate::block::BlockRegistry::new();
        let mut world = World::new(); // no chunks
        let mut plan = PlanData::debug_3x3_stone();
        plan.width = 3;
        plan.depth = 3;
        let mut inv = inv_with_blocks(&[(block::STONE, 20)]);
        let res = start_build(
            &mut world,
            &reg,
            "survival",
            plan,
            0,
            (0, 60, 0),
            &mut inv,
            &[],
        );
        assert!(matches!(res, Err(BuildStartError::Placement(_))));
        // Inventory unchanged — start_build only locks AFTER placement passes.
        let remaining: u32 = (0..36)
            .filter_map(|i| inv.slot(i))
            .filter_map(|s| match s.item {
                crate::item::Item::Block(b) if b == block::STONE => Some(s.count as u32),
                _ => None,
            })
            .sum();
        assert_eq!(remaining, 20);
    }

    #[test]
    fn tick_build_consumes_locked_materials_in_survival() {
        let reg = crate::block::BlockRegistry::new();
        let mut world = world_with_3x3_solid_at((0, 60, 0), (2, 60, 2));
        let mut plan = PlanData::debug_3x3_stone();
        plan.width = 3;
        plan.depth = 3;
        let mut inv = inv_with_blocks(&[(block::STONE, 9)]);
        start_build(&mut world, &reg, "survival", plan, 0, (0, 60, 0), &mut inv, &[(100, 100, 100)]).unwrap();
        // Tick once — 2 blocks placed.
        let placed = tick_build(&mut world, (0, 60, 0));
        assert_eq!(placed.len(), 2);
        let anchor = world.construction_anchors.get(&(0, 60, 0)).unwrap();
        assert_eq!(anchor.locked_materials[0].count, 7, "2 stone consumed");
    }

    #[test]
    fn tick_build_skips_material_consumption_in_creative() {
        let reg = crate::block::BlockRegistry::new();
        let mut world = world_with_3x3_solid_at((0, 60, 0), (2, 60, 2));
        let mut plan = PlanData::debug_3x3_stone();
        plan.width = 3;
        plan.depth = 3;
        let mut inv = crate::inventory::Inventory::new();
        start_build(&mut world, &reg, "creative", plan, 0, (0, 60, 0), &mut inv, &[(100, 100, 100)]).unwrap();
        let placed = tick_build(&mut world, (0, 60, 0));
        assert_eq!(placed.len(), 2);
        let anchor = world.construction_anchors.get(&(0, 60, 0)).unwrap();
        // locked_materials stays empty; build progresses normally.
        assert!(anchor.locked_materials.is_empty());
    }

    #[test]
    fn tick_build_completes_after_ceil_n_over_2_ticks() {
        let reg = crate::block::BlockRegistry::new();
        let mut world = world_with_3x3_solid_at((0, 60, 0), (2, 60, 2));
        let mut plan = PlanData::debug_3x3_stone();
        plan.width = 3;
        plan.depth = 3;
        let mut inv = inv_with_blocks(&[(block::STONE, 9)]);
        start_build(&mut world, &reg, "survival", plan, 0, (0, 60, 0), &mut inv, &[(100, 100, 100)]).unwrap();
        // 9 cells / 2 per tick = 5 ticks (last tick places 1).
        for _ in 0..5 {
            tick_build(&mut world, (0, 60, 0));
        }
        assert!(build_is_complete(&world, (0, 60, 0)));
    }

    #[test]
    fn cancel_build_refunds_remaining_locked_materials_in_survival() {
        let reg = crate::block::BlockRegistry::new();
        let mut world = world_with_3x3_solid_at((0, 60, 0), (2, 60, 2));
        let mut plan = PlanData::debug_3x3_stone();
        plan.width = 3;
        plan.depth = 3;
        let mut inv = inv_with_blocks(&[(block::STONE, 9)]);
        start_build(&mut world, &reg, "survival", plan, 0, (0, 60, 0), &mut inv, &[(100, 100, 100)]).unwrap();
        tick_build(&mut world, (0, 60, 0)); // 2 placed, 7 remain locked
        assert!(cancel_build(&mut world, (0, 60, 0), &mut inv).is_empty());
        // Anchor gone.
        assert!(world.construction_anchors.get(&(0, 60, 0)).is_none());
        // 7 stone refunded.
        let remaining: u32 = (0..36)
            .filter_map(|i| inv.slot(i))
            .filter_map(|s| match s.item {
                crate::item::Item::Block(b) if b == block::STONE => Some(s.count as u32),
                _ => None,
            })
            .sum();
        assert_eq!(remaining, 7);
    }

    #[test]
    fn short_npub_truncates_by_chars_not_bytes() {
        assert_eq!(short_npub("npub1qqqqqqqqqq", 12), "npub1qqqqqqq");
        // A mixed-width string where byte 12 falls mid-char: the old
        // `&s[..s.len().min(12)]` byte-slice panicked here; chars().take is safe.
        let mixed = format!("{}{}", "a".repeat(5), "あ".repeat(10)); // 5 + 30 bytes
        let out = short_npub(&mixed, 12);
        assert_eq!(out.chars().count(), 12, "12 chars kept, no mid-char panic");
    }

    #[test]
    fn lock_materials_does_not_truncate_count_above_255() {
        // A survival plan needing 300 of one block must lock all 300. The old
        // `needed as u8` truncated to 300 % 256 = 44, so a cancel under-refunded
        // by 256 (engine audit 2026-06-04, A: plan material loss).
        let cells: Vec<CapturedCell> = (0..300u32)
            .map(|i| cell((i % 16) as u8, (i / 16) as u8, 0, block::STONE))
            .collect();
        let mut inv = crate::inventory::Inventory::new();
        for s in 0..5 {
            inv.set_slot(s, Some(crate::item::ItemStack::new_block(block::STONE, 60))); // 5×60 = 300
        }
        let locked = lock_materials_for_mode("survival", &cell_block_counts(&cells), &mut inv).unwrap();
        let total: u32 = locked.iter().map(|s| s.count as u32).sum();
        assert_eq!(total, 300, "all 300 locked, not truncated to 44");
        let left: u32 = inv.slots_iter().flatten()
            .filter(|s| matches!(s.item, crate::item::Item::Block(b) if b == block::STONE))
            .map(|s| s.count as u32).sum();
        assert_eq!(left, 0, "all 300 consumed from the inventory");
    }

    /// Living world S1 — a Plan that skips a Commons Stone cell (a Plot stands
    /// there) must not eat the stone: the locked item comes back with the
    /// build's leftovers and lands on the ground at the anchor.
    #[test]
    fn a_skipped_commons_stone_is_returned_with_the_leftovers() {
        let reg = crate::block::BlockRegistry::new();
        let mut world = world_with_3x3_solid_at((0, 60, 0), (2, 60, 2));
        let mut plan = PlanData::debug_3x3_stone();
        plan.cells[0].block_id = block::COMMONS_STONE;
        plan.cells[8].block_id = block::COMMONS_STONE;
        // Someone's Plot covers the whole build site.
        world.plots.push(crate::plot::PlotData::from_marker(
            crate::plot::PlotOwner::Npub("npub1someoneelse".into()),
            1,
            60,
            1,
        ));
        let mut inv = inv_with_blocks(&[(block::STONE, 7), (block::COMMONS_STONE, 2)]);
        start_build(&mut world, &reg, "survival", plan, 0, (0, 60, 0), &mut inv, &[(100, 100, 100)]).unwrap();
        assert_eq!(world.construction_anchors[&(0, 60, 0)].locked_materials.len(), 2);
        for _ in 0..10 {
            tick_build(&mut world, (0, 60, 0));
        }
        assert!(build_is_complete(&world, (0, 60, 0)));
        // The two claim cells were skipped: still air, their items still locked.
        let anchor = &world.construction_anchors[&(0, 60, 0)];
        let locked_stone: u8 = anchor
            .locked_materials
            .iter()
            .filter(|s| matches!(s.item, crate::item::Item::Block(b) if b == block::COMMONS_STONE))
            .map(|s| s.count)
            .sum();
        assert_eq!(locked_stone, 2);
        let done = complete_build(&mut world, (0, 60, 0)).expect("the plaque is placed");
        assert_eq!(
            done.leftovers,
            vec![crate::item::ItemStack::new_block(block::COMMONS_STONE, 2)],
            "the two skipped stones are handed back, nothing else"
        );
        // And they land on the ground just outside the corner, as real items.
        let mut ecs = hecs::World::new();
        spill_leftovers(&mut ecs, (0, 60, 0), done.leftovers);
        let items: Vec<_> = ecs
            .query::<(&crate::entity::Position, &crate::entity::ItemEntity)>()
            .iter()
            .map(|(_, (pos, it))| (pos.0, it.stack.clone()))
            .collect();
        assert_eq!(items.len(), 1);
        assert!(matches!(items[0].1.item, crate::item::Item::Block(b) if b == block::COMMONS_STONE));
        assert_eq!(items[0].1.count, 2);
        assert!(items[0].0.x < 0.0 && items[0].0.z < 0.0, "one block outside the build's corner: {:?}", items[0].0);
    }

    /// Times the 3 x 3 stone design was built in `world`.
    fn built_count(world: &World) -> u32 {
        world.plan_builds.counts(&crate::plan_builds::build_key(&PlanData::debug_3x3_stone())).built
    }

    /// Run a 3 x 3 stone survival build at the origin for `starter` with `plot`
    /// standing over the site; returns the finished world and what came back.
    fn build_under_a_plot(starter: Option<crate::authorship::AuthorKey>, plot: Option<crate::plot::PlotOwner>) -> (World, CompletedBuild) {
        let reg = crate::block::BlockRegistry::new();
        let mut world = world_with_3x3_solid_at((0, 60, 0), (2, 60, 2));
        if let Some(owner) = plot {
            world.plots.push(crate::plot::PlotData::from_marker(owner, 1, 60, 1));
        }
        let mut inv = inv_with_blocks(&[(block::STONE, 9)]);
        start_build(&mut world, &reg, "survival", PlanData::debug_3x3_stone(), 0, (0, 60, 0), &mut inv, &[(100, 100, 100)]).unwrap();
        world.authors.set_starter((0, 60, 0), starter.as_ref());
        for _ in 0..10 {
            tick_build(&mut world, (0, 60, 0));
        }
        let done = complete_build(&mut world, (0, 60, 0)).expect("the plaque is placed");
        (world, done)
    }

    #[test]
    fn a_plan_builds_nothing_inside_another_seats_plot_and_the_items_come_back() {
        use crate::authorship::AuthorKey;
        let (world, done) = build_under_a_plot(Some(AuthorKey::Local(1)), Some(crate::plot::PlotOwner::LocalPlayer(0)));
        assert_eq!(world.get_block(0, 61, 0), block::AIR, "nothing stamped in seat 0's Plot");
        assert_eq!(done.plaque, None, "and no plaque over the Plot's owner's cell");
        assert_eq!(world.get_block(1, 61, 1), block::AIR);
        assert_eq!(built_count(&world), 0, "a build that placed nothing counts for nothing");
        assert_eq!(done.leftovers, vec![crate::item::ItemStack::new_block(block::STONE, 9)], "all nine come back");
        // The Plot's own seat builds there as it always did.
        let (world, done) = build_under_a_plot(Some(AuthorKey::Local(0)), Some(crate::plot::PlotOwner::LocalPlayer(0)));
        assert_eq!(world.get_block(0, 61, 0), block::STONE);
        assert!(done.leftovers.is_empty());
        assert_eq!(done.plaque, Some((1, 61, 1)), "the Plot's own seat gets its plaque");
        assert_eq!(built_count(&world), 1);
    }

    #[test]
    fn a_seats_plan_builds_nothing_inside_a_joiners_plot_and_the_joiners_own_plan_may() {
        use crate::authorship::AuthorKey;
        let joiner = || crate::plot::PlotOwner::Npub("npub1joiner".into());
        let (world, done) = build_under_a_plot(Some(AuthorKey::Local(0)), Some(joiner()));
        assert_eq!(world.get_block(0, 61, 0), block::AIR);
        assert_eq!(done.leftovers.len(), 1);
        assert_eq!(done.leftovers[0].count, 9);
        assert_eq!(done.plaque, None, "no plaque over the joiner's Plot");
        assert_eq!(world.get_block(1, 61, 1), block::AIR, "the joiner's cell is not overwritten");
        // Another joiner is as foreign as a seat.
        let (world, _) = build_under_a_plot(Some(AuthorKey::Npub("npub1other".into())), Some(joiner()));
        assert_eq!(world.get_block(0, 61, 0), block::AIR);
        // The owner's own build is whole.
        let (world, done) = build_under_a_plot(Some(AuthorKey::Npub("npub1joiner".into())), Some(joiner()));
        assert_eq!(world.get_block(0, 61, 0), block::STONE);
        assert!(done.leftovers.is_empty());
    }

    #[test]
    fn a_build_with_no_known_starter_keeps_the_old_behaviour_inside_a_plot() {
        let (world, done) = build_under_a_plot(None, Some(crate::plot::PlotOwner::Npub("npub1joiner".into())));
        assert_eq!(world.get_block(0, 61, 0), block::STONE, "no starter, no Plot gate (noted limit)");
        assert!(done.leftovers.is_empty());
    }

    #[test]
    fn a_clean_survival_build_leaves_nothing_and_spills_nothing() {
        let reg = crate::block::BlockRegistry::new();
        let mut world = world_with_3x3_solid_at((0, 60, 0), (2, 60, 2));
        let mut inv = inv_with_blocks(&[(block::STONE, 9)]);
        start_build(&mut world, &reg, "survival", PlanData::debug_3x3_stone(), 0, (0, 60, 0), &mut inv, &[(100, 100, 100)]).unwrap();
        for _ in 0..10 {
            tick_build(&mut world, (0, 60, 0));
        }
        let done = complete_build(&mut world, (0, 60, 0)).unwrap();
        assert!(done.leftovers.is_empty());
        let mut ecs = hecs::World::new();
        spill_leftovers(&mut ecs, (0, 60, 0), done.leftovers);
        assert_eq!(ecs.len(), 0);
    }

    #[test]
    fn leftovers_over_a_stack_limit_spill_as_several_stacks() {
        let mut ecs = hecs::World::new();
        let big = crate::item::ItemStack { item: crate::item::Item::Block(block::STONE), count: 150 };
        spill_leftovers(&mut ecs, (0, 60, 0), vec![big]);
        let mut counts: Vec<u8> = ecs.query::<&crate::entity::ItemEntity>().iter().map(|(_, i)| i.stack.count).collect();
        counts.sort();
        assert_eq!(counts, vec![22, 64, 64]);
    }

    #[test]
    fn complete_build_places_plaque_at_centre_with_authored_in() {
        let reg = crate::block::BlockRegistry::new();
        let mut world = world_with_3x3_solid_at((0, 60, 0), (2, 60, 2));
        let mut plan = PlanData::debug_3x3_stone();
        plan.width = 3;
        plan.depth = 3;
        plan.authored_in = "creative".to_string();
        let mut inv = inv_with_blocks(&[(block::STONE, 9)]);
        start_build(&mut world, &reg, "creative", plan, 0, (0, 60, 0), &mut inv, &[(100, 100, 100)]).unwrap();
        // Run all ticks.
        for _ in 0..5 {
            tick_build(&mut world, (0, 60, 0));
        }
        let done = complete_build(&mut world, (0, 60, 0)).expect("plaque placed");
        assert!(done.leftovers.is_empty(), "nothing was skipped, nothing is left");
        let plaque_pos = done.plaque.expect("a plaque");
        // 3×3 footprint → centre = (anchor.x + 1, anchor.y + 1, anchor.z + 1) = (1, 61, 1).
        assert_eq!(plaque_pos, (1, 61, 1));
        assert_eq!(world.get_block(1, 61, 1), block::ARCHITECT_PLAQUE);
        let plaque_data = world.architect_plaques.get(&plaque_pos).unwrap();
        assert_eq!(plaque_data.authored_in, "creative");
        assert!(!plaque_data.chain.is_empty());
    }

    #[test]
    fn architect_plaque_data_bincode_round_trips() {
        let plaque = ArchitectPlaqueData {
            mark: None,
            chain: vec![DerivationLink {
                author_npub: "abc".to_string(),
                plan_name: "Tavern".to_string(),
                license: PlanLicense::Ccbysa,
                captured_at: 42,
                plan_hash: [7; 32],
            }],
            authored_in: "creative".to_string(),
            builder_credit: None,
        };
        let bytes = bincode::serialize(&plaque).unwrap();
        let back: ArchitectPlaqueData = bincode::deserialize(&bytes).unwrap();
        assert_eq!(back.authored_in, "creative");
        assert_eq!(back.chain.len(), 1);
        assert_eq!(back.chain[0].plan_name, "Tavern");
    }

    #[test]
    fn rotate_cells_zero_rotations_is_identity() {
        let cells = vec![cell(0, 0, 0, block::STONE), cell(1, 0, 0, block::DIRT)];
        let out = rotate_cells(&cells, 0, 2, 1);
        assert_eq!(out, cells);
    }

    #[test]
    fn rotate_cells_360_returns_to_origin() {
        // 4 rotations = identity. The `n % 4 == 0` branch short-circuits
        // to a clone-of-input; this regression-guards that the
        // short-circuit covers `rotations = 4` (and 8, 12, ...) as well
        // as 0.
        let cells = vec![cell(0, 0, 0, block::STONE), cell(2, 1, 1, block::DIRT)];
        let out = rotate_cells(&cells, 4, 3, 2);
        assert_eq!(out, cells);
        let out8 = rotate_cells(&cells, 8, 3, 2);
        assert_eq!(out8, cells);
    }

    #[test]
    fn rotate_cells_quarter_turn_then_back_round_trips() {
        // Forward 90° clockwise → backward 90° (= 270° CW) on the
        // post-rotation dimensions reaches the original. This guards
        // the rotation formula's invertibility — and exercises the
        // dimension-swap that 360 doesn't.
        let cells = vec![cell(0, 0, 0, block::STONE), cell(2, 1, 1, block::DIRT)];
        let rotated = rotate_cells(&cells, 1, 3, 2);
        // Post-rotation: W=2, D=3. Rotate by 3 (270° CW = -90°) to undo.
        let back = rotate_cells(&rotated, 3, 2, 3);
        let mut a = cells;
        let mut b = back;
        a.sort_by_key(|c| (c.rx, c.ry, c.rz));
        b.sort_by_key(|c| (c.rx, c.ry, c.rz));
        assert_eq!(a, b);
    }

    #[test]
    fn rotate_cells_180_inverts_both_axes() {
        let cells = vec![cell(0, 0, 0, block::STONE)];
        let out = rotate_cells(&cells, 2, 3, 2);
        // 180°: (0,0,0) → (W-1, 0, D-1) = (2, 0, 1).
        assert_eq!(out[0].rx, 2);
        assert_eq!(out[0].rz, 1);
    }

    #[test]
    fn order_cells_for_build_y_ascending() {
        let cells = vec![
            cell(0, 2, 0, block::STONE),
            cell(0, 0, 0, block::DIRT),
            cell(0, 1, 0, block::OAK_PLANKS),
        ];
        let ordered = order_cells_for_build(&cells);
        assert_eq!(ordered[0].ry, 0);
        assert_eq!(ordered[1].ry, 1);
        assert_eq!(ordered[2].ry, 2);
    }

    #[test]
    fn detect_parent_via_content_hash() {
        let parent = PlanData::debug_3x3_stone();
        let candidate = parent.clone();
        let result = detect_parent(&candidate, [(5, &parent)]);
        assert_eq!(result, Some((5, ParentMatchKind::ContentHash)));
    }

    #[test]
    fn detect_parent_via_50_percent_block_match() {
        let parent = PlanData::debug_3x3_stone();
        // Candidate shares 5 of 9 cells with parent (≥50%).
        let mut candidate = parent.clone();
        for i in 0..4 {
            candidate.cells[i].block_id = block::DIRT;
        }
        // Cells changed → hash differs.
        assert_ne!(content_hash(&candidate), content_hash(&parent));
        let result = detect_parent(&candidate, [(2, &parent)]);
        assert_eq!(result, Some((2, ParentMatchKind::BlockMatch50)));
    }

    #[test]
    fn detect_parent_returns_none_at_low_match() {
        let parent = PlanData::debug_3x3_stone();
        // Candidate is completely different — single cell, different block.
        let candidate = PlanData {
            mark: None,
            version: 1,
            name: "Totally different".to_string(),
            author_npub: String::new(),
            license: PlanLicense::Ccbysa,
            derivation_chain: Vec::new(),
            is_master: true,
            width: 1, depth: 1, height: 1,
            cells: vec![cell(0, 0, 0, block::OAK_PLANKS)],
            authored_in: "survival".to_string(),
            develop_state: DevelopState::Developed,
            kind: PlanKind::Building,
            marker: None,
        };
        let result = detect_parent(&candidate, [(0, &parent)]);
        assert!(result.is_none());
    }

    #[test]
    fn detect_parent_skips_non_master_plans() {
        let mut parent = PlanData::debug_3x3_stone();
        parent.is_master = false;
        let candidate = parent.clone();
        let result = detect_parent(&candidate, [(0, &parent)]);
        assert!(result.is_none());
    }

    // ── Asymmetric-size regression (post-merge review #4, 2026-05-20) ─

    /// Helper: produce a PlanData with a row of stone cells of the
    /// given length, all at y=0, z=0. Useful for asymmetric-size tests
    /// since the row dimensions are predictable.
    fn stone_row(width: u8) -> PlanData {
        let mut cells = Vec::new();
        for x in 0..width {
            cells.push(CapturedCell { rx: x, ry: 0, rz: 0, block_id: block::STONE, meta: 0 });
        }
        PlanData {
            mark: None,
            version: 1,
            name: format!("row-{width}"),
            author_npub: String::new(),
            license: PlanLicense::Ccbysa,
            derivation_chain: Vec::new(),
            is_master: true,
            width, depth: 1, height: 1,
            cells,
            authored_in: "survival".to_string(),
            develop_state: DevelopState::Developed,
            kind: PlanKind::Building,
            marker: None,
        }
    }

    #[test]
    fn detect_parent_small_candidate_subset_of_large_parent_fires_match() {
        // Subset relationship: candidate's 3 cells all exist inside
        // parent's 20-cell row at matching (rx, ry, rz, block). All
        // 3 candidate cells are in parent → matched=3, total=3,
        // 3*2 ≥ 3 → BlockMatch50 fires. Locks the "Save-As of a
        // sub-section is detected as a derivative" intent.
        let parent = stone_row(20);
        let candidate = stone_row(3);
        let result = detect_parent(&candidate, [(7, &parent)]);
        assert_eq!(result, Some((7, ParentMatchKind::BlockMatch50)));
    }

    #[test]
    fn detect_parent_large_candidate_against_small_parent_below_threshold() {
        // Asymmetric reverse: candidate is 20 cells, parent is 3
        // cells. All 3 parent cells exist in candidate → matched=3,
        // total=20, 3*2=6 < 20 → no match. Locks the "small parent
        // doesn't spuriously claim a big candidate" direction.
        let parent = stone_row(3);
        let candidate = stone_row(20);
        let result = detect_parent(&candidate, [(0, &parent)]);
        assert!(result.is_none(),
            "small parent must not spuriously match a large candidate; got {result:?}");
    }

    #[test]
    fn detect_parent_partial_overlap_below_threshold_does_not_fire() {
        // 9-cell candidate. Parent shares only the first 3 positions.
        // matched=3, total=9, 3*2=6 < 9 → no match.
        let parent = stone_row(3);
        let mut candidate = stone_row(9);
        // Drift candidate so only first 3 overlap (block id flip on
        // last 6 to be explicit about partial mismatch).
        for c in candidate.cells.iter_mut().skip(3) {
            c.block_id = block::DIRT;
        }
        let result = detect_parent(&candidate, [(0, &parent)]);
        assert!(result.is_none(),
            "3/9 overlap is below 50% — must not fire; got {result:?}");
    }

    #[test]
    fn detect_parent_exact_50_percent_overlap_fires() {
        // Edge case: matched=5, total=10 → 5*2=10 ≥ 10 → fires.
        // Locks the ≥ (not >) threshold.
        let parent = stone_row(5);
        let mut candidate = stone_row(10);
        for c in candidate.cells.iter_mut().skip(5) {
            c.block_id = block::DIRT;
        }
        let result = detect_parent(&candidate, [(2, &parent)]);
        assert_eq!(result, Some((2, ParentMatchKind::BlockMatch50)));
    }

    #[test]
    fn detect_parent_content_hash_short_circuits_first() {
        // Post-merge review #9: locks iteration order. When a
        // ContentHash match exists in the inventory, `detect_parent`
        // short-circuits and returns it — even if a later parent
        // would also BlockMatch50. The IntoIterator order is
        // deterministic per call; this test names that contract.
        let parent_exact = PlanData::debug_3x3_stone();
        let mut parent_partial = parent_exact.clone();
        // Make the partial parent visibly different (cells modified
        // so its content_hash differs), but keep 5/9 cells matching
        // so BlockMatch50 WOULD fire on it alone.
        for c in parent_partial.cells.iter_mut().take(4) {
            c.block_id = block::DIRT;
        }
        let candidate = parent_exact.clone();
        // Order: partial first, exact second. ContentHash from
        // `parent_exact` wins — slot index 2.
        let result = detect_parent(
            &candidate,
            [(1, &parent_partial), (2, &parent_exact)],
        );
        assert_eq!(result, Some((2, ParentMatchKind::ContentHash)));
    }

    #[test]
    fn detect_parent_multiple_parents_returns_last_block_match() {
        // When NO ContentHash match exists, `detect_parent` falls
        // through to BlockMatch50 and ends up with the LAST matching
        // parent in iteration order (the loop's `best = Some(...)`
        // updates on every match without breaking). Locks that
        // last-wins contract so a future refactor doesn't silently
        // change which slot is suggested.
        let parent_a = stone_row(9);
        let parent_b = stone_row(9);
        let candidate = stone_row(9);
        // Both parents match content-hash with the candidate
        // (identical stone_row(9)), so ContentHash fires on the
        // first one. To test BlockMatch50 fall-through we need a
        // candidate that DIFFERS from both parents but overlaps ≥50%.
        let mut diff_candidate = candidate.clone();
        diff_candidate.cells[8].block_id = block::DIRT; // drift one cell
        let result = detect_parent(
            &diff_candidate,
            [(7, &parent_a), (8, &parent_b)],
        );
        // ContentHash differs (candidate != either parent); but both
        // parents BlockMatch50 against candidate. Last-wins → slot 8.
        // (If this assert ever fails because the loop short-circuits
        // on first BlockMatch50, the contract has changed — update
        // both this test and the spec.)
        assert_eq!(result, Some((8, ParentMatchKind::BlockMatch50)));
    }

    // ── Spec 24 Phase 8: ghost preview helpers ─────────────────────────

    #[test]
    fn ghost_tint_green_when_valid_and_creative() {
        // Creative short-circuits the material check — even with
        // `materials_sufficient = false` the tint is still Green.
        assert_eq!(
            ghost_tint(PlacementCheck::Valid, false, true),
            GhostTint::Green,
        );
    }

    #[test]
    fn ghost_tint_green_when_valid_and_survival_sufficient() {
        assert_eq!(
            ghost_tint(PlacementCheck::Valid, true, false),
            GhostTint::Green,
        );
    }

    #[test]
    fn ghost_tint_yellow_when_valid_survival_short_materials() {
        assert_eq!(
            ghost_tint(PlacementCheck::Valid, false, false),
            GhostTint::Yellow,
        );
    }

    #[test]
    fn ghost_tint_red_when_invalid_regardless_of_materials() {
        // Every non-Valid placement check should map to Red, even when
        // materials are sufficient and creative is on.
        for check in [
            PlacementCheck::VolumeOccupied,
            PlacementCheck::NotFlat,
            PlacementCheck::PlayerInside,
            PlacementCheck::ChunksMissing,
            PlacementCheck::BuildUnderway,
        ] {
            assert_eq!(ghost_tint(check, true, true), GhostTint::Red);
            assert_eq!(ghost_tint(check, false, false), GhostTint::Red);
        }
    }

    #[test]
    fn ghost_tint_rgb_values_are_distinct() {
        let g = GhostTint::Green.rgb();
        let y = GhostTint::Yellow.rgb();
        let r = GhostTint::Red.rgb();
        assert_ne!(g, y);
        assert_ne!(g, r);
        assert_ne!(y, r);
        // Guard against accidental NaN / out-of-range — the line shader
        // expects sRGB values in [0,1].
        for tint in [g, y, r] {
            for ch in tint {
                assert!(ch >= 0.0 && ch <= 1.0, "channel {ch} out of [0,1]");
            }
        }
    }

    #[test]
    fn inventory_has_materials_true_when_empty_plan() {
        let inv = crate::inventory::Inventory::new();
        // No cells → no requirements → trivially sufficient.
        assert!(inventory_has_materials(&cell_block_counts(&[]), &inv));
    }

    #[test]
    fn inventory_has_materials_false_when_short() {
        let cells = vec![cell(0, 0, 0, block::STONE), cell(1, 0, 0, block::STONE)];
        let inv = crate::inventory::Inventory::new();
        // Empty inventory holds zero stone, but the plan needs 2 → short.
        assert!(!inventory_has_materials(&cell_block_counts(&cells), &inv));
    }

    #[test]
    fn inventory_has_materials_true_when_sufficient() {
        let cells = vec![cell(0, 0, 0, block::STONE)];
        let mut inv = crate::inventory::Inventory::new();
        // One stone block in inventory satisfies the one-stone plan.
        let added = inv.add_item(crate::item::ItemStack::new_block(block::STONE, 4)).is_none();
        assert!(added);
        assert!(inventory_has_materials(&cell_block_counts(&cells), &inv));
    }

    #[test]
    fn ghost_state_struct_is_cheap_to_copy() {
        // The struct is `Copy` so the per-frame ghost handler can lift
        // it out of PlayerSlot without cloning. Lock that in.
        fn assert_copy<T: Copy>() {}
        assert_copy::<GhostState>();
    }

    #[test]
    fn tick_build_places_two_cells_per_tick() {
        let mut world = World::new();
        let plan = PlanData::debug_3x3_stone();
        let total_cells = plan.cells.len();
        let anchor_pos = (0, 64, 0);
        world.construction_anchors.insert(
            anchor_pos,
            ConstructionAnchorData {
                plan,
                rotations: 0,
                anchor: anchor_pos,
                placed_index: 0,
                locked_materials: Vec::new(),
                is_creative_build: true,
                pace_divider: 1,
                pace_counter: 0,
                builder_credit: None,
            },
        );
        let placed = tick_build(&mut world, anchor_pos);
        assert_eq!(placed.len(), 2);
        // After one tick, two cells should be set in the world.
        assert_eq!(world.construction_anchors.get(&anchor_pos).unwrap().placed_index, 2);
        // Ensure those world positions actually contain the captured
        // block id (STONE for debug_3x3_stone).
        for (x, y, z, block_id) in placed {
            assert_eq!(world.get_block(x, y, z), block_id);
            assert_eq!(block_id, block::STONE);
        }
        // The build needs ceil(9/2) = 5 ticks to complete.
        let mut ticks = 1;
        while !build_is_complete(&world, anchor_pos) {
            tick_build(&mut world, anchor_pos);
            ticks += 1;
            assert!(ticks <= 10, "build should not run more than 10 ticks for 9 cells");
        }
        assert_eq!(
            world.construction_anchors.get(&anchor_pos).unwrap().placed_index,
            total_cells,
        );
    }

    #[test]
    fn tick_build_returns_empty_for_unknown_anchor() {
        let mut world = World::new();
        let placed = tick_build(&mut world, (99, 99, 99));
        assert!(placed.is_empty());
    }

    // Rubber feature (2026-05-23) — Eraser-driven Plan reset.

    #[test]
    fn wipe_captured_cells_resets_to_debug_footprint() {
        let mut p = PlanData::debug_3x3_stone();
        p.name = "Player's Cottage".to_string();
        // Stamp an extra cell to verify the wipe overrides.
        p.cells.push(CapturedCell {
            rx: 9, ry: 9, rz: 9, block_id: block::OAK_LOG, meta: 0,
        });
        let original_cell_count = PlanData::debug_3x3_stone().cells.len();
        p.wipe_captured_cells();
        assert_eq!(p.cells.len(), original_cell_count,
            "wipe should reset to debug-footprint cell count");
        // Player's chosen name is preserved across wipe.
        assert_eq!(p.name, "Player's Cottage");
    }

    // ─── Spec 38 (Blueprint / Cyanotype) — develop-state pure tests ──

    #[test]
    fn develop_state_default_is_developed() {
        // Legacy saves missing the field deserialise as Developed (the
        // conservative assumption — pre-Spec-38 captures were finished).
        assert_eq!(default_develop_state(), DevelopState::Developed);
    }

    #[test]
    fn develop_state_advance_sun_tick_latent_progress() {
        // One tick of direct sun adds 1 to exposure_ticks, no transition.
        let mut s = DevelopState::Latent { exposure_ticks: 0 };
        let transitioned = s.advance_sun_tick();
        assert!(!transitioned, "still well below threshold");
        assert_eq!(s, DevelopState::Latent { exposure_ticks: 1 });
    }

    #[test]
    fn develop_state_advance_sun_tick_threshold_flips_to_developed() {
        // One tick before the threshold → one more tick flips to
        // Developed and returns true.
        let mut s = DevelopState::Latent { exposure_ticks: DEVELOP_THRESHOLD_TICKS - 1 };
        let transitioned = s.advance_sun_tick();
        assert!(transitioned, "transition tick should signal true");
        assert_eq!(s, DevelopState::Developed);
    }

    #[test]
    fn develop_state_advance_sun_tick_no_op_when_developed() {
        // Developed never re-flips on sun ticks.
        let mut s = DevelopState::Developed;
        let transitioned = s.advance_sun_tick();
        assert!(!transitioned);
        assert_eq!(s, DevelopState::Developed);
    }

    #[test]
    fn develop_state_saturates_at_u16_max() {
        // saturating_add at u16::MAX should NOT panic; the threshold
        // guard then flips to Developed.
        let mut s = DevelopState::Latent { exposure_ticks: u16::MAX };
        let transitioned = s.advance_sun_tick();
        assert!(transitioned);
        assert_eq!(s, DevelopState::Developed);
    }

    #[test]
    fn develop_state_is_developed_helper() {
        assert!(DevelopState::Developed.is_developed());
        assert!(!DevelopState::Latent { exposure_ticks: 0 }.is_developed());
        assert!(!DevelopState::Latent { exposure_ticks: DEVELOP_THRESHOLD_TICKS - 1 }.is_developed());
    }

    // ─── Spec 38 multi-stage develop colour (2026-05-28) ─────────────

    #[test]
    fn develop_state_color_developed_is_prussian_blue() {
        // Final colour matches the blue-look slice from 2026-05-27.
        let c = develop_state_color(DevelopState::Developed);
        assert!((c[0] - 0.16).abs() < 1e-3);
        assert!((c[1] - 0.32).abs() < 1e-3);
        assert!((c[2] - 0.62).abs() < 1e-3);
    }

    #[test]
    fn develop_state_color_stage_0_is_pale_at_zero_exposure() {
        // Freshly Latent — exposure_ticks = 0 — falls into stage 0.
        let c = develop_state_color(DevelopState::Latent { exposure_ticks: 0 });
        assert!((c[0] - 0.78).abs() < 1e-3,
            "stage 0 should be pale yellow-green; got {c:?}");
    }

    #[test]
    fn develop_state_color_four_distinct_latent_stages() {
        // Sample each quarter of the 0..THRESHOLD range — must hit 4
        // distinct colours, plus Developed.
        let stage_quarter = DEVELOP_THRESHOLD_TICKS / 4;
        let s0 = develop_state_color(DevelopState::Latent {
            exposure_ticks: 0,
        });
        let s1 = develop_state_color(DevelopState::Latent {
            exposure_ticks: stage_quarter,
        });
        let s2 = develop_state_color(DevelopState::Latent {
            exposure_ticks: stage_quarter * 2,
        });
        let s3 = develop_state_color(DevelopState::Latent {
            exposure_ticks: stage_quarter * 3,
        });
        let dev = develop_state_color(DevelopState::Developed);
        // All five values must be distinct — the player can read them
        // off the hotbar icon as separate stages.
        let stages = [s0, s1, s2, s3, dev];
        for i in 0..stages.len() {
            for j in (i + 1)..stages.len() {
                assert_ne!(
                    stages[i], stages[j],
                    "stages {i} and {j} should not share a colour"
                );
            }
        }
    }

    #[test]
    fn develop_state_color_progresses_toward_blue() {
        // Pale yellow-green → deep blue: the red component should
        // strictly decrease across the 4 Latent stages (the green tint
        // fades, the blue darkens), and the blue component should
        // strictly increase.
        let quarter = DEVELOP_THRESHOLD_TICKS / 4;
        let mut prev = develop_state_color(DevelopState::Latent { exposure_ticks: 0 });
        for stage in 1..4 {
            let c = develop_state_color(DevelopState::Latent {
                exposure_ticks: stage * quarter,
            });
            assert!(c[0] <= prev[0],
                "red channel should fall or stay (stage {stage}): prev {prev:?} cur {c:?}");
            assert!(c[2] >= prev[2],
                "blue channel should rise or stay (stage {stage}): prev {prev:?} cur {c:?}");
            prev = c;
        }
    }

    #[test]
    fn develop_state_color_handles_over_threshold_exposure() {
        // Defensive — if exposure_ticks somehow exceeds the threshold
        // before the tick driver flips Latent → Developed (shouldn't
        // happen, but `saturating_mul` guards), the colour stays in
        // the deep-blue stage rather than panicking on overflow.
        let c = develop_state_color(DevelopState::Latent {
            exposure_ticks: u16::MAX,
        });
        // It's the deepest Latent stage (raw quotient saturates at >= 3).
        assert_eq!(c, [0.24, 0.40, 0.62]);
    }

    /// Lay a 1×1 tile, then put a STONE block directly on it so the
    /// connectivity-flood catches it as the captured build. Returns the
    /// world so callers can assert post-capture invariants.
    fn capture_1x1_build(authored_in: &str) -> (World, PlanCaptureCandidate) {
        let mut world = World::new();
        world.set_block(0, 70, 0, block::STONE);          // the tile cell = foundation
        world.set_face_attachment(                        // the laid blueprint
            (0, 70, 0),
            crate::mesh::Face::Top.index(),
            crate::world::FaceAttachment::BlueprintBlank,
        );
        world.set_block(0, 71, 0, block::STONE);          // build sits ON the paper
        let candidate = capture(&world, (0, 70, 0), authored_in)
            .expect("capture should succeed on 1×1 build-on-paper");
        (world, candidate)
    }

    #[test]
    fn capture_stamps_latent_zero_on_fresh_survival_plan() {
        // Survival captures land as Latent { exposure_ticks: 0 } and only
        // develop once the player re-lays the resulting Plan under sun.
        let (world, candidate) = capture_1x1_build("survival");
        assert_eq!(
            candidate.data.develop_state,
            DevelopState::Latent { exposure_ticks: 0 },
            "fresh survival capture must be Latent"
        );
        // And the build is untouched in-world (only the attachment is
        // consumed on commit).
        assert_eq!(world.get_block(0, 71, 0), block::STONE,
            "spec: the build is untouched on lift");
        assert_eq!(candidate.data.kind, PlanKind::Building,
            "horizontal capture path produces Building-kind plans");
    }

    #[test]
    fn capture_stamps_developed_on_fresh_creative_plan() {
        // R3b — creative captures are instantly Developed (usable
        // immediately, no sun needed).
        let (_world, candidate) = capture_1x1_build("creative");
        assert_eq!(
            candidate.data.develop_state,
            DevelopState::Developed,
            "fresh creative capture must be instantly Developed"
        );
    }

    // ─── Spec 38 R5 — Art capture (vertical wall slice) ──────────────

    #[test]
    fn capture_art_refuses_horizontal_face_normal() {
        // Vertical paper placement (face_normal = ±Y) is the building
        // path, not art. Refuse with NotFlat so the caller routes to
        // `capture` instead.
        let world = World::new();
        let r = capture_art(&world, (0, 70, 0), [0, 1, 0], "survival");
        assert_eq!(r.err(), Some(CaptureRefusal::NotFlat));
        let r = capture_art(&world, (0, 70, 0), [0, -1, 0], "survival");
        assert_eq!(r.err(), Some(CaptureRefusal::NotFlat));
    }

    #[test]
    fn capture_art_samples_single_block_wall() {
        // A lone STONE at the anchor — the simplest possible art.
        // Should produce a 1×1×1 Art-kind plan.
        let mut world = World::new();
        world.set_block(5, 70, 0, block::STONE);
        let candidate = capture_art(&world, (5, 70, 0), [1, 0, 0], "survival")
            .expect("single-block wall art should capture");
        assert_eq!(candidate.data.kind, PlanKind::Art);
        assert_eq!(candidate.data.width, 1);
        assert_eq!(candidate.data.height, 1);
        assert_eq!(candidate.data.depth, 1);
        assert_eq!(candidate.data.cells.len(), 1);
        assert_eq!(candidate.data.develop_state,
            DevelopState::Latent { exposure_ticks: 0 });
    }

    #[test]
    fn capture_art_floodfills_a_2d_rectangle() {
        // A 3-wide × 2-tall block of wall art (all STONE) at x=5
        // (face_normal = +X). Capture should return all 6 cells as
        // a 3×2 plan.
        let mut world = World::new();
        for dx in 0..3 {
            for dy in 0..2 {
                world.set_block(5, 70 + dy, dx, block::STONE);
            }
        }
        let candidate = capture_art(&world, (5, 70, 1), [1, 0, 0], "survival")
            .expect("3×2 wall art should capture");
        assert_eq!(candidate.data.width, 3);
        assert_eq!(candidate.data.height, 2);
        assert_eq!(candidate.data.depth, 1);
        assert_eq!(candidate.data.cells.len(), 6);
    }

    #[test]
    fn capture_art_refuses_empty_anchor() {
        // No block at anchor → nothing to capture.
        let world = World::new();
        let r = capture_art(&world, (5, 70, 0), [1, 0, 0], "survival");
        assert_eq!(r.err(), Some(CaptureRefusal::EmptyVolume));
    }

    #[test]
    fn capture_art_stays_on_the_wall_plane() {
        // Two STONE blocks: one on the wall plane at (5, 70, 0) and
        // one off-plane at (6, 70, 0). The flood must NOT reach the
        // off-plane block — Art capture is single-plane only.
        let mut world = World::new();
        world.set_block(5, 70, 0, block::STONE); // on plane (x=5)
        world.set_block(6, 70, 0, block::STONE); // off plane
        let candidate = capture_art(&world, (5, 70, 0), [1, 0, 0], "survival")
            .unwrap();
        assert_eq!(candidate.data.cells.len(), 1,
            "off-plane blocks must not flood into the wall slice");
    }

    #[test]
    fn capture_art_works_on_z_aligned_wall_too() {
        // Same test as the X-wall flood, but on a Z-aligned wall
        // (face_normal = ±Z). Locks the axis-handling symmetry.
        let mut world = World::new();
        for dx in 0..3 {
            for dy in 0..2 {
                world.set_block(dx, 70 + dy, 5, block::STONE);
            }
        }
        let candidate = capture_art(&world, (1, 70, 5), [0, 0, 1], "survival")
            .expect("3×2 Z-wall art should capture");
        assert_eq!(candidate.data.width, 3);
        assert_eq!(candidate.data.height, 2);
        assert_eq!(candidate.data.cells.len(), 6);
    }

    #[test]
    fn plan_kind_default_is_building_for_legacy_saves() {
        // Pre-Spec-38-R5 plans (without `kind` in the wire) load as
        // Building-kind via the serde default. Same shape as the
        // develop_state back-compat.
        assert_eq!(default_plan_kind(), PlanKind::Building);
    }

    #[test]
    fn content_hash_independent_of_plan_kind() {
        // A Building-kind plan and an Art-kind plan with identical
        // cells must share a content hash — `kind` is metadata, not
        // content. Mirrors the develop_state / authored_in independence.
        let mut building = PlanData::debug_3x3_stone();
        building.kind = PlanKind::Building;
        let mut art = PlanData::debug_3x3_stone();
        art.kind = PlanKind::Art;
        assert_eq!(content_hash(&building), content_hash(&art),
            "kind must be zeroed in content_hash");
    }

    #[test]
    fn plandata_serde_round_trips_latent_state() {
        // A Latent capture survives a serde round-trip with the same
        // exposure_ticks counter.
        let mut p = PlanData::debug_3x3_stone();
        p.develop_state = DevelopState::Latent { exposure_ticks: 1234 };
        let bytes = bincode::serialize(&p).expect("serialise");
        let back: PlanData = bincode::deserialize(&bytes).expect("deserialise");
        assert_eq!(back.develop_state, DevelopState::Latent { exposure_ticks: 1234 });
    }

    #[test]
    fn plandata_serde_round_trips_developed_state() {
        // Mirror to the Latent round-trip above — Developed must also
        // survive intact. Together these lock the serde wire shape for
        // both variants. NB: bincode v1 reads positionally so the
        // `#[serde(default = "default_develop_state")]` annotation does
        // NOT rescue pre-Spec-38 saves with EOF mid-PlanData — that's
        // an accepted save-format break (cf. fantasy-roster excision).
        // The annotation guards forward-compat for future formats with
        // self-describing field maps (JSON, CBOR) if save ever switches.
        let mut p = PlanData::debug_3x3_stone();
        p.develop_state = DevelopState::Developed;
        let bytes = bincode::serialize(&p).expect("serialise");
        let back: PlanData = bincode::deserialize(&bytes).expect("deserialise");
        assert_eq!(back.develop_state, DevelopState::Developed);
    }

    #[test]
    fn content_hash_independent_of_develop_state() {
        // A Latent plan and the same plan once Developed must share a
        // content hash — develop progress is process state, not content,
        // so derivation detection should not be tricked by it.
        let mut latent = PlanData::debug_3x3_stone();
        latent.develop_state = DevelopState::Latent { exposure_ticks: 42 };
        let mut developed = PlanData::debug_3x3_stone();
        developed.develop_state = DevelopState::Developed;
        assert_eq!(
            content_hash(&latent),
            content_hash(&developed),
            "Spec 38: develop_state must be zeroed in the content hash"
        );
    }
    #[test]
    fn smallfix_capture_preflight_accepts_32_axes_not_32_tiles() {
        let positions: Vec<_> = (0..32).flat_map(|x| (0..32).map(move |z| (x, 70, z))).collect();
        let world = build_test_world_with_tiles(&positions);
        let tiles = checked_capture_tiles(&world, (0, 70, 0), |_| true).unwrap();
        assert_eq!(tiles.len(), 1024);
        assert_eq!(tiles, flood_fill_tiles(&world, (0, 70, 0)), "deterministic BFS is preserved");
    }

    #[test]
    fn smallfix_capture_preflight_refuses_whole_oversized_or_forbidden_component() {
        for positions in [
            (0..33).map(|x| (x, 70, 0)).collect::<Vec<_>>(),
            (0..33).map(|z| (0, 70, z)).collect(),
        ] {
            let world = build_test_world_with_tiles(&positions);
            assert_eq!(checked_capture_tiles(&world, positions[0], |_| true), Err(CapturePaperRefusal::TooLarge));
            assert!(positions.iter().all(|&p| has_blank_paper(&world, p)));
        }
        let positions = [(0, 70, 0), (1, 70, 0), (2, 70, 0)];
        let world = build_test_world_with_tiles(&positions);
        assert_eq!(checked_capture_tiles(&world, positions[0], |p| p.0 != 2), Err(CapturePaperRefusal::Forbidden));
        assert!(positions.iter().all(|&p| has_blank_paper(&world, p)));
        assert_eq!(checked_capture_tiles(&world, (8, 70, 8), |_| true), Err(CapturePaperRefusal::Empty));
        let edge = build_test_world_with_tiles(&[(i32::MAX, 70, i32::MIN)]);
        assert_eq!(checked_capture_tiles(&edge, (i32::MAX, 70, i32::MIN), |_| true).unwrap().len(), 1);
    }

    #[test]
    fn smallfix_joined_commit_keeps_paper_and_identical_plan_body() {
        let mut solo_world = World::new();
        let pending = make_pending(&mut solo_world);
        let mut joined_world = build_test_world_with_tiles(&pending.candidate.tile_positions);
        let solo = commit_capture(&mut solo_world, &mut crate::inventory::Inventory::new(), &pending, None);
        let joined = commit_capture_with_paper(&mut joined_world, &mut crate::inventory::Inventory::new(), &pending, None, false);
        assert_eq!(joined.committed_plan, solo.committed_plan);
        assert_eq!(marker(&joined.committed_plan), marker(&solo.committed_plan));
        assert!(pending.candidate.tile_positions.iter().all(|&p| has_blank_paper(&joined_world, p)));
        assert!(pending.candidate.tile_positions.iter().all(|&p| !has_blank_paper(&solo_world, p)));
    }

}

#[cfg(test)]
#[path = "plan_split_pins.rs"]
mod split_pins; // Tier 3 S6b-2 — the local start and capture pinned across the mechanical split.
