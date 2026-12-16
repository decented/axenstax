//! Tier 3 S6a (decision 1) — the washed copy of a Plan: what the world keeps behind a plaque
//! (`plan_keep`) and what a copy hands a player (`plan_copy`).
//!
//! [`washed`] keeps the design (the sizes, the cells in stored order, the kind) and every hash of its
//! lineage, and drops every piece of text a player typed: the title and each link's name become two words
//! drawn from a hash (`feast::two_words`), authors are emptied, licences and timestamps reset, and the copy is
//! never a Master. So `plan_builds::build_key(washed(p)) == build_key(p)`. A plaque copy's chain is then
//! rebuilt from design hashes (S11b, S11-03), and a build from it counts for the same design and for each
//! ancestor through the keep's original body (`plan_keep::counted_as`, ruling R12). A shipped Plan (bundled or built in) has its own awarded form,
//! [`award_shipped`], which keeps the name we gave it. An **award** is either ([`is_award`]); the keep takes
//! in awards only and gives out awards only.
//!
//! Pure functions over a `PlanData`: no clock, no randomness, no I/O; compiled for web and native alike.

use crate::block::BlockRegistry;
use crate::plan::{DerivationLink, DevelopState, PlanData, PlanLicense};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::sync::LazyLock;

/// The largest store encoding (bincode, `plan_store`'s) a kept body may have: 1 MiB. One bound, used at
/// admission, at binding, on load and at export (decision 1).
pub const MAX_KEEPABLE_BYTES: u64 = 1024 * 1024;

/// The largest size of a sound body on each axis (the capture limits, `plan::MAX_FOOTPRINT`, `MAX_HEIGHT`).
pub const MAX_AXIS: u8 = 32;

/// The domain string of [`design_hash`] (B §3.2).
const DESIGN_DOMAIN: &[u8] = b"AxeNStax/plan-design/v1";

/// The block registry the keep judges soundness against: the engine's own, built once. Block ids are fixed
/// at build time (`BlockRegistry::new`), so every registry a world holds answers the same.
pub fn blocks() -> &'static BlockRegistry {
    static REGISTRY: LazyLock<BlockRegistry> = LazyLock::new(BlockRegistry::new);
    &REGISTRY
}

/// B §3.2 — the design hash: `SHA-256("AxeNStax/plan-design/v1" || version || width || depth || height ||
/// cells)`, the blocks and the size and nothing a person typed. Byte layout: the domain string's 23 ASCII
/// bytes; `version`, `width`, `depth`, `height` one byte each; then every cell in stored order as five bytes,
/// `rx`, `ry`, `rz` and the block id as a little-endian `u16`. No length prefix: the four sizes are fixed
/// width and the cells run to the end. Repeated cells and their order count. From version 3
/// (`plan::META_PLAN_VERSION`) each cell is six bytes, its block state (`CapturedCell::meta`) after the block id;
/// a Plan of an earlier version hashes exactly as it always did.
pub fn design_hash(plan: &PlanData) -> [u8; 32] {
    let mut h = Sha256::new();
    h.update(DESIGN_DOMAIN);
    h.update([plan.version, plan.width, plan.depth, plan.height]);
    let with_state = plan.version >= crate::plan::META_PLAN_VERSION;
    for c in &plan.cells {
        h.update([c.rx, c.ry, c.rz]);
        h.update(c.block_id.to_le_bytes());
        if with_state {
            h.update([c.meta]);
        }
    }
    h.finalize().into()
}

/// The two words a hash names: the Feast lists, indexed by its first two bytes.
pub fn name_of(hash: &[u8; 32]) -> String {
    crate::feast::two_words(hash[0], hash[1])
}

/// A lineage link with nothing typed in it: two words from its own hash, no author, the default licence,
/// no timestamp.
fn washed_link(plan_hash: [u8; 32]) -> DerivationLink {
    DerivationLink {
        author_npub: String::new(),
        plan_name: name_of(&plan_hash),
        license: PlanLicense::default(),
        captured_at: 0,
        plan_hash,
    }
}

/// The two origins the engine writes: `"creative"` stays, anything else is `"survival"`.
fn washed_origin(authored_in: &str) -> String {
    if authored_in == "creative" { "creative" } else { "survival" }.to_string()
}

