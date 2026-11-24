//! Tier 3 S6a (decision 6) — where a plaque's Plan is looked up: its binding in the world's keep, and
//! nothing else. There is no fallback: a lineage row holds no cells and no marker, so it cannot identify a
//! body.
//!
//! This step holds the lookup only. Taking a copy (`take_local`: reach, room, price, payment) is S6a step
//! F3, which adds the remaining refusals.
// The plaque window that calls this lands in S6a step F3.
#![cfg_attr(not(test), allow(dead_code))]

use crate::plan::PlanData;
use crate::world::World;

/// Why a copy cannot be had. (Step F3 adds the others of decision 9.)
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CopyRefusal {
    /// No kept body for this plaque, or the kept one failed its checks when used.
    NotKept,
    /// A two-world `--no-lend` host: the keep sleeps.
    Asleep,
}

impl CopyRefusal {
    /// What the player is told.
    pub fn words(self) -> &'static str {
        match self {
            CopyRefusal::NotKept => "This Plan was not kept here.",
            CopyRefusal::Asleep => "Copies are not taken while hosting with --no-lend.",
        }
    }
}

/// Decision 6 — the body bound to the plaque at `cell`, inflated and checked (decision 2): it must inflate
/// within 1 MiB with nothing after its stream, decode with no bytes left over, hash to its marker and be
/// keepable (sound and an award). A body that fails is dropped with every binding that names it, so a body
/// spoiled by hand never reaches a player as a Plan.
pub fn body_for(world: &mut World, cell: (i32, i32, i32)) -> Result<PlanData, CopyRefusal> {
    match world.plan_keep.role() {
        crate::plan_keep::KeepRole::Keeps => {}
        crate::plan_keep::KeepRole::Asleep => return Err(CopyRefusal::Asleep),
        crate::plan_keep::KeepRole::Off => return Err(CopyRefusal::NotKept),
    }
    let Some(binding) = world.plan_keep.binding(cell) else { return Err(CopyRefusal::NotKept) };
    let body = world.plan_keep.stored(&binding.marker).and_then(|blob| checked(blob, binding.marker));
    match body {
        Some(body) => Ok(body),
        None => {
            world.plan_keep.drop_body(&binding.marker);
            Err(CopyRefusal::NotKept)
        }
    }
}

/// A stored blob as the Plan it must be, or `None`. The one check of a kept body: at use here, and at the
/// export funnel (`plan_keep_save::rewrite_for_export`).
pub(crate) fn checked(blob: &[u8], marker: [u8; 32]) -> Option<PlanData> {
    use bincode::Options;
    let max = crate::plan_wash::MAX_KEEPABLE_BYTES;
    let payload = crate::plan_keep::inflate_bounded(blob, max)?;
    let body: PlanData = bincode::DefaultOptions::new()
        .with_fixint_encoding()
        .with_limit(max)
        .reject_trailing_bytes()
        .deserialize(&payload)
        .ok()?;
    (body.marker.is_none()
        && crate::plan::marker(&body) == marker
        && crate::plan_wash::is_keepable(&body, crate::plan_wash::blocks()))
    .then_some(body)
}
