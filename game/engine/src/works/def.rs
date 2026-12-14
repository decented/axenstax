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
    /// W15: begun only in a world that stays on without its owner, on a Keep or a dedicated server (the Library).
    #[serde(default)]
    pub needs_always_on: bool,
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

/// A gift (Spec W §3.7). Each kind reads its own numbers; the others stay 0.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct GiftDef {
    pub kind: GiftKind,
    /// `QuietNights`: how many chunks past the place's edge the quiet nights reach.
    #[serde(default)]
    pub extra_chunks: u8,
    /// `QuietNights`: how far off the lamp's beam is seen, in blocks.
    #[serde(default)]
    pub beam_blocks: u16,
    /// `Junction` (Tier 3 S12b): how many working Gate arches the place may hold past the world's one line.
    #[serde(default)]
    pub extra_arches: u8,
    /// `Irrigation`: Chebyshev distance between the two place centres, in chunks.
    #[serde(default)]
    pub reach_chunks: u8,
    /// `Shelf`: how many drawings the shelf holds (`works::library`).
    #[serde(default)]
    pub drawings: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum GiftKind {
    /// Quiet nights reach further (the Lighthouse).
    QuietNights,
    /// The place becomes a junction: more working Gate arches (the Station, Tier 3 S12b, `gates::working_arches`).
    Junction,
    /// Other settlements need less Food (the Aqueduct).
    Irrigation,
    /// A shelf for the drawings people leave (the Library, `works::library::standing`).
    Shelf,
}

/// The bundled Work definitions: `(file name, JSON)`.
pub const WORK_SOURCES: &[(&str, &str)] = &[
    ("lighthouse", include_str!("../../assets/works/lighthouse.json")),
    ("station", include_str!("../../assets/works/station.json")),
    ("library", include_str!("../../assets/works/library.json")),
    ("aqueduct", include_str!("../../assets/works/aqueduct.json")),
];

/// The bundled stage Plans: `(name, JSON)`, the `plan_registry::BundledPlan` form. Never in the village
/// registry.
pub const STAGE_PLAN_SOURCES: &[(&str, &str)] = &[
    ("lighthouse_footing", include_str!("../../assets/works/lighthouse_footing.plan.json")),
    ("lighthouse_tower", include_str!("../../assets/works/lighthouse_tower.plan.json")),
    ("lighthouse_lamp", include_str!("../../assets/works/lighthouse_lamp.plan.json")),
    ("station_hall", include_str!("../../assets/works/station_hall.plan.json")),
    ("station_tower", include_str!("../../assets/works/station_tower.plan.json")),
    ("station_clock", include_str!("../../assets/works/station_clock.plan.json")),
    ("library_room", include_str!("../../assets/works/library_room.plan.json")),
    ("library_roof", include_str!("../../assets/works/library_roof.plan.json")),
    ("library_lantern", include_str!("../../assets/works/library_lantern.plan.json")),
    ("aqueduct_footings", include_str!("../../assets/works/aqueduct_footings.plan.json")),
    ("aqueduct_arcade", include_str!("../../assets/works/aqueduct_arcade.plan.json")),
    ("aqueduct_channel", include_str!("../../assets/works/aqueduct_channel.plan.json")),
];

/// The Lighthouse's id (Spec W §3.7).
pub const LIGHTHOUSE: u8 = 1;
/// The Station's id (Spec W §3.7, Tier 3 S12b): its gift makes its place a junction of Gate lines.
pub const STATION: u8 = 2;
/// The Library (Spec W §3.7a): its gift is a shelf for drawings. Begun only in a world that stays on when
/// its owner is away.
pub const LIBRARY: u8 = 3;
/// The Aqueduct helps neighbouring places to grow.
pub const AQUEDUCT: u8 = 4;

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

/// Tier 3 S9-7 carry-in — the box, relative to the stone, of every cell a Work of this definition writes or reads
/// as its own: the stone, each stage Plan's volume and its build anchor (one below the Plan), the sockets, the lamp,
/// the plaque, and the site square (the footprint and the garden ring round it, every layer of the box).
/// `([min x, y, z], [max x, y, z])`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Reach {
    pub min: [i32; 3],
    pub max: [i32; 3],
}

fn reach_of(def: &WorkDef) -> Reach {
    let mut r = Reach { min: [0; 3], max: [0; 3] };
    let mut take = |c: [i32; 3]| {
        for (i, at) in c.into_iter().enumerate() {
            r.min[i] = r.min[i].min(at);
            r.max[i] = r.max[i].max(at);
        }
    };
    let cell = |c: &WorkCell| [i32::from(c[0]), i32::from(c[1]), i32::from(c[2])];
    take(cell(&def.lamp));
    take(cell(&def.plaque));
    let (hx, hz, ring) = (i32::from(def.footprint[0]) / 2, i32::from(def.footprint[1]) / 2, i32::from(def.site.clear_radius));
    take([-hx - ring, 0, -hz - ring]);
    take([hx + ring, 0, hz + ring]);
    for stage in &def.stages {
        let o = cell(&stage.offset);
        if let Some(plan) = stage.plan.as_deref().and_then(stage_plan) {
            take([o[0], o[1] - 1, o[2]]);
            take([o[0] + i32::from(plan.width) - 1, o[1] + i32::from(plan.height) - 1, o[2] + i32::from(plan.depth) - 1]);
        }
        for step in &stage.steps {
            if let StepDef::Keystones { sockets, .. } = step {
                for s in sockets {
                    take(cell(s));
                }
            }
        }
    }
    r
}

static REACHES: LazyLock<Vec<(u8, Reach)>> = LazyLock::new(|| WORKS.iter().map(|w| (w.id, reach_of(w))).collect());

/// The [`Reach`] of the bundled Work with this id.
pub fn reach(id: u8) -> Option<Reach> {
    REACHES.iter().find(|(i, _)| *i == id).map(|(_, r)| *r)
}

/// Does every cell of a Work `id` whose stone is at `stone` lie inside the world: its layers within the world's
/// height and its columns within `i32` (no sum overflows)? `false` for an unknown Work.
pub fn fits_world(id: u8, stone: (i32, i32, i32)) -> bool {
    let Some(r) = reach(id) else { return false };
    let s = [i64::from(stone.0), i64::from(stone.1), i64::from(stone.2)];
    let low = [i64::from(i32::MIN), 0, i64::from(i32::MIN)];
    let high = [i64::from(i32::MAX), i64::from(crate::world::WORLD_HEIGHT) - 1, i64::from(i32::MAX)];
    (0..3).all(|i| s[i] + i64::from(r.min[i]) >= low[i] && s[i] + i64::from(r.max[i]) <= high[i])
}

/// A bundled stage Plan by name. Each is parsed once: a stone's window reads its stage's price every time it opens.
pub fn stage_plan(name: &str) -> Option<crate::plan::PlanData> {
    static PLANS: LazyLock<Vec<(&str, Option<crate::plan::PlanData>)>> = LazyLock::new(|| {
        STAGE_PLAN_SOURCES
            .iter()
            .map(|(n, json)| (*n, serde_json::from_str::<crate::plan_registry::BundledPlan>(json).ok().map(|b| b.plan)))
            .collect()
    });
    PLANS.iter().find(|(n, _)| *n == name)?.1.clone()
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