/// Decision 1 — the same design with no text a player typed (see the module doc). An empty chain gets one
/// self link holding the original's `content_hash`; otherwise no link is added, removed or reordered.
/// Idempotent. The original's layout and private marker are untouched.
pub fn washed(plan: &PlanData) -> PlanData {
    let mut chain: Vec<DerivationLink> = plan.derivation_chain.iter().map(|l| washed_link(l.plan_hash)).collect();
    if chain.is_empty() {
        chain.push(washed_link(crate::plan::content_hash(plan)));
    }
    PlanData {
        version: plan.version,
        name: name_of(&design_hash(plan)),
        author_npub: String::new(),
        license: PlanLicense::default(),
        derivation_chain: chain,
        is_master: false,
        width: plan.width,
        depth: plan.depth,
        height: plan.height,
        cells: plan.cells.clone(),
        authored_in: washed_origin(&plan.authored_in),
        develop_state: DevelopState::Developed,
        kind: plan.kind,
        // Tier 3 S11: the keep holds the design, not the credit. A plaque row carries the mark key of the Plan
        // it was built from (`ArchitectPlaqueData::mark`), so a kept body is never marked.
        mark: None,
        marker: None,
    }
}

/// Is `plan` its own wash?
pub fn is_washed(plan: &PlanData) -> bool {
    washed(plan) == *plan
}

/// Decision 1 — a shipped Plan's awarded form: the Plan with `is_master` false and nothing else changed, so
/// it keeps the name we gave it and is no Master. Used where the engine itself installs a shipped Plan's
/// plaque (a village), never for a player's build.
pub fn award_shipped(plan: &PlanData) -> PlanData {
    PlanData { is_master: false, ..plan.clone() }
}

/// Every shipped Plan as the engine holds it: the bundled registry's entries (with the synthetic self link
/// `load_bundled` gives them, which is what village generation installs) and the three built-in Plans the
/// Plan store resolves without a file.
pub fn shipped_plans() -> Vec<PlanData> {
    let mut out: Vec<PlanData> =
        crate::plan_registry::PlanRegistry::bundled().entries().iter().map(|e| e.plan.clone()).collect();
    out.extend(crate::plan_store::builtin_plans());
    out
}

/// The awarded shipped forms, built once: each one's marker to its deflated store encoding (what the keep
/// stores, `plan_keep`). A generation twin regenerates village columns often, so a village plaque's install
/// copies these bytes rather than encoding and deflating again.
pub(crate) fn shipped_awards() -> &'static BTreeMap<[u8; 32], Box<[u8]>> {
    static AWARDS: LazyLock<BTreeMap<[u8; 32], Box<[u8]>>> = LazyLock::new(|| {
        shipped_plans()
            .iter()
            .map(award_shipped)
            .map(|a| (crate::plan::marker(&a), crate::plan_keep::deflate(&crate::plan_keep::encode(&a))))
            .collect()
    });
    &AWARDS
}

/// Decision 1 — an award: a washed body or one of the awarded shipped forms.
pub fn is_award(plan: &PlanData) -> bool {
    is_washed(plan) || (plan.marker.is_none() && shipped_awards().contains_key(&crate::plan::marker(plan)))
}

/// Decision 1 — sound: width, depth and height 1 to 32, at least one cell, every cell inside the sizes,
/// every block id known to the registry and none of them Air, and no marker (a body, not a stand-in).
/// Repeated positions are allowed (two shipped Plans have them and stamp in order). Every cell's block state is
/// what a capture keeps (`plan_meta::kept`: no running state) and a state its block can stand in
/// (`plan_meta::is_valid_state`: no facing code past the six faces, a door or stair facing a side), and only a
/// Plan of version 3 or later has any.
pub fn is_sound(plan: &PlanData, registry: &BlockRegistry) -> bool {
    let axis = |n: u8| (1..=MAX_AXIS).contains(&n);
    let stated = plan.version >= crate::plan::META_PLAN_VERSION;
    plan.marker.is_none()
        && plan.cells.iter().all(|c| c.meta == if stated { crate::plan_meta::kept(c.block_id, c.meta) } else { 0 })
        && plan.cells.iter().all(|c| crate::plan_meta::is_valid_state(c.block_id, c.meta))
        && axis(plan.width)
        && axis(plan.depth)
        && axis(plan.height)
        && !plan.cells.is_empty()
        && plan.cells.iter().all(|c| {
            c.rx < plan.width
                && c.ry < plan.height
                && c.rz < plan.depth
                && c.block_id != crate::block::AIR
                && registry.is_known(c.block_id)
        })
}

