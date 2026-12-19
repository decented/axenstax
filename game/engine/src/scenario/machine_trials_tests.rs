//! The machine trials (Trials audit P1-8): the two machine events, `PlanBuilt` and
//! `WorksOutput`, and the five trials that use them or the wind turbine. The world
//! side (an arena built, a real mill beat, a real build) is in
//! `test_integration/trials_machines.rs` and the GPU harness.
use super::*;

const TOKENS: [&str; 5] = ["stand-back", "mill-yard", "stone-mill", "bloomery", "wind-turbine"];

fn play(token: &str, events: &[ChallengeEvent]) -> ScenarioState {
    let mut s = ScenarioState::new(named_builtin_def(token).unwrap());
    for ev in events {
        assert!(!s.is_ended(), "{token} ended before {ev:?}");
        s.on_event(*ev);
    }
    s
}

fn works(kind: WorksMachine) -> ChallengeEvent {
    ChallengeEvent::WorksOutput { kind }
}

fn placed(id: crate::block::BlockId) -> ChallengeEvent {
    ChallengeEvent::PlaceBlock { block: Some(id) }
}

#[test]
fn the_machine_events_read_and_write_their_json() {
    let plan: ChallengeEvent = serde_json::from_str("\"PlanBuilt\"").unwrap();
    assert_eq!(plan, ChallengeEvent::PlanBuilt);
    for (name, kind) in [
        ("Sawmill", WorksMachine::Sawmill),
        ("StoneMill", WorksMachine::StoneMill),
        ("Bloomery", WorksMachine::Bloomery),
    ] {
        let json = format!("{{\"WorksOutput\":{{\"kind\":\"{name}\"}}}}");
        let ev: ChallengeEvent = serde_json::from_str(&json).unwrap();
        assert_eq!(ev, works(kind));
        assert_eq!(serde_json::to_string(&ev).unwrap(), json);
    }
    assert!(serde_json::from_str::<ChallengeEvent>("{\"WorksOutput\":{\"kind\":\"GasWorks\"}}").is_err());
    assert!(serde_json::from_str::<ChallengeEvent>("{\"WorksOutput\":{}}").is_err(), "the kind is required");
}

#[test]
fn works_output_counts_only_the_machine_it_names() {
    use WorksMachine::*;
    for want in [Sawmill, StoneMill, Bloomery] {
        for got in [Sawmill, StoneMill, Bloomery] {
            assert_eq!(works(want).matches(&works(got)), want == got, "{want:?} vs {got:?}");
        }
        assert!(!works(want).matches(&ChallengeEvent::PlanBuilt));
    }
}

#[test]
fn a_works_kind_maps_to_its_machine_and_the_gas_works_to_none() {
    use crate::places::works::{BLOOMERY_KIND, GAS_WORKS_KIND, SAWMILL_KIND, STONE_MILL_KIND};
    assert_eq!(WorksMachine::from_kind(SAWMILL_KIND), Some(WorksMachine::Sawmill));
    assert_eq!(WorksMachine::from_kind(STONE_MILL_KIND), Some(WorksMachine::StoneMill));
    assert_eq!(WorksMachine::from_kind(BLOOMERY_KIND), Some(WorksMachine::Bloomery));
    assert_eq!(WorksMachine::from_kind(GAS_WORKS_KIND), None, "a Gas Works makes no item");
    assert_eq!(WorksMachine::from_kind(200), None);
}

#[test]
fn each_machine_event_has_its_own_task_words() {
    assert_eq!(event_task_label(&ChallengeEvent::PlanBuilt, 1), "Let the Plan build itself");
    assert!(event_task_label(&works(WorksMachine::Sawmill), 1).contains("Sawmill"));
    assert!(event_task_label(&works(WorksMachine::StoneMill), 3).contains("3 cobblestone"));
    assert!(event_task_label(&works(WorksMachine::Bloomery), 1).contains("iron"));
}

#[test]
fn stand_back_ends_on_a_finished_auto_build_and_not_on_a_guided_one() {
    assert!(!play("stand-back", &[ChallengeEvent::CompleteBuildGuide]).is_ended(), "build-along is Follow the Plan");
    assert!(play("stand-back", &[ChallengeEvent::PlanBuilt]).is_ended());
    let def = named_builtin_def("stand-back").unwrap();
    assert!(def.kit.iter().any(|k| k.name == "hut_plan"));
    // Follow the Plan stays the build-along trial.
    assert!(!play("follow-the-plan", &[ChallengeEvent::PlanBuilt]).is_ended());
}

#[test]
fn the_mill_yard_wants_its_sawmill_and_the_sawmills_planks() {
    let saw = placed(crate::block::SAWMILL);
    assert!(!play("mill-yard", &[works(WorksMachine::Sawmill)]).is_ended(), "the mill is placed first");
    assert!(!play("mill-yard", &[saw, works(WorksMachine::StoneMill)]).is_ended(), "cobblestone is not planks");
    assert!(play("mill-yard", &[saw, works(WorksMachine::Sawmill)]).is_ended());
}

