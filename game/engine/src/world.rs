//! World — collection of sub-chunks with terrain generation and chunk streaming.
//!
//! Spec 02: The world is made of 16x16x16 sub-chunks identified by (cx, cy, cz).
//! Terrain generation uses the BiomeGenerator for biome-aware terrain, caves, and water.
//! Chunk streaming generates columns on demand as the player moves.

use ahash::AHashMap;
use crate::biome::{Biome, BiomeGenerator, LAVA_CAVE_LEVEL, SEA_LEVEL};
use crate::block::{self, BlockId, AIR};
use crate::chunk::{Chunk, CHUNK_SIZE};
use std::sync::Arc;

/// Highest chunk-section Y (`cy`) a world holds: sections `0..=MAX_CHUNK_Y`,
/// cells Y `0..WORLD_HEIGHT` (0..=255, Spec 02 §3.1). Raised from 5 (a 96-block
/// world) on 2026-10-23 for terrain generator v3; global, not per world, so an
/// old world just gains sky. Most columns hold far fewer sections: absent
/// sections are never stored, generated, lit, meshed or saved
/// ([`World::light_top`], [`World::column_top_y`]).
pub const MAX_CHUNK_Y: i32 = 15;

/// The top cell (Y) of the old 96-block world (`MAX_CHUNK_Y` 5): the most the v2
/// generator ever writes, and the floor of the sky-light pass
/// ([`World::light_top`]), so a v2 column is lit exactly as before the ceiling
/// was raised.
pub const V2_WORLD_TOP: i32 = 95;

/// The world's height in blocks: cells `0..WORLD_HEIGHT` exist
/// (`World::set_block` writes nothing above). C3d run 22 (run-21 review
/// LOW-5) — the one bound the joined door ceiling refusal and the server's
/// out-of-world checks read, never a literal.
pub const WORLD_HEIGHT: i32 = (MAX_CHUNK_Y + 1) * CHUNK_SIZE as i32;

/// Version of the **v2** terrain generator's output (gap-audit T2-9, Spec 02
/// §5) — `biome::Generator::V2`. A world records which generator made it
/// (`WorldMeta.worldgen_version`, 2026-10-23); this number is the v2 one, and
/// v3 is a separate generator (`biome::Generator::V3`), never a bump of this.
///
/// **Bump this whenever generation output for a given seed + world flags
/// changes** — terrain shape, biomes, caves, ore, trees, vegetation, villages,
/// hideouts, ravines, mineshafts, or the flat/void presets. Everything reached
/// from [`World::generate_column`] counts. The golden test in
/// `test_integration/worldgen_golden.rs` pins the output and fails until the
/// bump (and its new hash) land together.
///
/// A joiner generates the host's terrain locally from the seed in
/// `JoinAcceptPacket`, so the host sends [`worldgen_fingerprint`] (this
/// version folded with the bundled plan registry's content hash) there and the
/// joiner sends its own in `JoinRequestPacket`. On a mismatch the joiner warns
/// the player (terrain may differ) and the host records it on the player
/// (`ServerPlayer::worldgen_mismatch`) for a later pass to push real chunks.
///
/// **Generation is a pure function of (seed, world flags, fingerprint)**
/// (Phase B0): independent of the order columns are generated in and of
/// platform float maths. What keeps it so — break one and joiners desync:
/// - deepslate variants bake the fixed `biome::WORLDGEN_RESERVE_RICHNESS`,
///   never live Reserve state;
/// - every decoration pass writes only inside the column being generated and
///   reads neighbour columns only through pure functions of `biome_gen`
///   (`tree_at_column_cell`, `terrain_block_at`, `village_site`), never
///   `get_block` on a column that may not exist yet;
/// - the Brigand Hideout village gate asks `village_gen::village_site_within`,
///   not `village_anchors` (which fills in generation order);
/// - villages sample `PlanRegistry::bundled()`, not `World::plan_registry`
///   (runtime `/importschem` additions);
/// - layout trig is `libm` (`sinf`/`cosf`/`sincosf`), no `powi`/`powf`;
///   only IEEE-exact `+ - * / sqrt floor round` otherwise;
/// - no hash-map iteration order reaches a block write.
///
/// The golden test pins the output and generates a village + hideout area in
/// two column orders; Spec 02 §5.2 has the version log.
pub const WORLDGEN_VERSION: u32 = 2;

/// The value host and joiner exchange as `worldgen_version` in `JoinAccept` /
/// `JoinRequest`: [`WORLDGEN_VERSION`] folded with the content hash of the
/// bundled plan registry villages are built from
/// ([`crate::plan_registry::PlanRegistry::bundled`]). Two builds agree iff
/// both their generator version and their bundled plans match, so a plan edit
/// with no code change still reads as "terrain may differ". Never 0 (a peer
/// that sent no value decodes as 0, which must read as a mismatch).
///
/// This is the **v2** generator's value ([`worldgen_fingerprint_for`]`(V2)`),
/// unchanged since protocol v65: what `JoinRequestPacket.worldgen_version`
/// carries (a joiner announces before it knows the world's generator).
pub fn worldgen_fingerprint() -> u32 {
    worldgen_fingerprint_for(crate::biome::Generator::V2)
}

/// [`worldgen_fingerprint`] for one terrain generator: its version folded with
/// the bundled plan registry's content hash. A world's host sends the value
/// for the world's generator (`JoinAcceptPacket.worldgen_version`); a joiner
/// announces one per generator it has. v2's value is exactly the one every
/// build since v65 exchanged (`WORLDGEN_VERSION` is 2), and v3's differs, so
/// a v2 and a v3 world never agree by accident. v3's also folds in
/// [`crate::biome::V3_REVISION`] (bump it whenever v3 output changes), so a
/// build with different v3 output never reads as matching.
pub fn worldgen_fingerprint_for(generator: crate::biome::Generator) -> u32 {
    static FINGERPRINTS: std::sync::LazyLock<Vec<(crate::biome::Generator, u32)>> =
        std::sync::LazyLock::new(|| {
            let plans = crate::plan_registry::PlanRegistry::bundled().content_hash();
            crate::biome::Generator::ALL
                .into_iter()
                .map(|g| {
                    let version = match g {
                        // The v2 generator's output version (the golden's).
                        crate::biome::Generator::V2 => WORLDGEN_VERSION,
                        crate::biome::Generator::V3 => v3_output_version(crate::biome::V3_REVISION),
                        crate::biome::Generator::V4 => v4_output_version(crate::biome::V4_REVISION),
                    };
                    (g, worldgen_fingerprint_of(version, &plans))
                })
                .collect()
        });
    FINGERPRINTS.iter().find(|(g, _)| *g == generator).map(|&(_, fp)| fp).expect("every generator has a fingerprint")
}

/// The version number hashed into v3's fingerprint: the generator's number
/// (3) in the low byte and its output revision ([`crate::biome::V3_REVISION`])
/// above it. At revision 0 this is 3, so the value is unchanged until the
/// first bump; any bump gives a value no other generator's plain number can
/// equal.
pub(crate) const fn v3_output_version(revision: u32) -> u32 {
    (revision << 8) | crate::biome::Generator::V3.version()
}

/// The version number hashed into v4's fingerprint: the generator's number
/// (4) in the low byte and its output revision ([`crate::biome::V4_REVISION`])
/// above it, like [`v3_output_version`]. The low byte differs from v3's, so v3
/// and v4 never agree whatever their revisions.
pub(crate) const fn v4_output_version(revision: u32) -> u32 {
    (revision << 8) | crate::biome::Generator::V4.version()
}

/// Pure core of [`worldgen_fingerprint`]: the first four bytes (LE) of
/// SHA-256(domain, version, plan-registry hash), with 0 mapped to 1.
pub(crate) fn worldgen_fingerprint_of(version: u32, plans_hash: &[u8; 32]) -> u32 {
    use sha2::{Digest, Sha256};
    let mut h = Sha256::new();
    h.update(b"axenstax-worldgen-fingerprint\0");
    h.update(version.to_le_bytes());
    h.update(plans_hash);
    let d = h.finalize();
    match u32::from_le_bytes([d[0], d[1], d[2], d[3]]) {
        0 => 1,
        fp => fp,
    }
}

// `BlockPos`/`ChunkPos` (plain (x,y,z) wrapper structs) were removed here —
// zero references anywhere; every call site in this codebase addresses
// positions as raw `(i32, i32, i32)` tuples instead, so these predate that
// convention and were never adopted.

/// Spec 20 Phase 2 — tagged-enum block-entity payload. Lives in
/// `World.block_entities` at per-block-position keys. Each variant is a
/// concrete state struct owned by the system that defines it. New
/// block-entity types (Mill, Oven, Aging Rack, Chest, …) land as
/// additional variants here.
///
/// Tagged-enum chosen over `Box<dyn BlockEntity>` per the spec's
/// Design choice 1: alpha block-entity count is tractable, bincode
/// serialises the enum for free, and the variant tag survives save
/// migrations cleanly.
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub enum BlockEntityData {
    Campfire(crate::campfire::CampfireData),
    Furnace(crate::furnace::FurnaceData),
    Vendor(crate::vendor::VendorData),
    /// Spec 28d chunk 8 — Bee Hive. State: bees_inside + honey_level.
    Hive(crate::bee_hive::HiveData),
    /// Historical Pivot Sub-Foundation 2 (HP-2, 2026-05-22) — Chest.
    /// 27-slot storage container. See `crate::chest::ChestData`.
    Chest(crate::chest::ChestData),
    /// Spec 34 Tip Jar — owner + escrow + lifetime counter. See
    /// `crate::tip_jar::TipJarData`.
    TipJar(crate::tip_jar::TipJarData),
    /// Spec 38 Auction — timed lot + reserve + high bid. See
    /// `crate::auction::AuctionData`.
    Auction(crate::auction::AuctionData),
    /// Spec 38 (Blueprint / Cyanotype, 2026-05-27) — Latent Print.
    /// Holds a captured Plan whose `develop_state` is still progressing
    /// under direct sun. See `crate::latent_print::LatentPrintData`.
    LatentPrint(crate::latent_print::LatentPrintData),
    /// #47 — Grave. A death container holding the player's 36-slot inventory
    /// snapshot (index-aligned). See `crate::grave::GraveData`.
    Grave(crate::grave::GraveData),
    /// Spec 48 (Electricity) — a power device (lever/button/plate/gate/crank/
    /// generator/battery/lamp). Rich per-device state (switch, gate op, fuel,
    /// charge, facing). Stateless power blocks (Cable) have NO block-entity —
    /// their on/off is read from `World::power.energised`.
    PowerDevice(crate::power::PowerDeviceData),
    /// Dispenser/Dropper (2026-07-04) — 9-slot eject-on-power container.
    /// See `crate::dispenser::DispenserData`.
    Dispenser(crate::dispenser::DispenserData),
    /// Solo Buildout Wave 2c — a Sign's editable text. See `crate::sign`.
    Sign(crate::sign::SignData),
    /// Solo Buildout Wave 2c — an Item Frame's displayed item + rotation. See
    /// `crate::item_frame`.
    ItemFrame(crate::item_frame::ItemFrameData),
    /// Spec 49 (Explosives) — a Composter ageing plant/food waste into Compost,
    /// then Compost into Saltpetre. Reuses the generic `WorkstationState`
    /// (input/output/progress, fuel-free). See `crate::composter`.
    Composter(crate::workstation::WorkstationState),
}

/// The block-entity families a joiner's edit has to keep in step: the
/// containers a joiner's break spills (`HostedServer::spill_container_on_change`),
/// and the economy blocks whose owner the server checks. A lit/unlit furnace
/// or a chest tier change stays in its family, so the entity survives it.
/// A lending host (D1, `sim_lend`) has one world, so nothing is mirrored; an
/// owning `--no-lend` host still mirrors these families from its client into
/// its server's copy (`HostedServer::mirror_host_world_state`, a BRIDGE that
/// goes with `--no-lend`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MirroredFamily {
    Chest,
    Furnace,
    Dispenser,
    Grave,
    Vendor,
    TipJar,
    Auction,
}

impl MirroredFamily {
    /// The containers — the families whose contents spill when broken.
    pub fn is_container(self) -> bool {
        matches!(self, Self::Chest | Self::Furnace | Self::Dispenser | Self::Grave)
    }
}

/// Which mirrored family a block id carries, if any.
pub fn mirrored_family(b: BlockId) -> Option<MirroredFamily> {
    use block::*;
    match b {
        CHEST | COPPER_CHEST | IRON_CHEST | DIAMOND_CHEST | SATORI_CHEST | COMMONS_SHELF => {
            Some(MirroredFamily::Chest)
        }
        FURNACE | FURNACE_LIT => Some(MirroredFamily::Furnace),
        DISPENSER | DROPPER => Some(MirroredFamily::Dispenser),
        GRAVE => Some(MirroredFamily::Grave),
        VENDOR_BLOCK => Some(MirroredFamily::Vendor),
        TIP_JAR => Some(MirroredFamily::TipJar),
        AUCTION_BLOCK => Some(MirroredFamily::Auction),
        _ => None,
    }
}

/// Does [`World::apply_remote_block_change`] run side effects beyond writing the
/// block id when this block id enters or leaves a cell: a power-device
/// block-entity (register / drop), a mirrored container / economy block-entity
/// (drop on break), or a plot-marker claim (release)?
///
/// Those effects fire only when the apply SEES the block change, so a delivery
/// path that folds `A → B → A′` at one cell into `A′` (`state_outbox`'s backlog
/// coalescing) must not do it when either end carries them — the joiner would
/// see no change at all and keep a stale entity. Composed from the very
/// predicates the apply uses, so there is no second list to drift; **add a new
/// side-effect branch to the apply and it belongs here too.**
pub fn block_has_remote_apply_effects(b: BlockId) -> bool {
    crate::power::device_kind_for_block(b).is_some()
        || mirrored_family(b).is_some()
        || b == block::PLOT_MARKER
        // Living world S3 — a table -> marker change raises the confetti and
        // the bloom surge when it is SEEN, so a backlog must not fold it away.
        || b == block::FEAST_TABLE
        || b == block::FEAST_MARKER
        // Living world Tier 2 S7 — a board's list leaves with its block (`set_block`).
        || b == block::SITE_BOARD
}

impl BlockEntityData {
    /// The mirrored family this entity belongs to, if any.
    pub fn mirrored_family(&self) -> Option<MirroredFamily> {
        match self {
            Self::Chest(_) => Some(MirroredFamily::Chest),
            Self::Furnace(_) => Some(MirroredFamily::Furnace),
            Self::Dispenser(_) => Some(MirroredFamily::Dispenser),
            Self::Grave(_) => Some(MirroredFamily::Grave),
            Self::Vendor(_) => Some(MirroredFamily::Vendor),
            Self::TipJar(_) => Some(MirroredFamily::TipJar),
            Self::Auction(_) => Some(MirroredFamily::Auction),
            _ => None,
        }
    }
}

/// A décor/data attachment coating ONE face of a block (generalises the
/// 2026-06-03 wallpaper overlay). Render-only — no collision, no cell, no
/// height. Stored in `World.face_attachments` keyed by block position with one
/// optional entry per face (index via `crate::mesh::Face::index`). Unlike
/// `salt_licks`, this has no block to rebuild from, so it IS serialised —
/// mirroring the `block_entities` / `SavedCampfire` pattern (see
/// `save::SavedFaceOverlay`). `Wallpaper` recovers as `Item::Block(block)`;
/// `Blueprint` carries a laid, possibly-still-developing plan and recovers as
/// `Item::Plan(*plan)`. NOT `Copy` (the Blueprint payload boxes a `PlanData`).
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum FaceAttachment {
    Wallpaper(BlockId),
    /// Laid blank cream draughting paper, pre-capture. Carries no payload — the
    /// plan only exists after capture, at which point it becomes `Blueprint`.
    BlueprintBlank,
    Blueprint(Box<crate::plan::PlanData>),
}

/// One optional attachment per face. Index by `crate::mesh::Face::index()`
/// (Top=0, Bottom=1, North=2, South=3, East=4, West=5).
pub type FaceAttachments = [Option<FaceAttachment>; 6];

impl BlockEntityData {
    /// Convenience: borrow the inner Campfire if this entry is one.
    pub fn as_campfire(&self) -> Option<&crate::campfire::CampfireData> {
        match self {
            BlockEntityData::Campfire(c) => Some(c),
            _ => None,
        }
    }
    pub fn as_campfire_mut(&mut self) -> Option<&mut crate::campfire::CampfireData> {
        match self {
            BlockEntityData::Campfire(c) => Some(c),
            _ => None,
        }
    }
    /// Convenience: borrow the inner Furnace if this entry is one.
    pub fn as_furnace(&self) -> Option<&crate::furnace::FurnaceData> {
        match self {
            BlockEntityData::Furnace(f) => Some(f),
            _ => None,
        }
    }
    pub fn as_furnace_mut(&mut self) -> Option<&mut crate::furnace::FurnaceData> {
        match self {
            BlockEntityData::Furnace(f) => Some(f),
            _ => None,
        }
    }
    /// Convenience: borrow the inner Vendor if this entry is one.
    pub fn as_vendor(&self) -> Option<&crate::vendor::VendorData> {
        match self {
            BlockEntityData::Vendor(v) => Some(v),
            _ => None,
        }
    }
    pub fn as_vendor_mut(&mut self) -> Option<&mut crate::vendor::VendorData> {
        match self {
            BlockEntityData::Vendor(v) => Some(v),
            _ => None,
        }
    }
    /// Convenience: borrow the inner Hive if this entry is one.
    pub fn as_hive(&self) -> Option<&crate::bee_hive::HiveData> {
        match self {
            BlockEntityData::Hive(h) => Some(h),
            _ => None,
        }
    }
    pub fn as_hive_mut(&mut self) -> Option<&mut crate::bee_hive::HiveData> {
        match self {
            BlockEntityData::Hive(h) => Some(h),
            _ => None,
        }
    }
    /// Convenience: borrow the inner Sign if this entry is one.
    pub fn as_sign(&self) -> Option<&crate::sign::SignData> {
        match self {
            BlockEntityData::Sign(s) => Some(s),
            _ => None,
        }
    }
    pub fn as_sign_mut(&mut self) -> Option<&mut crate::sign::SignData> {
        match self {
            BlockEntityData::Sign(s) => Some(s),
            _ => None,
        }
    }
    /// Convenience: borrow the inner Item Frame if this entry is one.
    pub fn as_item_frame(&self) -> Option<&crate::item_frame::ItemFrameData> {
        match self {
            BlockEntityData::ItemFrame(f) => Some(f),
            _ => None,
        }
    }
    pub fn as_item_frame_mut(&mut self) -> Option<&mut crate::item_frame::ItemFrameData> {
        match self {
            BlockEntityData::ItemFrame(f) => Some(f),
            _ => None,
        }
    }
    /// Spec 49 (Explosives) — borrow the inner Composter if this entry is one.
    pub fn as_composter(&self) -> Option<&crate::workstation::WorkstationState> {
        match self {
            BlockEntityData::Composter(c) => Some(c),
            _ => None,
        }
    }
    pub fn as_composter_mut(&mut self) -> Option<&mut crate::workstation::WorkstationState> {
        match self {
            BlockEntityData::Composter(c) => Some(c),
            _ => None,
        }
    }
    /// Convenience: borrow the inner Chest if this entry is one.
    pub fn as_chest(&self) -> Option<&crate::chest::ChestData> {
        match self {
            BlockEntityData::Chest(c) => Some(c),
            _ => None,
        }
    }
    pub fn as_chest_mut(&mut self) -> Option<&mut crate::chest::ChestData> {
        match self {
            BlockEntityData::Chest(c) => Some(c),
            _ => None,
        }
    }
    /// #47 — borrow the inner Grave if this entry is one.
    pub fn as_grave(&self) -> Option<&crate::grave::GraveData> {
        match self {
            BlockEntityData::Grave(g) => Some(g),
            _ => None,
        }
    }
    /// Kept for API consistency with the other `as_X_mut` block-entity
    /// getters (`as_tip_jar_mut`, `as_auction_mut`, both live) — Grave
    /// mutation currently goes through the clone → mutate → `insert_grave`
    /// idiom (see `game_loop.rs`) instead, so this one has no caller yet.
    #[allow(dead_code)]
    pub fn as_grave_mut(&mut self) -> Option<&mut crate::grave::GraveData> {
        match self {
            BlockEntityData::Grave(g) => Some(g),
            _ => None,
        }
    }
    /// Convenience: borrow the inner Tip Jar if this entry is one.
    pub fn as_tip_jar(&self) -> Option<&crate::tip_jar::TipJarData> {
        match self {
            BlockEntityData::TipJar(t) => Some(t),
            _ => None,
        }
    }
    pub fn as_tip_jar_mut(&mut self) -> Option<&mut crate::tip_jar::TipJarData> {
        match self {
            BlockEntityData::TipJar(t) => Some(t),
            _ => None,
        }
    }
    /// Convenience: borrow the inner Auction if this entry is one.
    pub fn as_auction(&self) -> Option<&crate::auction::AuctionData> {
        match self {
            BlockEntityData::Auction(a) => Some(a),
            _ => None,
        }
    }
    pub fn as_auction_mut(&mut self) -> Option<&mut crate::auction::AuctionData> {
        match self {
            BlockEntityData::Auction(a) => Some(a),
            _ => None,
        }
    }
    /// Convenience: borrow the inner Latent Print if this entry is one.
    pub fn as_latent_print(&self) -> Option<&crate::latent_print::LatentPrintData> {
        match self {
            BlockEntityData::LatentPrint(l) => Some(l),
            _ => None,
        }
    }
    /// Same story as `as_grave_mut` — kept for API consistency; LatentPrint
    /// mutation goes through clone → mutate → `insert_latent_print` instead.
    #[allow(dead_code)]
    pub fn as_latent_print_mut(&mut self) -> Option<&mut crate::latent_print::LatentPrintData> {
        match self {
            BlockEntityData::LatentPrint(l) => Some(l),
            _ => None,
        }
    }
}

/// One row of a `/ws browse` result: a published override set discovered on
/// Beacon. Display-only (npub already encoded at fill time); `/ws adopt <n>`
/// reads the `blob_hash`. Filled by the Task 9 browse driver.
#[derive(Clone, Debug, Default)]
pub struct BrowseEntry {
    pub label: String,
    // `author_npub`/`size` are read by the `/ws browse` chat listing
    // (game_loop.rs), which is wasm32-only — invisible to a native
    // `cargo clippy` run.
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    pub author_npub: String, // npub for display (encoded at fill time)
    pub blob_hash: String,
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    pub size: u64,
}

/// C3b-fix-d (A-L5) — most cells a world's `tables_gone` log holds between a
/// server's takes (it takes them every tick, so an honest tick logs a few);
/// past it the oldest is dropped.
pub const MAX_TABLES_GONE_LOGGED: usize = 256;

/// pt1124 — most cells [`World`]'s support log holds between two support
/// passes (a pass drains it at 5 Hz). Past it a change marks its 16-cube
/// section for a later rescan instead (`support_sections`), so a bulk edit
/// loses no support check.
pub const MAX_SUPPORT_LOG: usize = 8192;

/// C3c-3b — most face-attachment changes a world's log holds between a
/// server's takes (it takes them every tick; an honest tick logs a few, a
/// keg blast or a falling column a few dozen); past it the oldest is dropped.
pub const MAX_ATTACHMENT_CHANGES_LOGGED: usize = 4096;

/// Keep slice 2b — the lowest section [`ChunkColumnLayout`] can name. A column
/// holds more than `0..=MAX_CHUNK_Y`: a light write conjures an empty section
/// just past the world's floor or roof. Bit 0 of a mask is this section.
#[cfg(not(target_arch = "wasm32"))]
const LAYOUT_LOWEST_SECTION: i32 = -8;

/// Keep slice 2b — the bits of a layout mask a column can really set:
/// `0..=MAX_CHUNK_Y` and the section either side of them a light write conjures.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) const LAYOUT_COLUMN_SECTIONS: u32 = {
    let lowest = (-1 - LAYOUT_LOWEST_SECTION) as u32;
    let highest = (MAX_CHUNK_Y + 1 - LAYOUT_LOWEST_SECTION) as u32;
    (u32::MAX >> (u32::BITS - 1 - highest)) & (u32::MAX << lowest)
};

/// Keep slice 2b — one column of [`World::chunk_layout`]: which of its sections
/// (see [`LAYOUT_LOWEST_SECTION`]) are live and which are in the evicted store,
/// whether the column counts as evicted, and whether any of its chunks carries
/// `persist` (the one thing a stream-out reads of the flag, so a column's worth
/// is enough).
#[cfg(not(target_arch = "wasm32"))]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct ChunkColumnLayout {
    pub column: (i32, i32),
    pub live_sections: u32,
    pub evicted_sections: u32,
    pub evicted_column: bool,
    pub persist: bool,
}

