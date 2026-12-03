//! Tier 3 S9-1 — the Great Work definitions (Spec W §3.2) and their stage Plans.
//!
//! One JSON file per Work under `assets/works/`, and one bundled Plan file per stage that has a Plan, in the
//! same `{"plan": .., "category": ..}` form as `assets/registered_plans/` (`plan_registry::BundledPlan`), but in
//! a list of their own ([`STAGE_PLAN_SOURCES`]) so village procgen never samples a Work stage. The Lighthouse's
//! stage Plans are made by `works::lighthouse_gen` (a committed `#[ignore]` generator test) and pinned by
//! `the_lighthouse_plans_match_their_generator`.
//!
//! Parsing is tolerant at run time (a field this build does not know is dropped), as `ScenarioDef` is; the
//! strictness is `test_integration::works_lint`, over the bundled files only. Work cells (sockets, the lamp,
//! the plaque) and stage offsets are relative to the Foundation Stone's cell: x and z across the footprint,
//! y up from the stone's own layer.

use serde::{Deserialize, Serialize};
use std::sync::LazyLock;

/// A cell relative to the Foundation Stone: `[dx, dy, dz]`.
pub type WorkCell = [i16; 3];

/// The most Keystone sockets a Keystones step may mark (Spec W §3.4; the plan's §S9-2 caps the socket table at
/// this).
pub const MAX_SOCKETS: usize = 8;
/// The most hands a Raise step may ask (Spec W §3.5).
pub const MAX_HANDS: u8 = 8;
/// The largest side of a stage Plan, the Plan system's built limit (`plan::MAX_FOOTPRINT`, `plan::MAX_HEIGHT`).
pub const MAX_STAGE_SIDE: u8 = 32;

/// One Great Work's definition (Spec W §3.2). `id` is append-only.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WorkDef {
    pub id: u8,
    pub name: String,
    /// The place stage a Work is begun at (Spec W §3.3: Town).
    pub needs_stage: NeedsStage,
    pub site: SiteDef,
    /// The footprint `[x, z]`, centred on the Foundation Stone.
    pub footprint: [u8; 2],
    /// How many layers the Work stands, from the stone's own layer up.
    pub height: u8,
    pub stages: Vec<StageDef>,
    /// Where the lamp is set when the Work is raised (S9-7). AIR in every stage Plan; not a Build cell.
    pub lamp: WorkCell,
    /// Where the Work Plaque is written when the Work is raised (S9-7). AIR in every stage Plan.
    pub plaque: WorkCell,
    /// The gift of a lesser Work (Spec W §3.5); `works_lint` fails a Work without it.
    #[serde(default)]
    pub gift_lesser: Option<GiftDef>,
    /// The gift of a full Work; `works_lint` fails a Work without it.
    #[serde(default)]
    pub gift_full: Option<GiftDef>,
}

/// The place stage a Work needs. Only Town is used.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum NeedsStage {
    Town,
}

/// The site rule (Spec W §3.3), checked by S9-3's `works::site`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SiteDef {
    pub kind: SiteKind,
    /// The stone's layer at least this far above sea level.
    pub min_height_above_sea: u8,
    /// The ring round the footprint that must be clear, in columns.
    pub clear_radius: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SiteKind {
    HighGround,
}

/// One stage: an optional bundled Plan stacked at `offset`, and its steps in order.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StageDef {
    pub name: String,
    /// The stage Plan's name in [`STAGE_PLAN_SOURCES`]; `None` for a stage with no Build step (the garden).
    #[serde(default)]
    pub plan: Option<String>,
    /// Where the stage Plan's `(0, 0, 0)` cell stands, relative to the stone.
    #[serde(default)]
    pub offset: WorkCell,
    pub steps: Vec<StepDef>,
}

/// The four kinds of step (Spec W §3.4).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind")]
pub enum StepDef {
    /// The stage's Plan stands, cell for cell.
    Build,
    /// `count` Keystones set in `sockets`, each by a different person (S9-5).
    Keystones { count: u8, sockets: Vec<WorkCell> },
    /// At least `kinds` living kinds over at least `cells` ring columns, grown since the step began (S9-6).
    Grown { kinds: u8, cells: u16 },
    /// `hands` different people holding Use on the lamp in one window (S9-7).
    Raise { hands: u8 },
}

/// A gift (Spec W §3.7).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct GiftDef {
    pub kind: GiftKind,
    /// How many chunks past the place's edge the quiet nights reach.
    pub extra_chunks: u8,
    /// How far off the lamp's beam is seen, in blocks.
    pub beam_blocks: u16,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum GiftKind {
    /// Quiet nights reach further (the Lighthouse).
    QuietNights,
}

/// The bundled Work definitions: `(file name, JSON)`.
pub const WORK_SOURCES: &[(&str, &str)] = &[("lighthouse", include_str!("../../assets/works/lighthouse.json"))];

/// The bundled stage Plans: `(name, JSON)`, the `plan_registry::BundledPlan` form. Never in the village
/// registry.
pub const STAGE_PLAN_SOURCES: &[(&str, &str)] = &[
    ("lighthouse_footing", include_str!("../../assets/works/lighthouse_footing.plan.json")),
    ("lighthouse_tower", include_str!("../../assets/works/lighthouse_tower.plan.json")),
    ("lighthouse_lamp", include_str!("../../assets/works/lighthouse_lamp.plan.json")),
];

/// The Lighthouse's id (Spec W §3.7). Ids 2 to 4 are reserved (the Station, the Library, the Aqueduct).
pub const LIGHTHOUSE: u8 = 1;

static WORKS: LazyLock<Vec<WorkDef>> = LazyLock::new(|| {
    WORK_SOURCES
        .iter()
        .filter_map(|(name, json)| match serde_json::from_str::<WorkDef>(json) {
            Ok(def) => Some(def),
            Err(e) => {
                log::warn!("works: the bundled definition '{name}' does not parse: {e}");
                None
            }
        })
        .collect()
});

/// Every bundled Work definition that parses, in file order.
pub fn bundled() -> &'static [WorkDef] {
    &WORKS
}

/// The bundled Work with this id.
pub fn work(id: u8) -> Option<&'static WorkDef> {
    WORKS.iter().find(|w| w.id == id)
}

/// A bundled stage Plan by name, parsed.
pub fn stage_plan(name: &str) -> Option<crate::plan::PlanData> {
    let (_, json) = STAGE_PLAN_SOURCES.iter().find(|(n, _)| *n == name)?;
    serde_json::from_str::<crate::plan_registry::BundledPlan>(json).ok().map(|b| b.plan)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_lighthouse_is_bundled_and_every_stage_plan_parses() {
        let w = work(LIGHTHOUSE).expect("the Lighthouse parses");
        assert_eq!(w.name, "The Lighthouse");
        for stage in &w.stages {
            if let Some(plan) = &stage.plan {
                assert!(stage_plan(plan).is_some(), "{plan}");
            }
        }
        assert!(stage_plan("small_house_oak_cottage").is_none(), "a village Plan is not a stage Plan");
        let villages = crate::plan_registry::PlanRegistry::load_bundled();
        for (name, _) in STAGE_PLAN_SOURCES {
            let plan = stage_plan(name).unwrap();
            let hash = crate::plan::content_hash(&plan);
            assert!(
                !villages.entries().iter().any(|e| crate::plan::content_hash(&e.plan) == hash),
                "{name}: a Work stage is never in the village registry"
            );
        }
    }
}
