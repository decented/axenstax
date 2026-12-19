//! The races moved to the current generator (course 2, then course 3 for the
//! moved Cross Country and Marathon starts): an older store's race
//! times and rival ghosts are dropped, never compared with the new course,
//! while its challenge progress stays; an old ghost file is refused.
use super::*;

fn ghost() -> GhostRecording {
    let mut g = GhostRecording::new();
    g.record(GhostFrame { pos: [0.0, 64.0, 0.0], yaw: 0.0, pitch: 0.0 });
    g
}

/// A store as an older build wrote it: no `race_course`, a best, a rival and
/// some progress.
const OLD_STORE: &str = r#"{
    "bests": {"sprint": {"ticks": 100, "ghost": {"frames": [{"pos": [0.0, 64.0, 0.0], "yaw": 0.0, "pitch": 0.0}]}}},
    "completed_challenges": ["Quarry Run"],
    "rivals": {"sprint": {"label": "Pal", "ticks": 90, "ghost": {"frames": []}}},
    "unlocked": ["dye"]
}"#;

#[test]
fn an_old_course_store_drops_its_race_times_and_ghosts_but_keeps_its_progress() {
    let store = TrialBests::from_json(OLD_STORE);
    assert!(store.best("sprint").is_none(), "an old-course time must not be compared with the new course");
    assert!(store.rivals.is_empty(), "an old-course rival ghost must not race the new course");
    assert!(store.is_challenge_done("Quarry Run"));
    assert!(store.unlocked.contains("dye"));
    assert_eq!(store.race_course, RaceCourse(RACE_COURSE));
    // Written back, it is a current store: a new best survives the next load.
    let mut store = store;
    assert!(store.submit("sprint", 500, ghost()), "the first run on the new course is a best");
    let back = TrialBests::from_json(&store.to_json());
    assert_eq!(back.best("sprint").map(|b| b.ticks), Some(500));
}

#[test]
fn merging_an_old_course_store_takes_its_progress_but_not_its_times() {
    let mut mine = TrialBests::default();
    assert!(mine.submit("sprint", 500, ghost()));
    let old: TrialBests = serde_json::from_str(OLD_STORE).expect("parses raw");
    assert_eq!(old.race_course, RaceCourse(1), "a store with no course is course 1");
    mine.merge(&old);
    assert_eq!(mine.best("sprint").map(|b| b.ticks), Some(500), "the faster OLD time must not win");
    assert!(mine.rivals.is_empty());
    assert!(mine.is_challenge_done("Quarry Run"));
}

#[test]
fn a_ghost_file_from_the_old_course_is_refused_in_words() {
    let f = GhostShareFile {
        version: 1,
        trial_id: "sprint".into(),
        trial_name: "The Sprint".into(),
        ticks: 1,
        author: None,
        ghost: ghost(),
    };
    let err = GhostShareFile::from_json(&f.to_json()).unwrap_err();
    assert!(err.contains("old course"), "{err}");
}

#[test]
fn every_race_has_its_own_pinned_seed_and_runs_from_the_spawn_column() {
    let mut seeds: Vec<u32> = CATALOG.iter().map(|d| d.seed).collect();
    seeds.sort_unstable();
    seeds.dedup();
    assert_eq!(seeds.len(), CATALOG.len(), "each race has its own course seed");
    for d in CATALOG {
        assert_eq!(race_scenario_def(d).arena_seed, Some(d.seed), "{}", d.id);
        let [sx, sz, fx, fz] = course_cells(d, (100, -40));
        assert_eq!([sx - 100, sz + 40, fx - 100, fz + 40], [d.start_xz[0], d.start_xz[1], d.finish_xz[0], d.finish_xz[1]]);
    }
}