#[cfg(test)]
thread_local! {
    /// How many columns this thread has generated: a load that should generate
    /// nothing can be seen to, whatever the terrain happens to hold.
    pub(crate) static COLUMNS_GENERATED: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// Sections by position, each of which a save under way may also hold.
type Sections = AHashMap<(i32, i32, i32), Arc<Chunk>>;

pub struct World {
    /// Random durable gameplay authority scope, restored from the selected snapshot.
    pub(crate) quest_scope: Option<crate::progression::GameplayId>,
    /// Shared with a [`World::save_copy`] until that save is over. A write goes
    /// through `Arc::make_mut`, so a section is copied only if it changes meanwhile.
    chunks: Sections,
    /// Spec 02 §7.5 — the evicted-chunk store. A column streamed out of range
    /// whose chunks carry `persist` (edited after generation, or loaded from a
    /// save / the network) moves here instead of being dropped, so re-entry
    /// restores it (`restore_column`) rather than regenerating over the edit,
    /// and every save path still writes it (`persistable_chunks`). Whole-column
    /// granularity. In memory only (not paged to disk) so native and WASM behave
    /// the same. Bounded by the edited + saved columns the player has visited.
    evicted: Sections,
    /// Columns currently in `evicted` (a column can have evicted chunks at only
    /// some cys; a write to an absent cy of an evicted column still belongs in
    /// the store). Block reads/writes that miss `chunks` go through to the
    /// store for these columns; light writes to them are dropped.
    evicted_columns: ahash::AHashSet<(i32, i32)>,
    /// Non-zero while `generate_column` runs: block writes made by world-gen (terrain,
    /// trees, villages, structures — including spill into neighbouring chunks)
    /// don't mark a chunk `persist`. Runtime-only.
    worldgen_depth: u32,
    /// The highest Y a block write may land on: [`WORLD_HEIGHT`]` - 1`, except
    /// while `generate_column` runs, when it is the generator's
    /// `BiomeGenerator::max_generated_height` — so a v2 tree, village or
    /// hideout piece running off the old 96-block roof is still clipped there
    /// exactly as before the ceiling was raised (the v2 golden pins this).
    /// Runtime-only.
    worldgen_top: i32,
    /// Phase B2b (Spec 04 §4.1 "Touched columns") — the columns written
    /// outside world-gen since the last [`World::take_edited_columns`]:
    /// blocks, metadata, player-placed bits, block entities (a `&mut` handed
    /// out counts) and face attachments. `None` = not tracking: only a world a
    /// hosted server pushes from tracks (it drains this every tick into its
    /// shared verdict cache), so single-player and a joiner keep nothing.
    /// Never set by world-gen (`worldgen_depth`), by a save restore
    /// ([`World::without_edit_tracking`]) or by `insert_chunk`
    /// (`Chunk::from_wire_bytes`). Runtime-only.
    edited_columns: Option<ahash::AHashSet<(i32, i32)>>,
    /// C3b-fix-d (A-L5) — the cells that stopped being a crafting table
    /// outside world-gen since the last [`World::take_tables_gone`], oldest
    /// first, at most [`MAX_TABLES_GONE_LOGGED`]. `None` = not tracking:
    /// only a world a server runs on logs them (the server turns this on and
    /// takes them in every tick, for its table grace:
    /// `window_ops::TablesGone`), so single-player and a joiner keep nothing.
    /// Runtime-only.
    tables_gone: Option<Vec<(i32, i32, i32)>>,
    /// pt1124 — cells whose block changed outside world-gen since the last
    /// [`World::take_support_cells`] (at most [`MAX_SUPPORT_LOG`], in cell
    /// order): the queue `support::tick_support` checks for attached blocks
    /// (torches, lanterns) that lost what held them. Every change passes
    /// `set_block`, so a break, a blast, a piston, a fall, a fire and a joiner's
    /// edit all land here alike. A joined client discards it (its server drops
    /// the blocks); `insert_chunk` never fills it, but a save restore queues
    /// each loaded player-placed torch and lantern for a check
    /// (`note_loaded_for_support`, `support_rechecks`), so a collapse a save cut
    /// resumes after the load. Runtime-only.
    support_log: std::collections::BTreeSet<(i32, i32, i32)>,
    /// pt1124 review 9 — the sections (chunk coordinates) whose changes did not
    /// fit in `support_log`: a later support pass rescans each whole section
    /// (and the cells round it) once the cell log has room. Runtime-only.
    support_sections: std::collections::BTreeSet<(i32, i32, i32)>,
    /// pt1124 review 3 items 6 and 7 — the player-placed torches and lanterns
    /// in sections a load brought in from a save (or back from the evicted
    /// store), each to be checked once by a support pass
    /// ([`World::note_loaded_for_support`]). Runtime-only.
    support_rechecks: std::collections::BTreeSet<(i32, i32, i32)>,
    /// C3c-3b — the faces whose attachment changed (set, removed, or a laid
    /// Blueprint developed) since the last [`World::take_attachment_changes`],
    /// oldest first, at most [`MAX_ATTACHMENT_CHANGES_LOGGED`]; a face can
    /// appear more than once (the reader dedupes and reads what it holds
    /// now). `None` = not tracking: only a world a server runs on logs them
    /// (the server turns this on and streams them to joiners every tick:
    /// `StateUpdatePacket::attachment_changes`), so single-player and a
    /// joiner keep nothing. Every attachment setter logs, whoever calls it.
    /// Runtime-only.
    attachment_log: Option<Vec<((i32, i32, i32), u8)>>,
    /// Spec 02 §8.4 — chunk coordinates whose `.chunk` file this session read in
    /// (`save::load_chunk_dir`, from `chunks/` or `autosave/chunks/`) or wrote (every
    /// native save path). A save deletes a chunk's file — the all-air, mined-out
    /// case — only for a coordinate in here: a file this session never read is
    /// unknown data and is left alone, never deleted because the in-memory chunk
    /// there happens to be empty. Interior-mutable because the savers take
    /// `&World`, and shared with a [`World::save_copy`], so this session learns of
    /// a section the moment a save of that copy makes it live. Runtime-only;
    /// replaced on a change of world folder.
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    disk_chunks: Arc<std::sync::Mutex<ahash::AHashSet<(i32, i32, i32)>>>,
    /// Per-block-position state for blocks that need it (Wave 27 campfires;
    /// Spec 20 furnaces; future brewing stands, signs, etc). Keyed by
    /// world-space block position. The value is the tagged
    /// `BlockEntityData` enum; per-variant convenience getters on World
    /// (`campfire_at`, `furnace_at`, etc.) downcast for the common
    /// call sites that don't need the enum directly.
    pub block_entities: AHashMap<(i32, i32, i32), BlockEntityData>,
    /// Wave 29 (log seasoning) — per-position state for Drying Rack blocks.
    /// Mirrors the campfire pattern: a parallel map until Spec 20 Furnace
    /// introduces the BlockEntityData enum framework. Then this folds in
    /// as a one-variant addition; the field name + struct shape are picked
    /// to make that migration mechanical.
    pub drying_racks: AHashMap<(i32, i32, i32), crate::drying_rack::DryingRackData>,
    /// Spec 19 phase 4 — village anchors that have been touched by
    /// `place_villages_for_column`. Keyed by `(grid_x, grid_z)` so each
    /// village appears once even if multiple columns contribute blocks to
    /// it. The value is the anchor's world position; used downstream to
    /// (a) spawn villagers near the anchor exactly once per village,
    /// (b) drive Iron Golem auto-spawn checks (Phase 8), and (c) serialise
    /// village positions on save (Phase 11).
    pub village_anchors: AHashMap<(i32, i32), [i32; 3]>,
    /// Village cells whose initial villager cohort has been spawned. Stops
    /// the spawn pass from duplicating villagers when chunks repeatedly
    /// stream in. Persisted on save (Phase 11).
    pub populated_villages: ahash::AHashSet<(i32, i32)>,
    /// Spec 19 phase 10 — Village Bells the player has placed. World-space
    /// block positions; each acts as a Wandering-Villager beacon over a
    /// 32-block radius and (after a wanderer reaches it) becomes a
    /// player-founded village anchor. Persisted on save (Phase 11).
    pub village_bells: Vec<[i32; 3]>,
    /// Spec 24 (Build Schematics Core) — in-progress builds. Keyed by
    /// the anchor block's world position. The animated builder ticks
    /// each entry at 2 cells/tick; entry is removed on completion or
    /// player-abandon. Persisted on save (Phase 13).
    pub construction_anchors: AHashMap<(i32, i32, i32), crate::plan::ConstructionAnchorData>,
    /// Tier 3 S3 (T §6.2, C3r) [D] (S3, review of C3c, 2026-11-19) — the cells each build (keyed by its anchor)
    /// found standing exactly as designed ahead of its cursor when the world was restored, and what each one
    /// debited from the build's lock then (`plan::presettle_on_restore`). Runtime only: never saved. A save
    /// writes the lock with the debits of the cells still standing added back (`plan::anchor_for_save`), so
    /// the next restore derives them again.
    pub presettled: std::collections::BTreeMap<(i32, i32, i32), crate::plan::PresettledCells>,
    /// The 2026-12 security review: the paid materials of each construction site the restore could not keep
    /// (past `save::MAX_ANCHOR_CELLS` together, a world written before the start refused more), by anchor.
    /// Runtime only: the machine sweep spills them at the anchor on the first tick the world is live
    /// (`plan::drain_site_spills`), on every path, so a dropped site's materials are never lost.
    pub site_spills: Vec<((i32, i32, i32), Vec<crate::item::ItemStack>)>,
    /// Spec 24 — Architect's Plaques placed by completed builds.
    /// Keyed by plaque block position; value is the derivation chain
    /// for the build. Right-click the plaque opens an attribution
    /// dialog reading from this map. Persisted on save (Phase 13).
    pub architect_plaques: AHashMap<(i32, i32, i32), crate::plan::PlaqueChain>,
    /// Spec 29 — one-shot legacy migration queue. When a v1 save with
    /// raw meat in a furnace input slot loads, the meat is ejected
    /// (the v2 furnace is ore-only per the tester's 2026-05-21 playtest
    /// call) and queued here for the GameState / GameServer first-tick
    /// path to spawn as ItemEntities near the furnace block. NOT
    /// persisted on save — drained on each tick.
    pub pending_legacy_meat_drops: Vec<((i32, i32, i32), crate::item::ItemStack)>,
    /// Spec 22 Phase 13 — per-village sats treasury. Funded by 20 % of
    /// quest payouts + 5 % of Vendor Block sales inside the village
    /// radius. Drained by raid bounties. Persisted on save (Phase 11).
    pub village_treasuries: AHashMap<(i32, i32), u64>,
    /// Spec 22 — in-flight raids. Single-round MVP allows multiple
    /// raids in parallel (one per village). The scheduler appends new
    /// entries on the daily-tick roll; the per-tick raid update drains
    /// terminal entries after bounty payout / reputation effects fire.
    /// Persisted on save (Phase 11).
    pub active_raids: Vec<crate::raid::Raid>,
    /// Spec 22 — raid scheduler state (monotonic id counter + last day
    /// the daily roll fired). Persisted alongside `active_raids`.
    pub raid_scheduler: crate::raid::RaidScheduler,
    /// Spec 22 Phase 18 — per-village per-player kill totals across
    /// every raid defended there. Updated on raid-Cleared resolution
    /// (`tally_raid_kills_into_leaderboard`); read by the villager
    /// dialogue to surface top-3 defenders. PlayerKey is the local
    /// PlayerSlot index on alpha (pubkey when Spec 1 Phase 4 lands).
    /// Persisted on save with `#[serde(default)]` so older saves load
    /// with an empty leaderboard.
    pub raid_kills: AHashMap<(crate::reputation::VillageId, crate::raid::PlayerKey), u32>,
    /// Spec 27 — registry of `.plan.json` plans for `/buildguide` and
    /// friends: the engine bundle (`World::load_bundled_plans()` at world
    /// init) plus runtime additions (`/importschem`). **Not read by world
    /// generation** — village procgen samples the immutable
    /// `PlanRegistry::bundled()`, so an import never changes what a seed
    /// generates (Phase B0). Persisted? No — rebuilt on load.
    pub plan_registry: crate::plan_registry::PlanRegistry,
    /// Owner-inbox #18 — `block_id → micro-model` render override table. A
    /// registered block draws its baked sub-voxel shell instead of its default
    /// cube/cross. Populated at world init (`load_bundled_micro_models`); empty
    /// until a block is bound (flowers in Phase C). Not persisted — rebuilt from
    /// the engine bundle on load, like `plan_registry`.
    pub micro_registry: crate::micro_model_registry::MicroModelRegistry,
    /// Spec 40 (The Workshop) — per-asset appearance override layer. Authored
    /// 16×16 reskins of existing blocks/mobs, applied at the render seams (block
    /// mesher + entity vertex builder) before the asset's default texture.
    /// Default-empty ⇒ byte-identical render. The authored data is persisted with
    /// the save; the `(asset,face)→layer` map is rebuilt on load against
    /// `texture_gen::texture_count()`.
    pub override_registry: crate::override_registry::OverrideRegistry,
    /// Spec 40 (The Workshop) — the player's authored, GLOBAL wardrobe: the
    /// designs + per-block active selections that follow the player into every
    /// world and are saved to the private Stash (WASM) / a profile file (native).
    /// This is the AUTHORITATIVE authored set; `override_registry` above is the
    /// DERIVED render view built from
    /// `official catalogue → player_wardrobe → per-world override`
    /// (see `official_overrides::resolve_render_set` + `GameState::reapply_overrides`).
    /// Authoring (pin / Wardrobe panel / adopt) mutates THIS; the render view is
    /// rebuilt from it. Kept across `clear()` — like the render catalogue — because
    /// the player's designs are a cross-world asset, not per-world state.
    ///
    /// Typed as an `OverrideRegistry` (not the bare authored `OverrideSet`) purely to
    /// reuse its tested mutation API (`add_block_design`, `set_block_active`, …) —
    /// only its `.set()` is live here; its GPU layer maps / appended buffers are NOT
    /// sampled (the renderer reads `override_registry`). Persistence serialises
    /// `player_wardrobe.set().to_blob_bytes()`.
    pub player_wardrobe: crate::override_registry::OverrideRegistry,
    /// Spec 40 (The Workshop) — the `workshop_projects` side-table: parked,
    /// possibly-inflated redesign WIP that lives in (and persists with) a Workshop
    /// world. Empty in normal worlds. Rides the save (`#[serde(default)]`).
    pub workshop: crate::workshop::WorkshopProjects,
    /// Spec 40 — runtime flag: is this the player's Workshop world? Set from
    /// `WorldMeta.is_workshop` when the world is entered. Drives the **void**
    /// world-gen preset (a blank platform, no terrain) in `generate_column`. Not
    /// serialised — a runtime mirror of the meta flag, default `false`.
    pub is_workshop: bool,
    /// Living world Tier 2 S8 — runtime flag: a Trial (a scenario, a pending
    /// launch, a race) is running in the host's client. Written each tick by the
    /// host client (`GameState::tick_machines`) and read by the authority wherever
    /// it borrows this world (`blight::allowed`: a farming trial must not turn
    /// flaky). Not serialised; never set on a dedicated server.
    pub trial_running: bool,
    /// Living world Tier 2 S6 — how full each Commons Shelf was when its world
    /// day began (`shelf::DayMark`). Saved in `WorldSave` field 64
    /// (`SavedPlaces.shelf_days`, `places_save::saved_form`) where the world has a
    /// carrier for that field (a pace other than 0, or machine or crew rows), and
    /// restored onto a cell that still holds a Commons Shelf; in a world with no
    /// carrier it stays runtime only and a day begins at whatever the shelf holds
    /// after a reload. Cleaned when the shelf leaves its cell.
    pub(crate) shelf_days: std::collections::HashMap<(i32, i32, i32), crate::shelf::DayMark>,

    // ─── Blank-canvas world config (Task B1) — runtime mirrors of WorldMeta ──
    // Set from meta at every load/entry seam so world-gen + gameplay systems can
    // read these without going through the save layer. Never serialised — the
    // canonical values live in WorldMeta (world_meta.json).
    /// Runtime mirror of `WorldMeta.world_type`. `"normal"` or `"flat"`.
    pub world_type: String,
    /// Runtime mirror of `WorldMeta.ground`. Ground block for flat worlds.
    pub ground: String,
    /// Runtime mirror of `WorldMeta.water_depth`. Water-layer depth for flat
    /// worlds with `ground = "water"`.
    pub water_depth: u8,
    /// Runtime mirror of `WorldMeta.time_lock`. `"cycle"` | `"day"` | `"night"`.
    pub time_lock: String,
    /// Runtime mirror of `WorldMeta.mobs_enabled`. When `false`, the mob-spawn
    /// driver skips this world entirely.
    pub mobs_enabled: bool,
    /// #47 — runtime mirror of `WorldMeta.keep_inventory`. When `true`, death
    /// leaves the inventory intact and creates no grave (default `false` =
    /// graves). Set from meta at every load/entry seam, mirroring `mobs_enabled`.
    pub keep_inventory: bool,
    /// The terrain generator this world was made with (its meta's
    /// `worldgen_version`), mirrored on world entry (`apply_meta_rules`,
    /// `GameState::apply_world_seed`) so a save writes it into `world.dat`
    /// (`WorldSave.worldgen_version`). Generation itself reads the
    /// `BiomeGenerator` it is handed, which carries the same selector.
    pub generator: crate::biome::Generator,
    /// #6 — map waypoints (manual pins + rolling death markers). Persisted per
    /// world in `WorldSave.waypoints` (append-only, serde-default).
    pub waypoints: Vec<crate::waypoint::Waypoint>,
    /// Creator-gallery exhibits (Spec 2026-06-19 §9). The live, authoritative
    /// list of placed 2D art surfaces — rendered by the painting pipeline (1b)
    /// and authored via `/exhibit` (1c). Restored from `WorldSave.exhibits` on
    /// load; snapshotted back on save (1c). Empty in normal worlds. Mirrors the
    /// `waypoints` runtime/save pattern.
    pub exhibits: Vec<crate::exhibit::Exhibit>,
    /// Transient (session-only, never persisted): the last `/ws browse` result rows,
    /// indexed by the number shown to the player; `/ws adopt <n>` reads this. Filled
    /// by the game-loop browse driver (Task 9). Empty until a browse runs.
    pub beacon_browse_cache: Vec<BrowseEntry>,
    /// Spec 27 Phase 8 — registry of Architect's Plaques the village
    /// procgen pass placed (as opposed to player builds). Looked up
    /// by the plaque dialog to surface the "Sampled by village
    /// procgen" line + the Village Bell "Houses" tab to enumerate
    /// procgen-attributable buildings. Keyed by plaque position.
    /// Persisted? Mirror of `architect_plaques` membership; tracked
    /// separately so we don't need to bump the SaveV1 schema for the
    /// flag — derived from village_anchors on load (a plaque inside
    /// any village's radius is presumed procgen).
    pub procgen_plaque_sources: ahash::AHashSet<(i32, i32, i32)>,
    /// Tier 3 S6a (decisions 2 to 4) — the washed copy of the Plan behind every plaque this world
    /// installed, deflated, and each plaque cell's binding (`plan_keep`). Its role is fixed when the world
    /// is entered. Emptied by [`World::clear`] (the role stays); a generation twin starts with an empty one.
    /// In memory only until S6a step F2 saves it.
    pub plan_keep: crate::plan_keep::PlanKeep,
    /// Tier 3 S11 (decisions 2, 3, 15) — who first drew each design here and each mark's signed row
    /// (`plan_tables`, `WorldSave` fields 66 and 67), held by the keep's role. Emptied by [`World::clear`];
    /// a generation twin starts with empty ones.
    pub plan_tables: crate::plan_tables::PlanTables,
    /// Tier 3 S12a (D4) — each Gate Arch's line, by cell, and the next ordinal (`gates`, `WorldSave` field
    /// 68), held by the keep's role. Emptied by [`World::clear`]; a generation twin starts with an empty one.
    pub gates: crate::gates::Gates,
    /// Tier 3 S9-2 — the Great Works in play (`WorldSave` field 69), held by the keep's role, with the
    /// reservation that keeps the field under its cap. Emptied by [`World::clear`].
    pub works: crate::works::table::Works,
    /// Tier 3 S9-2 (M9) — set by the Keep authority restore's load (`world_open::open_bound_world`): the
    /// restore's reconcile of the Works waits until the unbound sections are pruned. Runtime only.
    pub defer_works_reconcile: bool,
    /// Tier 3 S9-4 — the Works in a Build step, by the chunk columns their stage volumes touch, with each scan's
    /// epoch and pass (`works::build::CellIndex`). Runtime only: rebuilt at every pick, step, removal and restore.
    pub works_cells: crate::works::build::CellIndex,
    /// Tier 3 S9-7 — the Raise's holds and the last wait each raising met (`works::raise::Holds`). Runtime only.
    pub works_holds: crate::works::raise::Holds,
    /// Tier 3 S9-8 — the garlands given this session (`works::plaque::Garlands`, owner call 3). Runtime only: never
    /// saved, checkpointed, sent or digested; emptied at world close.
    pub works_garlands: crate::works::plaque::Garlands,
    /// Spec 40 §5 (2026-06-18) — world cells to skip when meshing (render-only:
    /// block DATA is untouched, so raycast / charging / collapse / save are all
    /// unaffected). Used to hide a block while it's blown up in the Workshop so
    /// its original texture doesn't z-fight through the inflated working copy.
    /// Transient — rebuilt each tick by `reconcile_workshop_render_hidden`.
    pub render_hidden: ahash::AHashSet<(i32, i32, i32)>,
    /// Transient moving sand/gravel cubes; never part of a saved chunk.
    pub(crate) falling_visuals: crate::falling_blocks::view::Visuals,
    /// HP-3 (2026-05-23) — Brigand Hideout side-table. Keyed by the
    /// hideout's grid cell (HIDEOUT_GRID-sized chunks); the value is
    /// the mutable state (anchor world position, current/target
    /// population, replenish cooldown). The structure itself is
    /// regenerated from `(world_seed, gx, gz)` on column re-stream, so
    /// what persists across save/load is only the spawn-loop state.
    pub brigand_hideouts: AHashMap<(i32, i32), crate::brigand_hideout_gen::HideoutData>,
    /// Salt feature — index of every placed SALT_LICK block.
    /// Populated at place-time, drained at break-time, rebuilt on
    /// load via `rebuild_salt_lick_index`. NOT serialised — the
    /// block placement IS the canonical state; this is just a
    /// derived cache for fast aura lookups (`regen_multiplier_at_pos`,
    /// `wander_bias_for_salt_lick`, `within_any_salt_lick_aura`).
    pub salt_licks: ahash::AHashSet<(i32, i32, i32)>,
    /// Rubber feature — cooldown index for tapped rubber logs.
    /// Maps `(x, y, z)` to the tick the tap occurred. Drained when
    /// the cooldown driver restores the live RUBBER_LOG. NOT
    /// serialised — rebuilt from `RUBBER_LOG_TAPPED` block scan on
    /// load (cooldown clock continues from the load tick so a save
    /// + reload doesn't grant instant ready-again).
    pub tapped_rubber_logs: ahash::AHashMap<(i32, i32, i32), u64>,
    /// Spec 33 Mob Bounty Board — active bounties in the current
    /// rotation. Refreshed every BOUNTY_REFRESH_TICKS by
    /// `bounty::tick_bounty_refresh`. Persisted via WorldSave.
    pub bounties: Vec<crate::bounty::ActiveBounty>,
    /// Monotonic bounty id allocator. Persisted so claim history
    /// (per-player `bounties_claimed`) stays meaningful across save/
    /// reload. 0 = sentinel (uninitialised); allocator starts at 1.
    pub bounty_next_id: u32,
    /// `tick_counter` when `bounties` was last rolled. The refresh
    /// driver compares `monotonic_tick / BOUNTY_REFRESH_TICKS` to
    /// `bounty_last_refresh_tick / BOUNTY_REFRESH_TICKS` to decide
    /// whether to re-roll.
    pub bounty_last_refresh_tick: u64,
    /// Satoshi onboarding — per-world guide progress + house placement.
    /// Mirrors `WorldSave.satoshi`; round-trips through save like `bounties`.
    /// The Satoshi *entity* is re-derived on load (not serialised); only this
    /// state persists.
    pub satoshi: crate::satoshi::SatoshiState,
    /// Spec 36 Plot Ownership — claimed plots. Linear scan on every
    /// place/break (alpha-scale; mirrors the salt_licks posture).
    /// Persisted via WorldSave.plots.
    pub plots: Vec<crate::plot::PlotData>,
    /// Living world S2 — who placed which block (`authorship`). Authority-side:
    /// saved as `WorldSave.block_authors`, never sent on the wire, never shown
    /// per person. Its entries go with the placed bit (`set_placed(.., false)`).
    pub(crate) authors: crate::authorship::Authorship,
    /// Living world Tier 2 S3 — how each region has been used (lived days,
    /// nights slept; `use_record`). Authority-side: saved as
    /// `WorldSave.region_use`, never sent on the wire, never shown per person.
    pub(crate) use_record: crate::use_record::UseRecord,
    /// Living world Tier 2 S3 — partial footfall counts on grass
    /// (`path_wear`). Runtime only: never saved, never sent; the Worn Path
    /// block it produces is what persists.
    pub(crate) path_wear: crate::path_wear::PathWear,
    /// Living world Tier 2 S4 — how often each Plan has been built here
    /// (`plan_builds`). Authority-side: saved as `WorldSave.plan_builds`, never
    /// sent on the wire, holds no identities.
    pub(crate) plan_builds: crate::plan_builds::PlanBuilds,
    /// Living world Tier 2 S5 — when each Plot owner was last here and which
    /// Plots have passed on (`succession`). Authority-side: saved as
    /// `WorldSave.plot_succession`, never sent on the wire, never shown, dropped
    /// from an export.
    pub(crate) plot_succession: crate::succession::Succession,
    /// Living world Tier 2 S7 — each Site Board's job list, by the board's cell
    /// (`site_board`). Created by a board's first accepted op, removed with the
    /// block (`set_block`), saved as `WorldSave.site_boards` (sorted, an empty
    /// board saves nothing) and sent to joiners as a block view. Holds no
    /// identities, so an export and a handover keep it.
    pub site_boards: std::collections::BTreeMap<(i32, i32, i32), crate::site_board::SiteBoard>,
    /// Living world Tier 2 S7 — the night-calendar number on which each board
    /// last lifted bloom, so a board surges at most once per world day however
    /// often its tasks are ticked (`site_board::surge_if_due`). Authority-side
    /// and transient: never persisted or sent, so a reload forgets it.
    pub site_board_days: std::collections::BTreeMap<(i32, i32, i32), u32>,
    /// Spec 37 Market Hubs — vendor-discovery zones. Linear scan
    /// (alpha-scale). Persisted via WorldSave.market_hubs.
    pub market_hubs: Vec<crate::market_hub::MarketHubData>,
    /// Owner-inbox #1/2/3 (2026-06-03) — face attachments (generalises the
    /// face-overlay wallpaper). Maps a block position to one optional
    /// `FaceAttachment` (`Wallpaper` or `Blueprint`) per face. Sparse (only
    /// painted blocks appear). Persisted via `WorldSave.face_overlays` (NOT a
    /// derived cache like `salt_licks` — a face attachment has no block to
    /// rebuild from). Drawn as per-chunk decal geometry by the mesher.
    pub face_attachments: AHashMap<(i32, i32, i32), FaceAttachments>,

    // ─── Proof-of-Play per-world stats (Spec 2 §9.1) ───
    // Runtime mirrors of the WorldMeta fields: seeded from meta on world load,
    // accrued during play, flushed back to meta on save. NOT part of world.dat
    // (World isn't serialised) — WorldMeta is the on-disk source of truth.
    /// Lifetime proof-of-play work (sum of `crafting::block_work` over
    /// successful `can_harvest` breaks). See work-based-hashing foundations.
    pub total_work: u64,
    /// Lifetime active ticks — the world-clock; advances only while the world
    /// is being played (NOT wall-clock). Basis for Satori-Rush time-to-genesis.
    pub total_ticks: u64,

    // ─── Spec 48 (Electricity / Power & Logic) ───
    /// Sparse per-block metadata byte (facing/state/aux — see [`crate::meta`]).
    /// Absent ⇒ 0, the default for every plain block; only directional or
    /// stateful blocks (levers, gates, mirrors; the building-blocks backlog)
    /// ever store a byte. Persisted via `WorldSave.block_meta`.
    pub block_meta: AHashMap<(i32, i32, i32), u8>,
    /// Immature crops have a private clock saved in `WorldSave.crop_clocks`.
    /// Keep it out of live metadata so a timer step neither invalidates a
    /// visitor's pending edit nor needs a network or terrain update.
    pub(crate) crop_clocks: AHashMap<(i32, i32, i32), crate::growth::PlantClock>,
    /// Neighbour-update / scheduled-tick scheduler. Transient — never
    /// serialised; re-seeded on world load by enqueuing every power source so
    /// `energised` state is rederived rather than saved.
    pub scheduler: crate::block_update::UpdateScheduler,
    /// Transient energised-conductor state. Never serialised — rederived on
    /// load from saved device state via [`crate::power::reseed_on_load`].
    pub power: crate::power::PowerState,
    /// Rail Freight P3 — in-world hostile-act ledger (cart robberies, future
    /// griefing). Persisted via `WorldSave.hostile_acts`.
    pub hostile_acts: crate::hostile_acts::HostileActLedger,
    /// #19 Rig Studio — placed authored rigs (standing, animated displays). Stored
    /// as world data (not ECS — no physics/AI), rendered by
    /// `entity_model::build_rigged_vertices`. Persisted via `WorldSave.rigs`.
    pub rigs: Vec<RigDisplay>,
    /// D1 — how often each shared world-sim system has run on THIS world
    /// (`sim_lend`). Travels with the world through a host's lend, so a system
    /// that both the host client and the server ran in one tick shows up as a
    /// double count. Diagnostic only; never persisted.
    pub sim_tally: crate::sim_lend::SimTally,
    /// Spec 06 §2.2c.3 — when mining first exposed each pure-deepslate cell
    /// (the tick of the break beside it), the Satori roll's exposure clock
    /// (`break_drops`). A cell never exposed by mining (a cave wall) is
    /// absent: fully decayed. On the world, not the client, so it travels
    /// with a host's lend and a host's breaks and its joiners' (which the
    /// server rolls, C1) share one clock. Transient; never persisted.
    pub pop_exposure: AHashMap<(i32, i32, i32), u64>,
    /// Living world S3 — feasts held in this world since `GameState` last
    /// looked, as `(x, y, z, guests)`: pushed where a Feast Table becomes a
    /// Feast Marker (`feast::convert`, the authority's, or a received block
    /// change, `apply_remote_block_change`), drained each tick for the confetti
    /// and `BloomField::note_feast`. Transient; never persisted or sent. Capped
    /// ([`FEAST_EVENTS_CAP`]) so a server nobody drains cannot grow it.
    pub feast_events: Vec<(i32, i32, i32, u8)>,
    /// Living world S1 (review L4) — the night-calendar number on which each
    /// column (`feast::surge_column`) last held a feast, so a column's Feast
    /// surge is not renewed within one world day. Authority-side and
    /// transient: never persisted or sent, so a reload forgets it (and the
    /// feast on a reloaded world can be held again that day). Sorted map.
    pub feast_days: std::collections::BTreeMap<(i32, i32), u32>,
    /// Tier 3 T §2.2 — runtime mirror of `WorldMeta.pace` (0 none, 1 Sprint, 2
    /// Steady, 3 Saga): the simulation's copy, written only by
    /// [`World::apply_meta_rules`]. A world cleared or reset keeps it (it is the
    /// world's setting, not its state).
    pub pace: u8,
    /// Tier 3 T §11.2 — the Place table, `lived_ticks`, `next_incarnation`,
    /// `scan_after`, the machine records, `crews` and the keg lighters: world
    /// state, saved as `WorldSave.places`. Its own `shelf_days` stays empty:
    /// each Shelf's day baseline lives in [`World::shelf_days`] and is joined to
    /// the saved form at capture and put back at restore (`places_save`).
    /// Emptied by [`World::clear`]; a generation twin inherits none of it.
    pub places: crate::places::state::Places,
    /// Tier 3 T §6.2, §11.2 — free provenance: chunk position to a 4,096-bit
    /// mask (64 `u64`, the shape of `Chunk.placed`), held only beside a held chunk
    /// and only on placed cells. Empty until S3 fills it; emptied by
    /// [`World::clear`]; a generation twin inherits none.
    pub free_cells: std::collections::BTreeMap<(i32, i32, i32), [u64; crate::chunk::PLACED_WORDS]>,
    /// Tier 3 T §3.4 — the Places scan's memo of natural tops. Session only: never
    /// saved, digested or sent, emptied by [`World::clear`], and it never decides
    /// what is scanned or found (a missing top is generated at once).
    pub places_memo: crate::bloom::natural::NaturalCache,
    /// Tier 3 S5 (review of the S5 diff, M2) — the Bloomery feed search's memo
    /// (`places::mill::FeedMemo`). Session only: never saved, digested or sent,
    /// emptied by [`World::clear`] and by every Places restore, and it never
    /// changes what a machine does.
    pub(crate) bloomery_feed: crate::places::mill::FeedMemo,
    /// Tier 3 S8b P3 — every blimp's hull as a grapple sees it (`blimp::SkyHull`). Transient:
    /// never saved, digested or sent. The authority's blimp pass (`blimp::rest`) rebuilds it each
    /// tick from the ECS; a joined client rebuilds it from the mob mirror's raw blimp positions
    /// when a state update lands. Emptied by [`World::clear`].
    pub sky_hulls: Vec<crate::blimp::SkyHull>,
    /// Tier 3 S3 (T §5.2) — the cells of logs a Sawmill felled since the leaf-decay pass last ran, each
    /// with the mill that felled it: a machine phase holds no `LeafDecaySystem`, so it leaves them here
    /// and the pass that owns decay (the host client's, or a dedicated server's) drains them into
    /// `on_mill_log_felled` before it ticks. Session only: never saved, digested or sent, emptied by [`World::clear`].
    log_falls: Vec<((i32, i32, i32), (i32, i32, i32))>,
}

/// The most feasts [`World::feast_events`] holds undrained.
pub const FEAST_EVENTS_CAP: usize = 32;

/// #19 Rig Studio — one placed authored rig: where it stands, which way it
/// faces, and the `RiggedModel` (skeleton + per-part block assignments).
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct RigDisplay {
    pub pos: [f32; 3],
    pub yaw: f32,
    pub rig: crate::skeleton::RiggedModel,
    /// #19 — which inherited clip this rig plays (author's pick in the Rig
    /// Studio; Walk for every rig placed before the picker existed).
    ///
    /// **Deliberately `serde(skip)`.** `RigDisplay` is serialised INSIDE
    /// `WorldSave.rigs`, a `Vec` in the middle of a positional bincode blob:
    /// appending a field to the element type would shift every byte after it and
    /// silently corrupt the fields that follow (`exhibits`, `composters`,
    /// `saved_mobs`, …) in any save that already contains a rig. The clip
    /// therefore rides the index-aligned `WorldSave.rig_clips` side table, which
    /// IS a genuine append at the end of the blob.
    #[serde(skip)]
    pub clip: crate::anim_set::AnimClip,
}

/// Phase B2b — mark the column holding block `pos` edited in `set` (the
/// `World::edited_columns` field), unless world-gen is running (`worldgen_depth`).
/// A free function so a `&mut` accessor can mark through a disjoint field
/// borrow while it hands out its reference.
fn note_edit(
    set: &mut Option<ahash::AHashSet<(i32, i32)>>,
    worldgen_depth: u32,
    pos: (i32, i32, i32),
) {
    if worldgen_depth == 0
        && let Some(set) = set
    {
        let cs = CHUNK_SIZE as i32;
        set.insert((pos.0.div_euclid(cs), pos.2.div_euclid(cs)));
    }
}

/// A [`World::save_copy`] is written on another thread.
#[cfg(not(target_arch = "wasm32"))]
const _: () = {
    const fn can_move_to_a_thread<T: Send + 'static>() {}
    can_move_to_a_thread::<World>();
};

impl World {
    pub fn new() -> Self {
        Self {
            quest_scope: None,
            chunks: AHashMap::new(),
            evicted: AHashMap::new(),
            evicted_columns: ahash::AHashSet::new(),
            worldgen_depth: 0,
            worldgen_top: WORLD_HEIGHT - 1,
            edited_columns: None,
            tables_gone: None,
            support_log: std::collections::BTreeSet::new(),
            support_sections: std::collections::BTreeSet::new(),
            support_rechecks: std::collections::BTreeSet::new(),
            attachment_log: None,
            disk_chunks: Arc::default(),
            block_entities: AHashMap::new(),
            drying_racks: AHashMap::new(),
            village_anchors: AHashMap::new(),
            populated_villages: ahash::AHashSet::new(),
            village_bells: Vec::new(),
            construction_anchors: AHashMap::new(),
            presettled: std::collections::BTreeMap::new(),
            site_spills: Vec::new(),
            architect_plaques: AHashMap::new(),
            pending_legacy_meat_drops: Vec::new(),
            village_treasuries: AHashMap::new(),
            active_raids: Vec::new(),
            raid_scheduler: crate::raid::RaidScheduler::new(),
            raid_kills: AHashMap::new(),
            plan_registry: crate::plan_registry::PlanRegistry::new(),
            micro_registry: crate::micro_model_registry::MicroModelRegistry::new(),
            override_registry: crate::override_registry::OverrideRegistry::new(),
            player_wardrobe: crate::override_registry::OverrideRegistry::new(),
            workshop: crate::workshop::WorkshopProjects::new(),
            is_workshop: false,
            trial_running: false,
            shelf_days: std::collections::HashMap::new(),
            world_type: "normal".to_string(),
            ground: "grass".to_string(),
            water_depth: 3,
            time_lock: "cycle".to_string(),
            mobs_enabled: true,
            keep_inventory: false,
            generator: crate::biome::Generator::V2,
            waypoints: Vec::new(),
            exhibits: Vec::new(),
            beacon_browse_cache: Vec::new(),
            procgen_plaque_sources: ahash::AHashSet::new(),
            plan_keep: crate::plan_keep::PlanKeep::default(),
            plan_tables: crate::plan_tables::PlanTables::default(),
            gates: crate::gates::Gates::default(),
            works: crate::works::table::Works::default(),
            defer_works_reconcile: false,
            works_cells: crate::works::build::CellIndex::default(),
            works_holds: crate::works::raise::Holds::default(),
            works_garlands: crate::works::plaque::Garlands::default(),
            render_hidden: ahash::AHashSet::new(),
            falling_visuals: Default::default(),
            brigand_hideouts: AHashMap::new(),
            salt_licks: ahash::AHashSet::new(),
            tapped_rubber_logs: ahash::AHashMap::new(),
            bounties: Vec::new(),
            bounty_next_id: 0,
            bounty_last_refresh_tick: 0,
            satoshi: crate::satoshi::SatoshiState::default(),
            plots: Vec::new(),
            authors: crate::authorship::Authorship::new(),
            use_record: crate::use_record::UseRecord::default(),
            path_wear: crate::path_wear::PathWear::default(),
            plan_builds: crate::plan_builds::PlanBuilds::default(),
            plot_succession: crate::succession::Succession::default(),
            site_boards: std::collections::BTreeMap::new(),
            site_board_days: std::collections::BTreeMap::new(),
            market_hubs: Vec::new(),
            face_attachments: AHashMap::new(),
            total_work: 0,
            total_ticks: 0,
            block_meta: AHashMap::new(),
            crop_clocks: AHashMap::new(),
            scheduler: crate::block_update::UpdateScheduler::new(),
            power: crate::power::PowerState::default(),
            hostile_acts: crate::hostile_acts::HostileActLedger::new(),
            rigs: Vec::new(),
            sim_tally: crate::sim_lend::SimTally::default(),
            pop_exposure: AHashMap::new(),
            feast_events: Vec::new(),
            feast_days: std::collections::BTreeMap::new(),
            pace: 0,
            places: crate::places::state::Places::default(),
            free_cells: std::collections::BTreeMap::new(),
            places_memo: crate::bloom::natural::NaturalCache::default(),
            bloomery_feed: crate::places::mill::FeedMemo::default(),
            sky_hulls: Vec::new(),
            log_falls: Vec::new(),
        }
    }

    /// Advance the per-world active-tick clock (the world-clock). Called once
    /// per sim tick from both `GameState::tick` and `GameServer::tick` while
    /// the world is being played. Saturating — a world-clock never wraps.
    pub fn tick_world_clock(&mut self) {
        self.total_ticks = self.total_ticks.saturating_add(1);
    }

    /// Tally `work` proof-of-play units into the world's lifetime `total_work`.
    /// `work` is `crafting::block_work(block)` for a successful `can_harvest`
    /// break, or `0` for non-harvest / creative / instant breaks (no work done).
    pub fn add_work(&mut self, work: u64) {
        self.total_work = self.total_work.saturating_add(work);
    }

    /// Apply the world's `time_lock` to a raw cyclic world-time value (0–23999)
    /// and return the **effective** world-time that sky, lighting, and mob-spawn
    /// systems should use.
    ///
    /// - `"cycle"` (default) — returns `raw` unchanged; normal day/night cycle.
    /// - `"day"`   — returns `12000` (solar noon, peak brightness).
    /// - `"night"` — returns `0` (midnight, minimum brightness).
    ///
    /// The Workshop is always day, whatever its `time_lock` says: it is a
    /// creative authoring room, and its saved metas (made before this rule,
    /// still `"cycle"`) must not go dark at midnight under the light rule.
    ///
    /// All consumers that need day/night information should call this rather than
    /// using the raw world-time directly, so blank-canvas worlds with a locked
    /// time work consistently across sky colour, mob spawning, and brigand AI.
    #[inline]
    pub fn effective_world_time(&self, raw: u32) -> u32 {
        if self.is_workshop {
            return 12000;
        }
        match self.time_lock.as_str() {
            "day"   => 12000,
            "night" => 0,
            _       => raw, // "cycle" or any unrecognised value → live clock
        }
    }

    /// Salt feature — full scan of every loaded chunk for SALT_LICK
    /// blocks; rebuilds `salt_licks`. Called at load-time from
    /// `WorldSave::load_finalise` (or equivalent post-load hook) so
    /// the index is consistent with the freshly-restored chunk data
    /// without needing to serialise the index separately.
    pub fn rebuild_salt_lick_index(&mut self) {
        let cs = crate::chunk::CHUNK_SIZE as i32;
        // Collect into a Vec first so the iter_chunks borrow is released
        // before we mutate self.salt_licks.
        let found: Vec<(i32, i32, i32)> = self
            .iter_chunks()
            .flat_map(|((cx, cy, cz), chunk)| {
                let mut hits: Vec<(i32, i32, i32)> = Vec::new();
                for lx in 0..cs {
                    for ly in 0..cs {
                        for lz in 0..cs {
                            let block = chunk.get(
                                lx as usize, ly as usize, lz as usize,
                            );
                            if block == crate::block::SALT_LICK {
                                hits.push((
                                    cx * cs + lx,
                                    cy * cs + ly,
                                    cz * cs + lz,
                                ));
                            }
                        }
                    }
                }
                hits
            })
            .collect();
        self.salt_licks.clear();
        for entry in found {
            self.salt_licks.insert(entry);
        }
    }

    /// Rubber feature — full scan of loaded chunks for
    /// RUBBER_LOG_TAPPED blocks; rebuilds `tapped_rubber_logs` with
    /// each entry stamped at `load_tick`. The cooldown clock continues
    /// from the load tick so players don't get instant ready-again
    /// from a save+load cycle.
    pub fn rebuild_tapped_rubber_logs_index(&mut self, load_tick: u64) {
        let cs = crate::chunk::CHUNK_SIZE as i32;
        let found: Vec<(i32, i32, i32)> = self
            .iter_chunks()
            .flat_map(|((cx, cy, cz), chunk)| {
                let mut hits: Vec<(i32, i32, i32)> = Vec::new();
                for lx in 0..cs {
                    for ly in 0..cs {
                        for lz in 0..cs {
                            let block = chunk.get(
                                lx as usize, ly as usize, lz as usize,
                            );
                            if block == crate::block::RUBBER_LOG_TAPPED {
                                hits.push((
                                    cx * cs + lx,
                                    cy * cs + ly,
                                    cz * cs + lz,
                                ));
                            }
                        }
                    }
                }
                hits
            })
            .collect();
        self.tapped_rubber_logs.clear();
        for entry in found {
            self.tapped_rubber_logs.insert(entry, load_tick);
        }
    }

    /// Spec 27 Phase 5 — populate `plan_registry` from the engine-
    /// bundled `.plan.json` files. Called once during world init so
    /// village procgen has content to sample from. Idempotent; safe
    /// to call multiple times (replaces the existing registry).
    pub fn load_bundled_plans(&mut self) {
        self.plan_registry = crate::plan_registry::PlanRegistry::bundled().clone();
    }

    /// Owner-inbox #18 — register the engine's built-in micro-model overrides
    /// into `micro_registry`. Called at client world init (after
    /// `load_bundled_plans`). A registered block renders its baked sub-voxel
    /// shell instead of its default billboard/cube; the renderer uploads the
    /// per-type shell geometry via `Renderer::sync_micro_models`. Today: the hand
    /// lantern's two shells (`micro_model_assets`).
    pub fn load_bundled_micro_models(&mut self, registry: &crate::block::BlockRegistry) {
        crate::micro_model_assets::register_builtin_micro_models(&mut self.micro_registry, registry);
    }

    pub fn get_chunk(&self, cx: i32, cy: i32, cz: i32) -> Option<&Chunk> {
        self.chunks.get(&(cx, cy, cz)).map(Arc::as_ref)
    }

    /// Kept for API symmetry with `get_chunk` — every current mutation path
    /// (block placement, worldgen, save/load) goes through higher-level
    /// setters rather than a raw `&mut Chunk`, so this has no caller yet.
    #[allow(dead_code)]
    pub fn get_chunk_mut(&mut self, cx: i32, cy: i32, cz: i32) -> Option<&mut Chunk> {
        self.chunks.get_mut(&(cx, cy, cz)).map(Arc::make_mut)
    }

    /// A joiner's live leaf edit. The renderer can decline to tint this cell without
    /// inventing placement history or waking an evicted column.
    pub(crate) fn preserve_leaf_colour(&mut self, x: i32, y: i32, z: i32) {
        let (key, idx) = free_index(x, y, z);
        if let Some(chunk) = self.chunks.get_mut(&key).or_else(|| self.evicted.get_mut(&key)) {
            Arc::make_mut(chunk).preserve_leaf_colour(idx);
        }
    }

    /// A live copy of a section the evicted store also holds, which no game path
    /// makes: for the test that a checkpoint refuses one.
    #[cfg(all(test, not(target_arch = "wasm32")))]
    pub(crate) fn force_live_chunk(&mut self, cx: i32, cy: i32, cz: i32, chunk: Chunk) {
        self.chunks.insert((cx, cy, cz), Arc::new(chunk));
    }

    pub fn insert_chunk(&mut self, cx: i32, cy: i32, cz: i32, chunk: Chunk) {
        // A section has one home, and the evicted copy is the one a save keeps
        // and a stream-in brings back (`persistable_chunks`, `restore_column`).
        if self.evicted.contains_key(&(cx, cy, cz)) {
            return;
        }
        self.falling_visuals.invalidate_section((cx, cy, cz));
        self.chunks.insert((cx, cy, cz), Arc::new(chunk));
        // Tier 3 S9-4 — a stage volume's chunk arriving starts its pass again.
        if !self.works_cells.is_empty() {
            crate::works::build::volume_chunk_changed(self, cx, cz);
        }
    }

    /// Tier 3 S3 (T §11.2, "Chunk records") — [`Self::insert_chunk`] for a chunk a file or an archive
    /// brought with its free mask (`chunk_record::decode`): the mask goes back beside the chunk, and
    /// a chunk loaded with none leaves the cell with none (a load replaces the section whole). A
    /// section the evicted store holds is left as it is, mask and all, as `insert_chunk` leaves it.
    pub fn insert_chunk_with_free(
        &mut self,
        cx: i32,
        cy: i32,
        cz: i32,
        chunk: Chunk,
        free: Option<crate::chunk_record::FreeMask>,
    ) {
        let key = (cx, cy, cz);
        if self.evicted.contains_key(&key) {
            return;
        }
        self.falling_visuals.invalidate_section(key);
        self.chunks.insert(key, Arc::new(chunk));
        if !self.works_cells.is_empty() {
            crate::works::build::volume_chunk_changed(self, cx, cz);
        }
        match free {
            Some(mask) => {
                self.free_cells.insert(key, mask);
            }
            None => {
                self.free_cells.remove(&key);
            }
        }
    }

    pub fn has_chunk(&self, cx: i32, cy: i32, cz: i32) -> bool {
        self.chunks.contains_key(&(cx, cy, cz))
    }

    /// Drop the live chunk at `(cx, cy, cz)`, if any (side tables are the
    /// caller's). A joiner taking in a pushed all-air chunk removes its own
    /// copy rather than store an empty one: an absent section reads as open
    /// sky and costs nothing (`chunk_intake`).
    ///
    /// Tier 3 S3 (T §6.2, review of C3) — the section's free mask goes only when a live chunk really
    /// went: a mask beside a chunk this call leaves held (an evicted one, which still counts as held)
    /// is kept, so restoring that column brings its free bits back.
    pub fn remove_chunk(&mut self, cx: i32, cy: i32, cz: i32) {
        self.falling_visuals.invalidate_section((cx, cy, cz));
        if self.chunks.remove(&(cx, cy, cz)).is_some() {
            self.free_cells.remove(&(cx, cy, cz));
            if !self.works_cells.is_empty() {
                crate::works::build::volume_chunk_changed(self, cx, cz);
            }
        }
    }

    /// Keep slice 3 — drop every held section `named` doesn't say yes to, live or
    /// evicted. A restore keeps the sections its manifest binds: a file the manifest
    /// doesn't name is a stale one (the section was empty when the run saved), and the
    /// layout puts back an empty section where the run held one.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn retain_sections(&mut self, named: impl Fn(&(i32, i32, i32)) -> bool) {
        self.chunks.retain(|key, _| named(key));
        self.evicted.retain(|key, _| named(key));
        self.free_cells.retain(|key, _| named(key));
    }

    /// The highest section of column `(cx, cz)` holding a real block (live or
    /// evicted), if any. Above it every cell is air.
    pub fn top_block_section(&self, cx: i32, cz: i32) -> Option<i32> {
        (0..=MAX_CHUNK_Y).rev().find(|&cy| {
            self.chunks
                .get(&(cx, cy, cz))
                .or_else(|| self.evicted.get(&(cx, cy, cz)))
                .is_some_and(|c| !c.is_empty())
        })
    }

    /// The top cell (Y) of the highest section holding a real block in the
    /// column containing block `(x, z)`, or `-1` when it holds none. Every
    /// top-down block scan starts here instead of at `WORLD_HEIGHT - 1`, so a
    /// column costs what it holds, not the world's height (a v2 column is never
    /// above [`V2_WORLD_TOP`]).
    pub fn column_top_y(&self, x: i32, z: i32) -> i32 {
        let cs = CHUNK_SIZE as i32;
        self.top_block_section(x.div_euclid(cs), z.div_euclid(cs))
            .map_or(-1, |cy| (cy + 1) * cs - 1)
    }

    /// The top cell (Y) the sky-light pass covers in column `(cx, cz)`: the
    /// top of its highest live section (empty or not), but never below
    /// [`V2_WORLD_TOP`] — so a column of the old 96-block world gets exactly
    /// the sections and light it always did, and only a column built or
    /// generated higher pays for more. Above it every section is absent and
    /// reads as open sky (`sky_light_at` = 15).
    pub fn light_top(&self, cx: i32, cz: i32) -> i32 {
        let cs = CHUNK_SIZE as i32;
        (0..=MAX_CHUNK_Y)
            .rev()
            .find(|&cy| self.chunks.contains_key(&(cx, cy, cz)))
            .map_or(V2_WORLD_TOP, |cy| ((cy + 1) * cs - 1).max(V2_WORLD_TOP))
    }

    /// The chunk a write conjures at `(cx, cy, cz)` outside world-gen. Above
    /// every live section of an already-present column it is open sky (sky
    /// light 15 everywhere — what the absent section read as a moment ago), so
    /// a torch or a glass pane placed in the open air above the terrain does
    /// not sit in a dark box; the light update re-runs the column's sky pass if
    /// the write blocks the sky. Otherwise (world-gen, a gap below the top, an
    /// empty column) it starts dark, as before: the sky pass relies on that
    /// below the first opaque block.
    fn conjured_chunk(&self, cx: i32, cy: i32, cz: i32) -> Chunk {
        let above_column = self.worldgen_depth == 0
            && (0..cy).any(|y| self.chunks.contains_key(&(cx, y, cz)))
            && !(cy + 1..=MAX_CHUNK_Y).any(|y| self.chunks.contains_key(&(cx, y, cz)));
        if above_column { Chunk::new_open_sky() } else { Chunk::new() }
    }

    /// Record that the `.chunk` file for `key` was read in or written by this
    /// session (see the `disk_chunks` field).
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    pub(crate) fn note_disk_chunk(&self, key: (i32, i32, i32)) {
        self.disk_chunks
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .insert(key);
    }

    /// Forget every known chunk file — on a change of world folder only. A new
    /// set, not a cleared one: a save copy of the old world still holds the old
    /// set, and what it notes there must not reach the next world.
    pub(crate) fn forget_disk_chunks(&mut self) {
        self.disk_chunks = Arc::default();
    }

    /// Whether this session read in or wrote the `.chunk` file for `key` — the
    /// only chunk files a save may delete (Spec 02 §8.4).
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    pub(crate) fn knows_disk_chunk(&self, key: (i32, i32, i32)) -> bool {
        self.disk_chunks
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .contains(&key)
    }

    /// Phase B2b — start recording which columns are edited (see the
    /// `edited_columns` field). Idempotent; a hosted server calls it on the
    /// world it pushes from.
    pub fn track_edited_columns(&mut self) {
        self.edited_columns.get_or_insert_with(ahash::AHashSet::new);
    }

    /// Phase B2b — the columns edited since the last call (none when not
    /// tracking), cleared.
    pub fn take_edited_columns(&mut self) -> Vec<(i32, i32)> {
        self.edited_columns
            .as_mut()
            .map(|set| set.drain().collect())
            .unwrap_or_default()
    }

    /// C3b-fix-d (A-L5) — start logging the cells that stop being a crafting
    /// table (see the `tables_gone` field). Idempotent; a server calls it on
    /// the world it runs on.
    pub fn track_tables_gone(&mut self) {
        self.tables_gone.get_or_insert_with(Vec::new);
    }

    /// C3b-fix-d (A-L5) — the cells that stopped being a crafting table since
    /// the last call, oldest first (none when not tracking), cleared.
    pub fn take_tables_gone(&mut self) -> Vec<(i32, i32, i32)> {
        self.tables_gone.as_mut().map(std::mem::take).unwrap_or_default()
    }

    /// pt1124 — up to `max` logged changed cells, in cell order, taken off the
    /// support log (`support::tick_support`); the rest wait for the next pass.
    pub fn take_support_cells(&mut self, max: usize) -> Vec<(i32, i32, i32)> {
        let mut out = Vec::with_capacity(max.min(self.support_log.len()));
        while out.len() < max {
            let Some(cell) = self.support_log.pop_first() else { break };
            out.push(cell);
        }
        out
    }

    /// pt1124 review 9 — up to `max` sections whose changes overflowed the
    /// cell log, in order, taken off for a rescan (`support::tick_support`).
    pub fn take_support_sections(&mut self, max: usize) -> Vec<(i32, i32, i32)> {
        let mut out = Vec::with_capacity(max.min(self.support_sections.len()));
        while out.len() < max {
            let Some(section) = self.support_sections.pop_first() else { break };
            out.push(section);
        }
        out
    }

    /// pt1124 — drop the support log unread: a joined client's world, whose
    /// server runs the support pass and sends what it drops.
    pub fn discard_support_log(&mut self) {
        self.support_log.clear();
        self.support_sections.clear();
        self.support_rechecks.clear();
    }

    /// pt1124 — how many changed cells wait for the support pass.
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn support_log_len(&self) -> usize {
        self.support_log.len()
    }

    /// pt1124 review 9 — how many overflowed sections wait for a rescan.
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn support_sections_len(&self) -> usize {
        self.support_sections.len()
    }

    /// pt1124 review 3 items 6 and 7 — every player-placed torch and lantern in
    /// a section brought in from a save (or back from the evicted store) is
    /// queued for one support check ([`World::take_support_rechecks`]). The
    /// support log is runtime-only and a save does not settle it, so a collapse
    /// cut by a save resumes after the load: each link still hanging falls then,
    /// as one item. Only placed blocks (the placed bit a save keeps): world-gen
    /// torches are never checked here, as some bundled village plans hang one
    /// in mid-air (a town hall's four, a cabin's), and a never-saved section is
    /// never loaded.
    pub fn note_loaded_for_support(&mut self, key: (i32, i32, i32)) {
        let Some(chunk) = self.chunks.get(&key).filter(|c| c.holds_any(block::may_attach)) else { return };
        let cs = CHUNK_SIZE as i32;
        let (bx, by, bz) = (key.0 * cs, key.1 * cs, key.2 * cs);
        for ly in 0..CHUNK_SIZE {
            for lz in 0..CHUNK_SIZE {
                for lx in 0..CHUNK_SIZE {
                    if block::may_attach(chunk.get(lx, ly, lz)) && chunk.is_placed(lx, ly, lz) {
                        self.support_rechecks.insert((bx + lx as i32, by + ly as i32, bz + lz as i32));
                    }
                }
            }
        }
    }

    /// pt1124 review 3 items 6 and 7 — up to `max` queued load rechecks, in
    /// cell order (`support::tick_support` checks each cell itself).
    pub fn take_support_rechecks(&mut self, max: usize) -> Vec<(i32, i32, i32)> {
        let mut out = Vec::with_capacity(max.min(self.support_rechecks.len()));
        while out.len() < max {
            let Some(cell) = self.support_rechecks.pop_first() else { break };
            out.push(cell);
        }
        out
    }

    /// How many loaded torches and lanterns wait for their support check.
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn support_rechecks_len(&self) -> usize {
        self.support_rechecks.len()
    }

    /// pt1124 review 10 — whether any support work is waiting (cells or
    /// overflowed sections).
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn support_pending(&self) -> bool {
        !self.support_log.is_empty() || !self.support_sections.is_empty() || !self.support_rechecks.is_empty()
    }

    /// C3c-3b — start logging face-attachment changes (see the
    /// `attachment_log` field). Idempotent; a server calls it on the world it
    /// runs on.
    pub fn track_attachment_changes(&mut self) {
        self.attachment_log.get_or_insert_with(Vec::new);
    }

    /// C3c-3b — the faces whose attachment changed since the last call,
    /// oldest first (none when not tracking), cleared.
    pub fn take_attachment_changes(&mut self) -> Vec<((i32, i32, i32), u8)> {
        self.attachment_log.as_mut().map(std::mem::take).unwrap_or_default()
    }

    /// C3c-3b — log a change to the attachment on face `face_idx` of the
    /// block at `pos` (no-op when not tracking). The setters below call it;
    /// a change made in place through [`World::face_attachment_at_mut`] (a
    /// laid Blueprint developing) must call it too.
    pub fn note_attachment_change(&mut self, pos: (i32, i32, i32), face_idx: usize) {
        if face_idx >= 6 {
            return;
        }
        if let Some(log) = self.attachment_log.as_mut() {
            if log.len() >= MAX_ATTACHMENT_CHANGES_LOGGED {
                log.remove(0);
            }
            log.push((pos, face_idx as u8));
        }
    }

    /// Phase B2b — record an edit at block `pos` (no-op inside world-gen or
    /// when not tracking). Every World setter that changes what a joiner
    /// would see calls it; a raw write to a side table must call it too.
    pub fn mark_edited(&mut self, pos: (i32, i32, i32)) {
        note_edit(&mut self.edited_columns, self.worldgen_depth, pos);
    }

    /// Tier 3 S6a (tests) — run `f` as world generation runs: every write inside has `edit` false.
    #[cfg(test)]
    pub(crate) fn with_worldgen<R>(&mut self, f: impl FnOnce(&mut Self) -> R) -> R {
        self.worldgen_depth += 1;
        let out = f(self);
        self.worldgen_depth -= 1;
        out
    }

    /// Phase B2b — run `f` with edit tracking paused: a save restore puts back
    /// what a column already held, so it is no edit (the verdict compares a
    /// restored column against generation once).
    pub fn without_edit_tracking<R>(&mut self, f: impl FnOnce(&mut Self) -> R) -> R {
        let tracking = self.edited_columns.take();
        let out = f(self);
        if let Some(mut set) = tracking {
            if let Some(during) = self.edited_columns.take() {
                set.extend(during);
            }
            self.edited_columns = Some(set);
        }
        out
    }

    /// Spec 02 §7.5 — stream a column out. If ANY of its chunks has `persist`,
    /// move ALL of the column's chunks into the evicted store (whole-column, so a
    /// restore never mixes regenerated and restored slices); otherwise drop them
    /// (pristine world-gen regenerates identically). Side tables
    /// (`block_entities` etc.) stay in `World` untouched. Returns true if the
    /// column was kept.
    pub fn evict_column(&mut self, cx: i32, cz: i32) -> bool {
        self.falling_visuals.invalidate_column(cx, cz);
        let keep = (0..=MAX_CHUNK_Y)
            .any(|cy| self.chunks.get(&(cx, cy, cz)).is_some_and(|c| c.persist()));
        for cy in 0..=MAX_CHUNK_Y {
            if let Some(chunk) = self.chunks.remove(&(cx, cy, cz))
                && keep
            {
                self.evicted.insert((cx, cy, cz), chunk);
            }
        }
        if keep {
            self.evicted_columns.insert((cx, cz));
        }
        // Tier 3 S9-4 — a stage volume's column leaving starts its pass again (and pauses its completion).
        if !self.works_cells.is_empty() {
            crate::works::build::volume_chunk_changed(self, cx, cz);
        }
        keep
    }

    /// Drop a column outright — its live chunks and any evicted copy — with
    /// nothing kept. For a joiner letting go of a column its server pushed
    /// (Phase B2a, `chunk_intake`): the server pushes it afresh on return, so
    /// a stale copy must never be restored. Side tables are the caller's.
    pub fn discard_column(&mut self, cx: i32, cz: i32) {
        self.falling_visuals.invalidate_column(cx, cz);
        self.evicted_columns.remove(&(cx, cz));
        for cy in 0..=MAX_CHUNK_Y {
            self.chunks.remove(&(cx, cy, cz));
            self.evicted.remove(&(cx, cy, cz));
            self.free_cells.remove(&(cx, cy, cz));
        }
    }

    /// Spec 02 §7.5 — bring an evicted column back into `chunks`. Returns true
    /// if any evicted chunk was present; the caller must then NOT run
    /// `generate_column` for it (it would refill dug-out empty chunks). An
    /// evicted chunk overwrites any world-gen spill a neighbour's generation left
    /// at the same position while the column was out.
    pub fn restore_column(&mut self, cx: i32, cz: i32) -> bool {
        self.evicted_columns.remove(&(cx, cz));
        let mut any = false;
        for cy in 0..=MAX_CHUNK_Y {
            if let Some(mut chunk) = self.evicted.remove(&(cx, cy, cz)) {
                if !chunk.mesh_dirty {
                    Arc::make_mut(&mut chunk).mesh_dirty = true;
                }
                self.chunks.insert((cx, cy, cz), chunk);
                // A support check its neighbours could not finish while it was
                // out (a Keep load returns some columns straight to the store).
                self.note_loaded_for_support((cx, cy, cz));
                any = true;
            }
        }
        if any && !self.works_cells.is_empty() {
            crate::works::build::volume_chunk_changed(self, cx, cz);
        }
        any
    }

    /// True if the column has chunks in the evicted store.
    pub fn is_column_evicted(&self, cx: i32, cz: i32) -> bool {
        self.evicted_columns.contains(&(cx, cz))
    }

    /// Spec 02 §7.5 — is the column holding block `(x, z)` in the evicted
    /// store? Block reads see its real blocks (read-through); a block write
    /// there goes through to the store, so a remote edit is kept. The sims use
    /// the wider [`World::is_column_present_at`] as their barrier.
    #[inline]
    pub fn is_evicted_at(&self, x: i32, z: i32) -> bool {
        !self.evicted_columns.is_empty()
            && self.evicted_columns.contains(&(
                x.div_euclid(CHUNK_SIZE as i32),
                z.div_euclid(CHUNK_SIZE as i32),
            ))
    }

    /// Spec 02 §7.5 — is the column holding block `(x, z)` present: generated
    /// or restored into the live chunks, so at least one of its chunks holds a
    /// real block? False for a column never loaded, one dropped on stream-out,
    /// and an evicted one (its chunks sit in the evicted store). An empty chunk
    /// does not count: block-light BFS leaves light-only chunks in a
    /// never-loaded neighbour, and `generate_column` refills those as absent.
    ///
    /// The world sims (water, lava, fire, sapling growth, entity physics and
    /// mob AI) treat a column that is not present as a barrier: they neither
    /// write into it nor tick inside it. A `set_block` into a never-loaded
    /// column conjures a chunk (known debt), and `generate_column` skips a
    /// non-empty chunk, so a stray lava cell there left the streamed-in column
    /// without its bedrock and stone in that slice (Phase B1 review).
    #[inline]
    pub fn is_column_present_at(&self, x: i32, z: i32) -> bool {
        self.column_holds_blocks(x.div_euclid(CHUNK_SIZE as i32), z.div_euclid(CHUNK_SIZE as i32))
    }

    /// Does live column `(cx, cz)` hold at least one real block? The one test
    /// for "this column has been generated or loaded" ([`Self::is_column_present_at`]
    /// by column index). Empty chunks never count: light, `set_block(AIR)` and
    /// `set_placed` all conjure empty sections in a column nobody has generated
    /// yet, and a loader that took those for a loaded column left it without
    /// its terrain (Spec 02 §7.5.1).
    #[inline]
    pub fn column_holds_blocks(&self, cx: i32, cz: i32) -> bool {
        (0..=MAX_CHUNK_Y)
            .any(|cy| self.chunks.get(&(cx, cy, cz)).is_some_and(|c| !c.is_empty()))
    }

    /// Has the section `(cx, cy, cz)` been edited since generation, or did it
    /// come from a save or the network: its chunk's persist mark (what a save
    /// writes a column for), or any chunk of it held in the evicted store? A
    /// section nobody has touched reads `false`, as does one that is not loaded.
    pub fn section_edited(&self, cx: i32, cy: i32, cz: i32) -> bool {
        self.evicted_columns.contains(&(cx, cz))
            || self.evicted.contains_key(&(cx, cy, cz))
            || self.chunks.get(&(cx, cy, cz)).is_some_and(|c| c.persist())
    }

    /// Test setup: forget every edit made while building the scene, as if the
    /// world had just been generated (`set_block` marks a chunk for saving).
    #[cfg(test)]
    pub(crate) fn forget_edits(&mut self) {
        for c in self.chunks.values_mut() {
            Arc::make_mut(c).clear_persist();
        }
    }

    /// The chunk a block/placed-bit write at `(cx, cy, cz)` lands in: the
    /// evicted store for an evicted column (write-through — never a stray in
    /// `chunks` that restore/save would silently discard), else `chunks`.
    /// Creates the chunk if absent, as before.
    fn chunk_for_block_write(&mut self, cx: i32, cy: i32, cz: i32) -> &mut Chunk {
        if self.evicted_columns.contains(&(cx, cz)) {
            Arc::make_mut(self.evicted.entry((cx, cy, cz)).or_insert_with(|| Arc::new(Chunk::new())))
        } else {
            if !self.chunks.contains_key(&(cx, cy, cz)) {
                let fresh = self.conjured_chunk(cx, cy, cz);
                self.chunks.insert((cx, cy, cz), Arc::new(fresh));
            }
            Arc::make_mut(self.chunks.get_mut(&(cx, cy, cz)).expect("inserted above"))
        }
    }

    /// Read-side twin of `chunk_for_block_write`: `chunks`, then (on a miss)
    /// the evicted store.
    #[inline]
    pub(crate) fn chunk_for_block_read(&self, cx: i32, cy: i32, cz: i32) -> Option<&Chunk> {
        match self.chunks.get(&(cx, cy, cz)) {
            Some(c) => Some(c),
            None if !self.evicted.is_empty() => self.evicted.get(&(cx, cy, cz)).map(Arc::as_ref),
            None => None,
        }
    }

    /// True if light writes to this chunk column must be dropped (evicted:
    /// light isn't persisted and restore recomputes it).
    #[inline]
    fn light_write_dropped(&self, cx: i32, cz: i32) -> bool {
        !self.evicted_columns.is_empty() && self.evicted_columns.contains(&(cx, cz))
    }

    /// Does this world's generator lay the fixed flat floor (y 79) rather than
    /// biome terrain? True for `"flat"`, and for the retired built-in Gallery
    /// type ([`crate::save::RETIRED_GALLERY_WORLD_TYPE`]) — a save still carrying
    /// it loads as a plain flat world (the Gallery is now an external
    /// `.axeworld` pack), never biome terrain under its maze, never a panic.
    /// World metas are normalised on load, so the retired string only reaches
    /// here via a hand-written scenario def.
    pub fn has_flat_floor(&self) -> bool {
        self.world_type == "flat" || self.world_type == crate::save::RETIRED_GALLERY_WORLD_TYPE
    }

    /// Mirror a world meta's generation + rule flags onto this live `World`
    /// (the runtime mirrors above). Every world-entry seam calls it BEFORE any
    /// column is generated — a local load, the hosted server's `initial_load`,
    /// and a joiner building the host's world from `JoinAccept` (T2-9) — so
    /// they can't drift apart. Explosives and fire spread live on the game /
    /// server state, not here.
    pub fn apply_meta_rules(&mut self, meta: &crate::save::WorldMeta) {
        self.is_workshop = meta.is_workshop;
        self.world_type = meta.world_type.clone();
        self.ground = meta.ground.clone();
        self.water_depth = meta.water_depth;
        self.time_lock = meta.time_lock.clone();
        self.mobs_enabled = meta.mobs_enabled;
        self.keep_inventory = meta.keep_inventory;
        // Tier 3 T §2.2 — the simulation's copy of the pace. Every load path
        // refuses a pace above 3 first (`WorldMeta::runnable`); a value that
        // slipped through would play as no turn.
        self.pace = if meta.pace <= crate::save::PACE_MAX { meta.pace } else { 0 };
        // Every load path refuses an unknown generator before its meta gets
        // here (`save::read_world_meta`, `world_archive::unpack_world`,
        // `JoinedWorld::from_accept`).
        self.generator = meta.generator().expect("a world with an unknown generator is refused at load");
    }

    /// Phase B2b — a fresh, empty world with this one's generation inputs
    /// (the Workshop void, the world type, the flat floor and its water
    /// depth): what `generate_column` reads besides the `BiomeGenerator`
    /// (the seed). `chunk_verdict` regenerates a column into it to compare.
    pub fn generation_twin(&self) -> World {
        let mut twin = World::new();
        twin.is_workshop = self.is_workshop;
        twin.world_type = self.world_type.clone();
        twin.ground = self.ground.clone();
        twin.water_depth = self.water_depth;
        twin.generator = self.generator;
        twin
    }

    /// Keep slice 2b — call `f` with the world position of every `block` cell
    /// a rescan of column `(cx, cz)` finds: what `register_column_sources` walks
    /// with `get_block` (the sections up to the top one holding a block, read
    /// through to an evicted store), without a hash lookup per cell.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn for_each_cell_of(&self, cx: i32, cz: i32, block: crate::block::BlockId, mut f: impl FnMut((i32, i32, i32))) {
        let cs = CHUNK_SIZE as i32;
        let Some(top) = self.top_block_section(cx, cz) else { return };
        for cy in 0..=top {
            if let Some(chunk) = self.chunk_for_block_read(cx, cy, cz) {
                chunk.for_each_cell_of(block, |x, y, z| {
                    f((cx * cs + x as i32, cy * cs + y as i32, cz * cs + z as i32));
                });
            }
        }
    }

    /// Keep slice 2b — would [`Self::for_each_cell_of`] on column `(cx, cz)`
    /// find `cell`?
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn is_cell_of(&self, cx: i32, cz: i32, cell: (i32, i32, i32), block: crate::block::BlockId) -> bool {
        let cs = CHUNK_SIZE as i32;
        self.top_block_section(cx, cz).is_some_and(|top| cell.1 >= 0 && cell.1 < (top + 1) * cs)
            && self.get_block(cell.0, cell.1, cell.2) == block
    }

    /// Keep slice 2b — which chunks this world holds, and where, by column:
    /// `(column, live sections, evicted sections, evicted column?, any persist?)`,
    /// sorted by column. With the columns' blocks (the save) that is what
    /// [`Self::apply_chunk_layout`] needs to put the world back as it was.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn chunk_layout(&self) -> Result<Vec<ChunkColumnLayout>, String> {
        let mut by_column = std::collections::BTreeMap::<(i32, i32), ChunkColumnLayout>::new();
        let mut note = |&(cx, cy, cz): &(i32, i32, i32), chunk: &Chunk, evicted: bool| -> Result<(), String> {
            let Some(bit) = u32::try_from(cy - LAYOUT_LOWEST_SECTION).ok().filter(|bit| *bit < u32::BITS) else {
                return Err(format!("chunk section {cy} of column ({cx}, {cz}) is out of range"));
            };
            let e = by_column.entry((cx, cz)).or_insert_with(|| ChunkColumnLayout { column: (cx, cz), ..Default::default() });
            if evicted {
                e.evicted_sections |= 1 << bit;
            } else {
                e.live_sections |= 1 << bit;
            }
            e.persist |= chunk.persist();
            Ok(())
        };
        for (pos, chunk) in &self.chunks {
            note(pos, chunk, false)?;
        }
        for (pos, chunk) in &self.evicted {
            note(pos, chunk, true)?;
        }
        for &column in &self.evicted_columns {
            by_column.entry(column).or_insert_with(|| ChunkColumnLayout { column, ..Default::default() }).evicted_column = true;
        }
        Ok(by_column.into_values().collect())
    }

    /// Keep slice 2b — put this world's chunks where `layout` says they were.
    /// A load holds every saved chunk live: an evicted column goes back to the
    /// store, a chunk the run did not hold (a stale file of a column it has
    /// since dropped) goes, and a section the run held empty (never saved)
    /// comes back empty. Files and side tables aren't touched.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn apply_chunk_layout(&mut self, layout: &[ChunkColumnLayout]) {
        let mut held = std::mem::take(&mut self.chunks);
        // An evicted copy wins over a live one, as in `persistable_chunks`.
        held.extend(std::mem::take(&mut self.evicted));
        self.evicted_columns.clear();
        for c in layout {
            let (cx, cz) = c.column;
            // Upward: a section above the column's others comes back open sky.
            for bit in 0..u32::BITS {
                let cy = LAYOUT_LOWEST_SECTION + bit as i32;
                let bit = 1u32 << bit;
                if c.evicted_sections & bit != 0 {
                    let chunk = held.remove(&(cx, cy, cz)).unwrap_or_else(|| Arc::new(Chunk::new()));
                    self.evicted.insert((cx, cy, cz), chunk);
                }
                if c.live_sections & bit != 0 {
                    let chunk = held.remove(&(cx, cy, cz)).unwrap_or_else(|| Arc::new(self.conjured_chunk(cx, cy, cz)));
                    self.chunks.insert((cx, cy, cz), chunk);
                }
                for store in [&mut self.chunks, &mut self.evicted] {
                    if let Some(chunk) = store.get_mut(&(cx, cy, cz)).filter(|chunk| chunk.persist() != c.persist) {
                        let chunk = Arc::make_mut(chunk);
                        if c.persist {
                            chunk.mark_persist();
                        } else {
                            chunk.clear_persist();
                        }
                    }
                }
            }
            if c.evicted_column {
                self.evicted_columns.insert(c.column);
            }
        }
    }

    /// Spec 02 §7.5 — every chunk a save must write: the loaded chunks plus the
    /// evicted store. An evicted chunk wins over a loaded one at the same
    /// position (the loaded one can only be world-gen spill from a neighbour).
    /// The all-air delete rule applies to both.
    pub fn persistable_chunks(&self) -> impl Iterator<Item = ((i32, i32, i32), &Chunk)> {
        self.evicted.iter().map(|(&k, c)| (k, c.as_ref())).chain(
            self.chunks
                .iter()
                .filter(|(k, _)| !self.evicted.contains_key(k))
                .map(|(&k, c)| (k, c.as_ref())),
        )
    }

    /// Spec 02 §7.5.1 — the chunks a client save writes to a world folder (and
    /// packs into an archive): [`Self::persistable_chunks`] in every column that
    /// differs from generation, i.e. that holds at least one `persist` section
    /// (an empty, mined-out one counts) or sits in the evicted store. A column
    /// with no `persist` section is pristine world-gen: it is not written, and
    /// the next load generates it again, exactly as a stream-in does after
    /// `evict_column` dropped it. Column granularity, never per section: every
    /// loader leaves a column with any saved section ungenerated, so a column
    /// written in part would load with holes. The dedicated server's save and
    /// the Keep still write every held chunk (`persistable_chunks`): a Keep
    /// checkpoint binds each held section to its file.
    pub fn saved_chunks(&self) -> impl Iterator<Item = ((i32, i32, i32), &Chunk)> {
        let mut changed: ahash::AHashSet<(i32, i32)> = self.evicted.keys().map(|&(cx, _, cz)| (cx, cz)).collect();
        changed.extend(self.chunks.iter().filter(|(_, c)| c.persist()).map(|(&(cx, _, cz), _)| (cx, cz)));
        self.persistable_chunks().filter(move |((cx, _, cz), _)| changed.contains(&(*cx, *cz)))
    }

    /// Spec 02 §8.4 — what a save of this world would write, as a world of
    /// its own that can be saved while this one plays on. It holds sections and
    /// their free masks only: the caller encodes `world.dat` in the same tick.
    ///
    /// The sections are those `which` names that have a file to write or, mined
    /// out, one to replace. They are shared, not copied: a section this world
    /// changes while the copy holds it is copied then (`Arc::make_mut`), so the
    /// copy keeps this moment. All go in the copy's evicted store, whose columns a
    /// save always writes, so `save::chunks_to_write` and `save::known_empty_chunks`
    /// name the same ones in the copy as here, pristine sections included.
    ///
    /// `None`, with nothing taken, if there are more than `most` of them.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn save_copy(&self, which: crate::save::ChunksToWrite, most: usize) -> Option<Self> {
        let kept: Vec<_> = crate::save::chunks_to_write(self, which)
            .filter(|(key, chunk)| !chunk.is_empty() || (chunk.persist() && self.knows_disk_chunk(*key)))
            .map(|(key, _)| key)
            .collect();
        if kept.len() > most {
            return None;
        }
        let mut copy = Self::new();
        copy.disk_chunks = Arc::clone(&self.disk_chunks);
        copy.evicted.reserve(kept.len());
        for key in kept {
            let section = self.persistable_section(key).expect("named from these sections above");
            copy.evicted.insert(key, Arc::clone(section));
            if let Some(mask) = self.free_cells.get(&key) {
                copy.free_cells.insert(key, *mask);
            }
        }
        Some(copy)
    }

    fn persistable_section(&self, key: (i32, i32, i32)) -> Option<&Arc<Chunk>> {
        self.evicted.get(&key).or_else(|| self.chunks.get(&key))
    }

    /// Which sections this world and a save's copy of it still hold as one.
    #[cfg(all(test, not(target_arch = "wasm32")))]
    pub(crate) fn shares_section(&self, other: &Self, key: (i32, i32, i32)) -> bool {
        matches!((self.persistable_section(key), other.persistable_section(key)), (Some(a), Some(b)) if Arc::ptr_eq(a, b))
    }

    /// Look up one chunk the way `persistable_chunks` sees it (evicted first).
    pub fn persistable_chunk(&self, cx: i32, cy: i32, cz: i32) -> Option<&Chunk> {
        self.persistable_section((cx, cy, cz)).map(Arc::as_ref)
    }

    /// Tier 3 S3 (T §11.2) — the free mask of the chunk at `key` as a save writes it: held means live
    /// or evicted, as [`Self::persistable_chunks`] counts it (eviction leaves the mask alone), so a
    /// chunk streamed out keeps its free bits in its file. `None` when the chunk has no free cell or
    /// this world holds no chunk there.
    pub fn persistable_free_mask(&self, key: (i32, i32, i32)) -> Option<&crate::chunk_record::FreeMask> {
        if !self.evicted.contains_key(&key) && !self.chunks.contains_key(&key) {
            return None;
        }
        self.free_cells.get(&key)
    }

    /// Tier 3 S3 (T §11.2) — the record a chunk file holds for the chunk at `key`: its wire bytes and,
    /// when it has a free cell, its free section (`chunk_record::encode`). The one call every writer
    /// and binder makes, so a chunk file never leaves without its free bits.
    pub fn chunk_record_bytes(&self, key: (i32, i32, i32), chunk: &Chunk) -> Vec<u8> {
        crate::chunk_record::encode(chunk, self.persistable_free_mask(key))
    }

    // ── Spec 20 Phase 2: block-entity convenience accessors ──
    // Pre-refactor call sites that used `world.block_entities.get(&pos)`
    // on the `AHashMap<.., CampfireData>` migrate to `world.campfire_at(pos)`
    // — same semantics, one extra match-on-enum hidden inside the helper.
    // The raw `block_entities` map is still accessible for callers that
    // genuinely need to iterate every block-entity variant (the
    // game-loop tick sweep + save serialisation).

    /// Get the Campfire state at `pos`, if there is one.
    pub fn campfire_at(&self, pos: (i32, i32, i32)) -> Option<&crate::campfire::CampfireData> {
        self.block_entities.get(&pos).and_then(BlockEntityData::as_campfire)
    }

    /// Mutable get for the Campfire state at `pos`.
    pub fn campfire_at_mut(&mut self, pos: (i32, i32, i32)) -> Option<&mut crate::campfire::CampfireData> {
        let e = self.block_entities.get_mut(&pos).and_then(BlockEntityData::as_campfire_mut);
        if e.is_some() {
            note_edit(&mut self.edited_columns, self.worldgen_depth, pos);
        }
        e
    }

    /// Insert a Campfire entry at `pos`. Replaces any prior entry —
    /// callers that care about prior-state preservation must check
    /// first with `campfire_at`.
    pub fn insert_campfire(&mut self, pos: (i32, i32, i32), data: crate::campfire::CampfireData) {
        self.block_entities.insert(pos, BlockEntityData::Campfire(data));
        self.mark_edited(pos);
    }

    /// `Entry::or_insert_with` analog — returns a mutable Campfire
    /// reference, creating a default one if no entry existed yet.
    /// Used by the right-click-fuel-add path that doesn't care whether
    /// the slot was lit prior. If the slot held a different variant
    /// (e.g. a Furnace at this position — should never happen but
    /// guard against it) the entry is overwritten with a default
    /// Campfire.
    pub fn campfire_at_mut_or_default(&mut self, pos: (i32, i32, i32)) -> &mut crate::campfire::CampfireData {
        let is_campfire = matches!(self.block_entities.get(&pos), Some(BlockEntityData::Campfire(_)));
        self.mark_edited(pos);
        if !is_campfire {
            self.block_entities.insert(pos, BlockEntityData::Campfire(crate::campfire::CampfireData::default()));
        }
        match self.block_entities.get_mut(&pos) {
            Some(BlockEntityData::Campfire(c)) => c,
            _ => unreachable!("just inserted Campfire above"),
        }
    }

    /// Iterate every (position, Campfire) pair currently in the
    /// block-entity map. Skips non-Campfire variants. Used by the
    /// per-tick campfire sweep + save serialisation.
    pub fn iter_campfires(&self) -> impl Iterator<Item = ((i32, i32, i32), &crate::campfire::CampfireData)> {
        self.block_entities.iter().filter_map(|(&pos, be)| be.as_campfire().map(|c| (pos, c)))
    }

    /// Get the Furnace state at `pos`, if there is one.
    pub fn furnace_at(&self, pos: (i32, i32, i32)) -> Option<&crate::furnace::FurnaceData> {
        self.block_entities.get(&pos).and_then(BlockEntityData::as_furnace)
    }

    pub fn furnace_at_mut(&mut self, pos: (i32, i32, i32)) -> Option<&mut crate::furnace::FurnaceData> {
        let e = self.block_entities.get_mut(&pos).and_then(BlockEntityData::as_furnace_mut);
        if e.is_some() {
            note_edit(&mut self.edited_columns, self.worldgen_depth, pos);
        }
        e
    }

    pub fn insert_furnace(&mut self, pos: (i32, i32, i32), data: crate::furnace::FurnaceData) {
        self.block_entities.insert(pos, BlockEntityData::Furnace(data));
        self.mark_edited(pos);
    }

    pub fn iter_furnaces(&self) -> impl Iterator<Item = ((i32, i32, i32), &crate::furnace::FurnaceData)> {
        self.block_entities.iter().filter_map(|(&pos, be)| be.as_furnace().map(|f| (pos, f)))
    }

    // ── Spec 49 (Explosives) Composter ──

    pub fn composter_at(&self, pos: (i32, i32, i32)) -> Option<&crate::workstation::WorkstationState> {
        self.block_entities.get(&pos).and_then(BlockEntityData::as_composter)
    }

    pub fn composter_at_mut(&mut self, pos: (i32, i32, i32)) -> Option<&mut crate::workstation::WorkstationState> {
        let e = self.block_entities.get_mut(&pos).and_then(BlockEntityData::as_composter_mut);
        if e.is_some() {
            note_edit(&mut self.edited_columns, self.worldgen_depth, pos);
        }
        e
    }

    pub fn insert_composter(&mut self, pos: (i32, i32, i32), data: crate::workstation::WorkstationState) {
        self.block_entities.insert(pos, BlockEntityData::Composter(data));
        self.mark_edited(pos);
    }

    pub fn iter_composters(&self) -> impl Iterator<Item = ((i32, i32, i32), &crate::workstation::WorkstationState)> {
        self.block_entities.iter().filter_map(|(&pos, be)| be.as_composter().map(|c| (pos, c)))
    }

    // ── Spec 21 Vendor Block ──

    pub fn vendor_at(&self, pos: (i32, i32, i32)) -> Option<&crate::vendor::VendorData> {
        self.block_entities.get(&pos).and_then(BlockEntityData::as_vendor)
    }

    pub fn vendor_at_mut(&mut self, pos: (i32, i32, i32)) -> Option<&mut crate::vendor::VendorData> {
        let e = self.block_entities.get_mut(&pos).and_then(BlockEntityData::as_vendor_mut);
        if e.is_some() {
            note_edit(&mut self.edited_columns, self.worldgen_depth, pos);
        }
        e
    }

    pub fn insert_vendor(&mut self, pos: (i32, i32, i32), data: crate::vendor::VendorData) {
        self.block_entities.insert(pos, BlockEntityData::Vendor(data));
        self.mark_edited(pos);
    }

    pub fn iter_vendors(&self) -> impl Iterator<Item = ((i32, i32, i32), &crate::vendor::VendorData)> {
        self.block_entities.iter().filter_map(|(&pos, be)| be.as_vendor().map(|v| (pos, v)))
    }

    /// Spec 28d chunk 8 — Hive accessors.
    pub fn hive_at(&self, pos: (i32, i32, i32)) -> Option<&crate::bee_hive::HiveData> {
        self.block_entities.get(&pos).and_then(BlockEntityData::as_hive)
    }
    pub fn hive_at_mut(&mut self, pos: (i32, i32, i32)) -> Option<&mut crate::bee_hive::HiveData> {
        let e = self.block_entities.get_mut(&pos).and_then(BlockEntityData::as_hive_mut);
        if e.is_some() {
            note_edit(&mut self.edited_columns, self.worldgen_depth, pos);
        }
        e
    }
    pub fn insert_hive(&mut self, pos: (i32, i32, i32), data: crate::bee_hive::HiveData) {
        self.block_entities.insert(pos, BlockEntityData::Hive(data));
        self.mark_edited(pos);
    }
    pub fn iter_hives(&self) -> impl Iterator<Item = ((i32, i32, i32), &crate::bee_hive::HiveData)> {
        self.block_entities.iter().filter_map(|(&pos, be)| be.as_hive().map(|h| (pos, h)))
    }

    // ── HP-2 Chest accessors ──

    pub fn chest_at(&self, pos: (i32, i32, i32)) -> Option<&crate::chest::ChestData> {
        self.block_entities.get(&pos).and_then(BlockEntityData::as_chest)
    }
    pub fn chest_at_mut(&mut self, pos: (i32, i32, i32)) -> Option<&mut crate::chest::ChestData> {
        let e = self.block_entities.get_mut(&pos).and_then(BlockEntityData::as_chest_mut);
        if e.is_some() {
            note_edit(&mut self.edited_columns, self.worldgen_depth, pos);
        }
        e
    }
    pub fn insert_chest(&mut self, pos: (i32, i32, i32), data: crate::chest::ChestData) {
        self.block_entities.insert(pos, BlockEntityData::Chest(data));
        self.mark_edited(pos);
    }
    pub fn iter_chests(&self) -> impl Iterator<Item = ((i32, i32, i32), &crate::chest::ChestData)> {
        self.block_entities.iter().filter_map(|(&pos, be)| be.as_chest().map(|c| (pos, c)))
    }

    // ── Wave 2c Sign accessors ──
    pub fn sign_at(&self, pos: (i32, i32, i32)) -> Option<&crate::sign::SignData> {
        self.block_entities.get(&pos).and_then(BlockEntityData::as_sign)
    }
    pub fn sign_at_mut(&mut self, pos: (i32, i32, i32)) -> Option<&mut crate::sign::SignData> {
        let e = self.block_entities.get_mut(&pos).and_then(BlockEntityData::as_sign_mut);
        if e.is_some() {
            note_edit(&mut self.edited_columns, self.worldgen_depth, pos);
        }
        e
    }
    pub fn insert_sign(&mut self, pos: (i32, i32, i32), data: crate::sign::SignData) {
        self.block_entities.insert(pos, BlockEntityData::Sign(data));
        self.mark_edited(pos);
    }
    pub fn iter_signs(&self) -> impl Iterator<Item = ((i32, i32, i32), &crate::sign::SignData)> {
        self.block_entities.iter().filter_map(|(&pos, be)| be.as_sign().map(|s| (pos, s)))
    }

    // ── Wave 2c Item Frame accessors ──
    pub fn item_frame_at(&self, pos: (i32, i32, i32)) -> Option<&crate::item_frame::ItemFrameData> {
        self.block_entities.get(&pos).and_then(BlockEntityData::as_item_frame)
    }
    pub fn item_frame_at_mut(&mut self, pos: (i32, i32, i32)) -> Option<&mut crate::item_frame::ItemFrameData> {
        let e = self.block_entities.get_mut(&pos).and_then(BlockEntityData::as_item_frame_mut);
        if e.is_some() {
            note_edit(&mut self.edited_columns, self.worldgen_depth, pos);
        }
        e
    }
    pub fn insert_item_frame(&mut self, pos: (i32, i32, i32), data: crate::item_frame::ItemFrameData) {
        self.block_entities.insert(pos, BlockEntityData::ItemFrame(data));
        self.mark_edited(pos);
    }
    pub fn iter_item_frames(&self) -> impl Iterator<Item = ((i32, i32, i32), &crate::item_frame::ItemFrameData)> {
        self.block_entities.iter().filter_map(|(&pos, be)| be.as_item_frame().map(|f| (pos, f)))
    }

    // ── #47 Grave accessors ──

    pub fn grave_at(&self, pos: (i32, i32, i32)) -> Option<&crate::grave::GraveData> {
        self.block_entities.get(&pos).and_then(BlockEntityData::as_grave)
    }
    /// See `as_grave_mut` — kept for API symmetry with `grave_at`; the live
    /// mutation path clones + `insert_grave`s instead.
    #[allow(dead_code)]
    pub fn grave_at_mut(&mut self, pos: (i32, i32, i32)) -> Option<&mut crate::grave::GraveData> {
        let e = self.block_entities.get_mut(&pos).and_then(BlockEntityData::as_grave_mut);
        if e.is_some() {
            note_edit(&mut self.edited_columns, self.worldgen_depth, pos);
        }
        e
    }
    pub fn insert_grave(&mut self, pos: (i32, i32, i32), data: crate::grave::GraveData) {
        self.block_entities.insert(pos, BlockEntityData::Grave(data));
        self.mark_edited(pos);
    }
    pub fn iter_graves(&self) -> impl Iterator<Item = ((i32, i32, i32), &crate::grave::GraveData)> {
        self.block_entities.iter().filter_map(|(&pos, be)| be.as_grave().map(|g| (pos, g)))
    }

    // ── Spec 34 Tip Jar accessors ─────────────────────────────────
    pub fn tip_jar_at(&self, pos: (i32, i32, i32)) -> Option<&crate::tip_jar::TipJarData> {
        self.block_entities.get(&pos).and_then(BlockEntityData::as_tip_jar)
    }
    pub fn tip_jar_at_mut(&mut self, pos: (i32, i32, i32)) -> Option<&mut crate::tip_jar::TipJarData> {
        let e = self.block_entities.get_mut(&pos).and_then(BlockEntityData::as_tip_jar_mut);
        if e.is_some() {
            note_edit(&mut self.edited_columns, self.worldgen_depth, pos);
        }
        e
    }
    pub fn insert_tip_jar(&mut self, pos: (i32, i32, i32), data: crate::tip_jar::TipJarData) {
        self.block_entities.insert(pos, BlockEntityData::TipJar(data));
        self.mark_edited(pos);
    }
    pub fn iter_tip_jars(&self) -> impl Iterator<Item = ((i32, i32, i32), &crate::tip_jar::TipJarData)> {
        self.block_entities.iter().filter_map(|(&pos, be)| be.as_tip_jar().map(|t| (pos, t)))
    }

    // ── Spec 38 Auction accessors ─────────────────────────────────
    pub fn auction_at(&self, pos: (i32, i32, i32)) -> Option<&crate::auction::AuctionData> {
        self.block_entities.get(&pos).and_then(BlockEntityData::as_auction)
    }
    pub fn auction_at_mut(&mut self, pos: (i32, i32, i32)) -> Option<&mut crate::auction::AuctionData> {
        let e = self.block_entities.get_mut(&pos).and_then(BlockEntityData::as_auction_mut);
        if e.is_some() {
            note_edit(&mut self.edited_columns, self.worldgen_depth, pos);
        }
        e
    }
    pub fn insert_auction(&mut self, pos: (i32, i32, i32), data: crate::auction::AuctionData) {
        self.block_entities.insert(pos, BlockEntityData::Auction(data));
        self.mark_edited(pos);
    }
    pub fn iter_auctions(&self) -> impl Iterator<Item = ((i32, i32, i32), &crate::auction::AuctionData)> {
        self.block_entities.iter().filter_map(|(&pos, be)| be.as_auction().map(|a| (pos, a)))
    }

    // ── Spec 38 (Blueprint / Cyanotype) — Latent Print accessors ─
    pub fn latent_print_at(&self, pos: (i32, i32, i32)) -> Option<&crate::latent_print::LatentPrintData> {
        self.block_entities.get(&pos).and_then(BlockEntityData::as_latent_print)
    }
    /// See `as_latent_print_mut` — kept for API symmetry with
    /// `latent_print_at`; the live mutation path clones + `insert_latent_print`s
    /// instead.
    #[allow(dead_code)]
    pub fn latent_print_at_mut(&mut self, pos: (i32, i32, i32)) -> Option<&mut crate::latent_print::LatentPrintData> {
        let e = self.block_entities.get_mut(&pos).and_then(BlockEntityData::as_latent_print_mut);
        if e.is_some() {
            note_edit(&mut self.edited_columns, self.worldgen_depth, pos);
        }
        e
    }
    pub fn insert_latent_print(&mut self, pos: (i32, i32, i32), data: crate::latent_print::LatentPrintData) {
        self.block_entities.insert(pos, BlockEntityData::LatentPrint(data));
        self.mark_edited(pos);
    }
    pub fn iter_latent_prints(&self) -> impl Iterator<Item = ((i32, i32, i32), &crate::latent_print::LatentPrintData)> {
        self.block_entities.iter().filter_map(|(&pos, be)| be.as_latent_print().map(|l| (pos, l)))
    }

    /// Remove any block-entity entry at `pos`. Variant-agnostic — used
    /// by the universal break-block / set-block-to-air path.
    pub fn remove_block_entity(&mut self, pos: (i32, i32, i32)) {
        if self.block_entities.remove(&pos).is_some() {
            self.mark_edited(pos);
        }
    }

    /// Owner-inbox #1/2/3 — attach décor/data (`Wallpaper` or `Blueprint`) to
    /// one face of the block at `pos`. `face_idx` is `crate::mesh::Face::index()`
    /// (0..6). Replaces any existing attachment on that face.
    pub fn set_face_attachment(
        &mut self,
        pos: (i32, i32, i32),
        face_idx: usize,
        data: FaceAttachment,
    ) {
        if face_idx >= 6 {
            return;
        }
        self.face_attachments
            .entry(pos)
            .or_insert_with(|| std::array::from_fn(|_| None))[face_idx] = Some(data);
        self.mark_edited(pos);
        self.note_attachment_change(pos, face_idx);
    }

    /// Owner-inbox #1/2/3 — the attachment on one face, if any. By reference —
    /// `FaceAttachment` is not `Copy` (the Blueprint payload boxes a `PlanData`).
    pub fn face_attachment_at(
        &self,
        pos: (i32, i32, i32),
        face_idx: usize,
    ) -> Option<&FaceAttachment> {
        self.face_attachments
            .get(&pos)
            .and_then(|faces| faces.get(face_idx).and_then(Option::as_ref))
    }

    /// Owner-inbox #1/2/3 — mutable borrow of the attachment on one face, if
    /// any. Later phases mutate a laid Blueprint's develop state in place.
    pub fn face_attachment_at_mut(
        &mut self,
        pos: (i32, i32, i32),
        face_idx: usize,
    ) -> Option<&mut FaceAttachment> {
        let a = self
            .face_attachments
            .get_mut(&pos)
            .and_then(|faces| faces.get_mut(face_idx).and_then(Option::as_mut));
        if a.is_some() {
            note_edit(&mut self.edited_columns, self.worldgen_depth, pos);
        }
        a
    }

    /// Owner-inbox #1/2/3 — remove the attachment on one face (the peel action),
    /// returning what was there so the caller can recover the item. Drops the
    /// whole map entry once its last face clears.
    pub fn remove_face_attachment(
        &mut self,
        pos: (i32, i32, i32),
        face_idx: usize,
    ) -> Option<FaceAttachment> {
        let mut removed = None;
        if let Some(faces) = self.face_attachments.get_mut(&pos) {
            if face_idx < 6 {
                removed = faces[face_idx].take();
            }
            if faces.iter().all(Option::is_none) {
                self.face_attachments.remove(&pos);
            }
        }
        if removed.is_some() {
            self.mark_edited(pos);
            self.note_attachment_change(pos, face_idx);
        }
        removed
    }

    /// Owner-inbox #1/2/3 — remove ALL attachments on the block at `pos` (the
    /// destroy action), returning what was attached so the caller can drop the
    /// recovered items.
    pub fn remove_face_attachments_at(&mut self, pos: (i32, i32, i32)) -> FaceAttachments {
        match self.face_attachments.remove(&pos) {
            Some(faces) => {
                self.mark_edited(pos);
                for (face_idx, slot) in faces.iter().enumerate() {
                    if slot.is_some() {
                        self.note_attachment_change(pos, face_idx);
                    }
                }
                faces
            }
            None => std::array::from_fn(|_| None),
        }
    }

    /// Owner-inbox #1/2/3 — iterate every block with attachments + its per-face
    /// array. Used by the mesher to emit decal geometry.
    pub fn iter_face_attachments(
        &self,
    ) -> impl Iterator<Item = ((i32, i32, i32), &FaceAttachments)> {
        self.face_attachments.iter().map(|(&pos, faces)| (pos, faces))
    }

    /// Drop every chunk + every block-entity (campfires, drying-racks).
    /// Used by the menu → Playing transition so a stale world from a
    /// previous session can't bleed into a freshly-created one — without
    /// this clear, `world.generate_column` is idempotent on existing
    /// chunks (skip-if-present) and `chunk_stream::stream_chunks` only
    /// calls `initial_load` when `loaded_columns.is_empty()`, so a
    /// "new world" after a quit-to-menu would silently retain every
    /// chunk + block-entity from the prior world.
    ///
    /// Deliberately preserved across clears (cross-world / cross-session assets):
    /// - `override_registry` — the DERIVED render catalogue (official + player designs);
    ///   rebuilt from `player_wardrobe` via `GameState::reapply_overrides` on entry.
    /// - `player_wardrobe`   — the player's AUTHORED global wardrobe (Spec 40
    ///   persistence); saved to Stash (WASM) / profile file (native); never dropped on
    ///   world reset.
    /// - `plan_registry`     — engine-bundled content constant across world resets.
    pub fn clear(&mut self) {
        self.quest_scope = None;
        self.chunks.clear();
        self.falling_visuals.clear();
        self.crop_clocks.clear();
        self.evicted.clear();
        self.evicted_columns.clear();
        self.worldgen_depth = 0;
        self.worldgen_top = WORLD_HEIGHT - 1;
        // `disk_chunks` is deliberately KEPT: it describes the world folder, which
        // a Workshop reset clears in memory but keeps saving to — forgetting it
        // would leave the old build's chunk files to resurrect. A world change
        // forgets it (`world_exit::clear_per_world_fields`).
        self.block_entities.clear();
        self.face_attachments.clear();
        if let Some(log) = self.attachment_log.as_mut() {
            log.clear();
        }
        self.drying_racks.clear();
        self.village_anchors.clear();
        self.populated_villages.clear();
        self.village_bells.clear();
        self.construction_anchors.clear();
        self.presettled.clear();
        self.site_spills.clear();
        self.architect_plaques.clear();
        self.village_treasuries.clear();
        self.active_raids.clear();
        self.raid_scheduler = crate::raid::RaidScheduler::new();
        self.raid_kills.clear();
        self.procgen_plaque_sources.clear();
        // Tier 3 S6a — the kept Plans and their bindings go with the plaque rows; the role is the session's.
        self.plan_keep.clear();
        // Tier 3 S11 — and the two Plan tables.
        self.plan_tables.clear();
        self.gates.clear();
        self.works.clear();
        self.works_cells.clear();
        self.works_holds.clear();
        self.works_garlands.clear();
        self.brigand_hideouts.clear();
        self.bounties.clear();
        self.bounty_next_id = 0;
        self.bounty_last_refresh_tick = 0;
        self.satoshi = crate::satoshi::SatoshiState::default();
        self.plots.clear();
        self.authors.clear();
        self.use_record.clear();
        self.path_wear.clear();
        self.plan_builds.clear();
        self.plot_succession.clear();
        self.site_boards.clear();
        self.site_board_days.clear();
        self.market_hubs.clear();
        self.pop_exposure.clear();
        self.feast_events.clear();
        self.feast_days.clear();
        // Runtime-only per-world marks (a new world starts every shelf's day afresh).
        self.shelf_days.clear();
        // Tier 3 T §11.2 — Places, machine records, crews, lighters, free provenance
        // and the scan memo go beside the authorship table: a reset or a world change
        // starts with none. (`pace` is the world's setting and stays.)
        self.places = crate::places::state::Places::default();
        self.free_cells.clear();
        self.places_memo.clear();
        self.sky_hulls.clear();
        self.bloomery_feed.clear();
        self.log_falls.clear();
        // Plan registry deliberately preserved — engine-bundled
        // content is constant across world resets.
    }

    // ── Spec 36 Plot Ownership accessors ──────────────────────────
    /// The plot whose footprint contains column `(x, z)`, if any.
    pub fn plot_at_column(&self, x: i32, z: i32) -> Option<&crate::plot::PlotData> {
        self.plots.iter().find(|p| p.contains_column(x, z))
    }
    /// Remove the plot anchored at `marker_pos` (called when the owner
    /// breaks their marker). No-op if no plot is anchored there.
    pub fn release_plot(&mut self, marker_pos: (i32, i32, i32)) {
        self.plots.retain(|p| p.marker != marker_pos);
    }

    // ── Spec 37 Market Hub accessors ──────────────────────────────
    /// The hub anchored at `bell_pos`, if any.
    pub fn market_hub_at(&self, bell_pos: (i32, i32, i32)) -> Option<&crate::market_hub::MarketHubData> {
        self.market_hubs.iter().find(|h| h.bell == bell_pos)
    }
    /// Remove the hub anchored at `bell_pos` (owner broke the bell).
    pub fn release_market_hub(&mut self, bell_pos: (i32, i32, i32)) {
        self.market_hubs.retain(|h| h.bell != bell_pos);
    }

    /// Iterate every loaded chunk as ((cx, cy, cz), &Chunk). Used by the
    /// crop growth tick (Spec 16 Phase 6) and anything else that needs to
    /// scan world-state across all loaded chunks.
    pub fn iter_chunks(&self) -> impl Iterator<Item = ((i32, i32, i32), &Chunk)> {
        self.chunks.iter().map(|(&k, c)| (k, c.as_ref()))
    }

    /// The loaded chunks that hold at least one piston (plain or sticky).
    /// Reads each chunk's maintained counter (`Chunk::has_pistons`), so the
    /// per-tick piston pass costs one flag check per loaded chunk instead of
    /// a read of every cell. Correct on every write path by construction: the
    /// counter lives in the chunk, which `Chunk::set` / `from_bytes` alone can
    /// change, so chunk loads, restores, pushed chunks, paste and eviction
    /// cannot desynchronise it.
    pub(crate) fn chunks_with_pistons(&self) -> impl Iterator<Item = ((i32, i32, i32), &Chunk)> {
        self.chunks.iter().filter(|(_, c)| c.has_pistons()).map(|(&k, c)| (k, c.as_ref()))
    }

    /// The loaded chunks that hold at least one hopper (see
    /// [`Self::chunks_with_pistons`]).
    pub(crate) fn chunks_with_hoppers(&self) -> impl Iterator<Item = ((i32, i32, i32), &Chunk)> {
        self.chunks.iter().filter(|(_, c)| c.has_hoppers()).map(|(&k, c)| (k, c.as_ref()))
    }

    /// The loaded chunks that hold a crop or a Blighted Crop (see
    /// [`Self::chunks_with_pistons`]): what the growth pass walks.
    pub(crate) fn chunks_with_crops(&self) -> impl Iterator<Item = ((i32, i32, i32), &Chunk)> {
        self.chunks.iter().filter(|(_, c)| c.has_crops() || c.has_blighted()).map(|(&k, c)| (k, c.as_ref()))
    }

    /// The loaded chunks that hold a planted sapling (see
    /// [`Self::chunks_with_pistons`]).
    pub(crate) fn chunks_with_saplings(&self) -> impl Iterator<Item = ((i32, i32, i32), &Chunk)> {
        self.chunks.iter().filter(|(_, c)| c.has_saplings()).map(|(&k, c)| (k, c.as_ref()))
    }

    /// Note that a feast was held at `cell` for `guests` guests (see
    /// [`Self::feast_events`]).
    pub fn note_feast(&mut self, cell: (i32, i32, i32), guests: u8) {
        if self.feast_events.len() < FEAST_EVENTS_CAP {
            self.feast_events.push((cell.0, cell.1, cell.2, guests));
        }
    }

    /// Every Commons Shelf in the loaded world (living world Tier 2 S6), found
    /// by walking only the chunks whose maintained counter says they hold one.
    /// Evicted columns are not seen. Sorted, so the sweep is deterministic.
    pub fn shelf_cells(&self) -> Vec<(i32, i32, i32)> {
        let mut out = Vec::new();
        for (&(cx, cy, cz), chunk) in self.chunks.iter().filter(|(_, c)| c.has_shelves()) {
            let (ox, oy, oz) = (cx * CHUNK_SIZE as i32, cy * CHUNK_SIZE as i32, cz * CHUNK_SIZE as i32);
            chunk.for_each_cell_of(block::COMMONS_SHELF, |x, y, z| out.push((ox + x as i32, oy + y as i32, oz + z as i32)));
        }
        out.sort_unstable();
        out
    }

    /// Every Commons footprint in the loaded world (living world S3): one per
    /// Commons Stone, found by walking only the chunks whose maintained
    /// counter says they hold one. Evicted columns are not seen. Sorted, so
    /// the list is deterministic.
    pub fn commons_areas(&self) -> Vec<crate::bloom::CommonsArea> {
        self.commons_areas_in(self.chunks.iter())
    }

    /// [`Self::commons_areas`] over every section the world holds, the evicted store included
    /// (a section has one home, so none is counted twice). What the Places system reads: a
    /// Commons anywhere in a Place counts, whether or not its column is loaded (T §4.5, §4.7).
    pub(crate) fn commons_areas_held(&self) -> Vec<crate::bloom::CommonsArea> {
        self.commons_areas_in(self.chunks.iter().chain(self.evicted.iter()))
    }

    fn commons_areas_in<'a>(
        &self,
        sections: impl Iterator<Item = (&'a (i32, i32, i32), &'a Arc<Chunk>)>,
    ) -> Vec<crate::bloom::CommonsArea> {
        let mut out: Vec<(i32, i32)> = Vec::new();
        for (&(cx, _cy, cz), chunk) in sections.filter(|(_, c)| c.has_commons()) {
            let (ox, oz) = (cx * CHUNK_SIZE as i32, cz * CHUNK_SIZE as i32);
            chunk.for_each_cell_of(block::COMMONS_STONE, |x, _y, z| out.push((ox + x as i32, oz + z as i32)));
        }
        out.sort_unstable();
        out.dedup();
        out.into_iter().map(|(x, z)| crate::bloom::CommonsArea::from_marker(x, z)).collect()
    }

    /// Does a Commons footprint in the loaded world overlap the block
    /// rectangle `min..=max` (inclusive, x and z)?
    pub fn commons_overlaps(&self, min_x: i32, max_x: i32, min_z: i32, max_z: i32) -> bool {
        self.commons_areas().iter().any(|c| c.overlaps(min_x, max_x, min_z, max_z))
    }

    /// Every Feast Marker in the loaded world as `(x, z, guests)`, the guest
    /// count being the cell's meta byte. Only chunks with a marker are walked.
    /// Sorted.
    pub fn feast_markers(&self) -> Vec<(i32, i32, u8)> {
        let mut out: Vec<(i32, i32, i32, u8)> = Vec::new();
        for (&(cx, cy, cz), chunk) in self.chunks.iter().filter(|(_, c)| c.has_feast_markers()) {
            let (ox, oy, oz) = (cx * CHUNK_SIZE as i32, cy * CHUNK_SIZE as i32, cz * CHUNK_SIZE as i32);
            chunk.for_each_cell_of(block::FEAST_MARKER, |x, y, z| {
                let (wx, wy, wz) = (ox + x as i32, oy + y as i32, oz + z as i32);
                out.push((wx, wy, wz, self.meta_at(wx, wy, wz)));
            });
        }
        out.sort_unstable();
        out.into_iter().map(|(x, _y, z, g)| (x, z, g)).collect()
    }

    /// Get block at world-space position.
    /// Is this cell represented by a Workshop blow-up or a moving gravity
    /// cube? Empty visual tables short-circuit the per-cell meshing lookup.
    #[inline]
    pub fn is_render_hidden(&self, x: i32, y: i32, z: i32) -> bool {
        (!self.render_hidden.is_empty() && self.render_hidden.contains(&(x, y, z)))
            || self.falling_visuals.hides((x, y, z))
    }

    pub fn get_block(&self, x: i32, y: i32, z: i32) -> BlockId {
        let cx = x.div_euclid(CHUNK_SIZE as i32);
        let cy = y.div_euclid(CHUNK_SIZE as i32);
        let cz = z.div_euclid(CHUNK_SIZE as i32);
        let lx = x.rem_euclid(CHUNK_SIZE as i32) as usize;
        let ly = y.rem_euclid(CHUNK_SIZE as i32) as usize;
        let lz = z.rem_euclid(CHUNK_SIZE as i32) as usize;

        // Spec 02 §7.5 — read-through: an evicted column reads its real blocks.
        self.chunk_for_block_read(cx, cy, cz)
            .map(|c| c.get(lx, ly, lz))
            .unwrap_or(AIR)
    }

    /// Topmost non-air block in the world column `(x, z)` and its Y, scanning
    /// the full loaded vertical range top-down. `None` when the column is
    /// entirely air/unloaded. The surface-height primitive for the minimap
    /// (#6) and the spawn-proof overlay (#8). Delegates the scan to the pure
    /// `minimap::topmost_map_block` so there is one source of truth.
    pub fn highest_block(&self, x: i32, z: i32) -> Option<(i32, BlockId)> {
        let max_y = self.column_top_y(x, z);
        crate::minimap::topmost_map_block(
            max_y,
            0,
            |y| self.get_block(x, y, z),
            |id| id != AIR,
        )
    }

    // ── Spec 48 (Electricity) — per-block metadata + update scheduling ──

    /// Read the metadata byte at `(x, y, z)`. Absent ⇒ 0.
    pub fn meta_at(&self, x: i32, y: i32, z: i32) -> u8 {
        self.block_meta.get(&(x, y, z)).copied().unwrap_or(0)
    }

    /// Set the metadata byte at `pos`. Writing 0 removes the entry so the map
    /// stays sparse (the plain-block default is "no entry").
    pub fn set_meta(&mut self, pos: (i32, i32, i32), m: u8) {
        let was = if m == 0 { self.block_meta.remove(&pos) } else { self.block_meta.insert(pos, m) };
        if was.unwrap_or(0) != m {
            self.mark_edited(pos);
        }
    }

    /// Enqueue `pos` itself for power/logic re-evaluation this tick.
    pub fn mark_dirty(&mut self, pos: (i32, i32, i32)) {
        self.scheduler.enqueue(pos);
    }

    /// Enqueue the six cardinal neighbours of `pos` for re-evaluation.
    pub fn notify_neighbours(&mut self, pos: (i32, i32, i32)) {
        self.scheduler.enqueue_neighbours(pos);
    }

    /// Schedule `pos` for re-evaluation `delay` ticks from `now`
    /// (absolute target tick = `now + delay`).
    pub fn schedule_update(
        &mut self,
        pos: (i32, i32, i32),
        delay: u64,
        kind: crate::block_update::ScheduleKind,
        now: u64,
    ) {
        self.scheduler
            .schedule(pos, now.saturating_add(delay), kind);
    }

    /// THE gameplay block-edit path (Spec 48 §2.3): set the block + its meta,
    /// mark the chunk dirty (via `set_block`), queue a `BlockChange` for
    /// broadcast, and notify neighbours so power/logic re-evaluates. Worldgen
    /// and chunk-fill keep calling raw `set_block` (no notify, no broadcast) —
    /// we must not schedule a power re-eval per worldgen block.
    /// Tested below. The live player place/break arms (`game_loop.rs`) don't
    /// call this helper — their edits interleave lighting/drops/block-entity
    /// cleanup and don't broadcast — but as of 2026-07-10 they perform the
    /// same neighbour notify (+ ghost-PowerDevice removal on break); the
    /// regression tests pinning that sequence live in `power.rs`
    /// (`manual_break_sequence_kills_the_network_and_the_ghost_device`).
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn edit_block(
        &mut self,
        pos: (i32, i32, i32),
        new_block: BlockId,
        meta: u8,
        out: &mut Vec<crate::protocol::BlockChange>,
    ) {
        self.set_block(pos.0, pos.1, pos.2, new_block);
        self.set_meta(pos, meta);
        out.push(crate::protocol::BlockChange::with_meta(
            pos.0, pos.1, pos.2, new_block, meta,
        ));
        self.notify_neighbours(pos);
    }

    /// Apply a server-broadcast [`BlockChange`] to this (client) world: block
    /// id AND metadata. Returns `true` if anything changed so the caller can
    /// re-mesh the chunk. Before this helper the client apply loops set only
    /// the block id and silently dropped `bc.meta` — which broke any state the
    /// server encodes in meta (water depth levels, facing on server-placed
    /// blocks, …).
    ///
    /// The metadata write also folds a Lever's latch bit back into the device
    /// standing there ([`crate::power::sync_device_from_meta`]). BOTH client
    /// apply loops — a joined client's, and the HOST's loopback consumption of
    /// its own server's broadcast — come through here, and either of them
    /// leaving `PowerDeviceData.on` stale lets that machine's own (still
    /// duplicated) power sim darken a wire the server holds lit, then push the
    /// correction back. Doing it inside this one function is deliberate: a
    /// third apply site cannot forget it.
    ///
    /// For the same reason it also rebuilds the `PowerDevice` block-entity when
    /// the broadcast changes the device KIND standing in the cell — dropping an
    /// orphaned device the broadcast deleted (the ghost source), registering one
    /// the broadcast placed. Keyed on the kind, exactly as `hosted_server`'s
    /// joiner-placement arm is, so a lit/unlit twin swap leaves a generator's
    /// fuel and a battery's charge alone.
    pub fn apply_remote_block_change(&mut self, bc: &crate::protocol::BlockChange) -> bool {
        let pos = (bc.x, bc.y, bc.z);
        let old_block = self.get_block(bc.x, bc.y, bc.z);
        let block_changed = old_block != bc.new_block;
        // `set_block` clears the outgoing crop kind, shelf state or beam
        // axis. Apply the broadcast's byte even if it had the same value.
        let meta_changed = self.meta_at(bc.x, bc.y, bc.z) != bc.meta
            || (block_changed && (old_block == block::BLIGHTED_CROP || old_block == block::COMMONS_SHELF
                || block::is_any_log_block(old_block)));
        if block_changed {
            self.set_block(bc.x, bc.y, bc.z, bc.new_block);
            // Spec 48 (Electricity) — the block-entity behind a power block has
            // to travel with the block id, exactly as it does on the server
            // (`hosted_server`'s joiner-placement arm, same kind table, same
            // KIND key so a lit/unlit twin swap keeps the device's fuel and
            // charge). Latching the lever from the meta byte below was only
            // half of it: when the HOST breaks a Lever / Windmill / Battery the
            // broadcast is "power block → AIR", and without this the receiving
            // client kept the orphaned `PowerDevice` — a ghost source that its
            // own (still duplicated) power sim used to hold the run lit and
            // push `CABLE_LIT` back up to the host. The inverse matters too: a
            // broadcast that puts a power block somewhere this client had none
            // (a joiner's own placement echoed back, a host-side build) needs
            // the device registered or the block is inert here.
            let old_kind = crate::power::device_kind_for_block(old_block);
            let new_kind = crate::power::device_kind_for_block(bc.new_block);
            if old_kind != new_kind {
                self.block_entities.remove(&pos);
                if let Some(kind) = new_kind {
                    self.insert_power_device(
                        pos,
                        crate::power::PowerDeviceData::new(kind, crate::meta::facing(bc.meta)),
                    );
                }
                // …and wake the run so this client's sim re-evaluates it now,
                // rather than leaving the wire lit until something else
                // happens to dirty the network.
                self.mark_dirty(pos);
                self.notify_neighbours(pos);
            }
            // A broadcast break of a container / economy block (a joiner's,
            // validated by the host) leaves no orphan entity here. No spill:
            // the server already spilled its live copy
            // (`HostedServer::spill_container_on_change`), so spilling again
            // would duplicate the contents (audit 2026-09-27, review B1).
            self.drop_orphaned_family_entity(pos, old_block, bc.new_block);
            // C3b-2-fix (M4) — and a composter, drying rack, campfire, item
            // frame or hive leaves no state behind either (no spill: the
            // server spilled its real one), so the next such block placed
            // here starts empty.
            crate::block_use::drop_left_state(self, pos, old_block, bc.new_block);
            if old_block == block::PLOT_MARKER && bc.new_block != block::PLOT_MARKER {
                self.release_plot(pos);
            }
            // Living world S3 — a table that became a marker is a feast held.
            // (Its guest count rides `bc.meta`, set just below.)
            if old_block == block::FEAST_TABLE && bc.new_block == block::FEAST_MARKER {
                self.note_feast(pos, bc.meta);
            }
        }
        if meta_changed {
            self.set_meta(pos, bc.meta);
            crate::power::sync_device_from_meta(self, pos, bc.meta);
        }
        block_changed || meta_changed
    }

    /// When `old_block` → `new_block` leaves its [`MirroredFamily`] (a
    /// container or economy block broken or replaced), drop the entity that
    /// family left at `pos`, if it is still there — no spill. Shared by a
    /// receiving client's [`Self::apply_remote_block_change`] and the server's
    /// joiner-edit apply (which spills containers first).
    pub fn drop_orphaned_family_entity(
        &mut self,
        pos: (i32, i32, i32),
        old_block: BlockId,
        new_block: BlockId,
    ) {
        let old_family = mirrored_family(old_block);
        if old_family.is_some()
            && old_family != mirrored_family(new_block)
            && self.block_entities.get(&pos).and_then(BlockEntityData::mirrored_family)
                == old_family
        {
            self.block_entities.remove(&pos);
        }
    }

    /// Borrow the power device at `pos`, if a `PowerDevice` block-entity lives
    /// there.
    pub fn power_device_at(&self, pos: (i32, i32, i32)) -> Option<&crate::power::PowerDeviceData> {
        match self.block_entities.get(&pos) {
            Some(BlockEntityData::PowerDevice(d)) => Some(d),
            _ => None,
        }
    }

    /// Mutably borrow the power device at `pos`.
    pub fn power_device_at_mut(
        &mut self,
        pos: (i32, i32, i32),
    ) -> Option<&mut crate::power::PowerDeviceData> {
        let e = match self.block_entities.get_mut(&pos) {
            Some(BlockEntityData::PowerDevice(d)) => Some(d),
            _ => None,
        };
        if e.is_some() {
            note_edit(&mut self.edited_columns, self.worldgen_depth, pos);
        }
        e
    }

    /// Insert / replace the power-device block-entity at `pos` (Spec 48). Used
    /// by the place handler and the save-restore path. Mirrors `insert_furnace`.
    pub fn insert_power_device(&mut self, pos: (i32, i32, i32), data: crate::power::PowerDeviceData) {
        self.block_entities.insert(pos, BlockEntityData::PowerDevice(data));
        self.mark_edited(pos);
    }

    /// Borrow the dispenser/dropper at `pos`, if present.
    pub fn dispenser_at(&self, pos: (i32, i32, i32)) -> Option<&crate::dispenser::DispenserData> {
        match self.block_entities.get(&pos) {
            Some(BlockEntityData::Dispenser(d)) => Some(d),
            _ => None,
        }
    }

    /// Mutably borrow the dispenser/dropper at `pos`.
    pub fn dispenser_at_mut(
        &mut self,
        pos: (i32, i32, i32),
    ) -> Option<&mut crate::dispenser::DispenserData> {
        let e = match self.block_entities.get_mut(&pos) {
            Some(BlockEntityData::Dispenser(d)) => Some(d),
            _ => None,
        };
        if e.is_some() {
            note_edit(&mut self.edited_columns, self.worldgen_depth, pos);
        }
        e
    }

    /// Insert / replace the dispenser block-entity at `pos` (place path +
    /// save restore). Mirrors `insert_power_device`.
    pub fn insert_dispenser(&mut self, pos: (i32, i32, i32), data: crate::dispenser::DispenserData) {
        self.block_entities.insert(pos, BlockEntityData::Dispenser(data));
        self.mark_edited(pos);
    }

    /// Iterate all dispenser/dropper block-entities (save snapshot).
    pub fn iter_dispensers(
        &self,
    ) -> impl Iterator<Item = ((i32, i32, i32), &crate::dispenser::DispenserData)> {
        self.block_entities.iter().filter_map(|(p, be)| match be {
            BlockEntityData::Dispenser(d) => Some((*p, d)),
            _ => None,
        })
    }

    /// Iterate every power-device block-entity (Spec 48 save collection).
    /// Mirrors `iter_furnaces`.
    pub fn iter_power_devices(
        &self,
    ) -> impl Iterator<Item = ((i32, i32, i32), &crate::power::PowerDeviceData)> {
        self.block_entities.iter().filter_map(|(&pos, be)| match be {
            BlockEntityData::PowerDevice(d) => Some((pos, d)),
            _ => None,
        })
    }

    /// Set block at world-space position. Creates chunk if needed.
    ///
    /// Vertical bounds guard (Spec 02 — fixed-height column, Y `0..WORLD_HEIGHT`
    /// (0..=255), i.e. `MAX_CHUNK_Y+1` chunks tall). Horizontal `(x, z)` is unbounded by design,
    /// but `Y` is not: without this guard an out-of-range structure write (a
    /// mineshaft/ravine/village piece that runs off the top or bottom of the
    /// column) would `or_insert_with` a *phantom* chunk at a `cy` outside the
    /// playable range — leaking a chunk that height/lighting/topmost queries
    /// never expect and that nothing ever streams out. Drop the write instead.
    pub fn set_block(&mut self, x: i32, y: i32, z: i32, block: BlockId) {
        // `worldgen_top` is `WORLD_HEIGHT - 1` outside world-gen.
        if !(0..=self.worldgen_top.min(WORLD_HEIGHT - 1)).contains(&y) {
            return;
        }
        let cx = x.div_euclid(CHUNK_SIZE as i32);
        let cy = y.div_euclid(CHUNK_SIZE as i32);
        let cz = z.div_euclid(CHUNK_SIZE as i32);
        let lx = x.rem_euclid(CHUNK_SIZE as i32) as usize;
        let ly = y.rem_euclid(CHUNK_SIZE as i32) as usize;
        let lz = z.rem_euclid(CHUNK_SIZE as i32) as usize;

        let in_worldgen = self.worldgen_depth > 0;
        // Spec 02 §7.5 — write-through for an evicted column.
        let chunk = self.chunk_for_block_write(cx, cy, cz);
        // Spec 02 §7.5 — a real change outside world-gen makes the chunk
        // persist-worthy (it no longer matches what `generate_column` produces).
        let was = chunk.get(lx, ly, lz);
        let edit = !in_worldgen && was != block;
        if edit {
            chunk.mark_persist();
        }
        chunk.set(lx, ly, lz, block);
        if was != block {
            self.falling_visuals.invalidate_cell((x, y, z));
        }
        // Tier 3 S3 (T §6.2, C3s) [D] (S3, review of C3r, 2026-11-19) — retire-on-write: a block written over
        // a cell a Plan build presettled at the restore takes the cell out of the set at once, unless it is
        // the planned block's lit twin. Its debit is permanent from here, so a block that later stands there
        // again (another paid plank pushed in by a piston, one placed by hand) is not the one the debit stood
        // for. Every writer reaches this funnel (a break, a piston, a blast, a fall, a fire, an operator's
        // edit, a received change, the stamp), so none can put the debit back.
        if was != block && !self.presettled.is_empty() {
            self.retire_presettled((x, y, z), |entry| crate::plan::settles_as(block, entry.planned));
        }
        // Living world Tier 3 S3 (T §6.2) — a cell that is now empty or fluid holds no free block:
        // the bit goes with whatever emptied it (a break, a blast, a fire, a flood), whether or not
        // `edit` is set. Fire clears it too (review of C3): a flame consumes the block it is written
        // over, and `fire::ignite` and the spread both write `FIRE` through here, so the free bit
        // would otherwise ride on the flame until burnout. Any other non-air write keeps it (only a
        // transformation writes one over a block).
        if !self.free_cells.is_empty() && (block == block::AIR || block == block::FIRE || block::is_fluid(block)) {
            self.clear_free_cell(x, y, z);
        }
        // Living world Tier 3 S1 — a Hearth gone from its cell, by any path (a break, an
        // operator's fill, and world-gen too: a void-column repair writing over one), takes its
        // Place with it at once (T §3.1, §7.5). Outside `edit` on purpose; one id compare.
        if was == block::HEARTH && block != block::HEARTH {
            self.hearth_cleared((x, y, z));
        }
        // Tier 3 S9-3 — a Foundation Stone gone from its cell, by any path (a break, `/we`, a received change,
        // world-gen), takes its Work with it at once (`works::pick::stone_cleared`; the load's reconcile is the same
        // rule). Outside `edit` on purpose; one id compare, and an empty table asks nothing more.
        if was == block::WORK_STONE && block != block::WORK_STONE && !self.works.is_empty() {
            crate::works::pick::stone_cleared(self, (x, y, z));
        }
        // Tier 3 S9-5 — a Keystone gone from its cell, by any path (`/we`, a Creative break, a received change), clears
        // a Set socket's setter there during its Work's Keystones step (`works::sockets::keystone_left`; a Frozen
        // one stays). Outside `edit` on purpose; one id compare, and an empty table asks nothing more.
        if was == block::WORK_KEYSTONE && block != block::WORK_KEYSTONE && !self.works.is_empty() {
            crate::works::sockets::keystone_left(self, (x, y, z));
        }
        // Tier 3 S9-8 — a Ribbon gone from its cell, by any path (a break, a blast, `/we`, a received change), takes
        // its thanks' Ribbon row with it, so it can be hung again (`works::plaque::ribbon_gone`). Outside `edit` on
        // purpose; one id compare, and an empty table asks nothing more.
        if was == block::RIBBON && block != block::RIBBON && !self.works.is_empty() {
            crate::works::plaque::ribbon_gone(self, (x, y, z));
        }
        // Tier 3 S9-4 — a real write inside a stage volume under its Build step starts that stage's pass again
        // (`works::build::cell_written`, the epoch). An empty index asks nothing more.
        if was != block && !self.works_cells.is_empty() {
            crate::works::build::cell_written(self, (x, y, z));
        }
        // Tier 3 S9-6 — any write to a counted garden column's top drops the column, and any write to a planted cell
        // but a later stage of its crop drops the planting (`works::garden::cell_written`). Outside the change test on
        // purpose; an empty garden index asks nothing more.
        if !self.works_cells.garden.is_empty() {
            crate::works::garden::cell_written(self, (x, y, z), was, block);
        }
        // Tier 3 S6a (decision 4 a) — a binding never outlives its plaque block: a plaque block that leaves
        // the cell, by any path (a break by any seat, a blast, a command, a received change, and world-gen
        // too: a generated block written over a plaque), takes the cell's binding, lineage row and generated
        // flag with it; and a plaque block that arrives starts with none (its installer writes the block
        // first and the row and binding after; a hand-placed Mason's Mark has neither). Outside `edit` on
        // purpose, in the Site Board's form. Only in a world that keeps (`plan_keep::KeepRole::Keeps`).
        if (was == block::ARCHITECT_PLAQUE) != (block == block::ARCHITECT_PLAQUE) && self.plan_keep.keeps() {
            crate::plan_keep::retire_cell(self, (x, y, z));
        }
        // Tier 3 S12a (D4) — a line never outlives its arch: a Gate Arch that leaves the cell, by any path (a
        // break, a replacement, a blast, a piston, `/we`, world-gen), takes the cell's line with it, and one
        // that arrives starts with none (a same-cell replacement does not bring the old line back). Outside
        // `edit` on purpose; role-gated as the plaque's retirement is.
        if (was == block::GATE_ARCH) != (block == block::GATE_ARCH) && self.plan_keep.keeps() {
            self.gates.retire((x, y, z));
        }
        if edit {
            self.mark_edited((x, y, z));
            // Living world S2 — a cell that becomes empty (a break, a blast, a
            // fire, a drained source) has no builder any more, whatever left its
            // placed bit set.
            if block == block::AIR && !self.authors.is_empty() {
                self.authors.clear_cell((cx, cy, cz), crate::authorship::cell_of(x, y, z));
            }
            // Living world Tier 3 S2 — a keg gone from its cell (a break, a blast, anything written
            // over it) takes its lighter row with it (T §7.5); the fallback sweep drops any other.
            if was == block::BLASTING_KEG && block != block::BLASTING_KEG {
                self.places.lighters.remove(&(x, y, z));
            }
            crate::growth::cell_written(self, (x, y, z), was, block);
            // Do not leave a beam's axis behind for the next sapling or
            // flowing water. Rubber tapping and recovery keep the same log.
            if block::is_any_log_block(was) && !block::is_any_log_block(block)
                && crate::meta::LogAxis::from_meta(self.meta_at(x, y, z)) != crate::meta::LogAxis::Y
            {
                self.set_meta((x, y, z), 0);
            }
            // Living world Tier 2 S8 — a Blighted Crop's meta byte is the crop kind
            // it remembers, per-cell state of that block alone: whatever leaves
            // the cell (a break by any seat, a blast, a flood, a piston) takes
            // it, so the next block put here does not start with a stale kind.
            if was == block::BLIGHTED_CROP && block != block::BLIGHTED_CROP {
                self.set_meta((x, y, z), 0);
            }
            // Living world Tier 2 S6 — the same for a Commons Shelf: its byte is
            // its fill and looted bit, and its day mark is its own.
            if was == block::COMMONS_SHELF && block != block::COMMONS_SHELF {
                self.set_meta((x, y, z), 0);
                self.shelf_days.remove(&(x, y, z));
            }
            // Living world Tier 2 S7 — a Site Board's list is the block's own:
            // whatever takes the board out of the cell (a break by any seat, a
            // joiner's edit, a received change, a blast) takes the list, and a
            // board put into a cell starts empty (a joiner's stale entry, from a
            // break it was never told of, cannot come back to life).
            if (was == block::SITE_BOARD) != (block == block::SITE_BOARD) {
                self.site_boards.remove(&(x, y, z));
            }
            // pt1124 — a changed cell may have held a torch or a lantern (or
            // be one put where nothing holds it): the support pass checks it.
            if self.support_log.len() < MAX_SUPPORT_LOG {
                self.support_log.insert((x, y, z));
            } else {
                self.support_sections.insert((cx, cy, cz));
            }
            // C3b-fix-d (A-L5) — a table gone, for a server's table grace.
            if was == block::CRAFTING_TABLE
                && let Some(log) = self.tables_gone.as_mut()
            {
                if log.len() >= MAX_TABLES_GONE_LOGGED {
                    log.remove(0);
                }
                log.push((x, y, z));
            }
        }
        // C3b-fix-e (decision 6) — a hive written where no hive state is gets
        // an empty one, so the honey sweep (`bee_hive::accumulate_honey`,
        // which walks hive states) fills it. Every seat's placement passes
        // here (single-player's and a host's `place_player_block`, a joiner's
        // edit on the server, a broadcast on a client). A break drops the
        // old state (`block_use::take_on_break` / `drop_left_state`), and
        // since C3b-2-fix (L7) a refused click creates none, so a re-placed
        // hive never filled. World-gen's found hive overwrites this at once
        // with its stocked one; a save restore's hive (`insert_hive`) does the
        // same, and one already restored is kept.
        if block == crate::block::BEE_HIVE && self.hive_at((x, y, z)).is_none() {
            self.insert_hive((x, y, z), crate::bee_hive::HiveData::default());
        }
    }

    // ── Spec 06 §2.2 — player-placed mask (anti-farming) ─────────────

    /// True if a player placed the block at `(x, y, z)`. Unloaded chunks
    /// read as natural (`false`). See [`World::place_player_block`].
    pub fn is_placed(&self, x: i32, y: i32, z: i32) -> bool {
        let cx = x.div_euclid(CHUNK_SIZE as i32);
        let cy = y.div_euclid(CHUNK_SIZE as i32);
        let cz = z.div_euclid(CHUNK_SIZE as i32);
        let lx = x.rem_euclid(CHUNK_SIZE as i32) as usize;
        let ly = y.rem_euclid(CHUNK_SIZE as i32) as usize;
        let lz = z.rem_euclid(CHUNK_SIZE as i32) as usize;
        self.chunk_for_block_read(cx, cy, cz)
            .map(|c| c.is_placed(lx, ly, lz))
            .unwrap_or(false)
    }

    /// Tier 3 S3 (T §5.2) — a log at `cell` was felled by the mill at `mill`: its leaves are left to leaf
    /// decay, which hears of it at its next pass ([`Self::take_log_falls`]) with the mill's name, so the
    /// leaves it brings down are held to the mill's felling rules. Bounded (4,096 logs a pass, which a
    /// mill never reaches: it fells at most 64 a beat), as the decay queue is.
    pub fn note_log_fall(&mut self, cell: (i32, i32, i32), mill: (i32, i32, i32)) {
        if self.log_falls.len() < 4096 {
            self.log_falls.push((cell, mill));
        }
    }

    /// Drain the felled logs, each with the mill that felled it, that the leaf-decay pass has not heard
    /// of yet, in the order they fell.
    pub fn take_log_falls(&mut self) -> Vec<((i32, i32, i32), (i32, i32, i32))> {
        std::mem::take(&mut self.log_falls)
    }

    /// Tier 3 T §6.2 — does the block at `(x, y, z)` carry free provenance (it was placed without
    /// spending the placer's stock)? Read from [`World::free_cells`]; a cell in a chunk with no
    /// mask is not free. Free implies placed.
    pub fn is_free_cell(&self, x: i32, y: i32, z: i32) -> bool {
        let (key, idx) = free_index(x, y, z);
        self.free_cells.get(&key).is_some_and(|m| (m[idx / 64] >> (idx % 64)) & 1 == 1)
    }

    /// Tier 3 S3 (T §6.2) — mark `(x, y, z)` as a free placement (it took nothing from the placer).
    /// Free implies placed, so the caller sets the placed bit first (`place_player_block_as`); a
    /// cell in a chunk this world does not hold is not marked.
    pub fn set_free_cell(&mut self, x: i32, y: i32, z: i32) {
        let (key, idx) = free_index(x, y, z);
        if !self.chunks.contains_key(&key) && !self.evicted.contains_key(&key) {
            return;
        }
        self.free_cells.entry(key).or_insert([0; crate::chunk::PLACED_WORDS])[idx / 64] |= 1u64 << (idx % 64);
        // [D] (S3, review of C3r, 2026-11-19) — a presettled cell whose bit changes has left the set.
        if !self.presettled.is_empty() {
            self.retire_presettled((x, y, z), |entry| entry.free);
        }
    }

    /// Take `at` out of every build's presettled set unless `keep` says the entry still stands for it
    /// (`plan::presettle_on_restore`, [D] (S3, review of C3r, 2026-11-19)). A set left with no cell goes.
    pub(crate) fn retire_presettled(&mut self, at: (i32, i32, i32), keep: impl Fn(&crate::plan::Presettled) -> bool) {
        self.presettled.retain(|_, cells| {
            if cells.get(&at).is_some_and(|entry| !keep(entry)) {
                cells.remove(&at);
            }
            !cells.is_empty()
        });
    }

    /// Tier 3 T §6.2, §11.2 — clear the free bit of `(x, y, z)`. A mask left with no bit is dropped,
    /// so a chunk with no free cell holds no entry (the digest and the record read the same).
    pub fn clear_free_cell(&mut self, x: i32, y: i32, z: i32) {
        let (key, idx) = free_index(x, y, z);
        let Some(mask) = self.free_cells.get_mut(&key) else { return };
        mask[idx / 64] &= !(1u64 << (idx % 64));
        if mask.iter().all(|w| *w == 0) {
            self.free_cells.remove(&key);
        }
        // [D] (S3, review of C3r, 2026-11-19) — as `set_free_cell`: the bit changed, the entry is retired.
        if !self.presettled.is_empty() {
            self.retire_presettled((x, y, z), |entry| !entry.free);
        }
    }

    /// Set / clear the player-placed bit at `(x, y, z)`. Setting `true`
    /// creates the chunk if needed; clearing on an unloaded chunk is a no-op.
    pub fn set_placed(&mut self, x: i32, y: i32, z: i32, placed: bool) {
        let cx = x.div_euclid(CHUNK_SIZE as i32);
        let cy = y.div_euclid(CHUNK_SIZE as i32);
        let cz = z.div_euclid(CHUNK_SIZE as i32);
        let lx = x.rem_euclid(CHUNK_SIZE as i32) as usize;
        let ly = y.rem_euclid(CHUNK_SIZE as i32) as usize;
        let lz = z.rem_euclid(CHUNK_SIZE as i32) as usize;
        let in_worldgen = self.worldgen_depth > 0;
        // Living world S2 — the one author funnel: every call drops the cell's
        // author, `true` included. A break clears the bit and the author; a
        // placement overwrites a stale entry (the recording writers call
        // `record_author` AFTER `set_placed(true)`, see `place_player_block_as`);
        // and a block that moves (a piston, a falling block) carries its author:
        // its mover reads it first and records it at the new cell after this call
        // (Tier 3 S2, T §7.5 and §12, revising Tier 2's "a moved block lands anonymous").
        if !self.authors.is_empty() {
            self.authors.clear_cell((cx, cy, cz), crate::authorship::cell_of(x, y, z));
        }
        let chunk = if placed {
            Some(self.chunk_for_block_write(cx, cy, cz))
        } else if self.evicted_columns.contains(&(cx, cz)) {
            self.evicted.get_mut(&(cx, cy, cz)).map(Arc::make_mut)
        } else {
            self.chunks.get_mut(&(cx, cy, cz)).map(Arc::make_mut)
        };
        if let Some(c) = chunk {
            // Spec 02 §7.5 — the placed mask is saved, so flipping it is an edit.
            let edit = !in_worldgen && c.is_placed(lx, ly, lz) != placed;
            if edit {
                c.mark_persist();
            }
            c.set_placed(lx, ly, lz, placed);
            if edit {
                self.mark_edited((x, y, z));
            }
        }
    }

    /// Set a block AND flag it as player-placed (the placement hot path).
    /// Breaking a player-placed block earns no proof-of-play hash/work,
    /// closing the place→break / re-mine farming loop (Spec 06 §2.2). Use
    /// plain [`World::set_block`] for natural / world-gen / system changes.
    pub fn place_player_block(&mut self, x: i32, y: i32, z: i32, block: BlockId) {
        self.set_block(x, y, z, block);
        self.set_placed(x, y, z, true);
    }

    // ── Spec 30 — per-voxel light accessors ──────────────────────────

    /// Block-light level (0..=15) at world position. Returns 0 for
    /// unloaded chunks (no propagation has reached there yet).
    pub fn block_light_at(&self, x: i32, y: i32, z: i32) -> u8 {
        let cx = x.div_euclid(CHUNK_SIZE as i32);
        let cy = y.div_euclid(CHUNK_SIZE as i32);
        let cz = z.div_euclid(CHUNK_SIZE as i32);
        let lx = x.rem_euclid(CHUNK_SIZE as i32) as usize;
        let ly = y.rem_euclid(CHUNK_SIZE as i32) as usize;
        let lz = z.rem_euclid(CHUNK_SIZE as i32) as usize;
        self.chunks
            .get(&(cx, cy, cz))
            .map(|c| c.block_light_at(lx, ly, lz))
            .unwrap_or(0)
    }

    /// Sky-light level (0..=15) at world position. Returns 15 for
    /// unloaded chunks above the build height (open sky by default).
    pub fn sky_light_at(&self, x: i32, y: i32, z: i32) -> u8 {
        let cx = x.div_euclid(CHUNK_SIZE as i32);
        let cy = y.div_euclid(CHUNK_SIZE as i32);
        let cz = z.div_euclid(CHUNK_SIZE as i32);
        let lx = x.rem_euclid(CHUNK_SIZE as i32) as usize;
        let ly = y.rem_euclid(CHUNK_SIZE as i32) as usize;
        let lz = z.rem_euclid(CHUNK_SIZE as i32) as usize;
        self.chunks
            .get(&(cx, cy, cz))
            .map(|c| c.sky_light_at(lx, ly, lz))
            .unwrap_or(15)
    }

    /// Set block-light at world position. Creates chunk if needed.
    pub fn set_block_light_at(&mut self, x: i32, y: i32, z: i32, v: u8) {
        let cx = x.div_euclid(CHUNK_SIZE as i32);
        let cy = y.div_euclid(CHUNK_SIZE as i32);
        let cz = z.div_euclid(CHUNK_SIZE as i32);
        let lx = x.rem_euclid(CHUNK_SIZE as i32) as usize;
        let ly = y.rem_euclid(CHUNK_SIZE as i32) as usize;
        let lz = z.rem_euclid(CHUNK_SIZE as i32) as usize;
        if self.light_write_dropped(cx, cz) {
            return; // Spec 02 §7.5 — no light-only strays for evicted columns
        }
        let chunk = match self.chunks.get_mut(&(cx, cy, cz)) {
            Some(chunk) => chunk,
            None => {
                let fresh = self.conjured_chunk(cx, cy, cz);
                self.chunks.entry((cx, cy, cz)).or_insert_with(|| Arc::new(fresh))
            }
        };
        // Light is often written as it already stands, which must not copy a section a save holds.
        if chunk.block_light_at(lx, ly, lz) != v & 0x0F {
            Arc::make_mut(chunk).set_block_light_at(lx, ly, lz, v);
        }
    }

    /// Set sky-light at world position. Creates chunk if needed.
    pub fn set_sky_light_at(&mut self, x: i32, y: i32, z: i32, v: u8) {
        let cx = x.div_euclid(CHUNK_SIZE as i32);
        let cy = y.div_euclid(CHUNK_SIZE as i32);
        let cz = z.div_euclid(CHUNK_SIZE as i32);
        let lx = x.rem_euclid(CHUNK_SIZE as i32) as usize;
        let ly = y.rem_euclid(CHUNK_SIZE as i32) as usize;
        let lz = z.rem_euclid(CHUNK_SIZE as i32) as usize;
        if self.light_write_dropped(cx, cz) {
            return; // Spec 02 §7.5 — no light-only strays for evicted columns
        }
        let chunk = match self.chunks.get_mut(&(cx, cy, cz)) {
            Some(chunk) => chunk,
            None => {
                let fresh = self.conjured_chunk(cx, cy, cz);
                self.chunks.entry((cx, cy, cz)).or_insert_with(|| Arc::new(fresh))
            }
        };
        // Light is often written as it already stands, which must not copy a section a save holds.
        if chunk.sky_light_at(lx, ly, lz) != v & 0x0F {
            Arc::make_mut(chunk).set_sky_light_at(lx, ly, lz, v);
        }
    }

    /// Effective combined light (max of block_light and sky_light minus
    /// 4 — Minecraft's "night threshold" offset). Used by mob-spawn
    /// gating; sky-light goes from 15 at noon to 4 at midnight per
    /// Spec 5 §7, so the -4 bumps the night floor up to 0.
    pub fn effective_light_at(&self, x: i32, y: i32, z: i32) -> u8 {
        let bl = self.block_light_at(x, y, z);
        let sl = self.sky_light_at(x, y, z).saturating_sub(4);
        bl.max(sl)
    }

    /// Per-entity light sample: `(block/15, sky/15)` at the cell 0.9 above
    /// the given FEET position (mid-body — never the solid ground block).
    /// The two channels feed the shader's light rule (Spec 03 §4.7: sky
    /// scaled by sun.w, block light time-independent), so callers bake them
    /// into `Vertex.light` / `Vertex.sky_light`
    /// verbatim. Unloaded chunks inherit the per-channel fallbacks (block 0,
    /// sky 15) so distant entities render daylit rather than black.
    pub fn light_channels_at(&self, x: f32, y: f32, z: f32) -> (f32, f32) {
        let bx = x.floor() as i32;
        let by = (y + 0.9).floor() as i32;
        let bz = z.floor() as i32;
        (
            self.block_light_at(bx, by, bz) as f32 / 15.0,
            self.sky_light_at(bx, by, bz) as f32 / 15.0,
        )
    }

    /// Get the chunk coordinates for a world-space block position.
    pub fn block_to_chunk(x: i32, y: i32, z: i32) -> (i32, i32, i32) {
        (
            x.div_euclid(CHUNK_SIZE as i32),
            y.div_euclid(CHUNK_SIZE as i32),
            z.div_euclid(CHUNK_SIZE as i32),
        )
    }

    /// Check if a block position is solid.
    pub fn is_solid(&self, x: i32, y: i32, z: i32, registry: &crate::block::BlockRegistry) -> bool {
        registry.is_solid(self.get_block(x, y, z))
    }

    /// A shut pen boundary stops a walking animal, including its automatic step-up.
    pub fn pen_boundary(&self, x: i32, y: i32, z: i32) -> bool {
        let id = self.get_block(x, y, z);
        crate::block::is_fence_post(id) || (crate::block_shape::shape_of(id) == crate::block_shape::BlockShape::FenceGate
            && !crate::block_shape::is_open(self.meta_at(x, y, z)))
    }

    pub fn mob_solid(&self, x: i32, y: i32, z: i32, registry: &crate::block::BlockRegistry) -> bool {
        let id = self.get_block(x, y, z);
        registry.is_solid(id) && (crate::block_shape::shape_of(id) != crate::block_shape::BlockShape::FenceGate
            || !crate::block_shape::is_open(self.meta_at(x, y, z)))
    }

    /// F1 — the world-space solid collision boxes at a cell.
    ///
    /// - non-solid / AIR → empty (no collision);
    /// - ordinary full-cube solid → one unit cube at the cell;
    /// - shaped block (slab, stairs, …) → its meta-derived sub-boxes, offset to
    ///   world space.
    ///
    /// Physics resolves the player against these instead of a boolean. Full-cube
    /// solids return exactly the box the old `is_solid` path assumed, so their
    /// behaviour is unchanged.
    /// P-bugfix: is `(x, y, z)` inside a LOCKED Workshop blow-up's cage (the
    /// committed inflated working copy)? Used to give that copy solid collision.
    /// Gated to the Workshop world so it's a cheap `false` everywhere else.
    pub fn is_in_locked_blowup_cage(&self, x: i32, y: i32, z: i32) -> bool {
        self.is_workshop && self.workshop.locked_cage_contains((x, y, z))
    }

    pub fn collision_boxes_at(
        &self,
        x: i32,
        y: i32,
        z: i32,
        registry: &crate::block::BlockRegistry,
    ) -> Vec<crate::block_shape::Aabb> {
        use crate::block_shape::{self, Aabb, BlockShape};
        // P-bugfix: a LOCKED Workshop blow-up's inflated working copy is solid —
        // the player should bump into it, not walk through. Its cage cells are
        // otherwise air, so give every cage cell a full-cube box. Gated to the
        // Workshop world (cheap no-op everywhere else).
        if self.is_in_locked_blowup_cage(x, y, z) {
            let (fx, fy, fz) = (x as f32, y as f32, z as f32);
            return vec![Aabb::new([fx, fy, fz], [fx + 1.0, fy + 1.0, fz + 1.0])];
        }
        let id = self.get_block(x, y, z);
        let shape = block_shape::shape_of(id);
        let (fx, fy, fz) = (x as f32, y as f32, z as f32);
        if shape == BlockShape::FullCube {
            if registry.is_solid(id) {
                return vec![Aabb::new([fx, fy, fz], [fx + 1.0, fy + 1.0, fz + 1.0])];
            }
            return Vec::new();
        }
        // Shaped blocks collide via their authored boxes (they are `solid: true`).
        // Connecting shapes (Wall, Pane) derive their geometry from a live
        // neighbour mask rather than stored meta.
        let m = if block_shape::is_connecting(shape) {
            self.connection_mask(x, y, z, shape, registry)
        } else {
            self.meta_at(x, y, z)
        };
        block_shape::collision_aabbs(shape, m)
            .into_iter()
            .map(|b| {
                Aabb::new(
                    [fx + b.min[0], fy + b.min[1], fz + b.min[2]],
                    [fx + b.max[0], fy + b.max[1], fz + b.max[2]],
                )
            })
            .collect()
    }

    /// 4-bit horizontal connection mask for a *connecting* shaped block (Wall,
    /// Pane) at `(x,y,z)`, derived from its live cardinal neighbours. Each set
    /// bit (`block_shape::CONN_*`) means an arm grows toward that neighbour.
    /// Pure read — no stored state, so a wall/pane restyles the moment a
    /// neighbour is placed or broken (the chunk re-mesh + per-tick collision
    /// both call this fresh).
    pub fn connection_mask(
        &self,
        x: i32,
        y: i32,
        z: i32,
        shape: crate::block_shape::BlockShape,
        registry: &crate::block::BlockRegistry,
    ) -> u8 {
        use crate::block_shape::{self, CONN_E, CONN_N, CONN_S, CONN_W};
        let mut m = 0u8;
        if block_shape::connects(shape, self.get_block(x, y, z - 1), registry) {
            m |= CONN_N;
        }
        if block_shape::connects(shape, self.get_block(x, y, z + 1), registry) {
            m |= CONN_S;
        }
        if block_shape::connects(shape, self.get_block(x - 1, y, z), registry) {
            m |= CONN_W;
        }
        if block_shape::connects(shape, self.get_block(x + 1, y, z), registry) {
            m |= CONN_E;
        }
        m
    }

    /// Check if a block position contains water.
    pub fn is_water(&self, x: i32, y: i32, z: i32) -> bool {
        self.get_block(x, y, z) == block::WATER
    }

    /// #30 — true if a climbable block (ladder; future vines) sits at this cell.
    /// Mirrors `is_water` (block-id check, no registry) so the physics climb
    /// branch can read it cheaply.
    pub fn is_climbable(&self, x: i32, y: i32, z: i32) -> bool {
        self.get_block(x, y, z) == block::LADDER
    }

    /// Iterate over all chunk positions.
    pub fn chunk_positions(&self) -> impl Iterator<Item = (i32, i32, i32)> + '_ {
        self.chunks.keys().copied()
    }

    /// Spec 40 (The Workshop) — generate one column of the **void** Workshop
    /// preset: a single flat floor at `workshop::WORKSHOP_FLOOR_Y`, all else
    /// air. No terrain, ores, trees, villages or hideouts. A clean, well-lit
    /// platform to place + inflate assets on.
    ///
    /// The visible surface is **sand** — a light, neutral floor so dark or
    /// coloured assets read clearly against it (the old solid-bedrock floor was
    /// too dark to see your work on). Directly beneath it sits one layer of
    /// **bedrock**: it's unbreakable (the mining handler refuses bedrock — see
    /// `game_loop.rs`), so even if you mine the sand surface you land on bedrock
    /// rather than dropping into the infinite void, and it supports the sand so
    /// the surface never falls. To build downward, build up off the floor first.
    fn generate_workshop_column(&mut self, cx: i32, cz: i32) {
        let floor_y = crate::workshop::WORKSHOP_FLOOR_Y;
        let cy = floor_y.div_euclid(CHUNK_SIZE as i32);
        let ly = floor_y.rem_euclid(CHUNK_SIZE as i32) as usize;
        // Skip only a floor section that holds real blocks, as the terrain
        // fills do: an empty one (light, or a `set_block(AIR)`, conjured it
        // before this column's turn) still gets its floor.
        if self.chunks.get(&(cx, cy, cz)).is_some_and(|c| !c.is_empty()) {
            return;
        }
        let mut chunk = Chunk::new();
        for lz in 0..CHUNK_SIZE {
            for lx in 0..CHUNK_SIZE {
                // Light sand surface to stand/build on...
                chunk.set(lx, ly, lz, block::SAND);
                // ...over an unbreakable bedrock base — catches a dug surface so
                // you can't fall into the void, and supports the sand so it
                // can't fall. (ly is 15 for the default floor_y=79, so ly-1 is
                // in the same chunk; the guard is belt-and-braces.)
                if ly > 0 {
                    chunk.set(lx, ly - 1, lz, block::BEDROCK);
                }
            }
        }
        self.insert_chunk(cx, cy, cz, chunk);
    }

    /// Blank-canvas flat-world generation. Produces a void column with a flat
    /// floor at `FLAT_FLOOR_Y` (= `WORKSHOP_FLOOR_Y` = 79) so the player spawns
    /// at y=80 onto the surface — the same Y that the Workshop uses, keeping
    /// spawn handling consistent.
    ///
    /// The floor stack is determined by `self.ground`:
    /// - `"none"`:  a single BEDROCK layer at FLAT_FLOOR_Y. No void-fall.
    /// - `"grass"` | `"sand"` | `"stone"` | `"dirt"` | `"snow"`:
    ///   that block at FLAT_FLOOR_Y, BEDROCK at FLAT_FLOOR_Y-1.
    /// - `"water"`: BEDROCK base, then one SAND bottom, then
    ///   `self.water_depth.clamp(1,8)` WATER layers up to FLAT_FLOOR_Y.
    ///   Player spawning at y=80 lands in the top water cell.
    /// - Unknown ground value: treated as `"grass"` (safe default).
    ///
    /// Everything else is air. No terrain, ores, trees, villages, or mobs.
    fn generate_flat_column(&mut self, cx: i32, cz: i32) {
        // All flat worlds share the same floor Y as the Workshop so the
        // existing spawn-at-80 logic works unmodified on all flat presets.
        let floor_y = crate::workshop::WORKSHOP_FLOOR_Y; // 79
        let cy = floor_y.div_euclid(CHUNK_SIZE as i32);
        let ly = floor_y.rem_euclid(CHUNK_SIZE as i32) as usize; // 15 for floor_y=79
        // As the Workshop floor: an empty conjured section gets its floor.
        if self.chunks.get(&(cx, cy, cz)).is_some_and(|c| !c.is_empty()) {
            return;
        }

        let ground = self.ground.as_str();

        // Resolve the surface block and the layer stack we need to place.
        // Each entry is (local_y_offset_from_floor, block_id) where offset 0
        // is floor_y, offset -1 is floor_y-1, etc.
        // All offsets must satisfy:  ly as i32 + offset >= 0  (stay in chunk).
        // With floor_y=79 → ly=15, the deepest safe offset is -15 (y=64),
        // well above the maximum water depth of 8.
        let layers: Vec<(i32, u16)> = match ground {
            "none" => {
                // Just an unbreakable bedrock slab — no sand overlay.
                vec![(0, block::BEDROCK)]
            }
            "water" => {
                // Bottom-up stack: BEDROCK base, SAND bottom, then N WATER
                // layers with the topmost at floor_y.
                let depth = self.water_depth.clamp(1, 8) as i32;
                let mut stack = Vec::with_capacity((depth + 2) as usize);
                // Bedrock at floor_y - depth - 1
                stack.push((-(depth + 1), block::BEDROCK));
                // Sand at floor_y - depth
                stack.push((-depth, block::SAND));
                // Water from floor_y - depth + 1 up to floor_y (inclusive)
                for i in (-(depth - 1))..=0 {
                    stack.push((i, block::WATER));
                }
                stack
            }
            surface_str => {
                // Map ground name → block id; unknown → grass (safe default).
                let surface = match surface_str {
                    "sand"  => block::SAND,
                    "stone" => block::STONE,
                    "dirt"  => block::DIRT,
                    "snow"  => block::SNOW,
                    _       => block::GRASS, // "grass" + unknown
                };
                vec![(-1, block::BEDROCK), (0, surface)]
            }
        };

        let mut chunk = Chunk::new();
        for lz in 0..CHUNK_SIZE {
            for lx in 0..CHUNK_SIZE {
                for &(offset, blk) in &layers {
                    let local_y = ly as i32 + offset;
                    debug_assert!(
                        local_y >= 0 && local_y < CHUNK_SIZE as i32,
                        "flat layer offset {offset} puts local_y={local_y} outside chunk"
                    );
                    chunk.set(lx, local_y as usize, lz, blk);
                }
            }
        }
        self.insert_chunk(cx, cy, cz, chunk);
    }

    /// Generate all chunks in a column at (cx, cz).
    /// Fills terrain using the BiomeGenerator, then decorates with trees.
    ///
    /// Spec 02 §7.5 — world-gen writes (including trees/structures that spill
    /// into neighbouring chunks) never mark a chunk `persist`; a neighbour's
    /// existing `persist` flag is left as it was.
    pub fn generate_column(&mut self, cx: i32, cz: i32, biome_gen: &BiomeGenerator) {
        #[cfg(test)]
        COLUMNS_GENERATED.with(|n| n.set(n.get() + 1));
        self.worldgen_depth += 1;
        let top = std::mem::replace(&mut self.worldgen_top, biome_gen.max_generated_height());
        self.generate_column_inner(cx, cz, biome_gen);
        self.worldgen_top = top;
        self.worldgen_depth -= 1;
    }

    fn generate_column_inner(&mut self, cx: i32, cz: i32, biome_gen: &BiomeGenerator) {
        // Spec 40 (The Workshop) — the Workshop is a BLANK/void authoring space:
        // a single flat floor platform, no terrain, no trees/villages/hideouts.
        // (Keeps the editor distraction-free; the floor gives somewhere to stand
        // and place assets on.)
        if self.is_workshop {
            self.generate_workshop_column(cx, cz);
            return;
        }
        // Blank-canvas flat worlds — void column with a configurable flat floor.
        // Must come AFTER the is_workshop guard so the Workshop keeps its own
        // sand-over-bedrock behaviour unchanged.
        // `has_flat_floor` also catches the retired built-in Gallery type (now an
        // external world pack), so an old gallery world gets a flat floor rather
        // than biome terrain under its saved maze.
        if self.has_flat_floor() {
            self.generate_flat_column(cx, cz);
            return;
        }
        match biome_gen.generator() {
            crate::biome::Generator::V2 => {
                self.fill_column_v2(cx, cz, biome_gen);
                self.decorate_column_v2(cx, cz, biome_gen);
            }
            crate::biome::Generator::V3 | crate::biome::Generator::V4 => {
                // v4 is v3 plus the dry caves, which the v3 fill applies when
                // the generator's terrain carries cave noise.
                self.fill_column_v3(cx, cz, biome_gen);
                // v3 is frozen with v2's decoration passes (trees root on the
                // real surface, `BiomeGenerator::surface_y`), so for v3 this
                // is frozen twice. v4 runs the same passes in the same order,
                // but its trees (`tree_at_column_cell` → design §9), village
                // and hideout sites, pads and posts (§10) and the sea-floor
                // seal of its carvers dispatch on the generator inside them.
                self.decorate_column_v2(cx, cz, biome_gen);
            }
        }
    }

    /// The v2 terrain fill: one pure per-voxel function (`biome_block_at`) of
    /// the 2D heightmap, caves and ore, section by section.
    fn fill_column_v2(&mut self, cx: i32, cz: i32, biome_gen: &BiomeGenerator) {
        // Sections above the generator's height are all air: never visited, so
        // raising the world's ceiling costs a v2 column nothing.
        let top_cy = biome_gen.max_generated_height().div_euclid(CHUNK_SIZE as i32).min(MAX_CHUNK_Y);
        for cy in 0..=top_cy {
            // Skip a cy only if its chunk already holds REAL blocks. An *empty*
            // existing chunk — a phantom born when a `set_block(AIR)` (e.g. a
            // structure carve) touches an ungenerated column and `or_insert`s a
            // blank chunk — must still be filled. Skipping it left the cy (and,
            // for cy=0, the unconditional bedrock floor) permanently absent: the
            // "void column / floor-grid-holes" bug where the player drops through.
            if self.chunks.get(&(cx, cy, cz)).is_some_and(|c| !c.is_empty()) {
                continue;
            }
            let mut chunk = Chunk::new();
            let base_y = cy * CHUNK_SIZE as i32;

            for lz in 0..CHUNK_SIZE {
                for lx in 0..CHUNK_SIZE {
                    let wx = cx * CHUNK_SIZE as i32 + lx as i32;
                    let wz = cz * CHUNK_SIZE as i32 + lz as i32;
                    let surface = biome_gen.terrain_height(wx, wz);
                    let biome = biome_gen.biome_at(wx, wz);

                    for ly in 0..CHUNK_SIZE {
                        let wy = base_y + ly as i32;
                        let blk = biome_block_at(wy, surface, biome, biome_gen, wx, wz);
                        if blk != AIR {
                            chunk.set(lx, ly, lz, blk);
                        }
                    }
                }
            }

            if !chunk.is_empty() {
                self.insert_chunk(cx, cy, cz, chunk);
            }
        }
    }

    /// The v3 terrain fill (`worldgen_v3::fill`): 2D climate splines, 3D
    /// density, surface rules, ore. Like v2 it skips a section that already
    /// holds real blocks and never stores an all-air one.
    fn fill_column_v3(&mut self, cx: i32, cz: i32, biome_gen: &BiomeGenerator) {
        let terrain = biome_gen.v3().expect("a V3 or V4 generator carries its v3 terrain");
        let blocks = crate::worldgen_v3::fill::column_blocks(biome_gen, terrain, cx, cz);
        let h = crate::worldgen_v3::fill::HEIGHT;
        for cy in 0..=MAX_CHUNK_Y {
            if self.chunks.get(&(cx, cy, cz)).is_some_and(|c| !c.is_empty()) {
                continue;
            }
            let mut chunk = Chunk::new();
            let base_y = (cy * CHUNK_SIZE as i32) as usize;
            for lz in 0..CHUNK_SIZE {
                for lx in 0..CHUNK_SIZE {
                    let col = (lz * CHUNK_SIZE + lx) * h + base_y;
                    for ly in 0..CHUNK_SIZE {
                        let blk = blocks[col + ly];
                        if blk != AIR {
                            chunk.set(lx, ly, lz, blk);
                        }
                    }
                }
            }
            if !chunk.is_empty() {
                self.insert_chunk(cx, cy, cz, chunk);
            }
        }
    }

    /// The v2 decoration stages, in order: trees, vegetation, villages,
    /// brigand hideouts, ravines, mineshafts.
    fn decorate_column_v2(&mut self, cx: i32, cz: i32, biome_gen: &BiomeGenerator) {
        // Decorate: scatter oak trees
        self.place_trees(cx, cz, biome_gen);

        // Decorate: scatter ground vegetation (tall grass, berry bushes,
        // shoreline papyrus). Runs after trees so it can skip cells a
        // trunk already occupies.
        self.place_vegetation(cx, cz, biome_gen);

        // Decorate: place village blocks that fall inside this column. The
        // anchor lives in a virtual grid cell (`VILLAGE_GRID` chunks wide);
        // every cell within reach gets a partial structure-build for the
        // overlapping blocks here, so villages straddle chunk boundaries
        // correctly without a global pre-pass.
        let mut placed = std::collections::BTreeMap::<(i32, i32), [i32; 3]>::new();
        crate::village_gen::place_villages_for_column(
            self, cx, cz, biome_gen, biome_gen.seed, &mut placed,
        );
        for (k, v) in placed {
            self.village_anchors.insert(k, v);
        }

        // HP-3 — Brigand Hideouts. Sparser than villages (1 per 64×64
        // chunks). The village-distance gate uses pure village sites, not
        // the anchors registered above (Phase B0: order-independent).
        crate::brigand_hideout_gen::place_hideouts_for_column(
            self, cx, cz, biome_gen, biome_gen.seed,
        );

        // Underworld C1 — Ravines. Carve any nearby ravine's slice of this
        // column. Runs last among the terrain features so it cuts cleanly
        // through whatever's above (it only opens to the local surface).
        crate::ravine_gen::place_ravines_for_column(self, cx, cz, biome_gen, biome_gen.seed);

        // Underworld C2 — Mineshafts. Bore the corridor network + supports +
        // loot for any nearby mineshaft that reaches this column.
        crate::mineshaft_gen::place_mineshafts_for_column(self, cx, cz, biome_gen, biome_gen.seed);
    }

    /// Place trees per the column's biome. Consults
    /// `biome_properties(biome).tree_species` for the per-biome species
    /// pool and delegates the actual trunk + canopy shape to
    /// `tree_shapes::place_tree`. Surface must match
    /// `biome_properties(biome).surface_block` (GRASS for forested
    /// biomes today). Tree blocks that fall outside the chunk column
    /// are clipped — matches the legacy oak placer's behaviour.
    fn place_trees(&mut self, cx: i32, cz: i32, biome_gen: &BiomeGenerator) {
        let cs = CHUNK_SIZE as i32;
        let col_min_x = cx * cs;
        let col_min_z = cz * cs;

        // Consult this column AND its 8 neighbours. A tree rooted in a
        // neighbour can have canopy that overflows into this column; we
        // keep only the blocks that land inside (cx, cz). Because
        // eligibility (`tree_at_column_cell`) and shape
        // (`tree_shapes::place_tree`) are both pure — deterministic per
        // world coords + seed — every block of every tree is placed
        // exactly once, by whichever column it falls in, regardless of
        // the order columns are generated. This replaces the legacy
        // clip-at-boundary placer that simply dropped cross-chunk leaves
        // and left bare half-canopies (2026-05-30 playtest). The
        // canopy-extent invariant (< CHUNK_SIZE, enforced by a
        // tree_shapes test) guarantees a canopy never reaches past an
        // immediate neighbour, so this 3×3 window is complete.
        for nz in (cz - 1)..=(cz + 1) {
            for nx in (cx - 1)..=(cx + 1) {
                let src_min_x = nx * cs;
                let src_min_z = nz * cs;
                for lz in 0..cs {
                    for lx in 0..cs {
                        let wx = src_min_x + lx;
                        let wz = src_min_z + lz;
                        let Some((species, surface)) = tree_at_column_cell(wx, wz, biome_gen)
                        else {
                            continue;
                        };
                        for tb in crate::tree_shapes::place_tree(species, wx, wz, biome_gen.seed) {
                            let bx = wx + tb.dx;
                            let by = surface + 1 + tb.dy;
                            let bz = wz + tb.dz;
                            // Keep only the blocks that fall in this column.
                            if bx < col_min_x
                                || bx >= col_min_x + cs
                                || bz < col_min_z
                                || bz >= col_min_z + cs
                            {
                                continue;
                            }
                            if self.get_block(bx, by, bz) == AIR {
                                self.set_block(bx, by, bz, tb.id);
                            }
                        }
                        // Wild bee hive (2026-07-04 gap-fill wave): ~1 tree in
                        // 12 carries a hive on its trunk side (the MC bee-nest
                        // idiom) — THE world source of honey (no recipe exists;
                        // hives were previously registered but unobtainable).
                        // Deterministic per (wx, wz, seed); same column-clip
                        // rule as the tree blocks; block-entity inserted here
                        // so the honey sweep sees it without lazy creation.
                        let hh = (wx as u32)
                            .wrapping_mul(0x9E37_79B9)
                            .wrapping_add((wz as u32).wrapping_mul(0x85EB_CA6B))
                            ^ biome_gen.seed;
                        if hh.is_multiple_of(12) {
                            let (hx, hy, hz) = (wx + 1, surface + 3, wz);
                            if hx >= col_min_x
                                && hx < col_min_x + cs
                                && hz >= col_min_z
                                && hz < col_min_z + cs
                                && self.get_block(hx, hy, hz) == AIR
                            {
                                // Asked BEFORE the block goes in: `set_block`
                                // gives a hive block with no data a default
                                // (empty) record, which would hide a fresh hive.
                                let known = self.hive_at((hx, hy, hz)).is_some();
                                self.set_block(hx, hy, hz, crate::block::BEE_HIVE);
                                // Found hives start part-stocked so the first
                                // discovery pays off without waiting a cycle.
                                // Only when no hive data was there already: the
                                // side table outlives a pristine column that
                                // streams out, and a re-entry must not refill a
                                // hive the player has emptied.
                                if !known {
                                    self.insert_hive(
                                        (hx, hy, hz),
                                        crate::bee_hive::HiveData { bees_inside: 1, honey_level: 2 },
                                    );
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    // Surface-decoration densities (per-cell roll out of 100). Halved on
    // 2026-05-30 after the tester's playtest: flower/grass density was both
    // visually cluttered ("too many flowers") and a frame-rate sink (each
    // plant is an individual non-solid cross-quad mesh). The renderer-side
    // lever is plant-mesh instancing; these constants trim the raw count.
    // Originals: flowers 4%, tall grass 12%.

    /// Scatter ground vegetation across a freshly generated column:
    /// tall grass + berry bushes on grassy surfaces, and papyrus reeds
    /// along the waterline. These are single-block plants, so unlike
    /// trees there's no cross-chunk clipping to worry about.
    ///
    /// Worldgen for these never existed before 2026-05-27 — the blocks
    /// were registered but nothing placed them, so fresh worlds had bare
    /// grass with no tufts, no berries, and no papyrus (the Build
    /// Schematics paper source). Deterministic per `(wx, wz, seed)`.
    /// Spec 02 §5.4 — surface decoration pass.
    fn place_vegetation(&mut self, cx: i32, cz: i32, biome_gen: &BiomeGenerator) {
        const FLOWER_PERCENT: u32 = 2;
        const TALL_GRASS_PERCENT: u32 = 6;
        let cs = CHUNK_SIZE as i32;
        let col_min_x = cx * cs;
        let col_min_z = cz * cs;

        for lz in 0..cs {
            for lx in 0..cs {
                let wx = col_min_x + lx;
                let wz = col_min_z + lz;
                let surface = biome_gen.surface_y(wx, wz);
                // Nothing grows below the waterline.
                if surface <= SEA_LEVEL {
                    continue;
                }
                let above = surface + 1;
                // The cell we'd plant into must be empty (skip tree trunks,
                // structure blocks, etc.).
                if self.get_block(wx, above, wz) != AIR {
                    continue;
                }
                let surf_block = self.get_block(wx, surface, wz);
                let h = veg_hash(wx, wz, biome_gen.seed);

                // Papyrus reeds — only on the immediate shoreline (one block
                // above sea level) bordering open water. Gives a reed fringe
                // around lakes/oceans rather than scattering them inland.
                if surface == SEA_LEVEL + 1
                    && matches!(surf_block, block::GRASS | block::DIRT | block::SAND)
                {
                    // Pure terrain, not `self.is_water`: at the column edge
                    // the neighbour cell is in another column, which reads
                    // AIR until it generates — so papyrus depended on
                    // generation order (Phase B0).
                    let water_near = [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().any(|&(dx, dz)| {
                        terrain_block_at(biome_gen, wx + dx, SEA_LEVEL, wz + dz) == block::WATER
                    });
                    if water_near {
                        if h % 100 < 35 {
                            self.set_block(wx, above, wz, block::PAPYRUS_STAGE_3);
                        }
                        continue; // a waterline cell doesn't also get grass
                    }
                }

                // Tall grass + berry bushes + flowers + fibre crops —
                // grassy surfaces only, so sand/gravel/rock/snow surfaces
                // are excluded implicitly. One plant per cell, prioritised
                // rare → common; sub-rolls use decorrelated slices of `h`.
                if surf_block != block::GRASS {
                    continue;
                }
                let biome = biome_gen.biome_at(wx, wz);
                if h % 1000 < 10 {
                    // Berry bush — rare resource; placed mature so it's
                    // immediately harvestable.
                    self.set_block(wx, above, wz, block::BERRY_BUSH_3);
                } else if matches!(biome, Biome::Savanna) && h % 100 < 6 {
                    // Cotton (Spec 36) — warm-biome fibre crop → String.
                    self.set_block(wx, above, wz, block::COTTON_PLANT);
                } else if matches!(biome, Biome::Plains | Biome::Forest) && (h / 7) % 100 < 5 {
                    // Hemp (Spec 36) — temperate fibre crop → Rope.
                    self.set_block(wx, above, wz, block::HEMP_PLANT);
                } else if (h / 13) % 100 < FLOWER_PERCENT {
                    // Dye flowers (Spec 35) — species from the position hash.
                    let flower = match (h / 17) % 3 {
                        0 => block::CORNFLOWER,
                        1 => block::FIELD_POPPY,
                        _ => block::BUTTERCUP,
                    };
                    self.set_block(wx, above, wz, flower);
                } else if h % 100 < TALL_GRASS_PERCENT {
                    // Tall grass — common, for a lived-in meadow look.
                    self.set_block(wx, above, wz, block::TALL_GRASS);
                }
            }
        }
    }
}

/// The block plain terrain generation puts at `(x, y, z)` — before trees,
/// vegetation and structures. Pure (only `biome_gen`), so a decoration pass
/// can ask about a neighbour column that has not been generated yet and get
/// the same answer it would after (Phase B0 worldgen purity).
pub(crate) fn terrain_block_at(biome_gen: &BiomeGenerator, x: i32, y: i32, z: i32) -> BlockId {
    if let Some(t) = biome_gen.v3() {
        return crate::worldgen_v3::fill::block_at(biome_gen, t, x, y, z);
    }
    let surface = biome_gen.terrain_height(x, z);
    biome_block_at(y, surface, biome_gen.biome_at(x, z), biome_gen, x, z)
}

/// Pure tree-eligibility for one column cell, plus the species + the y of
/// the surface block a tree there would root on. Returns `None` when no
/// tree belongs at `(wx, wz)`.
///
/// Crucially this is derived entirely from `biome_gen` noise (never
/// `self.get_block`), so it gives the same answer whether or not the
/// containing chunk has been generated yet. `place_trees` relies on that:
/// it consults the 8 neighbouring columns so a canopy straddling a chunk
/// boundary is placed whole by whichever column each block lands in. If
/// eligibility read `self.get_block`, a not-yet-generated neighbour would
/// read AIR and the cross-boundary canopy would silently vanish — the
/// 2026-05-30 "lots of trees without leaves" playtest bug.
///
/// The `surface > SEA_LEVEL` gate fixes the sibling "trees spawning in
/// water" bug: the grass-biome column keeps GRASS at `y == surface` even
/// when submerged, so the old surface-block match let trees root on a
/// lakebed. `place_vegetation` already gated on this; trees did not.
pub(crate) fn tree_at_column_cell(
    wx: i32,
    wz: i32,
    biome_gen: &BiomeGenerator,
) -> Option<(crate::block::WoodSpecies, i32)> {
    // v4: the jittered-grid trees of design §9 (`worldgen_v3::trees`). v2 and
    // v3 are frozen with the per-column dice below.
    if biome_gen.generator() == crate::biome::Generator::V4 {
        let t = biome_gen.v3().expect("a V4 generator carries its v3 terrain");
        return crate::worldgen_v3::trees::tree_at(biome_gen, t, wx, wz);
    }
    let biome = biome_gen.biome_at(wx, wz);
    let threshold = tree_threshold_for_biome(biome)?;
    if tree_hash(wx, wz, biome_gen.seed).rem_euclid(threshold) != 0 {
        return None;
    }
    let props = crate::biome::biome_properties(biome);
    if props.tree_species.is_empty() {
        return None;
    }
    // v2: `terrain_height`. v3: the real top (3D noise), so a tree neither
    // floats nor roots inside a bank.
    let surface = biome_gen.surface_y(wx, wz);
    // Reject only genuinely submerged surfaces. A surface *at* SEA_LEVEL is
    // dry land at the waterline — water fills `y > surface && y <= SEA_LEVEL`,
    // which is empty there — so a tree roots fine on it. The earlier `<=`
    // stripped every waterline cell, a big slice of lake-prone biomes like
    // Jungle, which is why jungles read as bare (2026-05-30).
    if surface < SEA_LEVEL {
        return None; // below the waterline → would grow out of water
    }
    // Surface block must be the biome's land surface (GRASS/SAND/SNOW…),
    // computed purely so neighbour columns can be consulted pre-generation.
    // (For v2 `terrain_block_at` is exactly `biome_block_at(surface, surface,
    // biome, ..)`: `surface` is `terrain_height` and `biome` is `biome_at`.)
    if terrain_block_at(biome_gen, wx, surface, wz) != props.surface_block {
        return None;
    }
    let species_idx = species_pick_for(wx, wz, biome_gen.seed, props.tree_species.len());
    Some((props.tree_species[species_idx], surface))
}

/// Pure species-pick from world position + seed. Independent of
/// `tree_hash` so the pick stays uniform even when the spawn-gate
/// threshold and pool size share a common factor (see place_trees
/// comment). Folding `seed` in means two worlds with different seeds
/// get different Rubber/Jungle distributions at identical coords.
pub(crate) fn species_pick_for(wx: i32, wz: i32, seed: u32, pool_len: usize) -> usize {
    if pool_len == 0 {
        return 0;
    }
    let mut h: u32 = (wx as u32).wrapping_mul(0xCAFE_BABE)
        ^ (wz as u32).wrapping_mul(0xDEAD_BEEF)
        ^ seed.wrapping_mul(0x9E37_79B9);
    h ^= h >> 16;
    h = h.wrapping_mul(0x85EB_CA6B);
    h ^= h >> 13;
    (h as usize) % pool_len
}

/// Per-biome tree-placement threshold. `tree_hash % threshold == 0` is
/// the spawn gate. Returns `None` for treeless biomes (Desert, Ocean,
/// Mountains today). Forest + Plains preserve their pre-Spec-28b
/// rates exactly to avoid jarring existing terrain. Jungle is
/// dense (1/10) to match Minecraft expectations; Birch/Taiga match
/// Forest; Savanna + SnowyTundra are sparse.
pub(crate) fn tree_threshold_for_biome(biome: Biome) -> Option<i32> {
    match biome {
        Biome::Forest | Biome::BirchForest => Some(20),
        Biome::Plains => Some(50),
        Biome::Jungle => Some(10),
        Biome::Taiga => Some(15),
        Biome::Savanna => Some(80),
        Biome::SnowyTundra => Some(80),
        Biome::Desert | Biome::Ocean | Biome::Mountains => None,
        Biome::DeepOcean | Biome::River | Biome::Beach => None,
    }
}

/// Determine block type at a given world position using biome rules.
fn biome_block_at(y: i32, surface: i32, biome: Biome, biome_gen: &BiomeGenerator, wx: i32, wz: i32) -> BlockId {
    if y == 0 {
        return block::BEDROCK;
    }

    // Cave carving (only below surface, above bedrock)
    if y > 1 && y < surface - 1 && biome_gen.is_cave(wx, y, wz) {
        // P10 — deep caves pool with lava (Minecraft's deep-cave lava lakes),
        // giving survival players a real lava source + light + hazard down low.
        if y <= LAVA_CAVE_LEVEL {
            return block::LAVA;
        }
        // Below the water table (but above the lava level), caves fill with water.
        if y <= SEA_LEVEL {
            return block::WATER;
        }
        return block::AIR;
    }

    if y < surface - 3 {
        // Ore overlay first; if no ore, fall through to the underlying base
        // rock (stone or pure deepslate per Spec 2 §5.3.1a). Both ore_at +
        // base_rock_at are deterministic on (x,y,z,seed).
        return biome_gen
            .ore_at(wx, y, wz)
            .unwrap_or_else(|| biome_gen.base_rock_at(wx, y, wz));
    }

    match biome {
        Biome::Desert => {
            if y < surface - 1 { block::SANDSTONE }
            else if y <= surface { block::SAND }
            else if y <= SEA_LEVEL { block::WATER }
            else { block::AIR }
        }
        Biome::Ocean => {
            if y < surface { biome_gen.base_rock_at(wx, y, wz) }
            else if y == surface { block::GRAVEL }
            else if y <= SEA_LEVEL { block::WATER }
            else { block::AIR }
        }
        Biome::Mountains => {
            if y < surface {
                if y > 80 {
                    biome_gen
                        .ore_at(wx, y, wz)
                        .unwrap_or_else(|| biome_gen.base_rock_at(wx, y, wz))
                } else { block::DIRT }
            } else if y == surface {
                if surface > 85 { block::SNOW } else { biome_gen.base_rock_at(wx, y, wz) }
            } else { block::AIR }
        }
        Biome::SnowyTundra => {
            // Snow surface so it reads as tundra and matches
            // `biome_properties(SnowyTundra).surface_block` (SNOW), which
            // tree placement checks before dropping a spruce.
            if y < surface { block::DIRT }
            else if y == surface { block::SNOW }
            else if y <= SEA_LEVEL { block::WATER }
            else { block::AIR }
        }
        _ => {
            // Plains, Forest, BirchForest, Taiga, Jungle, Savanna — all
            // grass-surfaced launch biomes.
            if y < surface { block::DIRT }
            else if y == surface { block::GRASS }
            else if y <= SEA_LEVEL { block::WATER }
            else { block::AIR }
        }
    }
}

/// Deterministic hash for tree placement. Now seeded — before, it ignored
/// the world seed, so tree *positions* were identical in every world (owner
/// inbox #8) and `tree_hash(0,0) == 0` meant a tree was always placed at the
/// origin in a tree biome (the canopy the player then spawned on top of, #9).
/// Folding the seed in (mirroring `veg_hash`) varies tree layout per world
/// and removes the fixed origin tree.
fn tree_hash(x: i32, z: i32, seed: u32) -> i32 {
    let mut h = x.wrapping_mul(374761393)
        ^ z.wrapping_mul(668265263)
        ^ (seed as i32).wrapping_mul(-1640531527); // 0x9E3779B9
    h = (h ^ (h >> 13)).wrapping_mul(1274126177);
    h = h ^ (h >> 16);
    h & i32::MAX // non-negative without the i32::MIN.abs() panic
}

/// Deterministic hash for vegetation placement. Seeded (unlike
/// `tree_hash`) so two worlds with different seeds scatter grass,
/// berries, and reeds differently. Distinct constants from `tree_hash`
/// so a tree and a grass tuft don't gate on a correlated value.
fn veg_hash(x: i32, z: i32, seed: u32) -> u32 {
    let mut h = (x as u32).wrapping_mul(0x27D4_EB2F)
        ^ (z as u32).wrapping_mul(0x1656_67B1)
        ^ seed.wrapping_mul(0x9E37_79B9);
    h = (h ^ (h >> 15)).wrapping_mul(0x85EB_CA6B);
    h ^= h >> 13;
    h
}

/// The chunk key and the bit index (`x + z * 16 + y * 256`, the order of `Chunk.placed`) of a cell,
/// for [`World::free_cells`].
fn free_index(x: i32, y: i32, z: i32) -> ((i32, i32, i32), usize) {
    let cs = CHUNK_SIZE as i32;
    let key = (x.div_euclid(cs), y.div_euclid(cs), z.div_euclid(cs));
    let (lx, ly, lz) = (x.rem_euclid(cs) as usize, y.rem_euclid(cs) as usize, z.rem_euclid(cs) as usize);
    (key, lx + lz * CHUNK_SIZE + ly * CHUNK_SIZE * CHUNK_SIZE)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn light_channels_at_samples_mid_body_cell() {
        // Entities pass their FEET position; the sampler reads the cell 0.9 up
        // so a mob standing on the ground samples the air it occupies, not the
        // solid block under it.
        let mut w = World::new();
        w.set_block_light_at(5, 5, 5, 12); // torch-lit cave cell
        w.set_sky_light_at(5, 5, 5, 0);
        let (block, sky) = w.light_channels_at(5.2, 4.6, 5.9); // floor(4.6+0.9)=5
        assert!((block - 12.0 / 15.0).abs() < 1e-6);
        assert_eq!(sky, 0.0);
    }

    #[test]
    fn light_channels_at_open_sky() {
        let mut w = World::new();
        w.set_sky_light_at(0, 10, 0, 15);
        let (block, sky) = w.light_channels_at(0.5, 9.5, 0.5);
        assert_eq!(block, 0.0);
        assert!((sky - 1.0).abs() < 1e-6);
    }

    #[test]
    fn light_channels_at_unloaded_chunk_defaults_to_open_sky() {
        // Inherits the per-channel fallbacks: block 0 (no propagation yet),
        // sky 15 (open sky) — so far-away entities render daylit, never black.
        let w = World::new();
        let (block, sky) = w.light_channels_at(9999.0, 40.0, 9999.0);
        assert_eq!(block, 0.0);
        assert!((sky - 1.0).abs() < 1e-6);
    }

    #[test]
    fn block_has_remote_apply_effects_names_every_block_the_apply_keeps_an_entity_for() {
        use crate::block::*;
        for b in [
            CHEST, COPPER_CHEST, COMMONS_SHELF, FURNACE, FURNACE_LIT, DISPENSER, GRAVE, VENDOR_BLOCK, TIP_JAR,
            AUCTION_BLOCK, LEVER, BATTERY, ELECTRIC_LAMP, ELECTRIC_LAMP_LIT, WINDMILL,
            PLOT_MARKER, FEAST_TABLE, FEAST_MARKER, SITE_BOARD,
        ] {
            assert!(block_has_remote_apply_effects(b), "block {b} carries apply side effects");
        }
        for b in [AIR, STONE, DIRT, COBBLESTONE, CABLE, CABLE_LIT, WATER] {
            assert!(!block_has_remote_apply_effects(b), "block {b} is a plain write");
        }
    }

    #[test]
    fn apply_remote_block_change_sets_block_and_meta() {
        // Regression: the client apply loops used to write only the block id
        // and drop `bc.meta`, so server-encoded state (water depth, facing)
        // never reached remote players.
        let mut w = World::new();
        let bc = crate::protocol::BlockChange::with_meta(3, 10, 5, crate::block::WATER, 0b0110_0000);
        assert!(w.apply_remote_block_change(&bc), "first apply reports a change");
        assert_eq!(w.get_block(3, 10, 5), crate::block::WATER);
        assert_eq!(w.meta_at(3, 10, 5), 0b0110_0000);
        // Re-applying the identical change is a no-op (no wasted re-mesh).
        assert!(!w.apply_remote_block_change(&bc), "identical re-apply is a no-op");
        // A meta-only change (level drop) still reports true.
        let bc2 = crate::protocol::BlockChange::with_meta(3, 10, 5, crate::block::WATER, 0b0100_0000);
        assert!(w.apply_remote_block_change(&bc2), "meta-only change re-meshes");
        assert_eq!(w.meta_at(3, 10, 5), 0b0100_0000);
    }

    #[test]
    fn apply_remote_block_change_latches_the_lever_the_broadcast_describes() {
        // Task 2b review fix. A joiner asks the host to flip a lever and never
        // touches it locally, so the latch reaches every OTHER copy of the
        // world — including the HOST's own client, which consumes its server's
        // broadcast over the loopback transport — as nothing but the metadata
        // state bit. Both apply loops go through this one function, and if it
        // leaves `PowerDeviceData.on` stale then that machine's own power sim
        // recomputes the run as unpowered the next time anything nearby dirties
        // it, and pushes the correction back: the wire goes dark for everyone.
        let pos = (2, 64, 2);
        let mut w = World::new();
        w.set_block(pos.0, pos.1, pos.2, crate::block::LEVER);
        w.insert_power_device(
            pos,
            crate::power::PowerDeviceData::new(
                crate::power::PowerDeviceKind::Lever,
                crate::meta::Facing::East,
            ),
        );
        assert!(!w.power_device_at(pos).unwrap().on, "fixture: the lever starts down");

        let on_meta = crate::meta::with_state(crate::meta::with_facing(0, crate::meta::Facing::East), 1);
        let lit = crate::protocol::BlockChange::with_meta(
            pos.0, pos.1, pos.2, crate::block::LEVER, on_meta,
        );
        assert!(w.apply_remote_block_change(&lit));
        assert!(
            w.power_device_at(pos).unwrap().on,
            "the broadcast latch bit reaches the device, not just the meta byte"
        );

        // …and back down again.
        let off_meta = crate::meta::with_state(on_meta, 0);
        let dark = crate::protocol::BlockChange::with_meta(
            pos.0, pos.1, pos.2, crate::block::LEVER, off_meta,
        );
        assert!(w.apply_remote_block_change(&dark));
        assert!(!w.power_device_at(pos).unwrap().on, "and switching off travels too");
    }

    #[test]
    fn apply_remote_block_change_removes_the_device_a_broadcast_break_deletes() {
        // Whole-branch review, IMPORTANT. The host breaks a Lever (or Windmill,
        // or Battery) and broadcasts "power block → AIR". Pre-fix the receiving
        // client wrote the AIR and left the `PowerDevice` block-entity standing
        // there — a ghost source. That client's own (still duplicated) power sim
        // then kept sourcing the run from a lever nobody can see, held the wire
        // at CABLE_LIT, and pushed that back up to the host.
        let pos = (4, 64, 4);
        let mut w = World::new();
        w.set_block(pos.0, pos.1, pos.2, crate::block::LEVER);
        w.insert_power_device(
            pos,
            crate::power::PowerDeviceData::new(
                crate::power::PowerDeviceKind::Lever,
                crate::meta::Facing::East,
            ),
        );
        w.power_device_at_mut(pos).unwrap().on = true;
        // Drain anything the fixture queued so the notify assertion below is
        // about THIS apply.
        let _ = w.scheduler.take_pending(100);

        let broken = crate::protocol::BlockChange::with_meta(pos.0, pos.1, pos.2, crate::block::AIR, 0);
        assert!(w.apply_remote_block_change(&broken), "the break re-meshes");
        assert_eq!(w.get_block(pos.0, pos.1, pos.2), crate::block::AIR);
        assert!(
            w.power_device_at(pos).is_none(),
            "the orphaned PowerDevice must go with the block, or it sources the run forever"
        );
        let woken = w.scheduler.take_pending(100);
        assert!(
            woken.contains(&pos) && woken.contains(&(pos.0 + 1, pos.1, pos.2)),
            "the cell and its neighbours are queued so the client's sim darkens the run now, \
             not whenever something else happens to dirty it (got {woken:?})"
        );
    }

    #[test]
    fn apply_remote_block_change_registers_a_device_a_broadcast_places() {
        // The inverse of the ghost: a broadcast that puts a power block where
        // this client had none (a host-side build, or a joiner's own placement
        // echoed back before it ever touched the cell) has to register the
        // device, or the block sits inert in this copy of the world. Mirrors
        // `hosted_server`'s joiner-placement arm — same kind table, same
        // meta-borne facing.
        let pos = (5, 64, 5);
        let mut w = World::new();
        let facing_meta = crate::meta::with_facing(0, crate::meta::Facing::South);
        let placed = crate::protocol::BlockChange::with_meta(
            pos.0, pos.1, pos.2, crate::block::WINDMILL, facing_meta,
        );
        assert!(w.apply_remote_block_change(&placed));
        let d = w.power_device_at(pos).expect("the broadcast placement registers a device");
        assert_eq!(d.kind, crate::power::PowerDeviceKind::Windmill);
        assert_eq!(d.facing, crate::meta::Facing::South, "facing rides the meta byte");
    }

    #[test]
    fn apply_remote_block_change_keeps_the_device_across_a_lit_twin_swap() {
        // Keyed on the device KIND, exactly as the server's arm is: a Steam
        // Generator lighting up is STEAM_GENERATOR → STEAM_GENERATOR_LIT, the
        // same kind, so the device — and the fuel burning inside it — must
        // survive. Rebuilding on every block id would have emptied the hopper
        // every time the fire caught.
        let pos = (6, 64, 6);
        let mut w = World::new();
        w.set_block(pos.0, pos.1, pos.2, crate::block::STEAM_GENERATOR);
        w.insert_power_device(
            pos,
            crate::power::PowerDeviceData::new(
                crate::power::PowerDeviceKind::SteamGenerator,
                crate::meta::Facing::North,
            ),
        );
        w.power_device_at_mut(pos).unwrap().charge = 7;

        let lit = crate::protocol::BlockChange::with_meta(
            pos.0, pos.1, pos.2, crate::block::STEAM_GENERATOR_LIT, 0,
        );
        assert!(w.apply_remote_block_change(&lit));
        assert_eq!(
            w.power_device_at(pos).map(|d| d.charge),
            Some(7),
            "a lit/unlit twin swap is the same kind — the device is left alone"
        );
    }

    /// C3b-2-fix (M4 b) — a broadcast that takes a composter, drying rack,
    /// campfire, item frame or hive out of its kind drops the entity it left
    /// (and a rack's side-table entry): a frame re-placed there later is
    /// drawn empty, not with the old framed item. A lit/unlit campfire flip
    /// keeps the fire's state.
    #[test]
    fn apply_remote_block_change_drops_a_block_use_entity_its_block_left() {
        use crate::block;
        let mut w = World::new();
        let frame = (1, 64, 1);
        w.set_block(frame.0, frame.1, frame.2, block::ITEM_FRAME);
        let mut data = crate::item_frame::ItemFrameData::new();
        data.try_insert(crate::item::ItemStack::new_block(block::DIAMOND_BLOCK, 1));
        w.insert_item_frame(frame, data);
        let bin = (2, 64, 1);
        w.set_block(bin.0, bin.1, bin.2, block::COMPOSTER);
        w.insert_composter(bin, crate::workstation::WorkstationState::new());
        let hive = (3, 64, 1);
        w.set_block(hive.0, hive.1, hive.2, block::BEE_HIVE);
        w.insert_hive(hive, crate::bee_hive::HiveData { bees_inside: 0, honey_level: 3 });
        let rack = (4, 64, 1);
        w.set_block(rack.0, rack.1, rack.2, block::DRYING_RACK);
        w.drying_racks.insert(rack, crate::drying_rack::DryingRackData::default());
        let fire = (5, 64, 1);
        w.set_block(fire.0, fire.1, fire.2, block::CAMPFIRE_UNLIT);
        w.insert_campfire(fire, crate::campfire::CampfireData { fuel_ticks: 400, ..Default::default() });

        let to = |(x, y, z): (i32, i32, i32), b| crate::protocol::BlockChange::with_meta(x, y, z, b, 0);
        assert!(w.apply_remote_block_change(&to(fire, block::CAMPFIRE)));
        assert_eq!(w.campfire_at(fire).map(|c| c.fuel_ticks), Some(400), "a relight keeps the fire");
        for cell in [frame, bin, hive, rack, fire] {
            assert!(w.apply_remote_block_change(&to(cell, block::AIR)));
        }
        assert!(w.item_frame_at(frame).is_none(), "the frame's entity went with its block");
        assert!(w.composter_at(bin).is_none());
        assert!(w.hive_at(hive).is_none());
        assert!(!w.drying_racks.contains_key(&rack), "and a rack's side-table entry");
        assert!(w.campfire_at(fire).is_none());
        // Re-placed: an empty frame.
        assert!(w.apply_remote_block_change(&to(frame, block::ITEM_FRAME)));
        assert!(w.item_frame_at(frame).is_none_or(|f| f.is_empty()), "drawn empty, never the old item");
    }

    #[test]
    fn an_emptied_wild_hive_stays_empty_when_its_pristine_column_streams_back_in() {
        // Wild hives are inserted by worldgen into the side tables, which survive
        // `evict_column`; re-entry must not refill a hive the player emptied.
        let mut found = None;
        'seeds: for seed in 1..40u32 {
            let bg = crate::biome::BiomeGenerator::new(seed, crate::biome::Generator::V2);
            let mut w = World::new();
            for cx in -6..6 {
                for cz in -6..6 {
                    w.generate_column(cx, cz, &bg);
                }
            }
            if w.iter_hives().next().is_some() {
                found = Some((bg, w));
                break 'seeds;
            }
        }
        let (bg, mut w) = found.expect("some seed grows a wild hive in a 12x12 patch");
        let pos = w.iter_hives().map(|(p, _)| p).min().unwrap();
        assert_eq!(w.get_block(pos.0, pos.1, pos.2), crate::block::BEE_HIVE);
        let fresh = w.hive_at(pos).unwrap();
        assert_eq!((fresh.bees_inside, fresh.honey_level), (1, 2), "a found hive starts part-stocked");
        *w.hive_at_mut(pos).unwrap() = crate::bee_hive::HiveData { bees_inside: 0, honey_level: 0 };
        let cs = CHUNK_SIZE as i32;
        let (hcx, hcz) = (pos.0.div_euclid(cs), pos.2.div_euclid(cs));
        for cx in -6..6 {
            for cz in -6..6 {
                w.evict_column(cx, cz);
            }
        }
        assert!(!w.has_chunk(hcx, pos.1.div_euclid(cs), hcz), "the pristine column was dropped");
        for cx in -6..6 {
            for cz in -6..6 {
                w.generate_column(cx, cz, &bg);
            }
        }
        assert_eq!(w.get_block(pos.0, pos.1, pos.2), crate::block::BEE_HIVE, "the hive block returns");
        let h = w.hive_at(pos).expect("hive data still there");
        assert_eq!((h.bees_inside, h.honey_level), (0, 0), "an emptied hive must not refill on re-entry");
    }

    #[test]
    fn generate_column_refills_empty_phantom_chunk_lays_bedrock() {
        // Root cause of the "void column / floor full of grid holes" bug: a
        // `set_block(.., AIR, ..)` into an UNGENERATED column `or_insert`s an
        // EMPTY phantom chunk (Chunk::new is all-air; setting AIR is a no-op).
        // Pre-fix, generate_column's `contains_key` skip stepped over that cy and
        // never laid its terrain — and for cy=0 that meant no bedrock floor, so
        // the player dropped through forever. The fix skips a cy only when its
        // chunk is NON-empty, so an empty phantom is refilled.
        let biome_gen = crate::biome::BiomeGenerator::new(1, crate::biome::Generator::V2);
        let mut w = World::new();
        let (cx, cz) = (5, 5);
        let (sx, sz) = (cx * CHUNK_SIZE as i32 + 4, cz * CHUNK_SIZE as i32 + 4);
        w.set_block(sx, 3, sz, crate::block::AIR);
        assert!(w.has_chunk(cx, 0, cz), "set_block(AIR) created a phantom chunk at cy=0");
        assert!(
            w.chunks.get(&(cx, 0, cz)).unwrap().is_empty(),
            "the phantom chunk is empty (would block the bedrock fill pre-fix)",
        );
        w.generate_column(cx, cz, &biome_gen);
        assert_eq!(
            w.get_block(cx * CHUNK_SIZE as i32 + 8, 0, cz * CHUNK_SIZE as i32 + 8),
            crate::block::BEDROCK,
            "generate_column must refill the empty phantom chunk's bedrock floor",
        );
    }

    #[test]
    fn generate_column_floors_and_surfaces_every_column() {
        // Fresh-world repro: generate a wide grid (covering the village/mineshaft/
        // ravine/hideout structure grids) and assert EVERY column has its bedrock
        // floor at y=0. A "fall-forever" void column = a missing or bedrock-less
        // bottom chunk. Several seeds because structures are sparse + seed-driven.
        for seed in [1u32, 7, 42, 1337, 90210] {
            let biome_gen = crate::biome::BiomeGenerator::new(seed, crate::biome::Generator::V2);
            let mut w = World::new();
            let r = 12; // 25×25 columns ≈ 400×400 blocks — wide enough for structures
            for cx in -r..=r {
                for cz in -r..=r {
                    w.generate_column(cx, cz, &biome_gen);
                }
            }
            let mut void_surface = 0u32;
            let mut examples = Vec::new();
            for cx in -r..=r {
                for cz in -r..=r {
                    for &(ox, oz) in &[(2, 2), (8, 8), (13, 13)] {
                        let wx = cx * CHUNK_SIZE as i32 + ox;
                        let wz = cz * CHUNK_SIZE as i32 + oz;
                        assert_eq!(
                            w.get_block(wx, 0, wz),
                            crate::block::BEDROCK,
                            "seed {seed}: ({wx},0,{wz}) no bedrock — bottomless VOID",
                        );
                        // Surface must be solid ground. A skipped surface chunk
                        // (pre-created by a neighbour's tree/structure) shows up as
                        // air all the way down from the expected surface height.
                        let surface = biome_gen.terrain_height(wx, wz).max(1);
                        let s = w.get_block(wx, surface, wz);
                        let below = w.get_block(wx, surface - 1, wz);
                        if s == crate::block::AIR && below == crate::block::AIR {
                            void_surface += 1;
                            if examples.len() < 6 {
                                examples.push((wx, wz, surface));
                            }
                        }
                    }
                }
            }
            assert_eq!(
                void_surface, 0,
                "seed {seed}: {void_surface} void-surface cells (skipped chunks); e.g. {examples:?}",
            );
        }
    }

    // ── Spec 48 (Electricity) — block_meta + edit_block ────────────────────────

    #[test]
    fn meta_defaults_to_zero_and_stays_sparse() {
        let mut w = World::new();
        assert_eq!(w.meta_at(3, 4, 5), 0);
        w.set_meta((3, 4, 5), 0b101);
        assert_eq!(w.meta_at(3, 4, 5), 0b101);
        // Writing 0 must remove the entry, not store a zero.
        w.set_meta((3, 4, 5), 0);
        assert_eq!(w.meta_at(3, 4, 5), 0);
        assert!(w.block_meta.is_empty(), "zero meta must not occupy the map");
    }

    #[test]
    fn set_block_drops_out_of_vertical_range_writes_no_phantom_chunks() {
        let mut w = World::new();
        let top = (MAX_CHUNK_Y + 1) * CHUNK_SIZE as i32; // exclusive top (Y 0..=95)
        // In-range writes land at the very bottom and very top of the column.
        w.set_block(4, 0, 4, crate::block::STONE);
        w.set_block(4, top - 1, 4, crate::block::STONE);
        assert_eq!(w.get_block(4, 0, 4), crate::block::STONE);
        assert_eq!(w.get_block(4, top - 1, 4), crate::block::STONE);
        // Out-of-range structure writes (a gen piece running off the top/bottom)
        // are dropped — no block stored, and crucially no phantom chunk born.
        for y in [-1, -1000, top, top + 1, 5000] {
            w.set_block(4, y, 4, crate::block::STONE);
            assert_eq!(
                w.get_block(4, y, 4),
                crate::block::AIR,
                "out-of-range write at y={y} must not stick",
            );
        }
        assert!(
            w.iter_chunks().all(|((_, cy, _), _)| (0..=MAX_CHUNK_Y).contains(&cy)),
            "no chunk may exist outside the playable column 0..=MAX_CHUNK_Y",
        );
    }

    #[test]
    fn wall_connection_mask_and_collision_track_live_neighbours() {
        use crate::block_shape::{self, BlockShape, CONN_E, CONN_W};
        let reg = crate::block::BlockRegistry::new();
        let mut w = World::new();
        // A lone wall: no connections → just the central post box.
        w.set_block(0, 64, 0, crate::block::COBBLESTONE_WALL);
        assert_eq!(w.connection_mask(0, 64, 0, BlockShape::Wall, &reg), 0);
        assert_eq!(w.collision_boxes_at(0, 64, 0, &reg).len(), 1);
        // Drop a solid block to the west and a wall to the east.
        w.set_block(-1, 64, 0, crate::block::STONE);
        w.set_block(1, 64, 0, crate::block::COBBLESTONE_WALL);
        let mask = w.connection_mask(0, 64, 0, BlockShape::Wall, &reg);
        assert_eq!(mask, CONN_W | CONN_E, "arms grow toward both neighbours");
        // Post + two arms now collide.
        assert_eq!(w.collision_boxes_at(0, 64, 0, &reg).len(), 3);
        // Remove the east wall → that arm disappears again, no stored state.
        w.set_block(1, 64, 0, crate::block::AIR);
        assert_eq!(w.connection_mask(0, 64, 0, BlockShape::Wall, &reg), CONN_W);
        assert!(block_shape::is_connecting(BlockShape::Wall));
    }

    #[test]
    fn edit_block_sets_block_meta_change_and_notifies_neighbours() {
        let mut w = World::new();
        let mut out = Vec::new();
        w.edit_block((10, 20, 30), crate::block::STONE, 0b011, &mut out);
        // Block + meta are written.
        assert_eq!(w.get_block(10, 20, 30), crate::block::STONE);
        assert_eq!(w.meta_at(10, 20, 30), 0b011);
        // One BlockChange queued, carrying the meta byte.
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].new_block, crate::block::STONE);
        assert_eq!(out[0].meta, 0b011);
        // The six cardinal neighbours are enqueued for re-evaluation.
        assert_eq!(w.scheduler.take_pending(100).len(), 6);
    }

    // ── time_lock / effective_world_time ──────────────────────────────────────

    /// `"cycle"` (the default) passes the raw tick through unchanged — two
    /// different raw values produce two different effective values, confirming
    /// the day/night cycle is live.
    #[test]
    fn effective_world_time_cycle_passes_raw_through() {
        let w = World::new(); // default time_lock = "cycle"
        assert_eq!(w.effective_world_time(0),     0);
        assert_eq!(w.effective_world_time(12000),  12000);
        assert_eq!(w.effective_world_time(18000),  18000);
        // Two distinct ticks stay distinct — the cycle is live.
        assert_ne!(w.effective_world_time(100), w.effective_world_time(5000));
    }

    /// `"day"` always returns noon (12000), regardless of the raw tick.
    #[test]
    fn effective_world_time_day_always_returns_noon() {
        let mut w = World::new();
        w.time_lock = "day".to_string();
        assert_eq!(w.effective_world_time(0),     12000, "midnight raw → noon");
        assert_eq!(w.effective_world_time(6000),  12000, "sunrise raw → noon");
        assert_eq!(w.effective_world_time(12000), 12000, "noon raw → noon");
        assert_eq!(w.effective_world_time(20000), 12000, "night raw → noon");
    }

    /// `"night"` always returns midnight (0), regardless of the raw tick.
    #[test]
    fn effective_world_time_night_always_returns_midnight() {
        let mut w = World::new();
        w.time_lock = "night".to_string();
        assert_eq!(w.effective_world_time(0),     0, "midnight raw → midnight");
        assert_eq!(w.effective_world_time(12000), 0, "noon raw → midnight");
        assert_eq!(w.effective_world_time(18000), 0, "sunset raw → midnight");
    }

    /// Locked worlds are visually stable: the same raw tick always yields
    /// the same effective value (locked worlds have no visible cycle).
    #[test]
    fn effective_world_time_locked_worlds_are_time_stable() {
        let ticks = [0u32, 1000, 6000, 12000, 20000, 23999];

        let mut day_world = World::new();
        day_world.time_lock = "day".to_string();
        let day_vals: Vec<u32> = ticks.iter().map(|&t| day_world.effective_world_time(t)).collect();
        assert!(day_vals.windows(2).all(|w| w[0] == w[1]),
            "day-lock: not all effective times equal: {day_vals:?}");

        let mut night_world = World::new();
        night_world.time_lock = "night".to_string();
        let night_vals: Vec<u32> = ticks.iter().map(|&t| night_world.effective_world_time(t)).collect();
        assert!(night_vals.windows(2).all(|w| w[0] == w[1]),
            "night-lock: not all effective times equal: {night_vals:?}");
    }

    /// Verify that `compute_sun` called with the locked effective times actually
    /// produces the expected lighting: noon = high brightness, midnight = low.
    #[test]
    fn effective_world_time_drives_correct_brightness() {
        let mut day_world = World::new();
        day_world.time_lock = "day".to_string();
        let (_, day_brightness) = crate::camera::compute_sun(day_world.effective_world_time(0));
        assert!(day_brightness > 0.9, "day-lock should be near peak brightness; got {day_brightness}");

        let mut night_world = World::new();
        night_world.time_lock = "night".to_string();
        let (_, night_brightness) = crate::camera::compute_sun(night_world.effective_world_time(12000));
        assert!(night_brightness < 0.3, "night-lock should be below night threshold; got {night_brightness}");
    }

    #[test]
    fn workshop_preset_generates_only_a_flat_floor() {
        // Spec 40 (The Workshop) — the void preset: a Workshop column is a single
        // flat floor at WORKSHOP_FLOOR_Y — a light SAND surface over an
        // unbreakable BEDROCK base — everything else air. No terrain/trees/villages.
        let floor_y = crate::workshop::WORKSHOP_FLOOR_Y;
        let mut w = World::new();
        w.is_workshop = true;
        // biome_gen is unused on the workshop path, but the signature needs one.
        let biome_gen = crate::biome::BiomeGenerator::new(1, crate::biome::Generator::V2);
        w.generate_column(0, 0, &biome_gen);

        // Exactly one chunk in the column (the one holding the floor layer).
        let chunks_in_col: Vec<_> = w.chunk_positions().filter(|(cx, _, cz)| *cx == 0 && *cz == 0).collect();
        assert_eq!(chunks_in_col.len(), 1, "void column has a single floor chunk");

        // The visible floor is a light SAND surface over an unbreakable BEDROCK
        // base, across the chunk footprint...
        for lx in 0..CHUNK_SIZE as i32 {
            for lz in 0..CHUNK_SIZE as i32 {
                assert_eq!(w.get_block(lx, floor_y, lz), block::SAND, "floor surface is sand");
                assert_eq!(w.get_block(lx, floor_y - 1, lz), block::BEDROCK, "floor base is unbreakable bedrock");
                // ...and the layer above the floor is open air (somewhere to stand).
                assert_eq!(w.get_block(lx, floor_y + 1, lz), block::AIR, "above floor is air");
            }
        }
        // No terrain below the bedrock base either.
        assert_eq!(w.get_block(3, floor_y - 5, 3), block::AIR, "no terrain under the platform");
    }

    #[test]
    fn clear_wipes_the_room_but_keeps_the_reskin_catalogue() {
        // Spec 40 — the Lobby "Reset Workshop" wipe keeps your skins. The invariant
        // lives here: World::clear() drops the built blocks but must PRESERVE the
        // in-memory override_registry (the reskin catalogue is NOT in world.dat, so a
        // clear that dropped it would lose the skins for the session).
        let mut w = World::new();
        w.is_workshop = true;
        let biome_gen = crate::biome::BiomeGenerator::new(1, crate::biome::Generator::V2);
        w.generate_column(0, 0, &biome_gen);
        let floor_y = crate::workshop::WORKSHOP_FLOOR_Y;
        assert_eq!(w.get_block(0, floor_y, 0), block::SAND, "room has a floor");
        // Author a reskin into the catalogue.
        w.override_registry.add_block_design(
            block::STONE,
            crate::override_registry::NamedDesign {
                id: 0,
                name: "test".into(),
                faces: Some(crate::override_registry::AuthoredFaces::solid([20, 180, 90, 255])),
                micro_model: None,
                author_npub: String::new(),
                derivation_chain: vec![],
            },
            0,
        );
        assert!(!w.override_registry.is_empty(), "catalogue has a reskin");

        w.clear();

        // Room gone...
        assert_eq!(w.get_block(0, floor_y, 0), block::AIR, "clear wipes built blocks");
        // ...catalogue kept.
        assert!(!w.override_registry.is_empty(), "clear KEEPS the reskin catalogue");
    }

    #[test]
    fn world_tracks_lifetime_work_and_clock() {
        // Goal 1 / Spec 2 §9.1: the per-world proof-of-play stats live on World
        // (runtime) and flush to WorldMeta on save. add_work tallies block work;
        // tick_world_clock advances the active world-clock. Both start at zero.
        let mut w = World::new();
        assert_eq!(w.total_work, 0);
        assert_eq!(w.total_ticks, 0);
        w.tick_world_clock();
        w.tick_world_clock();
        assert_eq!(w.total_ticks, 2);
        w.add_work(crate::crafting::block_work(block::STONE)); // 50
        w.add_work(crate::crafting::block_work(block::OAK_LEAVES)); // 1
        assert_eq!(w.total_work, 51);
    }

    #[test]
    fn place_player_block_marks_placed() {
        // Spec 06 §2.2 — placing through the player path both sets the block
        // and flags the voxel so re-mining earns no work.
        let mut w = World::new();
        w.place_player_block(2, 3, 4, block::STONE);
        assert_eq!(w.get_block(2, 3, 4), block::STONE);
        assert!(w.is_placed(2, 3, 4), "player placement must flag the voxel");
    }

    #[test]
    fn set_block_does_not_mark_placed() {
        // Natural / world-gen / falling-block writes go through set_block and
        // must NEVER flag placed — otherwise natural blocks would earn no work.
        let mut w = World::new();
        w.set_block(2, 3, 4, block::STONE);
        assert!(!w.is_placed(2, 3, 4), "set_block must leave the voxel natural");
    }

    #[test]
    fn is_placed_false_for_unloaded_chunk() {
        let w = World::new();
        assert!(!w.is_placed(1000, 5, -2000));
    }

    #[test]
    fn set_placed_false_clears_the_flag() {
        let mut w = World::new();
        w.place_player_block(2, 3, 4, block::STONE);
        w.set_placed(2, 3, 4, false);
        assert!(!w.is_placed(2, 3, 4), "breaking clears the placed flag");
    }

    #[test]
    fn set_block_preserves_an_existing_placed_flag() {
        // Spec 06 §2.2 invariant the growth tick + state transitions rely on:
        // changing a block in place via set_block (crop stage advance,
        // fertiliser, campfire lit<->unlit) must NOT clear the placed flag —
        // else an in-flight player-sown crop would silently lose its
        // anti-farming protection as it grows.
        let mut w = World::new();
        w.place_player_block(0, 1, 0, block::WHEAT_STAGE_0);
        assert!(w.is_placed(0, 1, 0));
        w.set_block(0, 1, 0, block::WHEAT_STAGE_1); // a growth stage change
        assert!(
            w.is_placed(0, 1, 0),
            "set_block must preserve the placed flag on an in-place change"
        );
    }

    #[test]
    fn placed_flag_persists_across_chunk_serialization() {
        // The mask travels with the chunk blob, so a save/reload round-trip
        // keeps player-placed voxels excluded from work.
        let mut w = World::new();
        w.place_player_block(5, 6, 7, block::OAK_PLANKS);
        let cx = 5i32.div_euclid(16);
        let cy = 6i32.div_euclid(16);
        let cz = 7i32.div_euclid(16);
        let bytes = w.chunks.get(&(cx, cy, cz)).unwrap().wire_bytes();
        let restored = crate::chunk::Chunk::from_wire_bytes(&bytes).unwrap();
        assert!(restored.is_placed(5, 6, 7), "placed bit must survive serialization");
    }

    #[test]
    fn face_attachment_set_get_remove() {
        // Owner-inbox #1/2/3 — set a wallpaper attachment on a face, read it
        // back, remove one face and confirm the others survive.
        let mut w = World::new();
        let pos = (3, 4, 5);
        assert!(w.face_attachment_at(pos, 2).is_none());
        w.set_face_attachment(pos, 2, FaceAttachment::Wallpaper(block::WALLPAPER_RED));
        w.set_face_attachment(pos, 4, FaceAttachment::Wallpaper(block::WALLPAPER_BLUE));
        assert!(matches!(w.face_attachment_at(pos, 2), Some(FaceAttachment::Wallpaper(b)) if *b == block::WALLPAPER_RED));
        assert!(matches!(w.face_attachment_at(pos, 4), Some(FaceAttachment::Wallpaper(b)) if *b == block::WALLPAPER_BLUE));
        let removed = w.remove_face_attachment(pos, 2);
        assert!(matches!(removed, Some(FaceAttachment::Wallpaper(b)) if b == block::WALLPAPER_RED));
        assert!(w.face_attachment_at(pos, 2).is_none());
        assert!(matches!(w.face_attachment_at(pos, 4), Some(FaceAttachment::Wallpaper(b)) if *b == block::WALLPAPER_BLUE));
    }

    #[test]
    fn remove_face_attachments_at_clears_and_returns() {
        // The destroy action: clearing a block returns every attached face so
        // the caller can drop the recovered items, and the map entry is fully
        // gone afterwards.
        let mut w = World::new();
        let pos = (0, 0, 0);
        w.set_face_attachment(pos, 0, FaceAttachment::Wallpaper(block::WALLPAPER_GREEN));
        w.set_face_attachment(pos, 5, FaceAttachment::Wallpaper(block::WALLPAPER_PINK));
        let removed = w.remove_face_attachments_at(pos);
        assert!(matches!(&removed[0], Some(FaceAttachment::Wallpaper(b)) if *b == block::WALLPAPER_GREEN));
        assert!(matches!(&removed[5], Some(FaceAttachment::Wallpaper(b)) if *b == block::WALLPAPER_PINK));
        assert!(removed[1].is_none());
        assert!(w.face_attachment_at(pos, 0).is_none());
        assert!(w.iter_face_attachments().next().is_none());
    }

    #[test]
    fn face_attachment_store_holds_wallpaper_and_blueprint() {
        use crate::plan::PlanData;
        let mut w = World::new();
        w.set_face_attachment((0, 70, 0), 0, FaceAttachment::Wallpaper(crate::block::WALLPAPER_RED));
        w.set_face_attachment((0, 70, 0), 1, FaceAttachment::Blueprint(Box::new(PlanData::debug_3x3_stone())));
        assert!(matches!(w.face_attachment_at((0, 70, 0), 0), Some(FaceAttachment::Wallpaper(b)) if *b == crate::block::WALLPAPER_RED));
        assert!(matches!(w.face_attachment_at((0, 70, 0), 1), Some(FaceAttachment::Blueprint(_))));
        w.remove_face_attachment((0, 70, 0), 0);
        assert!(w.face_attachment_at((0, 70, 0), 0).is_none());
        assert!(w.face_attachment_at((0, 70, 0), 1).is_some());
    }

    /// C3c-3b — every attachment setter logs the face it changed, once
    /// tracking is on (and only then), whoever calls it; a remove of a bare
    /// face logs nothing; a take clears the log.
    #[test]
    fn attachment_changes_are_logged_only_while_tracking() {
        let mut w = World::new();
        let pos = (4, 64, -2);
        w.set_face_attachment(pos, 0, FaceAttachment::BlueprintBlank);
        assert!(w.take_attachment_changes().is_empty(), "not tracking: nothing kept");
        w.track_attachment_changes();
        w.set_face_attachment(pos, 2, FaceAttachment::Wallpaper(crate::block::WALLPAPER_RED));
        assert!(w.remove_face_attachment(pos, 3).is_none());
        w.remove_face_attachment(pos, 0);
        w.set_face_attachment((1, 2, 3), 5, FaceAttachment::Wallpaper(crate::block::WALLPAPER_CYAN));
        w.set_face_attachment((1, 2, 3), 1, FaceAttachment::BlueprintBlank);
        let _ = w.remove_face_attachments_at((1, 2, 3));
        w.note_attachment_change(pos, 4);
        assert_eq!(
            w.take_attachment_changes(),
            vec![(pos, 2), (pos, 0), ((1, 2, 3), 5), ((1, 2, 3), 1), ((1, 2, 3), 1), ((1, 2, 3), 5), (pos, 4)],
            "oldest first; the bare face's remove logs nothing"
        );
        assert!(w.take_attachment_changes().is_empty(), "a take clears it");
    }

    /// C3c-3b — the log is bounded: past [`MAX_ATTACHMENT_CHANGES_LOGGED`]
    /// the oldest goes.
    #[test]
    fn attachment_log_drops_the_oldest_past_its_bound() {
        let mut w = World::new();
        w.track_attachment_changes();
        for x in 0..MAX_ATTACHMENT_CHANGES_LOGGED as i32 + 3 {
            w.note_attachment_change((x, 0, 0), 0);
        }
        let log = w.take_attachment_changes();
        assert_eq!(log.len(), MAX_ATTACHMENT_CHANGES_LOGGED);
        assert_eq!(log[0], ((3, 0, 0), 0), "the three oldest dropped");
    }

    #[test]
    fn clear_empties_chunks_and_block_entities() {
        // Regression: pre-2026-05-19 a "new world" after a quit-to-menu
        // would inherit the previous world's chunks because GameState
        // never reset world state on transition. World::clear is the
        // primitive that backs the menu-side reset; it MUST empty every
        // per-world map.
        let mut world = World::new();
        // Populate: chunks, campfire, drying-rack.
        world.set_block(0, 70, 0, block::STONE);
        world.set_block(5, 75, 5, block::CAMPFIRE);
        let mut cf = crate::campfire::CampfireData::default();
        cf.fuel_ticks = 100;
        world.insert_campfire((5, 75, 5), cf);
        let mut rack = crate::drying_rack::DryingRackData::default();
        rack.try_place_green(crate::drying_rack::LogSpecies::Oak);
        world.drying_racks.insert((10, 75, 10), rack);

        assert!(world.chunk_positions().count() > 0);
        assert_eq!(world.block_entities.len(), 1);
        assert_eq!(world.drying_racks.len(), 1);

        world.clear();

        assert_eq!(world.chunk_positions().count(), 0, "chunks must be empty after clear");
        assert!(world.block_entities.is_empty(), "block_entities must be empty after clear");
        assert!(world.drying_racks.is_empty(), "drying_racks must be empty after clear");
        // Block reads from a cleared world return AIR — same as a fresh
        // World::new(). This is what callers rely on (chunk_stream's
        // initial_load assumes empty world → fresh generation).
        assert_eq!(world.get_block(0, 70, 0), block::AIR);
        assert_eq!(world.get_block(5, 75, 5), block::AIR);
    }

    #[test]
    fn clear_on_already_empty_world_is_a_noop() {
        let mut world = World::new();
        world.clear();
        assert_eq!(world.chunk_positions().count(), 0);
        assert!(world.block_entities.is_empty());
        assert!(world.drying_racks.is_empty());
    }

    #[test]
    fn player_wardrobe_is_separate_from_render_registry_and_survives_clear() {
        let mut w = crate::world::World::new();
        assert!(w.player_wardrobe.is_empty(), "fresh wardrobe is empty");
        w.player_wardrobe.add_block_design(
            crate::block::STONE,
            crate::override_registry::NamedDesign {
                id: 0,
                name: "p".into(),
                faces: Some(crate::override_registry::AuthoredFaces::solid([1, 2, 3, 255])),
                micro_model: None,
                author_npub: String::new(),
                derivation_chain: vec![],
            },
            crate::texture_gen::texture_count(),
        );
        assert!(!w.player_wardrobe.is_empty());
        w.clear();
        assert!(!w.player_wardrobe.is_empty(), "clear KEEPS the player wardrobe");
    }

    #[test]
    fn render_registry_built_from_resolver_reflects_player_wardrobe() {
        // Mirrors what GameState::reapply_overrides does for the render registry:
        // render = from_set(resolve(official, player_wardrobe, world_override, remember)).
        let base = crate::texture_gen::texture_count();
        let mut player = crate::override_registry::OverrideRegistry::new();
        player.add_block_design(
            crate::block::STONE,
            crate::override_registry::NamedDesign {
                id: 0, name: "p".into(),
                faces: Some(crate::override_registry::AuthoredFaces::solid([5, 5, 5, 255])),
                micro_model: None, author_npub: String::new(), derivation_chain: vec![],
            },
            base,
        );
        let render_set = crate::official_overrides::resolve_render_set(
            &crate::override_registry::OverrideSet::default(),
            player.set(),
            None,
            true,
        );
        let render = crate::override_registry::OverrideRegistry::from_set(render_set, base);
        assert!(render.block_face_layer(crate::block::STONE, 0).is_some(), "player design renders");

        let stock_set = crate::official_overrides::resolve_render_set(
            &crate::override_registry::OverrideSet::default(), player.set(), None, false);
        let stock = crate::override_registry::OverrideRegistry::from_set(stock_set, base);
        assert!(stock.block_face_layer(crate::block::STONE, 0).is_none(), "start-at-standard => stock");
    }

    #[test]
    fn vegetation_scatters_grass_and_berries() {
        // Regression: pre-2026-05-27 worldgen placed trees but no ground
        // vegetation, so fresh worlds had bare grass — no tufts, no
        // berries. Generate a 5×5 chunk area and confirm both appear on
        // the grassy surface.
        let bg = BiomeGenerator::new(42, crate::biome::Generator::V2);
        let mut world = World::new();
        for cx in 0..5 {
            for cz in 0..5 {
                world.generate_column(cx, cz, &bg);
            }
        }
        let mut grass = 0;
        let mut berries = 0;
        for x in 0..(5 * CHUNK_SIZE as i32) {
            for z in 0..(5 * CHUNK_SIZE as i32) {
                for y in SEA_LEVEL..(SEA_LEVEL + 40) {
                    match world.get_block(x, y, z) {
                        block::TALL_GRASS => grass += 1,
                        block::BERRY_BUSH_3 => berries += 1,
                        _ => {}
                    }
                }
            }
        }
        assert!(grass > 0, "expected tall grass scattered on grassy surfaces");
        assert!(berries > 0, "expected at least one berry bush in a 5×5 chunk area");
    }

    #[test]
    fn flower_density_is_trimmed_for_playtest_lag() {
        // 2026-05-30 playtest: "too many flowers = lots of lag". Each
        // flower is an individual non-solid cross-quad mesh, so raw
        // density drives both visual clutter and frame cost. Guard that
        // flower coverage of grassy surface stays modest — the original
        // 4% roll read as "too many" to the tester.
        let bg = BiomeGenerator::new(42, crate::biome::Generator::V2);
        let mut world = World::new();
        for cx in 0..6 {
            for cz in 0..6 {
                world.generate_column(cx, cz, &bg);
            }
        }
        let mut flowers = 0u32;
        let mut grass_surface = 0u32;
        for x in 0..(6 * CHUNK_SIZE as i32) {
            for z in 0..(6 * CHUNK_SIZE as i32) {
                let s = bg.terrain_height(x, z);
                if s > SEA_LEVEL && world.get_block(x, s, z) == block::GRASS {
                    grass_surface += 1;
                    if matches!(
                        world.get_block(x, s + 1, z),
                        block::CORNFLOWER | block::FIELD_POPPY | block::BUTTERCUP
                    ) {
                        flowers += 1;
                    }
                }
            }
        }
        assert!(grass_surface > 0, "no grassy surface generated");
        assert!(flowers > 0, "flowers should still appear, just fewer");
        let pct = flowers as f32 / grass_surface as f32;
        assert!(
            pct <= 0.03,
            "flower density {pct:.3} of grassy surface is too high (>3%) — playtest lag regression",
        );
    }

    #[test]
    fn vegetation_sits_on_top_of_a_solid_surface() {
        // Every plant must rest on the surface block, never float. Spot
        // check: wherever a tall-grass/berry block exists, the block
        // directly below it is non-air.
        let bg = BiomeGenerator::new(7, crate::biome::Generator::V2);
        let mut world = World::new();
        for cx in 0..3 {
            for cz in 0..3 {
                world.generate_column(cx, cz, &bg);
            }
        }
        for x in 0..(3 * CHUNK_SIZE as i32) {
            for z in 0..(3 * CHUNK_SIZE as i32) {
                for y in (SEA_LEVEL + 1)..(SEA_LEVEL + 40) {
                    let b = world.get_block(x, y, z);
                    if matches!(b, block::TALL_GRASS | block::BERRY_BUSH_3 | block::PAPYRUS_STAGE_3) {
                        assert_ne!(
                            world.get_block(x, y - 1, z),
                            AIR,
                            "plant at ({x},{y},{z}) is floating",
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn tree_eligibility_rejects_below_sea_level() {
        // 2026-05-30 playtest "trees spawning in water". Scan a window wide
        // enough to include sub-sea-level terrain at this seed and assert no
        // cell whose surface is strictly *below* the waterline is ever
        // tree-eligible. Surface *at* SEA_LEVEL is dry waterline land and is
        // allowed (it carries no water above it).
        let bg = BiomeGenerator::new(42, crate::biome::Generator::V2);
        let mut submerged_cells = 0;
        for wx in -200..200 {
            for wz in -200..200 {
                if bg.terrain_height(wx, wz) < SEA_LEVEL {
                    submerged_cells += 1;
                    assert!(
                        tree_at_column_cell(wx, wz, &bg).is_none(),
                        "tree eligible at ({wx},{wz}) where surface < SEA_LEVEL",
                    );
                }
            }
        }
        assert!(submerged_cells > 0, "test window contained no water — not exercising the guard");
    }

    #[test]
    fn jungle_is_mostly_dry_land() {
        // 2026-05-30: jungles were generating ~56% below the waterline (deep
        // lake basins), so they read as drowned and treeless. After the +5
        // baseline lift the bulk of jungle should be dry land (surface at or
        // above the waterline) so its Rubber/Jungle trees actually grow,
        // while deeper dips remain real lakes.
        let bg = BiomeGenerator::new(42, crate::biome::Generator::V2);
        let mut jungle = 0u32;
        let mut dry = 0u32;
        for wx in (-1200..1200).step_by(7) {
            for wz in (-1200..1200).step_by(7) {
                if bg.biome_at(wx, wz) == Biome::Jungle {
                    jungle += 1;
                    if bg.terrain_height(wx, wz) >= SEA_LEVEL {
                        dry += 1;
                    }
                }
            }
        }
        assert!(jungle > 200, "need a meaningful jungle sample, got {jungle}");
        let frac = dry as f32 / jungle as f32;
        assert!(frac > 0.6, "jungle should be mostly dry land, got {frac:.2}");
    }

    #[test]
    fn no_tree_logs_at_or_below_the_waterline() {
        // End-to-end form of the same bug: generate a region and confirm
        // no tree-log block exists at or below SEA_LEVEL.
        let bg = BiomeGenerator::new(42, crate::biome::Generator::V2);
        let mut world = World::new();
        for cx in -2..3 {
            for cz in -2..3 {
                world.generate_column(cx, cz, &bg);
            }
        }
        for x in (-2 * CHUNK_SIZE as i32)..(3 * CHUNK_SIZE as i32) {
            for z in (-2 * CHUNK_SIZE as i32)..(3 * CHUNK_SIZE as i32) {
                for y in 0..=SEA_LEVEL {
                    assert!(
                        !block::is_any_log_block(world.get_block(x, y, z)),
                        "tree log at ({x},{y},{z}) is at/below SEA_LEVEL ({SEA_LEVEL})",
                    );
                }
            }
        }
    }

    #[test]
    fn cross_chunk_tree_canopies_are_whole() {
        // 2026-05-30 playtest "lots of trees without leaves": canopy
        // blocks falling outside a tree's own chunk column were clipped
        // and the neighbour never back-filled them. For every tree rooted
        // in the inner 3×3 chunks of a generated 5×5 area (all neighbours
        // present), every block of its pure shape must be present in the
        // world — no leaf silently dropped at a chunk seam.
        let bg = BiomeGenerator::new(42, crate::biome::Generator::V2);
        let cs = CHUNK_SIZE as i32;
        let mut world = World::new();
        for cx in 0..5 {
            for cz in 0..5 {
                world.generate_column(cx, cz, &bg);
            }
        }
        let mut trees_checked = 0;
        for wx in cs..(4 * cs) {
            for wz in cs..(4 * cs) {
                let Some((species, surface)) = tree_at_column_cell(wx, wz, &bg) else {
                    continue;
                };
                trees_checked += 1;
                for tb in crate::tree_shapes::place_tree(species, wx, wz, bg.seed) {
                    let bx = wx + tb.dx;
                    let by = surface + 1 + tb.dy;
                    let bz = wz + tb.dz;
                    assert_ne!(
                        world.get_block(bx, by, bz),
                        AIR,
                        "tree at ({wx},{wz}) {species:?}: shape block missing at ({bx},{by},{bz})",
                    );
                }
            }
        }
        assert!(trees_checked > 0, "expected at least one tree in the inner area");
    }

    #[test]
    fn tree_canopies_never_span_more_than_one_chunk() {
        // place_trees only consults *immediate* neighbour columns, so the
        // neighbour-overflow scheme is only complete if no canopy reaches
        // further than one chunk horizontally. Guard that invariant.
        let cs = CHUNK_SIZE as i32;
        for species in [
            crate::block::WoodSpecies::Oak,
            crate::block::WoodSpecies::Birch,
            crate::block::WoodSpecies::Spruce,
            crate::block::WoodSpecies::Jungle,
            crate::block::WoodSpecies::Acacia,
            crate::block::WoodSpecies::DarkOak,
            crate::block::WoodSpecies::Rubber,
        ] {
            for seed in 0..32u32 {
                for tb in crate::tree_shapes::place_tree(species, 0, 0, seed) {
                    assert!(
                        tb.dx.abs() < cs && tb.dz.abs() < cs,
                        "{species:?} canopy extent {},{} >= CHUNK_SIZE",
                        tb.dx, tb.dz,
                    );
                }
            }
        }
    }

    #[test]
    fn tree_threshold_table_excludes_treeless_biomes() {
        assert!(tree_threshold_for_biome(Biome::Desert).is_none());
        assert!(tree_threshold_for_biome(Biome::Ocean).is_none());
        assert!(tree_threshold_for_biome(Biome::Mountains).is_none());
        // Spawn-gate biomes return some positive period.
        for b in [
            Biome::Forest, Biome::Plains, Biome::Jungle,
            Biome::BirchForest, Biome::Taiga, Biome::Savanna,
            Biome::SnowyTundra,
        ] {
            let t = tree_threshold_for_biome(b).unwrap_or_else(|| panic!("{:?} should have a threshold", b));
            assert!(t > 0, "{:?} threshold must be positive, got {}", b, t);
        }
    }

    #[test]
    fn jungle_appears_in_warm_humid_zones() {
        // Spec 32 follow-on: confirm the Jungle wedge in `biome_at` is
        // reachable so Rubber trees actually have somewhere to spawn.
        // Sample a large range; assert ≥1 Jungle column.
        let biome_gen = BiomeGenerator::new(42, crate::biome::Generator::V2);
        let mut seen_jungle = false;
        'scan: for x in (-2000..=2000).step_by(50) {
            for z in (-2000..=2000).step_by(50) {
                if biome_gen.biome_at(x, z) == Biome::Jungle {
                    seen_jungle = true;
                    break 'scan;
                }
            }
        }
        assert!(seen_jungle, "Jungle biome should be reachable at seed 42");
    }

    #[test]
    fn tree_hash_is_seeded_and_origin_not_forced() {
        // #8/#9 — tree_hash now folds the seed. Before, it ignored the seed so
        // (a) tree_hash(0,0) == 0 ⇒ a tree was ALWAYS placed at the origin (the
        // canopy the player spawned on), and (b) every world had identical tree
        // positions. Lock in: origin varies by seed, output is deterministic
        // per (coord, seed), and different seeds diverge across a swath.
        assert_ne!(
            tree_hash(0, 0, 42),
            tree_hash(0, 0, 1337),
            "origin tree_hash must depend on the seed"
        );
        assert_eq!(tree_hash(5, 9, 42), tree_hash(5, 9, 42), "must be deterministic");
        assert!(tree_hash(13, 7, 99) >= 0, "result is non-negative for rem_euclid use");
        let differing = (0..64)
            .filter(|&i| tree_hash(i, i * 3, 7) != tree_hash(i, i * 3, 99))
            .count();
        assert!(
            differing > 50,
            "different seeds should change most placements, got {differing}/64"
        );
    }

    #[test]
    fn place_trees_in_jungle_can_produce_rubber_log() {
        // Spec 32 follow-on: scanning every chunk in a range that contains
        // Jungle cells should produce ≥1 RUBBER_LOG block — proves the
        // Rubber-in-Jungle wiring is live end-to-end. Range is broad
        // because the Jungle wedge in `biome_at` (temp > 0.3 && humidity
        // > 0.3) is a minority slice and per-chunk Jungle-cell density
        // is variable; broad sampling makes the test robust to the
        // noise-driven distribution.
        //
        // The chunk centre must also sit ABOVE the waterline: jungle
        // terrain (`SEA_LEVEL + scale_lake(14.0)`) dips below sea level in
        // a majority of cells, and since 2026-05-30 trees no longer root
        // in water. Before that fix this loop happened to find flooded
        // jungle and the test "passed" only on the above-water tips of
        // submerged trees — i.e. it was asserting the very trees-in-water
        // bug we fixed. Require above-water jungle so it tests the real
        // Rubber wiring rather than a worldgen artefact.
        let biome_gen = BiomeGenerator::new(42, crate::biome::Generator::V2);
        let cs = CHUNK_SIZE as i32;

        // Find chunks whose centre classifies as above-water Jungle.
        let mut jungle_chunks: Vec<(i32, i32)> = Vec::new();
        for cx in -100..=100 {
            for cz in -100..=100 {
                let centre_x = cx * cs + cs / 2;
                let centre_z = cz * cs + cs / 2;
                if biome_gen.biome_at(centre_x, centre_z) == Biome::Jungle
                    && biome_gen.terrain_height(centre_x, centre_z) > SEA_LEVEL
                {
                    jungle_chunks.push((cx, cz));
                    if jungle_chunks.len() >= 64 { break; }
                }
            }
            if jungle_chunks.len() >= 64 { break; }
        }
        assert!(!jungle_chunks.is_empty(), "expected at least one above-water Jungle chunk in scan range");

        let mut world = World::new();
        let mut rubber_logs = 0;
        for (cx, cz) in &jungle_chunks {
            world.generate_column(*cx, *cz, &biome_gen);
            for lx in 0..cs {
                for lz in 0..cs {
                    let wx = cx * cs + lx;
                    let wz = cz * cs + lz;
                    for y in 60..130 {
                        if world.get_block(wx, y, wz) == block::RUBBER_LOG {
                            rubber_logs += 1;
                        }
                    }
                }
            }
        }
        assert!(
            rubber_logs > 0,
            "expected ≥1 RUBBER_LOG across {} Jungle chunks; got 0",
            jungle_chunks.len(),
        );
    }

    #[test]
    fn species_pick_distributes_uniformly_over_pool() {
        // Regression: an earlier implementation used the same hash for
        // both the spawn gate and the species pick, which collapsed
        // the pick to index 0 whenever the threshold shared a factor
        // with the pool size. The current implementation derives the
        // species pick from a separate hash so a 2-species pool sees
        // both species across a sample range.
        let mut counts = [0usize; 2];
        for wx in 0..1000 {
            for wz in 0..2 {
                let idx = species_pick_for(wx, wz, 42, 2);
                counts[idx] += 1;
            }
        }
        // Each bucket should have a non-trivial share — within ±30 %
        // of the perfectly-uniform 1000 hits.
        assert!(counts[0] > 700 && counts[0] < 1300,
            "species 0 share lopsided: {:?}", counts);
        assert!(counts[1] > 700 && counts[1] < 1300,
            "species 1 share lopsided: {:?}", counts);
    }

    #[test]
    fn species_pick_varies_with_seed() {
        // Two different seeds at the same (wx, wz) should diverge
        // somewhere — otherwise every world has identical Rubber/Jungle
        // patterns.
        let mut differ = 0;
        for wx in 0..200 {
            for wz in 0..50 {
                if species_pick_for(wx, wz, 1, 2) != species_pick_for(wx, wz, 2, 2) {
                    differ += 1;
                }
            }
        }
        assert!(differ > 1000, "expected the species pick to vary with seed, got {differ} diffs");
    }

    // ─── Flat-world generation tests (Task B2) ───────────────────────────────

    /// Helper: build a flat world, generate column (0,0), return the world.
    fn flat_world(ground: &str, water_depth: u8) -> World {
        let mut w = World::new();
        w.world_type = "flat".to_string();
        w.ground = ground.to_string();
        w.water_depth = water_depth;
        let biome_gen = crate::biome::BiomeGenerator::new(1, crate::biome::Generator::V2); // unused on flat path
        w.generate_column(0, 0, &biome_gen);
        w
    }

    #[test]
    fn flat_world_grass_surface() {
        let floor_y = crate::workshop::WORKSHOP_FLOOR_Y;
        let w = flat_world("grass", 0);
        // Exactly one chunk (the one containing the floor).
        let chunks: Vec<_> = w.chunk_positions().filter(|(cx,_,cz)| *cx==0 && *cz==0).collect();
        assert_eq!(chunks.len(), 1, "flat column has exactly one chunk");
        assert_eq!(w.get_block(0, floor_y,     0), block::GRASS,   "grass surface at floor_y");
        assert_eq!(w.get_block(0, floor_y - 1, 0), block::BEDROCK, "bedrock below surface");
        assert_eq!(w.get_block(0, floor_y + 1, 0), block::AIR,     "air above floor");
        assert_eq!(w.get_block(0, floor_y - 5, 0), block::AIR,     "no terrain below bedrock");
    }

    #[test]
    fn flat_world_sand_surface() {
        let floor_y = crate::workshop::WORKSHOP_FLOOR_Y;
        let w = flat_world("sand", 0);
        assert_eq!(w.get_block(0, floor_y,     0), block::SAND,    "sand surface at floor_y");
        assert_eq!(w.get_block(0, floor_y - 1, 0), block::BEDROCK, "bedrock below surface");
        assert_eq!(w.get_block(0, floor_y + 1, 0), block::AIR,     "air above floor");
    }

    #[test]
    fn flat_world_stone_surface() {
        let floor_y = crate::workshop::WORKSHOP_FLOOR_Y;
        let w = flat_world("stone", 0);
        assert_eq!(w.get_block(0, floor_y,     0), block::STONE,   "stone surface at floor_y");
        assert_eq!(w.get_block(0, floor_y - 1, 0), block::BEDROCK, "bedrock below surface");
        assert_eq!(w.get_block(0, floor_y + 1, 0), block::AIR,     "air above floor");
    }

    #[test]
    fn flat_world_dirt_surface() {
        let floor_y = crate::workshop::WORKSHOP_FLOOR_Y;
        let w = flat_world("dirt", 0);
        assert_eq!(w.get_block(0, floor_y,     0), block::DIRT,    "dirt surface at floor_y");
        assert_eq!(w.get_block(0, floor_y - 1, 0), block::BEDROCK, "bedrock below surface");
        assert_eq!(w.get_block(0, floor_y + 1, 0), block::AIR,     "air above floor");
    }

    #[test]
    fn flat_world_snow_surface() {
        let floor_y = crate::workshop::WORKSHOP_FLOOR_Y;
        let w = flat_world("snow", 0);
        assert_eq!(w.get_block(0, floor_y,     0), block::SNOW,    "snow surface at floor_y");
        assert_eq!(w.get_block(0, floor_y - 1, 0), block::BEDROCK, "bedrock below surface");
        assert_eq!(w.get_block(0, floor_y + 1, 0), block::AIR,     "air above floor");
    }

    #[test]
    fn flat_world_none_surface() {
        // "none" = bedrock IS the visible floor; nothing below it.
        let floor_y = crate::workshop::WORKSHOP_FLOOR_Y;
        let w = flat_world("none", 0);
        assert_eq!(w.get_block(0, floor_y,     0), block::BEDROCK, "bedrock at floor_y for 'none'");
        assert_eq!(w.get_block(0, floor_y + 1, 0), block::AIR,     "air above 'none' floor");
        assert_eq!(w.get_block(0, floor_y - 1, 0), block::AIR,     "no block below bare bedrock floor");
    }

    #[test]
    fn flat_world_unknown_ground_defaults_to_grass() {
        let floor_y = crate::workshop::WORKSHOP_FLOOR_Y;
        let w = flat_world("bogus_type", 0);
        assert_eq!(w.get_block(0, floor_y,     0), block::GRASS,   "unknown ground falls back to grass");
        assert_eq!(w.get_block(0, floor_y - 1, 0), block::BEDROCK, "bedrock below fallback grass");
    }

    #[test]
    fn flat_world_water_depth_3() {
        // depth=3 → top water at floor_y, two more below, sand under water, bedrock base.
        let floor_y = crate::workshop::WORKSHOP_FLOOR_Y;
        let w = flat_world("water", 3);
        assert_eq!(w.get_block(0, floor_y,     0), block::WATER,   "top water layer at floor_y");
        assert_eq!(w.get_block(0, floor_y - 1, 0), block::WATER,   "second water layer");
        assert_eq!(w.get_block(0, floor_y - 2, 0), block::WATER,   "third water layer");
        assert_eq!(w.get_block(0, floor_y - 3, 0), block::SAND,    "sand below water");
        assert_eq!(w.get_block(0, floor_y - 4, 0), block::BEDROCK, "bedrock below sand");
        assert_eq!(w.get_block(0, floor_y + 1, 0), block::AIR,     "air above water surface");
    }

    #[test]
    fn flat_world_water_depth_clamped_to_1() {
        // depth=0 is clamped to 1 → one WATER layer at floor_y, sand below, bedrock base.
        let floor_y = crate::workshop::WORKSHOP_FLOOR_Y;
        let w = flat_world("water", 0);
        assert_eq!(w.get_block(0, floor_y,     0), block::WATER,   "single water layer at floor_y (depth clamped to 1)");
        assert_eq!(w.get_block(0, floor_y - 1, 0), block::SAND,    "sand below single water layer");
        assert_eq!(w.get_block(0, floor_y - 2, 0), block::BEDROCK, "bedrock below sand");
    }

    #[test]
    fn flat_world_water_depth_clamped_to_8() {
        // depth=255 is clamped to 8 → 8 WATER layers down to floor_y-7.
        let floor_y = crate::workshop::WORKSHOP_FLOOR_Y;
        let w = flat_world("water", 255);
        for i in 0i32..8 {
            assert_eq!(
                w.get_block(0, floor_y - i, 0), block::WATER,
                "water layer at floor_y-{i} (depth clamped to 8)"
            );
        }
        assert_eq!(w.get_block(0, floor_y - 8,  0), block::SAND,    "sand below 8 water layers");
        assert_eq!(w.get_block(0, floor_y - 9,  0), block::BEDROCK, "bedrock below sand");
        assert_eq!(w.get_block(0, floor_y + 1,  0), block::AIR,     "air above water surface");
    }

    #[test]
    fn flat_world_does_not_affect_workshop_preset() {
        // Workshop path must remain unchanged — sand over bedrock at WORKSHOP_FLOOR_Y.
        let floor_y = crate::workshop::WORKSHOP_FLOOR_Y;
        let mut w = World::new();
        // is_workshop=true but world_type deliberately NOT "flat" to
        // confirm the workshop branch runs first and wins.
        w.is_workshop = true;
        w.world_type = "flat".to_string(); // even if flat is also set, workshop wins
        w.ground = "stone".to_string();    // different ground; must be ignored
        let biome_gen = crate::biome::BiomeGenerator::new(1, crate::biome::Generator::V2);
        w.generate_column(0, 0, &biome_gen);
        // Workshop's sand-over-bedrock must be intact.
        assert_eq!(w.get_block(0, floor_y,     0), block::SAND,    "workshop floor is still sand, not stone");
        assert_eq!(w.get_block(0, floor_y - 1, 0), block::BEDROCK, "workshop bedrock unchanged");
    }

    #[test]
    fn highest_block_finds_the_topmost_non_air() {
        let mut w = World::new();
        // Stack: stone at y=10, dirt at y=11, grass at y=12 in column (3, 7).
        w.set_block(3, 10, 7, block::STONE);
        w.set_block(3, 11, 7, block::DIRT);
        w.set_block(3, 12, 7, block::GRASS);
        assert_eq!(w.highest_block(3, 7), Some((12, block::GRASS)));
    }

    #[test]
    fn highest_block_is_none_for_an_empty_column() {
        let w = World::new();
        assert_eq!(w.highest_block(0, 0), None);
    }

    // ── Spec 02 §7.5 — evicted-chunk store (chunk unload keeps edits) ──

    fn column_chunks(w: &World, cx: i32, cz: i32) -> usize {
        (0..=MAX_CHUNK_Y).filter(|&cy| w.has_chunk(cx, cy, cz)).count()
    }

    #[test]
    fn worldgen_leaves_persist_false() {
        let bg = crate::biome::BiomeGenerator::new(7, crate::biome::Generator::V2);
        let mut w = World::new();
        for cx in -1..=1 {
            for cz in -1..=1 {
                w.generate_column(cx, cz, &bg);
            }
        }
        assert!(
            w.iter_chunks().all(|(_, c)| !c.persist()),
            "world-gen (terrain, trees, structures, neighbour spill) must not mark persist"
        );
    }

    #[test]
    fn light_only_writes_do_not_set_persist() {
        let bg = crate::biome::BiomeGenerator::new(7, crate::biome::Generator::V2);
        let mut w = World::new();
        w.generate_column(0, 0, &bg);
        w.set_block_light_at(3, 70, 3, 12);
        w.set_sky_light_at(3, 70, 3, 9);
        // Light into an ungenerated column creates a chunk — still not persist.
        w.set_block_light_at(100, 10, 100, 5);
        let reg = crate::block::BlockRegistry::new();
        crate::lighting::run_initial_pass_for_column(&mut w, 0, 0, &reg);
        assert!(w.iter_chunks().all(|(_, c)| !c.persist()));
    }

    #[test]
    fn block_change_after_generation_sets_persist_same_value_does_not() {
        let bg = crate::biome::BiomeGenerator::new(7, crate::biome::Generator::V2);
        let mut w = World::new();
        w.generate_column(0, 0, &bg);
        let b = w.get_block(2, 1, 2);
        w.set_block(2, 1, 2, b); // no-op write
        assert!(!w.get_chunk(0, 0, 0).unwrap().persist());
        w.set_block(2, 1, 2, crate::block::GLASS);
        assert!(w.get_chunk(0, 0, 0).unwrap().persist());
        // The placed bit is saved too, so flipping it counts as an edit.
        w.set_placed(2, 17, 2, true);
        assert!(w.get_chunk(0, 1, 0).unwrap().persist());
    }

    #[test]
    fn pristine_column_unload_is_dropped_not_evicted() {
        let bg = crate::biome::BiomeGenerator::new(7, crate::biome::Generator::V2);
        let mut w = World::new();
        w.generate_column(0, 0, &bg);
        assert!(!w.evict_column(0, 0));
        assert_eq!(column_chunks(&w, 0, 0), 0);
        assert!(!w.is_column_evicted(0, 0));
        assert_eq!(w.persistable_chunks().count(), 0, "evicted store must stay empty");
        assert!(!w.restore_column(0, 0));
    }

    #[test]
    fn edited_column_evicts_and_restores_with_its_edit() {
        let bg = crate::biome::BiomeGenerator::new(7, crate::biome::Generator::V2);
        let mut w = World::new();
        w.generate_column(0, 0, &bg);
        w.set_block(4, 40, 4, crate::block::GLASS);
        // Dig one whole chunk out (all air). generate_column would REFILL an
        // empty chunk, so it staying empty after restore proves no regen ran.
        for x in 0..16 {
            for y in 16..32 {
                for z in 0..16 {
                    w.set_block(x, y, z, AIR);
                }
            }
        }
        let before = column_chunks(&w, 0, 0);
        assert!(w.evict_column(0, 0), "an edited column must be kept");
        assert_eq!(column_chunks(&w, 0, 0), 0, "evicted chunks leave `chunks`");
        assert!(w.is_column_evicted(0, 0));
        // Evicted chunks are still saved.
        assert_eq!(w.persistable_chunks().count(), before);
        assert_eq!(
            w.persistable_chunk(0, 2, 0).unwrap().get(4, 40 - 32, 4),
            crate::block::GLASS
        );

        assert!(w.restore_column(0, 0));
        assert!(!w.is_column_evicted(0, 0));
        assert_eq!(column_chunks(&w, 0, 0), before, "whole column comes back");
        assert_eq!(w.get_block(4, 40, 4), crate::block::GLASS);
        assert!(w.get_chunk(0, 1, 0).unwrap().is_empty(), "restore must not regenerate");
    }

    #[test]
    fn loaded_chunk_is_persist_and_evicts() {
        let bg = crate::biome::BiomeGenerator::new(7, crate::biome::Generator::V2);
        let mut src = World::new();
        src.generate_column(0, 0, &bg);
        let bytes = src.get_chunk(0, 0, 0).unwrap().wire_bytes();
        let mut w = World::new();
        w.insert_chunk(0, 0, 0, Chunk::from_wire_bytes(&bytes).unwrap());
        assert!(w.get_chunk(0, 0, 0).unwrap().persist());
        assert!(w.evict_column(0, 0));
        assert!(w.is_column_evicted(0, 0));
    }

    #[test]
    fn evicted_chunk_wins_over_neighbour_spill_and_clear_empties_store() {
        let mut w = World::new();
        w.set_block(1, 1, 1, crate::block::GLASS);
        assert!(w.evict_column(0, 0));
        // A neighbour's world-gen spills a block into the evicted column.
        w.worldgen_depth += 1;
        w.set_block(2, 2, 2, crate::block::STONE);
        w.worldgen_depth -= 1;
        assert_eq!(w.persistable_chunks().count(), 1, "no duplicate positions");
        assert_eq!(w.persistable_chunk(0, 0, 0).unwrap().get(1, 1, 1), crate::block::GLASS);
        assert!(w.restore_column(0, 0));
        assert_eq!(w.get_block(1, 1, 1), crate::block::GLASS);
        assert!(w.evict_column(0, 0));
        w.clear();
        assert!(!w.is_column_evicted(0, 0));
        assert_eq!(w.persistable_chunks().count(), 0);
    }

    /// Tier 3 S1 (T §3.1, §7.5) — a Hearth overwritten by a world-generation write (a void-column
    /// repair rerunning generation over it) takes its Place with it, as a break does; a write that
    /// leaves the Hearth alone does not.
    #[test]
    fn a_hearth_overwritten_by_world_generation_takes_its_place_with_it() {
        use crate::places::state::{Place, PlaceKey, PlaceKind};
        let mut w = World::new();
        w.pace = 2;
        let founded = (40, 64, 40);
        let village = (300, 64, 300);
        for c in [founded, village] {
            w.set_block(c.0, c.1, c.2, crate::block::HEARTH);
        }
        let fk = PlaceKey::new(2, 2);
        w.places.found_hearth(fk, Some(crate::authorship::AuthorKey::Local(0)), founded, 3).unwrap();
        let vk = PlaceKey::new(18, 18);
        let mut v = Place::new(vk, PlaceKind::Village, 1);
        v.hearth = Some(village);
        w.places.places.insert(vk, v);

        w.worldgen_depth += 1;
        // The same block again is no transition.
        w.set_block(founded.0, founded.1, founded.2, crate::block::HEARTH);
        assert!(!w.places.places[&fk].removed(), "a write that leaves the Hearth is nothing");
        w.set_block(founded.0, founded.1, founded.2, crate::block::STONE);
        w.set_block(village.0, village.1, village.2, crate::block::CAMPFIRE);
        w.worldgen_depth -= 1;

        assert!(w.places.places[&fk].removed(), "a founded Place is Removed");
        assert_eq!(w.places.places[&fk].hearth, None);
        assert_eq!((w.places.places[&vk].kind, w.places.places[&vk].hearth), (PlaceKind::Village, None), "a village stays, hearthless");
    }

    // ── Spec 02 §7.5 — read-through / write-through to evicted chunks ──

    fn evicted_world() -> World {
        let bg = crate::biome::BiomeGenerator::new(7, crate::biome::Generator::V2);
        let mut w = World::new();
        w.generate_column(0, 0, &bg);
        w.place_player_block(4, 40, 4, crate::block::GLASS);
        assert!(w.evict_column(0, 0));
        w
    }

    #[test]
    fn get_block_and_is_placed_read_through_to_evicted() {
        let w = evicted_world();
        assert_eq!(w.get_block(4, 40, 4), crate::block::GLASS);
        assert!(w.is_placed(4, 40, 4));
        assert_eq!(w.get_block(4, 0, 4), crate::block::BEDROCK);
    }

    #[test]
    fn writes_to_evicted_column_go_through_not_into_a_stray() {
        let mut w = evicted_world();
        w.set_block(5, 40, 5, crate::block::STONE); // existing cy
        w.place_player_block(5, 90, 5, crate::block::GLASS); // sky cy, absent
        w.set_placed(4, 40, 4, false);
        assert_eq!(
            (0..=MAX_CHUNK_Y).filter(|&cy| w.has_chunk(0, cy, 0)).count(),
            0,
            "no stray chunk in `chunks`"
        );
        assert_eq!(w.get_block(5, 40, 5), crate::block::STONE);
        assert!(w.persistable_chunk(0, 5, 0).is_some_and(|c| c.persist()));
        assert!(!w.is_placed(4, 40, 4));
        assert!(w.restore_column(0, 0));
        assert_eq!(w.get_block(5, 40, 5), crate::block::STONE);
        assert_eq!(w.get_block(5, 90, 5), crate::block::GLASS);
        assert!(w.is_placed(5, 90, 5));
    }

    #[test]
    fn light_writes_to_evicted_column_are_dropped() {
        let mut w = evicted_world();
        w.set_block_light_at(4, 40, 4, 9);
        w.set_sky_light_at(4, 90, 4, 9);
        assert!((0..=MAX_CHUNK_Y).all(|cy| !w.has_chunk(0, cy, 0)));
        assert!(w.is_evicted_at(4, 4));
        assert!(!w.is_evicted_at(40, 4));
    }

    #[test]
    fn never_loaded_column_keeps_old_air_read_and_stray_write() {
        let mut w = World::new();
        assert_eq!(w.get_block(100, 10, 100), AIR);
        w.set_block(100, 10, 100, crate::block::STONE);
        assert!(w.has_chunk(6, 0, 6), "no evicted data: behaviour unchanged");
    }

    // ── column-presence cost (B1 review perf follow-up) ──────────────────
    //
    // `is_column_present_at` runs per entity per tick on the client AND the
    // server, and per fluid/fire/sapling spread step. It used to scan chunk
    // cells for a non-air block (~3,800 reads for a flat floor in a chunk's top
    // layer); `Chunk` now maintains a non-air count, so it is O(1) per chunk.

    /// The question `is_column_present_at` answers, computed the slow, obvious
    /// way: one of the column's live chunks holds a non-air cell, by full recount.
    fn column_present_by_full_scan(w: &World, x: i32, z: i32) -> bool {
        let (cx, cz) = (x.div_euclid(CHUNK_SIZE as i32), z.div_euclid(CHUNK_SIZE as i32));
        (0..=MAX_CHUNK_Y)
            .any(|cy| w.chunks.get(&(cx, cy, cz)).is_some_and(|c| c.recount_non_air() > 0))
    }

    /// Every chunk the world holds — live and evicted — carries an exact
    /// non-air count, and the O(1) presence answer agrees with a full scan over
    /// a grid of columns (including ones that were never loaded).
    fn assert_world_counts_exact(w: &World, what: &str) {
        for (key, c) in w.chunks.iter().chain(w.evicted.iter()) {
            assert_eq!(
                c.non_air_count(),
                c.recount_non_air(),
                "{what}: chunk {key:?} count != full recount",
            );
        }
        for cx in -2..=3 {
            for cz in -2..=3 {
                let (x, z) = (cx * CHUNK_SIZE as i32 + 5, cz * CHUNK_SIZE as i32 + 9);
                assert_eq!(
                    w.is_column_present_at(x, z),
                    column_present_by_full_scan(w, x, z),
                    "{what}: presence at ({x}, {z}) disagrees with a full scan",
                );
            }
        }
    }

    /// A flat world with column (0, 0) generated.
    fn flat_world_with_one_column() -> World {
        let bg = crate::biome::BiomeGenerator::new(1, crate::biome::Generator::V2);
        let mut w = World::new();
        w.world_type = "flat".to_string();
        w.generate_column(0, 0, &bg);
        w
    }

    #[test]
    fn column_presence_cost_micro_benchmark() {
        // Rough and non-flaky: this only MEASURES and reports (run with
        // `--nocapture`). The deterministic bound — no full scans — is
        // `column_presence_does_no_full_chunk_scans`. Before the maintained count
        // this read ~3,800 cells per present column on a flat world.
        let w = flat_world_with_one_column();
        let t = std::time::Instant::now();
        let mut present = 0usize;
        for i in 0..1_000 {
            // Spread over the column's 16x16 footprint, plus an absent column.
            let (x, z) = (i % 16, (i / 16) % 16);
            present += usize::from(w.is_column_present_at(x, z));
            assert!(!w.is_column_present_at(200 + x, 200 + z));
        }
        let per_call_ns = t.elapsed().as_nanos() / 2_000;
        eprintln!("is_column_present_at: {per_call_ns} ns/call over 2,000 calls (half present, half absent)");
        assert_eq!(present, 1_000, "every footprint cell of the generated flat column is present");
    }

    #[test]
    fn column_presence_does_no_full_chunk_scans() {
        // Pins that the presence path never calls the test-only full recount
        // (`Chunk::recount_non_air`). It cannot see a production `is_empty` that
        // regresses to scanning cells; that is covered by the oracle tests above
        // (maintained count == full recount) and the timing benchmark.
        let w = flat_world_with_one_column();
        let before = crate::chunk::full_scans_on_this_thread();
        for i in 0..1_000 {
            let (x, z) = (i % 16, (i / 16) % 16);
            assert!(w.is_column_present_at(x, z));
            assert!(!w.is_column_present_at(200 + x, 200 + z));
        }
        assert_eq!(
            crate::chunk::full_scans_on_this_thread(),
            before,
            "is_column_present_at must read the maintained count, not scan cells",
        );
    }

    #[test]
    fn chunk_counts_stay_exact_through_worldgen() {
        // Biome terrain (trees and vegetation spill into the neighbours),
        // a flat world, and the Workshop floor — every bulk writer.
        let bg = crate::biome::BiomeGenerator::new(11, crate::biome::Generator::V2);
        let mut normal = World::new();
        normal.generate_column(0, 0, &bg);
        normal.generate_column(1, 0, &bg);
        assert_world_counts_exact(&normal, "biome worldgen");

        let flat = flat_world_with_one_column();
        assert_world_counts_exact(&flat, "flat worldgen");

        let mut workshop = World::new();
        workshop.is_workshop = true;
        workshop.generate_column(0, 0, &bg);
        assert_world_counts_exact(&workshop, "workshop worldgen");
        assert!(workshop.is_column_present_at(3, 3));
    }

    #[test]
    fn chunk_counts_stay_exact_through_random_world_edits() {
        // set_block / place_player_block over generated, empty-phantom and
        // never-loaded columns, with AIR and non-air writes. Schematic pastes and
        // `/we` reach cells only through these setters (`Chunk::blocks` is private).
        let bg = crate::biome::BiomeGenerator::new(5, crate::biome::Generator::V2);
        let mut w = World::new();
        w.generate_column(0, 0, &bg);
        let mut rng = 0x1234_5678_9ABC_DEF1u64;
        let mut next = || {
            rng ^= rng >> 12;
            rng ^= rng << 25;
            rng ^= rng >> 27;
            rng.wrapping_mul(0x2545_F491_4F6C_DD1D)
        };
        for step in 0..4_000 {
            let r = next();
            let x = (r % 80) as i32 - 24; // spills into never-loaded neighbours
            let z = ((r >> 8) % 80) as i32 - 24;
            let y = ((r >> 16) % 110) as i32;
            let block = if (r >> 28) % 3 == 0 { AIR } else { 1 + ((r >> 32) % 30) as u16 };
            if (r >> 40) % 4 == 0 {
                w.place_player_block(x, y, z, block);
            } else {
                w.set_block(x, y, z, block);
            }
            if step % 1_000 == 999 {
                assert_world_counts_exact(&w, &format!("random edits, step {step}"));
            }
        }
        assert_world_counts_exact(&w, "after random edits");
    }

    #[test]
    fn chunk_counts_stay_exact_through_load_from_bytes_and_decompression() {
        // The wire path a joiner takes (game_loop's chunk packet handler):
        // as_bytes -> LZ4 compress -> decompress -> from_bytes -> insert_chunk.
        let bg = crate::biome::BiomeGenerator::new(7, crate::biome::Generator::V2);
        let mut src = World::new();
        src.generate_column(0, 0, &bg);
        src.set_block(4, 40, 4, crate::block::GLASS);
        let mut dst = World::new();
        for cy in 0..=MAX_CHUNK_Y {
            let Some(chunk) = src.get_chunk(0, cy, 0) else { continue };
            let wire = crate::protocol::compress_chunk(&chunk.wire_bytes());
            let raw = crate::protocol::decompress_chunk(&wire).expect("valid LZ4");
            let loaded = Chunk::from_wire_bytes(&raw).expect("valid chunk bytes");
            assert_eq!(loaded.non_air_count(), chunk.non_air_count(), "cy {cy}");
            dst.insert_chunk(0, cy, 0, loaded);
        }
        assert_world_counts_exact(&dst, "decompressed + loaded");
        assert!(dst.is_column_present_at(4, 4));
        // An edit on top of a loaded chunk keeps the count exact.
        dst.set_block(4, 40, 4, AIR);
        dst.set_block(5, 41, 5, crate::block::STONE);
        assert_world_counts_exact(&dst, "edit after load");
    }

    #[test]
    fn chunk_counts_and_presence_stay_exact_through_eviction_and_restore() {
        let mut w = evicted_world();
        assert_world_counts_exact(&w, "evicted");
        assert!(!w.is_column_present_at(4, 4), "an evicted column is absent from the sims");
        // Write-through into the evicted store keeps ITS counts exact too.
        w.set_block(5, 40, 5, crate::block::STONE);
        w.set_block(4, 40, 4, AIR);
        w.place_player_block(5, 90, 5, crate::block::GLASS); // an absent cy, created in the store
        assert_world_counts_exact(&w, "write-through to evicted");
        assert!(w.restore_column(0, 0));
        assert_world_counts_exact(&w, "restored");
        assert!(w.is_column_present_at(4, 4), "a restored column is present again");
        // Evict again: drop-vs-keep, then a never-persisted column is dropped.
        assert!(w.evict_column(0, 0));
        assert!(!w.is_column_present_at(4, 4));
        assert_world_counts_exact(&w, "re-evicted");
        w.clear();
        assert!(!w.is_column_present_at(4, 4));
        assert_world_counts_exact(&w, "cleared");
    }
}