#[test]
fn the_stone_mill_ends_after_three_cobblestones() {
    let mill = placed(crate::block::STONE_MILL);
    let cobble = works(WorksMachine::StoneMill);
    assert!(!play("stone-mill", &[mill, cobble, cobble]).is_ended());
    assert!(play("stone-mill", &[mill, cobble, cobble, cobble]).is_ended());
}

#[test]
fn the_bloomery_ends_on_its_ingot_after_both_machines_go_down() {
    let mill = placed(crate::block::STONE_MILL);
    let bloomery = placed(crate::block::BLOOMERY);
    let iron = works(WorksMachine::Bloomery);
    assert!(!play("bloomery", &[bloomery, iron]).is_ended(), "the Stone Mill comes first");
    assert!(!play("bloomery", &[mill, bloomery, works(WorksMachine::StoneMill)]).is_ended());
    assert!(play("bloomery", &[mill, bloomery, iron]).is_ended());
    let def = named_builtin_def("bloomery").unwrap();
    assert!(def.kit.iter().any(|k| k.name == "coal"), "the Bloomery's fuel comes in the kit");
}

#[test]
fn catch_the_wind_needs_the_turbine_turning_then_a_lit_lamp() {
    let turbine = placed(crate::block::WINDMILL);
    let turned = ChallengeEvent::SourceTurned { kind: TurningSource::Windmill };
    assert!(!play("wind-turbine", &[turbine, ChallengeEvent::PowerDevice]).is_ended(), "a lamp lit another way is not enough");
    assert!(!play("wind-turbine", &[turbine, ChallengeEvent::SourceTurned { kind: TurningSource::WaterWheel }, ChallengeEvent::PowerDevice]).is_ended());
    assert!(play("wind-turbine", &[turbine, turned, ChallengeEvent::PowerDevice]).is_ended());
    let def = named_builtin_def("wind-turbine").unwrap();
    assert_eq!(def.weather_lock.as_deref(), Some("clear"), "no storm to help: the height is the lesson");
}

#[test]
fn the_wind_trial_says_wind_turbine_and_never_windmill() {
    let display = named_builtin_def("wind-turbine").unwrap().display_name;
    let (tag, how) = challenge_help("wind-turbine");
    let (intro, hint) = trial_satoshi("wind-turbine");
    let (t_intro, t_hint) = trial_satoshi_touch("wind-turbine");
    let hint_line = named_builtin_def("wind-turbine").unwrap().unlock.unwrap().hint;
    let mut text = vec![display, tag.into(), how.into(), intro.into(), hint.into(), t_intro.into(), t_hint.into(), hint_line];
    text.extend(trial_task_labels("wind-turbine").iter().map(|s| s.to_string()));
    let all = text.join("\n").to_lowercase();
    assert!(all.contains("wind turbine"));
    assert!(!all.contains("windmill") && !all.contains("wind mill"), "{all}");
}

#[test]
fn the_machine_trials_keep_to_the_hard_lines() {
    for token in TOKENS {
        let def = named_builtin_def(token).unwrap();
        assert!(def.world_type.is_some(), "{token} names its ground");
        assert!(def.unlock.as_ref().is_some_and(|u| !u.after.is_empty()), "{token} appears after a trial a child has done");
        let (tag, how) = challenge_help(token);
        let (intro, hint) = trial_satoshi(token);
        let (t_intro, t_hint) = trial_satoshi_touch(token);
        let text = [def.display_name.as_str(), tag, how, intro, hint, t_intro, t_hint].join("\n").to_lowercase();
        let hits = crate::copy_lint::banned_in(&text, &["safe", "score", "rank", "points", "leaderboard"]);
        assert!(hits.is_empty(), "{token}: {hits:?}");
        assert!(intro.chars().count() <= 140 && t_intro.chars().count() <= 140, "{token}");
    }
}

/// One power batch can turn the turbine and light the lamp together (the
/// cable was wired first). The trial still ends: the turn is heard first.
#[test]
fn a_turbine_and_lamp_in_one_power_batch_finish_the_wind_trials() {
    use crate::protocol::BlockChange;
    let lamp = BlockChange { x: 0, y: 70, z: 0, new_block: crate::block::ELECTRIC_LAMP_LIT, meta: 0 };
    let turning = BlockChange { x: 0, y: 90, z: 4, new_block: crate::block::WINDMILL_TURNING, meta: 0 };
    let batch = super::power_challenge_events(&[lamp, turning]);
    let turbine = placed(crate::block::WINDMILL);
    let turned = ChallengeEvent::SourceTurned { kind: TurningSource::Windmill };
    // The order the batch used to be heard in drops the lamp: the trial waits on.
    assert!(!play("wind-turbine", &[turbine, ChallengeEvent::PowerDevice, turned]).is_ended());
    let mut events = vec![turbine];
    events.extend(batch.iter().copied());
    assert!(play("wind-turbine", &events).is_ended(), "Catch the Wind: {batch:?}");
    assert!(play("generator", &events).is_ended(), "Power Plant's turbine way: {batch:?}");
}