/// Whether a construction anchor read from a save may keep its Plan (the 2026-12 security review, E1
/// section 4): sound, no larger than the keep's cap, and no more cells than its volume holds. Every Plan the
/// game starts a build from passes (a capture is at most 32 a side; a Plan file, a schematic and a copy are
/// checked sound), so only a hand-made or handed-over anchor whose Plan would make every tick scan and sort
/// millions of cells fails it, and is dropped at intake.
pub fn anchor_plan_is_sound(plan: &PlanData, registry: &BlockRegistry) -> bool {
    let volume = usize::from(plan.width) * usize::from(plan.depth) * usize::from(plan.height);
    plan.cells.len() <= volume && is_sound(plan, registry) && encoded_len(plan) <= MAX_KEEPABLE_BYTES
}

/// The length of `plan`'s store encoding (bincode, as `plan_store` writes it).
pub fn encoded_len(plan: &PlanData) -> u64 {
    bincode::serialized_size(plan).unwrap_or(u64::MAX)
}

/// Decision 1 — keepable: sound, an award, and a store encoding of at most [`MAX_KEEPABLE_BYTES`].
pub fn is_keepable(plan: &PlanData, registry: &BlockRegistry) -> bool {
    is_sound(plan, registry) && encoded_len(plan) <= MAX_KEEPABLE_BYTES && is_award(plan)
}

// ── Chain links (Tier 3 S11 T3, T4; moved here from `plan_file` for S11b, S11-03) ──

/// The domain of a rebuilt chain link's hash (T3).
pub(crate) const LINK_DOMAIN: &[u8] = b"AxeNStax/plan-file-link/v1";

/// One generation of a Plan's lineage: the design hash its mark signed and that mark, or `None` (unmarked, or
/// a mark that did not check out).
pub type Ancestor = Option<(crate::plan_tables::DesignHash, crate::plan_mark::Mark)>;

/// T3, ruling R-H3a-1 — a rebuilt link's hash wherever its design hash is known (the ancestor's, where its
/// (design hash, mark) is carried, and the Plan's own link's): `SHA-256("AxeNStax/plan-file-link/v1" || design
/// hash)`. So a parent's own link and a derivative's link to it meet, in any world both arrive in.
pub fn link_hash(design: &crate::plan_tables::DesignHash) -> [u8; 32] {
    let mut h = Sha256::new();
    h.update(LINK_DOMAIN);
    h.update(design);
    h.finalize().into()
}

/// T3 — a rebuilt earlier link's hash where no pair is carried: `SHA-256("AxeNStax/plan-file-link/v1" || child's
/// design hash || link index as a little-endian u32)`.
pub fn unpaired_link_hash(child: &crate::plan_tables::DesignHash, index: u32) -> [u8; 32] {
    let mut h = Sha256::new();
    h.update(LINK_DOMAIN);
    h.update(child);
    h.update(index.to_le_bytes());
    h.finalize().into()
}

/// T3, T4, ruling R-H3a-1 — give every link of `plan`'s chain a hash built from design hashes only. The Plan's
/// own (last) link is [`link_hash`] of its own design hash. The ancestors are in chain order, oldest first, and
/// stand for the links before it, aligned at the end (a carried list may have lost its oldest generations, or
/// name more than the chain does); an earlier link with no carried pair is [`unpaired_link_hash`]. An empty
/// chain gets one link, the Plan's own.
pub fn rebuild_chain(plan: &mut PlanData, ancestors: &[Ancestor]) {
    if plan.derivation_chain.is_empty() {
        plan.derivation_chain.push(DerivationLink {
            author_npub: String::new(),
            plan_name: String::new(),
            license: PlanLicense::default(),
            captured_at: 0,
            plan_hash: [0; 32],
        });
    }
    let child = design_hash(plan);
    let own = plan.derivation_chain.len() - 1;
    for (i, link) in plan.derivation_chain.iter_mut().enumerate() {
        // Ancestor `j` stands for link `i` when `own - i == ancestors.len() - j`.
        let pair = (i < own)
            .then(|| (ancestors.len() + i).checked_sub(own))
            .flatten()
            .and_then(|j| ancestors.get(j).copied().flatten());
        link.plan_hash = match pair {
            Some((design, _)) => link_hash(&design),
            None if i == own => link_hash(&child),
            None => unpaired_link_hash(&child, u32::try_from(i).unwrap_or(u32::MAX)),
        };
    }
}

#[cfg(test)]
mod tests;
