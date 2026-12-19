//! Trial-authoring guardrails (harness Task 1).
//!
//! `EXPLORER_CHALLENGES` + the onboarding arc were hand-audited and confirmed
//! correct — this module exists for the NEXT trial, likely authored by a
//! weak/cheap model. Every check here turns a silent-failure authoring
//! mistake (an objective that can never complete, an arena that can't
//! furnish its own targets, a stray "earn"/"sats" word) into a loud,
//! specific `cargo test` failure instead of a trial that ships broken.
//!
//! Each check is a PURE function `fn check_x(&[(&str, ScenarioDef)]) ->
//! Result<(), String>` with a thin `#[test]` wrapper — so a companion
//! "bites" test can hand it a known-bad fixture and assert it returns `Err`.
//! A lint that has never been proven to fail on bad input is not a
//! guardrail, so those negative tests are permanent, not scaffolding.

use crate::block::{self, BlockId};
use crate::breeding::{offspring_kind, pair_allowed};
use crate::commands::builtins::give::resolve_item;
use crate::mob::MobType;
use crate::trials_diorama::{CardArtDef, DioramaBlock};
use crate::scenario::{
    ArenaSetup, ChallengeEvent, Objective, PlaceArea, PlaceMeasure, ScenarioDef, ScenarioKind, ScenarioTuning,
    Scoring, trial_task_labels,
};
use std::collections::HashSet;

// ─────────────────────────────────────────────────────────────────────────
// Shared fixtures
// ─────────────────────────────────────────────────────────────────────────

/// Every bundled challenge, `(token, def)`, in the exact form `named_builtin_def`
/// resolves them by — the onboarding arc first (its own token), then every
/// `EXPLORER_CHALLENGES` entry. This is the corpus every check below runs over.
fn all_bundled_defs() -> Vec<(&'static str, ScenarioDef)> {
    let mut out = vec![(
        "onboarding",
        crate::scenario::load_scenario_def(crate::scenario::ONBOARDING_JSON)
            .expect("bundled onboarding.json must parse"),
    )];
    for (name, bytes) in crate::scenario::EXPLORER_CHALLENGES {
        out.push((
            name,
            crate::scenario::load_scenario_def(bytes)
                .unwrap_or_else(|e| panic!("bundled explorer challenge {name} must parse: {e}")),
        ));
    }
    out
}

/// Minimal `ScenarioDef` fixture for negative tests — a bare `Test`-kind def
/// wrapping whatever `objective`/`arena`/`kit` the test wants to poke at.
fn fixture_def(objective: Objective) -> ScenarioDef {
    ScenarioDef {
        kind: ScenarioKind::Test,
        display_name: "Fixture".to_string(),
        lock_creative: false,
        arena_mode: crate::scenario::ArenaMode::Reuse,
        kit: vec![],
        objective,
        scoring: Scoring::None,
        arena_seed: None,
        tuning: ScenarioTuning::default(),
        world_type: None,
        game_mode: None,
        time_lock: None,
        weather_lock: None,
        ground: None,
        water_depth: None,
        mobs_enabled: None,
        trial_race: None,
        card_art: None,
        unlock: None,
        arena: None,
    }
}

/// Every `ChallengeEvent`'s bare variant name — exhaustive match so a future
/// variant added to the enum forces a compile error HERE, prompting whoever
/// adds it to also teach this module (and the fired-event scan) about it.
fn event_variant_name(e: &ChallengeEvent) -> &'static str {
    match e {
        ChallengeEvent::BreakBlock { .. } => "BreakBlock",
        ChallengeEvent::PlaceBlock { .. } => "PlaceBlock",
        ChallengeEvent::CraftItem { .. } => "CraftItem",
        ChallengeEvent::CookAtCampfire => "CookAtCampfire",
        ChallengeEvent::TameMob => "TameMob",
        ChallengeEvent::VendorSale => "VendorSale",
        ChallengeEvent::ClaimPlot => "ClaimPlot",
        ChallengeEvent::GainMaterial { .. } => "GainMaterial",
        ChallengeEvent::KillMob => "KillMob",
        ChallengeEvent::EatFood => "EatFood",
        ChallengeEvent::HarvestCrop => "HarvestCrop",
        ChallengeEvent::SmeltItem => "SmeltItem",
        ChallengeEvent::CatchFish => "CatchFish",
        ChallengeEvent::RideEntity => "RideEntity",
        ChallengeEvent::PowerDevice => "PowerDevice",
        ChallengeEvent::UsePiston => "UsePiston",
        ChallengeEvent::Detonate => "Detonate",
        ChallengeEvent::UseBucket => "UseBucket",
        ChallengeEvent::ShearOrMilk => "ShearOrMilk",
        ChallengeEvent::BreedAnimals { .. } => "BreedAnimals",
        ChallengeEvent::SourceTurned { .. } => "SourceTurned",
        ChallengeEvent::CompleteBuildGuide => "CompleteBuildGuide",
        ChallengeEvent::SaveSkin => "SaveSkin",
        ChallengeEvent::SpawnRig => "SpawnRig",
        ChallengeEvent::PlaceWentGrey => "PlaceWentGrey",
        ChallengeEvent::HoldFeast => "HoldFeast",
        ChallengeEvent::ClaimCommons => "ClaimCommons",
        ChallengeEvent::PlanBuilt => "PlanBuilt",
        ChallengeEvent::WorksOutput { .. } => "WorksOutput",
        ChallengeEvent::StandOn { .. } => "StandOn",
        ChallengeEvent::GrappleHook => "GrappleHook",
        ChallengeEvent::FoundPlace => "FoundPlace",
        ChallengeEvent::PlaceCamp => "PlaceCamp",
    }
}

/// Collect every `Action` leaf's `(event, count)` directly under `obj` — one
/// level deep, matching the v1 objective-shape invariant that Sequence/
/// Checklist steps ARE Action leaves (nesting deeper is check 2's concern:
/// [`check_sequence_and_checklist_leaves_are_actions`] flags anything that
/// isn't, so this only needs to look at the immediate children).
fn collect_leaf_events(obj: &Objective) -> Vec<(&ChallengeEvent, u32)> {
    match obj {
        Objective::Action { event, count } => vec![(event, *count)],
        Objective::Sequence { steps } | Objective::Checklist { items: steps } => steps
            .iter()
            .filter_map(|s| match s {
                Objective::Action { event, count } => Some((event, *count)),
                _ => None,
            })
            .collect(),
        // Every route's leaves: each route must be completable on its own, so
        // the reachability and fired-event checks see all of them.
        Objective::AnyOf { routes } => routes.iter().flat_map(|r| collect_leaf_events(&r.objective)).collect(),
        Objective::Place { .. } | Objective::Timed { .. } | Objective::FirstSatori | Objective::FreeRoam => vec![],
    }
}

// ─────────────────────────────────────────────────────────────────────────
// Check 1 — every objective event is actually fired somewhere in gameplay
// ─────────────────────────────────────────────────────────────────────────

/// A future new fire-site living outside `game_loop.rs` needs its source
/// scanned here too — add another `include_str!` + `haystack.contains` pass.
fn check_events_fired_in_gameplay(defs: &[(&str, ScenarioDef)], game_loop_src: &str) -> Result<(), String> {
    for (token, def) in defs {
        // An unlock listening for an event gameplay never fires would leave
        // its trial hidden forever, so `unlock.on` is scanned too.
        let unlock_events = def.unlock.iter().flat_map(|u| u.on.iter());
        let leaf_events = collect_leaf_events(&def.objective).into_iter().map(|(e, _)| e);
        for event in leaf_events.chain(unlock_events) {
            let variant = event_variant_name(event);
            let needle = format!("ChallengeEvent::{variant}");
            if !game_loop_src.contains(&needle) {
                return Err(format!(
                    "{token}: objective references `{needle}`, but no fire/construct site for it \
                     was found in game_loop.rs — an objective listening for an event gameplay \
                     never fires can NEVER complete. Either wire up a `self.fire_challenge({needle} \
                     {{ .. }})` / `scenario.on_event({needle} {{ .. }})` call at the real gameplay \
                     action this represents, or fix the objective if the event kind was a typo. \
                     (If the fire site lives in a file other than game_loop.rs, scan that file too \
                     in `check_events_fired_in_gameplay`.)"
                ));
            }
        }
    }
    Ok(())
}

#[test]
fn every_objective_event_is_fired_in_gameplay() {
    let game_loop_src = concat!(
        include_str!("../game_loop.rs"),
        "\n",
        include_str!("../machine_client.rs"),
        "\n",
        // `PlanBuilt` and `WorksOutput` are counted outcomes the machine drain fires.
        include_str!("../sim_machines.rs"),
        "\n",
        // A power batch's `SourceTurned` and `PowerDevice`, in the order a trial hears them.
        include_str!("../scenario/power_events.rs"),
        "\n",
        // `StandOn` is judged and fired from the scenario's own look.
        include_str!("../scenario/stand_on.rs"),
        "\n",
        // `PlaceCamp` is fired from the Place trials' turn glue, after a Places step.
        include_str!("../place_trial/turn.rs"),
    );
    check_events_fired_in_gameplay(&all_bundled_defs(), game_loop_src)
        .unwrap_or_else(|e| panic!("{e}"));
}

#[test]
fn check_events_fired_in_gameplay_bites_on_a_never_fired_event() {
    // Prove it: a def referencing a real event, scanned against a haystack
    // that (deliberately) never mentions it must fail loudly, naming both
    // the offending trial and the missing fire site.
    let bad = vec![("bad-trial", fixture_def(Objective::Action { event: ChallengeEvent::KillMob, count: 1 }))];
    let err = check_events_fired_in_gameplay(&bad, "no challenge events are fired in this haystack")
        .expect_err("a never-fired event must be rejected");
    assert!(err.contains("bad-trial"), "error must name the offending trial: {err}");
    assert!(err.contains("ChallengeEvent::KillMob"), "error must name the missing event: {err}");
}

// ─────────────────────────────────────────────────────────────────────────
// Check 2 — Sequence/Checklist leaves must be Action (never complete otherwise)
// ─────────────────────────────────────────────────────────────────────────

/// The leaf rule for one (sub-)objective: every step of a `Sequence` or
/// `Checklist` is an `Action`. `where_` names the route for the message.
fn check_leaves_of(token: &str, where_: &str, obj: &Objective) -> Result<(), String> {
    let (kind, steps) = match obj {
        Objective::Sequence { steps } => ("Sequence", steps),
        Objective::Checklist { items } => ("Checklist", items),
        _ => return Ok(()),
    };
    for (i, step) in steps.iter().enumerate() {
        if !matches!(step, Objective::Action { .. } | Objective::Place { .. }) {
            return Err(format!(
                "{token}: {where_}{kind} step {i} is a nested {step:?}, not an `Action` or `Place` leaf. \
                 `ScenarioState::on_event` only recognises Action leaves (and the bloom probe \
                 only Place leaves) inside a {kind} — a nested Sequence/Checklist/Timed/AnyOf \
                 parses fine but can NEVER complete, silently stalling the trial forever. \
                 Flatten step {i} to a plain `Action {{ event: .., count: .. }}` or a `Place`."
            ));
        }
    }
    Ok(())
}

/// Every leaf inside a `Sequence`, a `Checklist` or an `AnyOf` route must be an
/// `Action`; an `AnyOf` is top level only (never nested in a route), and a
/// route is an `Action`, `Sequence` or `Checklist`.
fn check_sequence_and_checklist_leaves_are_actions(defs: &[(&str, ScenarioDef)]) -> Result<(), String> {
    for (token, def) in defs {
        if let Objective::AnyOf { routes } = &def.objective {
            if routes.is_empty() {
                return Err(format!("{token}: an AnyOf with no routes can never complete."));
            }
            for (r, route) in routes.iter().enumerate() {
                let where_ = format!("AnyOf route {r} (\"{}\") ", route.name);
                if !matches!(
                    route.objective,
                    Objective::Action { .. }
                        | Objective::Place { .. }
                        | Objective::Sequence { .. }
                        | Objective::Checklist { .. }
                ) {
                    return Err(format!(
                        "{token}: {where_}is a {:?}. A route must be an `Action` or a `Place`, or a \
                         `Sequence` / `Checklist` of them — an AnyOf is top level only (never nested), \
                         and Timed/FirstSatori/FreeRoam never complete through events.",
                        route.objective
                    ));
                }
                check_leaves_of(token, &where_, &route.objective)?;
            }
            continue;
        }
        check_leaves_of(token, "", &def.objective)?;
    }
    Ok(())
}

#[test]
fn sequence_and_checklist_leaves_are_actions() {
    check_sequence_and_checklist_leaves_are_actions(&all_bundled_defs())
        .unwrap_or_else(|e| panic!("{e}"));
}

#[test]
fn check_leaves_are_actions_bites_on_a_nested_sequence() {
    let bad = vec![(
        "bad-trial",
        fixture_def(Objective::Sequence {
            steps: vec![Objective::Sequence {
                steps: vec![Objective::Action { event: ChallengeEvent::CraftItem { item: None }, count: 1 }],
            }],
        }),
    )];
    let err = check_sequence_and_checklist_leaves_are_actions(&bad)
        .expect_err("a Sequence-of-Sequence must be rejected");
    assert!(err.contains("bad-trial"));
    assert!(err.contains("step 0"));
}

fn route(name: &str, objective: Objective) -> crate::scenario::Route {
    crate::scenario::Route { name: name.to_string(), objective }
}

#[test]
fn check_leaves_are_actions_bites_on_a_nested_any_of() {
    let craft = || Objective::Action { event: ChallengeEvent::CraftItem { item: None }, count: 1 };
    let nested = Objective::AnyOf { routes: vec![route("inner", craft())] };
    let bad = vec![("bad-anyof", fixture_def(Objective::AnyOf { routes: vec![route("outer", nested)] }))];
    let err = check_sequence_and_checklist_leaves_are_actions(&bad).expect_err("a nested AnyOf must be rejected");
    assert!(err.contains("bad-anyof") && err.contains("outer"), "{err}");
    // …and inside a Sequence too.
    let in_seq = Objective::Sequence { steps: vec![Objective::AnyOf { routes: vec![route("r", craft())] }] };
    assert!(check_sequence_and_checklist_leaves_are_actions(&[("bad-seq", fixture_def(in_seq))]).is_err());
}

#[test]
fn check_leaves_are_actions_bites_on_a_bad_leaf_inside_a_route() {
    let route_obj = Objective::Checklist {
        items: vec![Objective::Timed { ticks: 10 }],
    };
    let bad = vec![("bad-route", fixture_def(Objective::AnyOf { routes: vec![route("Slow way", route_obj)] }))];
    let err = check_sequence_and_checklist_leaves_are_actions(&bad).expect_err("a Timed leaf in a route must be rejected");
    assert!(err.contains("Slow way") && err.contains("step 0"), "{err}");
}

#[test]
fn check_leaves_are_actions_bites_on_a_timed_checklist_item() {
    let bad = vec![(
        "bad-trial-2",
        fixture_def(Objective::Checklist {
            items: vec![
                Objective::Action { event: ChallengeEvent::CraftItem { item: None }, count: 1 },
                Objective::Timed { ticks: 100 },
            ],
        }),
    )];
    let err = check_sequence_and_checklist_leaves_are_actions(&bad)
        .expect_err("a Timed leaf inside a Checklist must be rejected");
    assert!(err.contains("step 1"));
}

// ─────────────────────────────────────────────────────────────────────────
// Check 3 — compliance banlist over EVERY trial text surface
// ─────────────────────────────────────────────────────────────────────────

/// The banned-word list is the shared `copy_lint::BANNED_MONEY_WORDS` (the
/// single source of truth — `scenario.rs`'s trial-text test, packaging, Satoshi,
/// quests and the rest import the same list). This check covers the text
/// surfaces that `scenario.rs` test does NOT: `display_name`, the authored task
/// labels, and kit item names.
fn check_banlist_covers_all_text_surfaces(defs: &[(&str, ScenarioDef)]) -> Result<(), String> {
    for (token, def) in defs {
        let mut corpus = def.display_name.clone();
        corpus.push(' ');
        for line in trial_task_labels(token) {
            corpus.push_str(line);
            corpus.push(' ');
        }
        for kit in &def.kit {
            corpus.push_str(&kit.name);
            corpus.push(' ');
        }
        if let Some(unlock) = &def.unlock {
            corpus.push_str(&unlock.hint);
            corpus.push(' ');
        }
        if let Objective::AnyOf { routes } = &def.objective {
            for r in routes {
                corpus.push_str(&r.name);
                corpus.push(' ');
            }
        }
        if let Some(banned) =
            crate::copy_lint::banned_in(&corpus, crate::copy_lint::BANNED_MONEY_WORDS).first()
        {
            return Err(format!(
                "{token} (\"{}\"): display_name/task-label/kit-name/unlock-hint/route-name text contains banned \
                 money/earning word {banned:?}. Trials must never frame play as money/earning \
                 (compliance red line — see CLAUDE.md \"Regulatory Red Lines\"). Reword the \
                 offending text; \"trade/barter/swap\" is fine, \"buy/sell/earn/sats\" is not.",
                def.display_name,
            ));
        }
    }
    Ok(())
}

#[test]
fn compliance_banlist_covers_all_text_surfaces() {
    check_banlist_covers_all_text_surfaces(&all_bundled_defs()).unwrap_or_else(|e| panic!("{e}"));
}

#[test]
fn check_banlist_bites_on_a_banned_word_in_display_name() {
    let mut def = fixture_def(Objective::Action { event: ChallengeEvent::CraftItem { item: None }, count: 1 });
    def.display_name = "Buy Your First Sword".to_string();
    let err = check_banlist_covers_all_text_surfaces(&[("bad-trial", def)])
        .expect_err("a money word in display_name must be rejected");
    assert!(err.contains("bad-trial"));
    assert!(err.contains("\"buy\""));
}

#[test]
fn check_banlist_bites_on_a_banned_word_in_an_unlock_hint_or_route_name() {
    let mut def = fixture_def(Objective::Action { event: ChallengeEvent::CraftItem { item: None }, count: 1 });
    def.unlock = Some(Box::new(crate::trials_unlock::TrialUnlock {
        on: vec![],
        after: vec!["mine".into()],
        hint: "Something about earning\u{2026}".into(),
    }));
    let err = check_banlist_covers_all_text_surfaces(&[("bad-hint", def)]).expect_err("a money word in a hint");
    assert!(err.contains("\"earning\""), "{err}");
    let def = fixture_def(Objective::AnyOf {
        routes: vec![route("Sell it", Objective::Action { event: ChallengeEvent::VendorSale, count: 1 })],
    });
    let err = check_banlist_covers_all_text_surfaces(&[("bad-route", def)]).expect_err("a money word in a route");
    assert!(err.contains("\"sell\""), "{err}");
}

#[test]
fn check_banlist_bites_on_a_banned_word_in_kit_name() {
    let mut def = fixture_def(Objective::Action { event: ChallengeEvent::CraftItem { item: None }, count: 1 });
    def.kit = vec![crate::scenario::KitItem { name: "cash_stack".to_string(), count: 1 }];
    let err = check_banlist_covers_all_text_surfaces(&[("bad-trial", def)])
        .expect_err("a money word in a kit item name must be rejected");
    assert!(err.contains("\"cash\""));
}

// ─────────────────────────────────────────────────────────────────────────
// Check 4 — the arena actually furnishes the objective's targets
// ─────────────────────────────────────────────────────────────────────────

/// Trials whose objective reachability can't be decided by the static rules
/// below — each entry hand-verified against the real def. Keep this SHORT:
/// if a trial passes `check_arena_provides_objective_targets` on its own
/// merits it must NOT be listed here (see
/// `reachability_allowlist_entries_are_actually_needed`, which asserts every
/// entry would actually fail without the bypass).
const REACHABILITY_MANUALLY_VERIFIED: &[(&str, &str)] = &[
    (
        "obsidian",
        "the target block is FORMED by a world reaction (kit lava bucket + water bucket → \
         obsidian), never authored directly in arena.blocks, then broken — no static block-count \
         rule can see that transformation.",
    ),
    (
        "rail-rider",
        "RideEntity is satisfied by riding the CART the kit provides (after laying the kit's \
         rails), not an arena-authored mob — the arena has no `mobs` list at all.",
    ),
    (
        "craft",
        "the crafting table to place is CRAFTED from the planks of the arena's oak logs; it is \
         in neither the arena nor the kit.",
    ),
    (
        "harvest",
        "the wheat is GROWN from the kit's seeds (hoe + bone meal) — the arena deliberately \
         holds no ready crops (Trials in Two Acts §A.6), so no static count can see it.",
    ),
    (
        "the-blight",
        "the crop to harvest is GROWN in the arena's own field (380 planted wheat on lit, \
         watered soil, plus the kit's carrots, potatoes and bone meal); a run that brings the \
         farm to Alive has grown some past the blight (test_integration/place_trials.rs).",
    ),
];

/// Every mob a `ScenarioDef`'s arena authors, expanded to one `MobType` per
/// unit of `count` (an unresolvable name — already caught by
/// `every_challenge_kit_and_arena_name_resolves` — simply contributes none).
fn arena_mob_species(arena: Option<&ArenaSetup>) -> Vec<MobType> {
    let mut out = Vec::new();
    if let Some(a) = arena {
        for m in &a.mobs {
            if let Some(kind) = MobType::from_name(&m.mob) {
                for _ in 0..m.count {
                    out.push(kind);
                }
            }
        }
    }
    out
}

fn arena_mob_total_count(arena: Option<&ArenaSetup>) -> u32 {
    arena.map(|a| a.mobs.iter().map(|m| m.count as u32).sum()).unwrap_or(0)
}

/// How many arena mobs satisfy `pred` (summed over each entry's `count`).
/// Unresolvable names contribute nothing (already flagged elsewhere).
fn arena_mob_count_where(arena: Option<&ArenaSetup>, pred: impl Fn(MobType) -> bool) -> u32 {
    arena
        .map(|a| {
            a.mobs
                .iter()
                .filter(|m| MobType::from_name(&m.mob).is_some_and(&pred))
                .map(|m| m.count as u32)
                .sum()
        })
        .unwrap_or(0)
}

/// Whether `kind` is tameable via a real gameplay tame path — the companion
/// species (`companion::tame_food` returns their food) or the Wolf (its
/// `WolfData` bone-taming path; only Wolf mobs carry `WolfData`). Mirrors the
/// two `ChallengeEvent::TameMob` fire sites in game_loop.rs.
fn is_tameable_species(kind: MobType) -> bool {
    crate::companion::tame_food(kind).is_some() || kind == MobType::Wolf
}

/// Whether `kind` can be sheared or milked — the two `ShearOrMilk` fire paths
/// (shear a Sheep, milk a Cow).
fn is_shear_or_milk_species(kind: MobType) -> bool {
    matches!(kind, MobType::Sheep | MobType::Cow)
}

/// How many `arena.blocks` entries resolve (via `/give`'s item registry) to
/// block id `id`.
fn arena_block_count(arena: Option<&ArenaSetup>, id: BlockId) -> u32 {
    arena
        .map(|a| {
            a.blocks
                .iter()
                .filter(|b| resolve_item(&b.block, 1).ok().and_then(|s| s.item.as_block()) == Some(id))
                .count() as u32
        })
        .unwrap_or(0)
}

/// The mature (harvestable) stage of every crop family — see `crop_growth.rs`.
/// How many of block `id` the kit hands the player (a `PlaceBlock` target can
/// come from the kit; see `leaf_reachability`).
fn kit_block_count(def: &ScenarioDef, id: BlockId) -> u32 {
    def.kit
        .iter()
        .filter_map(|k| resolve_item(&k.name, k.count).ok())
        .filter(|stack| stack.item == crate::item::Item::Block(id))
        .map(|stack| stack.count as u32)
        .sum()
}

const MATURE_CROP_BLOCK_IDS: &[BlockId] = &[
    block::WHEAT_STAGE_3,
    block::CARROT_STAGE_3,
    block::POTATO_STAGE_3,
    block::CORN_STAGE_3,
    block::PAPYRUS_STAGE_3,
    block::SUGAR_BEET_STAGE_3,
    block::BEETROOT_STAGE_3,
    block::PUMPKIN_STEM_4,
    block::BERRY_BUSH_3,
];

fn arena_mature_crop_count(arena: Option<&ArenaSetup>) -> u32 {
    arena
        .map(|a| {
            a.blocks
                .iter()
                .filter(|b| {
                    resolve_item(&b.block, 1)
                        .ok()
                        .and_then(|s| s.item.as_block())
                        .is_some_and(|id| MATURE_CROP_BLOCK_IDS.contains(&id))
                })
                .count() as u32
        })
        .unwrap_or(0)
}

/// Is there a pairable duo in `species` that can breed `target` (`None` = any
/// offspring)? Encodes the same cross-rule as `breeding::pair_allowed` /
/// `offspring_kind` (same species always pairs; Horse×Donkey is the one cross).
fn breed_pair_available(species: &[MobType], target: Option<MobType>) -> bool {
    for i in 0..species.len() {
        for &b in &species[i + 1..] {
            let a = species[i];
            if pair_allowed(a, b) {
                match target {
                    None => return true,
                    Some(t) => {
                        if offspring_kind(a, b) == t {
                            return true;
                        }
                    }
                }
            }
        }
    }
    false
}

/// Reachability of a single objective leaf against its def's arena — `Ok`
/// when the event isn't one of the "names a concrete arena resource" kinds
/// this rule set understands (out of scope, not a claim either way).
fn leaf_reachability(token: &str, def: &ScenarioDef, event: &ChallengeEvent, count: u32) -> Result<(), String> {
    match event {
        // `KillMob` is genuinely unfiltered — ANY mob death counts, so a raw
        // headcount is the right rule.
        ChallengeEvent::KillMob => {
            let have = arena_mob_total_count(def.arena.as_ref());
            if have < count {
                return Err(format!(
                    "{token}: objective needs {count} x KillMob, but arena.mobs only totals {have} \
                     mob(s) — mobs are the completion fuel for this event. Either author at least \
                     {count} in arena.mobs, or add \"{token}\" to REACHABILITY_MANUALLY_VERIFIED with \
                     a reason if completion genuinely comes from outside the arena."
                ));
            }
        }
        // The next three events are SPECIES-GATED in real gameplay: only certain
        // kinds ever fire them, so a raw headcount would wrongly pass an arena
        // stocked with the wrong species (e.g. a "tame" trial full of cows).
        // Count only the compatible species, using the REAL gameplay predicates.
        ChallengeEvent::TameMob => {
            let have = arena_mob_count_where(def.arena.as_ref(), is_tameable_species);
            if have < count {
                return Err(format!(
                    "{token}: TameMob needs {count} tameable mob(s), but arena.mobs provides only \
                     {have} of a tameable species (cat/parrot/fox via companion food, or wolf via \
                     bones) — total mob count is irrelevant if none of them can actually be tamed. \
                     Stock the arena with a tameable species (or add \"{token}\" to \
                     REACHABILITY_MANUALLY_VERIFIED if the tame target comes from outside the arena)."
                ));
            }
        }
        ChallengeEvent::ShearOrMilk => {
            let have = arena_mob_count_where(def.arena.as_ref(), is_shear_or_milk_species);
            if have < count {
                return Err(format!(
                    "{token}: ShearOrMilk needs {count} shearable/milkable mob(s), but arena.mobs \
                     provides only {have} sheep/cow — no other species can be sheared or milked. \
                     Stock at least {count} sheep and/or cows."
                ));
            }
        }
        ChallengeEvent::RideEntity => {
            let have = arena_mob_count_where(def.arena.as_ref(), crate::mob::is_rideable);
            if have < count {
                return Err(format!(
                    "{token}: RideEntity needs {count} rideable mob(s), but arena.mobs provides only \
                     {have} of a rideable species (horse/donkey/mule/nostrich per mob::is_rideable). \
                     Stock a rideable mount, or add \"{token}\" to REACHABILITY_MANUALLY_VERIFIED if \
                     the ride target is a kit-provided cart rather than an arena mob (e.g. rail-rider)."
                ));
            }
        }
        ChallengeEvent::BreakBlock { block: Some(id) } | ChallengeEvent::PlaceBlock { block: Some(id) } => {
            // A block to PLACE comes from the player's hands, so the kit
            // counts too; a block to BREAK must be standing in the arena.
            let from_kit = if matches!(event, ChallengeEvent::PlaceBlock { .. }) { kit_block_count(def, *id) } else { 0 };
            let have = arena_block_count(def.arena.as_ref(), *id) + from_kit;
            if have < count {
                return Err(format!(
                    "{token}: objective needs {count} x block id {id}, but arena.blocks only \
                     authors {have} matching block(s). Either author at least {count}, or add \
                     \"{token}\" to REACHABILITY_MANUALLY_VERIFIED (e.g. a block formed by a world \
                     reaction rather than placed directly, like obsidian)."
                ));
            }
        }
        ChallengeEvent::HarvestCrop => {
            let have = arena_mature_crop_count(def.arena.as_ref());
            if have < count {
                return Err(format!(
                    "{token}: HarvestCrop needs {count} mature crop block(s), but arena.blocks only \
                     authors {have} — author at least {count} mature-stage crop blocks (e.g. \
                     \"wheat_mature\")."
                ));
            }
        }
        ChallengeEvent::BreedAnimals { offspring } => {
            let species = arena_mob_species(def.arena.as_ref());
            if !breed_pair_available(&species, *offspring) {
                return Err(format!(
                    "{token}: BreedAnimals {{ offspring: {offspring:?} }} needs a breedable parent \
                     pair in arena.mobs (two of the same species, or Horse+Donkey for a Mule) — \
                     none found."
                ));
            }
        }
        // BreakBlock{None}/PlaceBlock{None}/CraftItem/EatFood/etc. don't name a
        // concrete arena resource this rule set can verify — out of scope.
        _ => {}
    }
    Ok(())
}

fn check_arena_provides_objective_targets(defs: &[(&str, ScenarioDef)]) -> Result<(), String> {
    for (token, def) in defs {
        if REACHABILITY_MANUALLY_VERIFIED.iter().any(|(t, _)| t == token) {
            continue;
        }
        for (event, count) in collect_leaf_events(&def.objective) {
            leaf_reachability(token, def, event, count)?;
        }
    }
    Ok(())
}

#[test]
fn arena_provides_objective_targets() {
    check_arena_provides_objective_targets(&all_bundled_defs()).unwrap_or_else(|e| panic!("{e}"));
}

#[test]
fn reachability_allowlist_entries_are_actually_needed() {
    // Prove the allowlist isn't a rubber stamp: every entry must actually fail
    // the static check on its own merits (else it doesn't need the bypass).
    let defs = all_bundled_defs();
    for (token, reason) in REACHABILITY_MANUALLY_VERIFIED {
        let (_, def) = defs
            .iter()
            .find(|(t, _)| t == token)
            .unwrap_or_else(|| panic!("REACHABILITY_MANUALLY_VERIFIED references unknown trial {token}"));
        let genuinely_fails = collect_leaf_events(&def.objective)
            .into_iter()
            .any(|(event, count)| leaf_reachability(token, def, event, count).is_err());
        assert!(
            genuinely_fails,
            "{token} passes check_arena_provides_objective_targets WITHOUT the allowlist bypass \
             (reason on file: {reason:?}) — remove it from REACHABILITY_MANUALLY_VERIFIED, the \
             harness plan requires the allowlist stay minimal.",
        );
    }
}

#[test]
fn check_arena_provides_bites_on_an_undersupplied_mob_count() {
    let mut def = fixture_def(Objective::Action { event: ChallengeEvent::KillMob, count: 5 });
    def.arena = Some(ArenaSetup {
        blocks: vec![],
        mobs: vec![crate::scenario::ArenaMob { at: [1, 0, 0], mob: "brigand".to_string(), count: 1, gas: None }],
        ..Default::default()
    });
    let err = check_arena_provides_objective_targets(&[("bad-trial", def)])
        .expect_err("an arena with fewer mobs than the objective count must be rejected");
    assert!(err.contains("bad-trial"));
    assert!(err.contains("needs 5"));
}

#[test]
fn check_arena_provides_bites_on_an_unbreedable_pair() {
    // Cow + Pig can never pair (breeding::pair_allowed is same-species-only,
    // plus the one Horse×Donkey cross) — a "breed a Mule" trial stocked with
    // Cow + Pig can never complete.
    let mut def = fixture_def(Objective::Action {
        event: ChallengeEvent::BreedAnimals { offspring: Some(MobType::Mule) },
        count: 1,
    });
    def.arena = Some(ArenaSetup {
        blocks: vec![],
        mobs: vec![
            crate::scenario::ArenaMob { at: [1, 0, 0], mob: "cow".to_string(), count: 1, gas: None },
            crate::scenario::ArenaMob { at: [2, 0, 0], mob: "pig".to_string(), count: 1, gas: None },
        ],
        ..Default::default()
    });
    let err = check_arena_provides_objective_targets(&[("bad-trial", def)])
        .expect_err("Cow+Pig can never breed a Mule");
    assert!(err.contains("BreedAnimals"));
}

#[test]
fn check_arena_provides_bites_on_a_tame_trial_with_an_untameable_arena() {
    // The exact review gap: a Cow-only arena has a mob, but a cow is NEVER
    // tameable — a raw headcount would wrongly pass this unwinnable trial.
    let mut def = fixture_def(Objective::Action { event: ChallengeEvent::TameMob, count: 1 });
    def.arena = Some(ArenaSetup {
        blocks: vec![],
        mobs: vec![crate::scenario::ArenaMob { at: [1, 0, 0], mob: "cow".to_string(), count: 1, gas: None }],
        ..Default::default()
    });
    let err = check_arena_provides_objective_targets(&[("bad-trial", def)])
        .expect_err("a TameMob objective over a cow-only arena can never complete");
    assert!(err.contains("bad-trial"));
    assert!(err.contains("tameable"));
}

#[test]
fn check_arena_provides_bites_on_a_ride_trial_with_a_non_rideable_arena() {
    // A pig is a mob but not rideable — RideEntity can never fire on it.
    let mut def = fixture_def(Objective::Action { event: ChallengeEvent::RideEntity, count: 1 });
    def.arena = Some(ArenaSetup {
        blocks: vec![],
        mobs: vec![crate::scenario::ArenaMob { at: [1, 0, 0], mob: "pig".to_string(), count: 1, gas: None }],
        ..Default::default()
    });
    let err = check_arena_provides_objective_targets(&[("bad-trial", def)])
        .expect_err("a RideEntity objective over a non-rideable arena can never complete");
    assert!(err.contains("rideable"));
}

#[test]
fn check_arena_provides_bites_on_a_shear_trial_with_the_wrong_species() {
    // A horse can't be sheared or milked — only sheep/cow fire ShearOrMilk.
    let mut def = fixture_def(Objective::Action { event: ChallengeEvent::ShearOrMilk, count: 1 });
    def.arena = Some(ArenaSetup {
        blocks: vec![],
        mobs: vec![crate::scenario::ArenaMob { at: [1, 0, 0], mob: "horse".to_string(), count: 1, gas: None }],
        ..Default::default()
    });
    let err = check_arena_provides_objective_targets(&[("bad-trial", def)])
        .expect_err("a ShearOrMilk objective over a horse-only arena can never complete");
    assert!(err.contains("shearable"));
}

#[test]
fn check_arena_provides_bites_on_a_block_target_the_arena_never_authors() {
    // Mirrors the real obsidian shape MINUS the allowlist entry — proves the
    // check itself would flag it if it weren't manually verified.
    let mut def = fixture_def(Objective::Action {
        event: ChallengeEvent::BreakBlock { block: Some(block::OBSIDIAN) },
        count: 1,
    });
    def.arena = Some(ArenaSetup {
        blocks: vec![crate::scenario::ArenaBlock { at: [1, 0, 0], block: "cobblestone".to_string() }],
        mobs: vec![],
        ..Default::default()
    });
    let err = check_arena_provides_objective_targets(&[("bad-trial", def)])
        .expect_err("an arena with no matching block must be rejected");
    assert!(err.contains("bad-trial"));
}

#[test]
fn a_place_target_handed_over_in_the_kit_is_reachable() {
    let mut def = fixture_def(Objective::Action {
        event: ChallengeEvent::PlaceBlock { block: Some(block::FURNACE) },
        count: 1,
    });
    assert!(check_arena_provides_objective_targets(&[("no-furnace", def.clone())]).is_err());
    def.kit = vec![crate::scenario::KitItem { name: "furnace".to_string(), count: 1 }];
    check_arena_provides_objective_targets(&[("kit-furnace", def)]).expect("a kit furnace can be placed");
}

// ─────────────────────────────────────────────────────────────────────────
// Check 5 — an unfiltered mob event over a multi-species arena is a
// conscious choice, not an authoring accident
// ─────────────────────────────────────────────────────────────────────────

/// `KillMob`/`TameMob`/`ShearOrMilk`/`RideEntity` carry no per-species filter
/// (v1 taxonomy — see `ChallengeEvent`'s doc comment): ANY matching action
/// anywhere satisfies them. That's invisible when the arena only stocks one
/// species (nothing to be ambiguous about) but becomes a real "which mob did
/// they mean?" question once it stocks more than one — so THAT'S what this
/// check flags. `BreedAnimals` has its own explicit `offspring` filter and is
/// verified structurally by check 4 instead, so it's excluded here.
const UNFILTERED_EVENT_INTENTIONAL: &[(&str, &str)] = &[
    (
        "tame-wolf",
        "any of wolf/cat/parrot/fox is fine — Best Friend is one trial with four ways in \
         (Trials in Two Acts §A.4); the arena stocks all four and their foods.",
    ),
    (
        "ride",
        "horse or Nostrich, either is fine — Saddle Up offers both mounts (§A.4).",
    ),
    (
        "farmhand",
        "shear OR milk, either counts toward the 2 chores by design (arena stocks a sheep + a cow).",
    ),
    (
        "funny-farm",
        "each farm chore (tame/ride/shear-or-milk) is satisfied by whichever eligible animal from \
         the mixed farm pen is present — not a single specific target.",
    ),
];

fn is_mob_ambiguity_event(e: &ChallengeEvent) -> bool {
    matches!(
        e,
        ChallengeEvent::KillMob | ChallengeEvent::TameMob | ChallengeEvent::ShearOrMilk | ChallengeEvent::RideEntity
    )
}

/// Does `token`'s objective use one of the unfiltered mob events over an
/// arena that stocks more than one distinct species? `None` if the check
/// doesn't apply (no unfiltered mob event in this objective at all).
fn has_ambiguous_unfiltered_mob_event(def: &ScenarioDef) -> bool {
    let uses_ambiguity_prone_event =
        collect_leaf_events(&def.objective).iter().any(|(e, _)| is_mob_ambiguity_event(e));
    if !uses_ambiguity_prone_event {
        return false;
    }
    let distinct: HashSet<MobType> = arena_mob_species(def.arena.as_ref()).into_iter().collect();
    distinct.len() > 1
}

fn check_unfiltered_event_trials_are_intentional(defs: &[(&str, ScenarioDef)]) -> Result<(), String> {
    for (token, def) in defs {
        if !has_ambiguous_unfiltered_mob_event(def) {
            continue;
        }
        if !UNFILTERED_EVENT_INTENTIONAL.iter().any(|(t, _)| t == token) {
            return Err(format!(
                "{token}: uses an unfiltered mob event (Kill/Tame/ShearOrMilk/Ride — no per-species \
                 filter in v1) over an arena that stocks MORE THAN ONE distinct mob species, so any \
                 of them satisfies the objective. Add (\"{token}\", \"<why any-target is fine here>\") \
                 to UNFILTERED_EVENT_INTENTIONAL to consciously confirm that's intended, rather than \
                 an authoring slip where one specific species was meant."
            ));
        }
    }
    Ok(())
}

#[test]
fn unfiltered_event_trials_are_intentional() {
    check_unfiltered_event_trials_are_intentional(&all_bundled_defs()).unwrap_or_else(|e| panic!("{e}"));
}

#[test]
fn unfiltered_allowlist_entries_are_actually_needed() {
    let defs = all_bundled_defs();
    for (token, reason) in UNFILTERED_EVENT_INTENTIONAL {
        let (_, def) = defs
            .iter()
            .find(|(t, _)| t == token)
            .unwrap_or_else(|| panic!("UNFILTERED_EVENT_INTENTIONAL references unknown trial {token}"));
        assert!(
            has_ambiguous_unfiltered_mob_event(def),
            "{token} doesn't actually have an ambiguous unfiltered mob event (reason on file: \
             {reason:?}) — remove it from UNFILTERED_EVENT_INTENTIONAL, the harness plan requires \
             the allowlist stay minimal.",
        );
    }
}

#[test]
fn check_unfiltered_bites_on_an_unacknowledged_multi_species_arena() {
    let mut def = fixture_def(Objective::Action { event: ChallengeEvent::TameMob, count: 1 });
    def.arena = Some(ArenaSetup {
        blocks: vec![],
        mobs: vec![
            crate::scenario::ArenaMob { at: [1, 0, 0], mob: "cow".to_string(), count: 1, gas: None },
            crate::scenario::ArenaMob { at: [2, 0, 0], mob: "pig".to_string(), count: 1, gas: None },
        ],
        ..Default::default()
    });
    let err = check_unfiltered_event_trials_are_intentional(&[("bad-trial", def)])
        .expect_err("an unacknowledged multi-species arena over TameMob must be rejected");
    assert!(err.contains("bad-trial"));
}

#[test]
fn check_unfiltered_does_not_flag_a_single_species_arena() {
    // A control: the same event over a SINGLE species must pass — there's
    // nothing ambiguous about "tame the only tameable thing here".
    let mut def = fixture_def(Objective::Action { event: ChallengeEvent::TameMob, count: 1 });
    def.arena = Some(ArenaSetup {
        blocks: vec![],
        mobs: vec![crate::scenario::ArenaMob { at: [1, 0, 0], mob: "wolf".to_string(), count: 1, gas: None }],
        ..Default::default()
    });
    check_unfiltered_event_trials_are_intentional(&[("fine-trial", def)])
        .expect("a single-species arena is never ambiguous");
}

// ─────────────────────────────────────────────────────────────────────────
// Unrecognised-field check (test-time strict, over bundled trials only)
// ─────────────────────────────────────────────────────────────────────────
//
// Runtime `load_scenario_def` is deliberately TOLERANT of unknown fields —
// it must be, because `ScenarioDef` is (a) persisted to `WorldMeta.scenario_def`
// and re-parsed on load for resumable Satori-Rush runs and (b) deserialised
// from community-published open-stash mods authored against other client
// versions. Adding `#[serde(deny_unknown_fields)]` there would make a stale
// save or a forward-published mod fail to parse — a forward-compat regression
// against this project's tolerant-old-decode philosophy.
//
// So the strictness lives HERE, at CI/authoring time, over ONLY the bundled
// trials the engine ships. The #1 silent-typo failure mode is a misspelled
// field name ("objetive", "arena_seeed", "displayName") that serde silently
// drops and defaults — producing a subtly-wrong trial that still parses and
// still passes every other test. We catch it WITHOUT `deny_unknown_fields`:
// parse each bundled JSON to a `serde_json::Value` (the author's LITERAL keys)
// AND round-trip it through `ScenarioDef` (lenient parse → reserialise, giving
// the RECOGNISED keys), then assert every object key the author wrote survives
// the round-trip. A typo'd key is dropped by the lenient parse, so it's absent
// from the reserialised output → flagged, naming the trial and the exact key
// path. Recurses into nested objects and array elements (kit[], arena.mobs[],
// arena.blocks[], objective steps) so a typo at any depth is caught. Keys
// present in the OUTPUT but absent from the INPUT are fine (those are serde
// defaults being filled in) — only an input key missing from the output errs.
//
// MAINTAINER CAUTION: this rests on every `ScenarioDef` field serialising back
// under the exact key it was authored with. A future field carrying
// `#[serde(skip_serializing_if = ...)]`, `#[serde(alias = ...)]`, or
// `#[serde(skip)]` would drop a legitimately-present input key from the
// round-tripped output and thus FALSE-FAIL a valid bundled trial. If you add
// such an attribute, teach this check about it (e.g. skip that key path).

/// Every bundled scenario JSON as `(token, raw bytes)` — the four special
/// scenarios the engine ships plus every `EXPLORER_CHALLENGES` entry. This is
/// the corpus the unrecognised-field check runs over (raw bytes, because the
/// check compares the author's literal JSON keys against the round-tripped
/// recognised keys — a parsed `ScenarioDef` has already lost the stray keys).
fn all_bundled_json_bytes() -> Vec<(&'static str, &'static [u8])> {
    let mut out: Vec<(&'static str, &'static [u8])> = vec![
        ("onboarding", crate::scenario::ONBOARDING_JSON),
        ("hash-dash", crate::scenario::HASH_DASH_JSON),
        ("satori-rush", crate::scenario::SATORI_RUSH_JSON),
    ];
    for (name, bytes) in crate::scenario::EXPLORER_CHALLENGES {
        out.push((name, bytes));
    }
    out
}

/// Recursively assert every object key present in `input` (the author's literal
/// JSON) also survives in `output` (the round-tripped, recognised JSON).
/// `path` is a dotted breadcrumb for the error message. Recurses into matching
/// nested objects and zips matching arrays so a typo at any depth is named.
fn assert_input_keys_survive(
    path: &str,
    input: &serde_json::Value,
    output: &serde_json::Value,
) -> Result<(), String> {
    match (input, output) {
        (serde_json::Value::Object(in_map), serde_json::Value::Object(out_map)) => {
            for (key, in_val) in in_map {
                let child_path =
                    if path.is_empty() { key.clone() } else { format!("{path}.{key}") };
                match out_map.get(key) {
                    None => {
                        return Err(format!(
                            "unrecognised field `{child_path}` — it is not a field of \
                             ScenarioDef (or a nested authoring struct), so serde silently \
                             DROPS it at parse time and the trial ships subtly wrong. Fix the \
                             spelling against docs/authoring/trials.md §1, or remove the field."
                        ));
                    }
                    Some(out_val) => assert_input_keys_survive(&child_path, in_val, out_val)?,
                }
            }
            Ok(())
        }
        (serde_json::Value::Array(in_arr), serde_json::Value::Array(out_arr)) => {
            // Recognised arrays (kit[], arena.mobs[], objective steps, …) round-trip
            // element-for-element in order, so zip is sound. A length mismatch would
            // only arise if the whole array key were itself unrecognised, which the
            // object arm above already catches, so a short zip can't hide a typo.
            for (i, (in_el, out_el)) in in_arr.iter().zip(out_arr.iter()).enumerate() {
                assert_input_keys_survive(&format!("{path}[{i}]"), in_el, out_el)?;
            }
            Ok(())
        }
        // Leaves (or a recognised key whose value shape differs, e.g. an enum
        // rendered as a string): the key itself survived, which is all this check
        // asserts. Nothing deeper to compare.
        _ => Ok(()),
    }
}

/// For each bundled JSON, assert every key the author literally wrote is a
/// recognised `ScenarioDef` field (survives a lenient parse → reserialise
/// round-trip). See the section comment above for why this lives here and not
/// as `#[serde(deny_unknown_fields)]` on the runtime type.
fn check_no_unrecognised_fields(corpus: &[(&str, &[u8])]) -> Result<(), String> {
    for (token, bytes) in corpus {
        let authored: serde_json::Value = serde_json::from_slice(bytes)
            .map_err(|e| format!("{token}: bundled JSON is not valid JSON: {e}"))?;
        let def = crate::scenario::load_scenario_def(bytes)
            .map_err(|e| format!("{token}: bundled JSON does not parse as ScenarioDef: {e}"))?;
        let recognised: serde_json::Value = serde_json::from_str(
            &def.to_json().map_err(|e| format!("{token}: reserialise failed: {e}"))?,
        )
        .map_err(|e| format!("{token}: reserialised JSON is not valid JSON: {e}"))?;
        assert_input_keys_survive("", &authored, &recognised)
            .map_err(|e| format!("{token}: {e}"))?;
    }
    Ok(())
}

#[test]
fn every_bundled_field_is_recognised() {
    check_no_unrecognised_fields(&all_bundled_json_bytes()).unwrap_or_else(|e| panic!("{e}"));
}

#[test]
fn check_no_unrecognised_fields_bites_on_a_bogus_key() {
    // A bundled-style JSON with everything valid EXCEPT one typo'd top-level
    // key (`bogus_field`) — the lenient runtime parse drops it, so the strict
    // lint must flag it (naming the trial + the key). This is the guarantee the
    // runtime type deliberately can't give (it must stay forward-compatible).
    let json = br#"{
        "kind":"Challenge",
        "display_name":"X - y",
        "objective":{"Action":{"event":{"BreakBlock":{"block":null}},"count":1}},
        "bogus_field":1
    }"#;
    let err = check_no_unrecognised_fields(&[("bad-trial", json)])
        .expect_err("a bogus top-level key must be flagged by the strict lint");
    assert!(err.contains("bad-trial"), "error must name the trial: {err}");
    assert!(err.contains("bogus_field"), "error must name the bad key: {err}");
}

#[test]
fn check_no_unrecognised_fields_bites_on_a_nested_typo() {
    // A typo of an OPTIONAL field inside a nested array element (arena.mobs[].conut
    // instead of .count) — this is the true silent-drop case: `count` defaults, so
    // the def parses "successfully" and the stray `conut` vanishes. Proves the
    // recursion reaches array elements. (A typo of a REQUIRED nested field, e.g.
    // arena.blocks[].blok, is instead caught as a hard missing-field parse error,
    // which check_no_unrecognised_fields also surfaces — just via the parse step.)
    let json = br#"{
        "kind":"Challenge",
        "display_name":"X - y",
        "objective":{"Action":{"event":"TameMob","count":1}},
        "arena":{"mobs":[{"at":[1,0,0],"mob":"wolf","conut":3}]}
    }"#;
    let err = check_no_unrecognised_fields(&[("bad-trial", json)])
        .expect_err("a typo'd optional key inside arena.mobs[] must be flagged");
    assert!(err.contains("conut"), "error must name the nested bad key: {err}");
    assert!(err.contains("arena.mobs[0]"), "error must give the key path: {err}");
}

// ─────────────────────────────────────────────────────────────────────────
// Check 7 — a weather_lock must name a window the engine actually honours
// ─────────────────────────────────────────────────────────────────────────

/// `ScenarioDef.weather_lock` is a free-form string (the def format stays
/// tolerant of values a future build might add), so at RUNTIME an unrecognised
/// value is simply ignored and the world rolls its own weather. For a BUNDLED
/// trial that is a silent failure: `"stormy"` would leave a windmill trial
/// waiting on a breeze that may never come. Pin it here instead — the valid set
/// is `weather::WEATHER_LOCKS`, and each entry is proved to pin a real window by
/// `weather::tests::every_advertised_lock_value_actually_pins_a_window`.
fn check_weather_lock_values(defs: &[(&str, ScenarioDef)]) -> Result<(), String> {
    for (token, def) in defs {
        let Some(lock) = def.weather_lock.as_deref() else {
            continue;
        };
        if crate::weather::locked_window(Some(lock), 0).is_none() {
            return Err(format!(
                "{token}: weather_lock {lock:?} is not a window the engine honours — valid values \
                 are {:?}. An unrecognised value is IGNORED at runtime, so the trial would quietly \
                 run under normal rolling weather (a storm-locked windmill trial that never gets \
                 its storm). Fix the spelling, or teach `weather::locked_window` the new value.",
                crate::weather::WEATHER_LOCKS,
            ));
        }
    }
    Ok(())
}

#[test]
fn every_bundled_weather_lock_is_a_value_the_engine_honours() {
    check_weather_lock_values(&all_bundled_defs()).unwrap_or_else(|e| panic!("{e}"));
}

#[test]
fn check_weather_lock_values_bites_on_a_typo() {
    let mut def = fixture_def(Objective::Action { event: ChallengeEvent::CraftItem { item: None }, count: 1 });
    def.weather_lock = Some("stormy".to_string());
    let err = check_weather_lock_values(&[("bad-trial", def)])
        .expect_err("an unrecognised weather_lock must be rejected");
    assert!(err.contains("bad-trial"), "error must name the trial: {err}");
    assert!(err.contains("stormy"), "error must name the bad value: {err}");
}

#[test]
fn check_weather_lock_values_accepts_every_advertised_lock() {
    for name in crate::weather::WEATHER_LOCKS {
        let mut def = fixture_def(Objective::Action { event: ChallengeEvent::CraftItem { item: None }, count: 1 });
        def.weather_lock = Some((*name).to_string());
        check_weather_lock_values(&[("ok-trial", def)])
            .unwrap_or_else(|e| panic!("{name} is advertised as valid but the lint rejects it: {e}"));
    }
}

// ─────────────────────────────────────────────────────────────────────────
// Check 8 — a trial's gallery `card_art` must name a real item
// ─────────────────────────────────────────────────────────────────────────

/// `ScenarioDef.card_art` is the picture on a trial's card in the lobby's
/// Trials gallery: one `/give`-style item or block name, or a diorama of up to
/// 8 blocks. At runtime an unresolved name quietly falls back to the shelf icon
/// (and an unknown block is skipped), so a typo would ship as a bland card with
/// nothing to say why. Every bundled value must resolve through the same
/// resolver `/give` and kits use, every diorama block must be a real BLOCK on a
/// small grid with no two in one cell, and, because the gallery is the front
/// door, every bundled trial must name one.
fn check_card_art(defs: &[(&str, ScenarioDef)]) -> Result<(), String> {
    use crate::trials_diorama::{MAX_COORD, MAX_DIORAMA_BLOCKS};
    for (token, def) in defs {
        let Some(art) = def.card_art.as_ref() else {
            return Err(format!(
                "{token}: no `card_art` — set it to the trial's key item or block (a /give-style \
                 name such as \"furnace\" or \"bone\") or to a diorama list so its gallery card \
                 has a picture"
            ));
        };
        match art {
            CardArtDef::Name(name) => {
                if crate::commands::builtins::give::resolve_item(name, 1).is_err() {
                    return Err(format!(
                        "{token}: card_art {name:?} does not resolve to an item — use a name /give \
                         accepts (see docs/authoring/trials.md §4)"
                    ));
                }
            }
            CardArtDef::Diorama(blocks) => {
                if blocks.is_empty() || blocks.len() > MAX_DIORAMA_BLOCKS {
                    return Err(format!(
                        "{token}: a card_art diorama needs 1 to {MAX_DIORAMA_BLOCKS} blocks, has {}",
                        blocks.len()
                    ));
                }
                let mut seen = std::collections::HashSet::new();
                for b in blocks {
                    let is_block = crate::commands::builtins::give::resolve_item(&b.block, 1)
                        .is_ok_and(|s| matches!(s.item, crate::item::Item::Block(_)));
                    if !is_block {
                        return Err(format!(
                            "{token}: diorama block {:?} is not a block name /give accepts (items \
                             such as bone cannot be drawn; use a block, see docs/authoring/trials.md §4)",
                            b.block
                        ));
                    }
                    if b.at.iter().any(|c| c.abs() > MAX_COORD) {
                        return Err(format!(
                            "{token}: diorama block {:?} at {:?} is outside -{MAX_COORD}..={MAX_COORD}",
                            b.block, b.at
                        ));
                    }
                    if !seen.insert(b.at) {
                        return Err(format!(
                            "{token}: two diorama blocks share the cell {:?}",
                            b.at
                        ));
                    }
                }
            }
        }
    }
    Ok(())
}

#[test]
fn every_bundled_trial_has_card_art_that_resolves() {
    check_card_art(&all_bundled_defs()).unwrap_or_else(|e| panic!("{e}"));
}

#[test]
fn check_card_art_bites_on_a_typo_and_on_a_missing_value() {
    let mut def = fixture_def(Objective::Action { event: ChallengeEvent::CraftItem { item: None }, count: 1 });
    def.card_art = Some(CardArtDef::Name("furnaec".to_string()));
    let err = check_card_art(&[("bad-trial", def.clone())])
        .expect_err("an unresolvable card_art must be rejected");
    assert!(err.contains("bad-trial") && err.contains("furnaec"), "{err}");
    def.card_art = None;
    let err = check_card_art(&[("bare-trial", def)]).expect_err("a missing card_art must be rejected");
    assert!(err.contains("bare-trial"), "{err}");
}

#[test]
fn check_card_art_bites_on_a_bad_diorama() {
    let diorama = |blocks: Vec<(&str, [i32; 3])>| {
        let mut def = fixture_def(Objective::Action { event: ChallengeEvent::CraftItem { item: None }, count: 1 });
        def.card_art = Some(CardArtDef::Diorama(
            blocks
                .into_iter()
                .map(|(b, at)| DioramaBlock { block: b.to_string(), at })
                .collect(),
        ));
        def
    };
    check_card_art(&[("ok", diorama(vec![("furnace", [0, 1, 0]), ("stone", [0, 0, 0])]))])
        .expect("a good diorama passes");
    let err = check_card_art(&[("t1", diorama(vec![("furnaec", [0, 0, 0])]))]).expect_err("typo");
    assert!(err.contains("t1") && err.contains("furnaec"), "{err}");
    let err = check_card_art(&[("t2", diorama(vec![("bone", [0, 0, 0])]))]).expect_err("an item, not a block");
    assert!(err.contains("t2") && err.contains("bone"), "{err}");
    let err = check_card_art(&[("t3", diorama(vec![]))]).expect_err("empty");
    assert!(err.contains("t3"), "{err}");
    let nine: Vec<(&str, [i32; 3])> = (0..9).map(|i| ("stone", [i, 0, 0])).collect();
    let err = check_card_art(&[("t4", diorama(nine))]).expect_err("too many");
    assert!(err.contains("t4"), "{err}");
    let err = check_card_art(&[("t5", diorama(vec![("stone", [0, 0, 0]), ("dirt", [0, 0, 0])]))])
        .expect_err("same cell");
    assert!(err.contains("t5"), "{err}");
    let err = check_card_art(&[("t6", diorama(vec![("stone", [99, 0, 0])]))]).expect_err("far away");
    assert!(err.contains("t6"), "{err}");
}

// ─────────────────────────────────────────────────────────────────────────
// Check 9 — Place objectives and arena grey starts (living world §6)
// ─────────────────────────────────────────────────────────────────────────

/// The biggest area a Place probe may cover, in columns per side. A probe
/// scans its whole box once a second.
const MAX_PLACE_SIDE: u32 = 64;

/// Every `Place` leaf of an objective (any depth the engine looks: the top
/// level, `Sequence`/`Checklist` leaves and `AnyOf` routes).
fn place_leaves(obj: &Objective) -> Vec<(&PlaceArea, f32, u32)> {
    fn visit<'a>(o: &'a Objective, out: &mut Vec<(&'a PlaceArea, f32, u32)>) {
        if let Objective::Place { area, at_least, hold_seconds, .. } = o {
            out.push((area, *at_least, *hold_seconds));
        }
    }
    let mut out = Vec::new();
    match obj {
        Objective::Place { .. } => visit(obj, &mut out),
        Objective::Sequence { steps } | Objective::Checklist { items: steps } => {
            steps.iter().for_each(|s| visit(s, &mut out))
        }
        Objective::AnyOf { routes } => {
            for r in routes {
                match &r.objective {
                    Objective::Sequence { steps } | Objective::Checklist { items: steps } => {
                        steps.iter().for_each(|s| visit(s, &mut out))
                    }
                    other => visit(other, &mut out),
                }
            }
        }
        _ => {}
    }
    out
}

fn inside(outer: &PlaceArea, inner: &PlaceArea) -> bool {
    let (o_lo, o_hi) = ([outer.from[0].min(outer.to[0]), outer.from[2].min(outer.to[2])], [outer.from[0].max(outer.to[0]), outer.from[2].max(outer.to[2])]);
    let (i_lo, i_hi) = ([inner.from[0].min(inner.to[0]), inner.from[2].min(inner.to[2])], [inner.from[0].max(inner.to[0]), inner.from[2].max(inner.to[2])]);
    o_lo[0] <= i_lo[0] && o_lo[1] <= i_lo[1] && o_hi[0] >= i_hi[0] && o_hi[1] >= i_hi[1]
}

/// A bundled `Place` trial must (1) ask for a sane goal and a probe of a sane
/// size, (2) bring its own fresh arena, and (3) start the area grey: a
/// `drained` row that covers it, at a level below the goal. Without (3) the
/// probe would read the terrain the player happens to spawn on and the trial
/// could pass at once, or never.
fn check_place_objectives(defs: &[(&str, ScenarioDef)]) -> Result<(), String> {
    for (token, def) in defs {
        for (area, at_least, hold) in place_leaves(&def.objective) {
            if !(at_least > 0.0 && at_least <= 1.0) {
                return Err(format!("{token}: Place `at_least` {at_least} is not in (0, 1]."));
            }
            if !(1..=600).contains(&hold) {
                return Err(format!("{token}: Place `hold_seconds` {hold} is not between 1 and 600."));
            }
            let side = |a: i32, b: i32| (a - b).unsigned_abs() + 1;
            if side(area.from[0], area.to[0]) > MAX_PLACE_SIDE || side(area.from[2], area.to[2]) > MAX_PLACE_SIDE {
                return Err(format!(
                    "{token}: the Place area is wider than {MAX_PLACE_SIDE} columns a side; a probe scans \
                     the whole box once a second."
                ));
            }
            let Some(arena) = def.arena.as_ref() else {
                return Err(format!(
                    "{token}: a bundled Place trial needs an `arena` that starts the area grey (add \
                     `arena.drained` over the Place area), or the probe reads whatever terrain it lands on."
                ));
            };
            let grey_start = arena.drained.iter().any(|d| inside(&d.area, area) && d.level < at_least);
            if !grey_start {
                return Err(format!(
                    "{token}: no `arena.drained` row covers the Place area at a level below its \
                     `at_least` ({at_least}), so the place does not start grey and the trial can \
                     pass at once. Add `{{ \"area\": <the Place area>, \"level\": 0.05 }}`."
                ));
            }
        }
    }
    Ok(())
}

#[test]
fn bundled_place_trials_start_their_area_grey() {
    check_place_objectives(&all_bundled_defs()).unwrap_or_else(|e| panic!("{e}"));
    // And the Grey Quarry really is one, so the rule is not vacuous.
    let defs = all_bundled_defs();
    let (_, quarry) = defs.iter().find(|(t, _)| *t == "grey-quarry").expect("the Grey Quarry is bundled");
    assert_eq!(place_leaves(&quarry.objective).len(), 1);
}

/// Every arena fill and drained row is sane: its block resolves to a placeable
/// block, a fill is under the engine's cap, and a drained level is a level.
fn check_arena_fills_and_drained(defs: &[(&str, ScenarioDef)]) -> Result<(), String> {
    for (token, def) in defs {
        let Some(arena) = def.arena.as_ref() else { continue };
        for f in &arena.fills {
            let placeable = resolve_item(&f.block, 1).ok().and_then(|s| s.item.as_block()).is_some();
            if !placeable {
                return Err(format!("{token}: arena fill block {:?} is not a placeable block name.", f.block));
            }
            let cells: u64 =
                (0..3).map(|i| (f.to[i] - f.from[i]).unsigned_abs() as u64 + 1).product();
            if cells > crate::arena_build::MAX_FILL_CELLS {
                return Err(format!(
                    "{token}: arena fill {:?} covers {cells} cells, over the {} cap; split it.",
                    f.block,
                    crate::arena_build::MAX_FILL_CELLS
                ));
            }
        }
        for d in &arena.drained {
            if !(0.0..=1.0).contains(&d.level) {
                return Err(format!("{token}: arena.drained level {} is not between 0 and 1.", d.level));
            }
        }
    }
    Ok(())
}

#[test]
fn arena_fills_and_drained_rows_are_sane() {
    check_arena_fills_and_drained(&all_bundled_defs()).unwrap_or_else(|e| panic!("{e}"));
}

fn place_def(at_least: f32, hold: u32, area: PlaceArea) -> ScenarioDef {
    fixture_def(Objective::Place { area, measure: PlaceMeasure::Bloom, at_least, hold_seconds: hold })
}

fn area(from: [i32; 3], to: [i32; 3]) -> PlaceArea {
    PlaceArea { from, to }
}

fn grey_arena(over: PlaceArea, level: f32) -> ArenaSetup {
    ArenaSetup {
        drained: vec![crate::scenario::ArenaDrained { area: over, level }],
        ..Default::default()
    }
}

#[test]
fn check_place_objectives_bites_on_a_bad_goal_a_huge_area_and_a_place_that_starts_alive() {
    let a = area([6, 0, 6], [20, 4, 20]);
    let mut ok = place_def(0.55, 20, a);
    ok.arena = Some(grey_arena(a, 0.05));
    check_place_objectives(&[("ok", ok.clone())]).expect("a grey-started place passes");

    let mut bad_goal = ok.clone();
    bad_goal.objective = Objective::Place { area: a, measure: PlaceMeasure::Bloom, at_least: 1.5, hold_seconds: 20 };
    assert!(check_place_objectives(&[("bad-goal", bad_goal)]).unwrap_err().contains("at_least"));

    let mut no_hold = ok.clone();
    no_hold.objective = Objective::Place { area: a, measure: PlaceMeasure::Bloom, at_least: 0.5, hold_seconds: 0 };
    assert!(check_place_objectives(&[("no-hold", no_hold)]).unwrap_err().contains("hold_seconds"));

    let big = area([0, 0, 0], [200, 4, 10]);
    let mut huge = place_def(0.55, 20, big);
    huge.arena = Some(grey_arena(big, 0.05));
    assert!(check_place_objectives(&[("huge", huge)]).unwrap_err().contains("wider"));

    // No arena at all.
    let err = check_place_objectives(&[("no-arena", place_def(0.55, 20, a))]).unwrap_err();
    assert!(err.contains("no-arena") && err.contains("arena"), "{err}");

    // The drained row does not cover the area.
    let mut elsewhere = place_def(0.55, 20, a);
    elsewhere.arena = Some(grey_arena(area([100, 0, 100], [110, 4, 110]), 0.05));
    assert!(check_place_objectives(&[("elsewhere", elsewhere)]).unwrap_err().contains("grey"));

    // It covers the area, but not below the goal: it would start alive.
    let mut alive = place_def(0.55, 20, a);
    alive.arena = Some(grey_arena(a, 0.9));
    assert!(check_place_objectives(&[("alive", alive)]).unwrap_err().contains("start grey"));
}

#[test]
fn a_place_is_an_allowed_leaf_and_a_nested_objective_still_is_not() {
    let a = area([0, 0, 0], [8, 4, 8]);
    let place = || Objective::Place { area: a, measure: PlaceMeasure::Bloom, at_least: 0.5, hold_seconds: 5 };
    let act = || Objective::Action { event: ChallengeEvent::CraftItem { item: None }, count: 1 };
    for obj in [
        place(),
        Objective::Sequence { steps: vec![act(), place()] },
        Objective::Checklist { items: vec![place(), act()] },
        Objective::AnyOf { routes: vec![route("grow", place()), route("craft", act())] },
    ] {
        check_sequence_and_checklist_leaves_are_actions(&[("ok", fixture_def(obj))])
            .unwrap_or_else(|e| panic!("a Place leaf must be allowed: {e}"));
    }
    // A Timed leaf next to a Place is still caught.
    let bad = Objective::Checklist { items: vec![place(), Objective::Timed { ticks: 10 }] };
    let err = check_sequence_and_checklist_leaves_are_actions(&[("bad", fixture_def(bad))]).unwrap_err();
    assert!(err.contains("step 1"), "{err}");
}

#[test]
fn check_arena_fills_bites_on_a_typo_a_huge_fill_and_a_bad_level() {
    let mut def = fixture_def(Objective::FreeRoam);
    def.arena = Some(ArenaSetup {
        fills: vec![crate::scenario::ArenaFill { from: [0, 0, 0], to: [3, 0, 3], block: "stoen".into() }],
        ..Default::default()
    });
    assert!(check_arena_fills_and_drained(&[("typo", def.clone())]).unwrap_err().contains("stoen"));
    def.arena = Some(ArenaSetup {
        fills: vec![crate::scenario::ArenaFill { from: [0, 0, 0], to: [200, 20, 200], block: "stone".into() }],
        ..Default::default()
    });
    assert!(check_arena_fills_and_drained(&[("huge", def.clone())]).unwrap_err().contains("cap"));
    def.arena = Some(grey_arena(area([0, 0, 0], [3, 0, 3]), 1.5));
    assert!(check_arena_fills_and_drained(&[("level", def)]).unwrap_err().contains("level"));
}

// ─────────────────────────────────────────────────────────────────────────
// Check 8 — unlock by doing (Trials in Two Acts §A.5): every hidden trial can
// actually appear
// ─────────────────────────────────────────────────────────────────────────

/// Every `unlock` names something real and every trial is reachable from the
/// front shelf: `after` tokens exist, each unlock has a clause and a hint, and
/// iterating "visible from the start, or `on` an event (which can happen in the
/// player's own world), or every `after` reachable" reaches every trial — so
/// there is no unlock cycle and no orphan.
fn check_unlocks(defs: &[(&str, ScenarioDef)]) -> Result<(), String> {
    let tokens: HashSet<&str> = defs.iter().map(|(t, _)| *t).collect();
    for (token, def) in defs {
        let Some(u) = &def.unlock else { continue };
        if u.on.is_empty() && u.after.is_empty() {
            return Err(format!("{token}: `unlock` has neither `on` nor `after`, so it never appears."));
        }
        if u.hint.trim().is_empty() {
            return Err(format!("{token}: `unlock.hint` is empty — every hidden trial needs a one-line nudge."));
        }
        for a in &u.after {
            if !tokens.contains(a.as_str()) {
                return Err(format!("{token}: `unlock.after` names \"{a}\", which is not a bundled trial token."));
            }
        }
    }
    let mut reachable: HashSet<&str> = HashSet::new();
    loop {
        let before = reachable.len();
        for (token, def) in defs {
            let ok = match &def.unlock {
                None => true,
                Some(u) => !u.on.is_empty() || u.after.iter().all(|a| reachable.contains(a.as_str())),
            };
            if ok {
                reachable.insert(token);
            }
        }
        if reachable.len() == before {
            break;
        }
    }
    let mut stuck: Vec<&str> = defs.iter().map(|(t, _)| *t).filter(|t| !reachable.contains(t)).collect();
    stuck.sort();
    if !stuck.is_empty() {
        return Err(format!(
            "these trials can never appear (an unlock cycle, or `after` a trial that itself never \
             appears): {stuck:?}. Every trial must be reachable from the front shelf."
        ));
    }
    Ok(())
}

#[test]
fn every_unlock_is_reachable_from_the_front_shelf() {
    check_unlocks(&all_bundled_defs()).unwrap_or_else(|e| panic!("{e}"));
}

fn unlocked_after(after: &[&str]) -> ScenarioDef {
    let mut def = fixture_def(Objective::Action { event: ChallengeEvent::KillMob, count: 1 });
    def.unlock = Some(Box::new(crate::trials_unlock::TrialUnlock {
        on: vec![],
        after: after.iter().map(|s| s.to_string()).collect(),
        hint: "Something about raiders\u{2026}".into(),
    }));
    def
}

#[test]
fn check_unlocks_bites_on_an_unknown_token_a_cycle_and_a_missing_hint() {
    let front = fixture_def(Objective::Action { event: ChallengeEvent::KillMob, count: 1 });
    let err = check_unlocks(&[("front", front.clone()), ("a", unlocked_after(&["nope"]))]).unwrap_err();
    assert!(err.contains("nope"), "{err}");
    let err = check_unlocks(&[
        ("front", front.clone()),
        ("a", unlocked_after(&["b"])),
        ("b", unlocked_after(&["a"])),
    ])
    .unwrap_err();
    assert!(err.contains("[\"a\", \"b\"]"), "{err}");
    let mut no_hint = unlocked_after(&["front"]);
    no_hint.unlock.as_mut().unwrap().hint.clear();
    assert!(check_unlocks(&[("front", front.clone()), ("c", no_hint)]).unwrap_err().contains("hint"));
    // A chain from the front shelf is fine.
    check_unlocks(&[("front", front), ("a", unlocked_after(&["front"])), ("b", unlocked_after(&["a"]))])
        .expect("a chain from the front shelf is reachable");
}

// ─────────────────────────────────────────────────────────────────────────
// An arena needs ground it can trust
// ─────────────────────────────────────────────────────────────────────────

/// An arena writes its cells at offsets from the spawn cell, so on random
/// natural terrain its blocks can be buried or float, and a mob can spawn in
/// rock or over a drop (First Light's campfire and the Raiders' brigands did,
/// on four of five test worlds). A bundled Challenge with an `arena` must
/// therefore name its ground: a `world_type` (`"flat"` for a plain floor) or a
/// fixed `arena_seed`. And an arena on a natural world (not flat, not the
/// Workshop) must stand on a `pad` on a pinned `arena_seed`, with every cell it
/// writes on the pad (`dressed_arenas::check_pad`; the world itself is proven
/// by `dressed_arenas::every_dressed_arena_stands_level_on_its_pinned_seed`).
fn check_every_arena_trial_names_its_ground(defs: &[(&str, ScenarioDef)]) -> Result<(), String> {
    for (token, def) in defs {
        let Some(arena) = &def.arena else { continue };
        if def.world_type.is_none() && def.arena_seed.is_none() {
            return Err(format!(
                "{token}: has an `arena` but sets neither `world_type` nor `arena_seed`, so it is laid on \
                 random terrain where its blocks can be buried or float and its mobs can spawn in rock. \
                 Fix: add `\"world_type\": \"flat\"` to explorer-{token}.json, or a pinned `arena_seed` \
                 and a `pad` (docs/authoring/trials.md §1)."
            ));
        }
        super::dressed_arenas::check_pad(token, def, arena)?;
    }
    Ok(())
}

#[test]
fn every_arena_trial_names_its_ground() {
    check_every_arena_trial_names_its_ground(&all_bundled_defs()).unwrap_or_else(|e| panic!("{e}"));
}

#[test]
fn check_every_arena_trial_names_its_ground_bites_on_an_arena_with_no_ground() {
    let mut def = fixture_def(Objective::Action { event: ChallengeEvent::KillMob, count: 1 });
    def.arena = Some(ArenaSetup::default());
    let err = check_every_arena_trial_names_its_ground(&[("floating", def.clone())])
        .expect_err("an arena on random terrain must be rejected");
    assert!(err.contains("floating") && err.contains("world_type"), "{err}");
    def.world_type = Some("flat".to_string());
    check_every_arena_trial_names_its_ground(&[("grounded", def.clone())]).expect("a flat arena passes");
    def.world_type = None;
    def.arena_seed = Some(180);
    let err = check_every_arena_trial_names_its_ground(&[("seeded", def.clone())])
        .expect_err("a natural world with no pad must be rejected");
    assert!(err.contains("seeded") && err.contains("pad"), "{err}");
    def.arena.as_mut().unwrap().pad =
        Some(crate::scenario::ArenaPad { from: [-3, -3], to: [3, 3], floor: "grass".into(), under: "dirt".into(), clear: 8, blend: 3 });
    check_every_arena_trial_names_its_ground(&[("seeded", def.clone())]).expect("a fixed seed and a pad name its ground");
    // A small pad far from the spawn: under the column cap, but over its reach.
    def.arena.as_mut().unwrap().pad = Some(crate::scenario::ArenaPad {
        from: [10_000, 10_000],
        to: [10_002, 10_002],
        floor: "grass".into(),
        under: "dirt".into(),
        clear: 8,
        blend: 3,
    });
    let err = check_every_arena_trial_names_its_ground(&[("far", def)]).expect_err("a far-off pad must be rejected");
    assert!(err.contains("far") && err.contains("reaches"), "{err}");
}

// ─────────────────────────────────────────────────────────────────────────
// StandOn, GrappleHook and a blimp's starting gas
// ─────────────────────────────────────────────────────────────────────────

/// Does the arena lay at least one block of `id`, as a single block or in a fill?
fn arena_lays(arena: Option<&ArenaSetup>, id: BlockId) -> bool {
    let is = |name: &str| resolve_item(name, 1).ok().and_then(|s| s.item.as_block()) == Some(id);
    arena.is_some_and(|a| a.blocks.iter().any(|b| is(&b.block)) || a.fills.iter().any(|f| is(&f.block)))
}

/// A `StandOn` leaf names a block (an unnamed one is never looked for, so it
/// could never complete) that the arena lays; it is never an unlock `on` event
/// (it is only looked for while a trial has it open); a `GrappleHook` leaf's
/// kit holds a grappling hook; and an arena mob's `gas` is `"full"`, on a blimp.
fn check_stand_on_hook_and_gas(defs: &[(&str, ScenarioDef)]) -> Result<(), String> {
    for (token, def) in defs {
        for (event, _) in collect_leaf_events(&def.objective) {
            match event {
                ChallengeEvent::StandOn { block: None, .. } => {
                    return Err(format!(
                        "{token}: a StandOn leaf must name its block (`{{\"StandOn\": {{\"block\": 73}}}}`); \
                         an unnamed one is never looked for and can never complete."
                    ));
                }
                ChallengeEvent::StandOn { block: Some(id), .. } if !arena_lays(def.arena.as_ref(), *id) => {
                    return Err(format!(
                        "{token}: a StandOn leaf waits for block id {id}, but the arena never lays one. \
                         Add the marked spot to arena.blocks or arena.fills."
                    ));
                }
                ChallengeEvent::StandOn { mounted: Some(m), .. } if !gives_mount(def, *m) => {
                    return Err(format!(
                        "{token}: a StandOn leaf says `\"mounted\": \"{m:?}\"`, but nothing in the trial gives \
                         that mount. A Steed or Blimp needs that mob in arena.mobs; a Cart needs a cart in the kit."
                    ));
                }
                ChallengeEvent::GrappleHook
                    if !def.kit.iter().any(|k| {
                        resolve_item(&k.name, 1).is_ok_and(|s| crate::grapple::is_hook(Some(&s.item)))
                    }) =>
                {
                    return Err(format!(
                        "{token}: a GrappleHook leaf needs a grappling hook in the kit (`\"grappling_hook\"`)."
                    ));
                }
                _ => {}
            }
        }
        if let Some(u) = &def.unlock
            && u.on.iter().any(|e| matches!(e, ChallengeEvent::StandOn { .. }))
        {
            return Err(format!(
                "{token}: StandOn is only looked for while a trial has it open, so as an unlock `on` \
                 event it would never fire. Unlock this trial `after` another, or on another event."
            ));
        }
        for m in def.arena.iter().flat_map(|a| a.mobs.iter()) {
            if let Some(gas) = &m.gas
                && (gas != "full" || MobType::from_name(&m.mob) != Some(MobType::Blimp))
            {
                return Err(format!(
                    "{token}: arena mob {} has `\"gas\": \"{gas}\"`; `gas` is only for a blimp, and \
                     its one value is \"full\".",
                    m.mob
                ));
            }
        }
    }
    Ok(())
}

/// Does the trial give a seat this mount to ride: the mob in its arena, or a
/// cart in its kit?
fn gives_mount(def: &ScenarioDef, m: crate::scenario::Mount) -> bool {
    use crate::scenario::Mount;
    let mut mobs = def.arena.iter().flat_map(|a| a.mobs.iter()).filter_map(|am| MobType::from_name(&am.mob));
    match m {
        Mount::Blimp => mobs.any(|k| k == MobType::Blimp),
        Mount::Steed => mobs.any(|k| k != MobType::Blimp && crate::mob::is_rideable(k)),
        Mount::Cart => {
            let cart = resolve_item("cart", 1).ok().map(|s| s.item);
            cart.is_some() && def.kit.iter().any(|k| resolve_item(&k.name, 1).ok().map(|s| s.item) == cart)
        }
    }
}

#[test]
fn stand_on_hook_and_gas_rows_are_sound() {
    check_stand_on_hook_and_gas(&all_bundled_defs()).unwrap_or_else(|e| panic!("{e}"));
}

#[test]
fn check_stand_on_hook_and_gas_bites() {
    let amethyst = Some(crate::block::AMETHYST_BLOCK);
    // An unnamed StandOn.
    let def = fixture_def(Objective::Action { event: ChallengeEvent::StandOn { block: None, mounted: None }, count: 1 });
    assert!(check_stand_on_hook_and_gas(&[("unnamed", def)]).unwrap_err().contains("name its block"));
    // A StandOn on a block the arena never lays, then laid by a fill.
    let mut def = fixture_def(Objective::Action { event: ChallengeEvent::StandOn { block: amethyst, mounted: None }, count: 1 });
    def.arena = Some(ArenaSetup::default());
    assert!(check_stand_on_hook_and_gas(&[("bare", def.clone())]).unwrap_err().contains("never lays"));
    def.arena.as_mut().unwrap().fills.push(crate::scenario::ArenaFill {
        from: [4, -1, -1],
        to: [6, -1, 1],
        block: "amethyst".to_string(),
    });
    check_stand_on_hook_and_gas(&[("pad", def.clone())]).expect("a pad laid by a fill counts");
    // StandOn as an unlock event.
    let mut unlock = fixture_def(Objective::Action { event: ChallengeEvent::KillMob, count: 1 });
    unlock.unlock = Some(Box::new(crate::trials_unlock::TrialUnlock {
        after: vec![],
        on: vec![ChallengeEvent::StandOn { block: amethyst, mounted: None }],
        hint: "Somewhere purple".to_string(),
    }));
    assert!(check_stand_on_hook_and_gas(&[("unlock", unlock)]).unwrap_err().contains("unlock"));
    // A riding leaf whose trial gives no such mount, then one that does.
    let mut ride = def.clone();
    ride.objective = Objective::Action {
        event: ChallengeEvent::StandOn { block: amethyst, mounted: Some(crate::scenario::Mount::Cart) },
        count: 1,
    };
    assert!(check_stand_on_hook_and_gas(&[("nocart", ride.clone())]).unwrap_err().contains("gives"));
    ride.kit.push(crate::scenario::KitItem { name: "cart".to_string(), count: 1 });
    check_stand_on_hook_and_gas(&[("cart", ride)]).expect("the kit holds the cart");
    // A hook trial with no hook, then with one.
    let mut hook = fixture_def(Objective::Action { event: ChallengeEvent::GrappleHook, count: 1 });
    assert!(check_stand_on_hook_and_gas(&[("nohook", hook.clone())]).unwrap_err().contains("grappling hook"));
    hook.kit.push(crate::scenario::KitItem { name: "grappling_hook".to_string(), count: 1 });
    check_stand_on_hook_and_gas(&[("hook", hook)]).expect("the kit holds the hook");
    // Gas on a horse, and a gas value the engine does not know.
    let mut gas = fixture_def(Objective::Action { event: ChallengeEvent::RideEntity, count: 1 });
    gas.arena = Some(ArenaSetup {
        mobs: vec![crate::scenario::ArenaMob { at: [3, 0, 0], mob: "horse".to_string(), count: 1, gas: Some("full".to_string()) }],
        ..ArenaSetup::default()
    });
    assert!(check_stand_on_hook_and_gas(&[("horse", gas.clone())]).unwrap_err().contains("only for a blimp"));
    gas.arena.as_mut().unwrap().mobs[0].mob = "blimp".to_string();
    check_stand_on_hook_and_gas(&[("blimp", gas.clone())]).expect("a full blimp is fine");
    gas.arena.as_mut().unwrap().mobs[0].gas = Some("half".to_string());
    assert!(check_stand_on_hook_and_gas(&[("half", gas)]).unwrap_err().contains("\"full\""));
}

// ─────────────────────────────────────────────────────────────────────────
// The island's clock corner
// ─────────────────────────────────────────────────────────────────────────

/// `Ok` when the clock corner has a doorway for every trial that stands in it.
/// The corner holds [`CLOCK_DOORWAYS`](crate::trials_island_layout::CLOCK_DOORWAYS)
/// (one on each side of the running track) and does not grow: a trial past it
/// would get no doorway on the island, silently.
fn check_clock_corner_fits(tokens: &[&str]) -> Result<(), String> {
    let cap = crate::trials_island_layout::CLOCK_DOORWAYS;
    if tokens.len() <= cap {
        return Ok(());
    }
    Err(format!(
        "{} trials stand in the island's clock corner ({}), which holds {cap} doorways: the ones past {cap} \
         would have no doorway on the island. Put the trial on another shelf (its TrialType in TRIAL_ORDER), \
         or give the clock corner a second ring in trials_island_layout.rs (layout's clock loop, \
         CLOCK_DOORWAYS) and cover it in trials_island_layout_tests.",
        tokens.len(),
        tokens.join(", ")
    ))
}

#[test]
fn every_clock_trial_has_a_doorway_on_the_island() {
    let tokens: Vec<&str> = crate::trials_island_build::inputs(&crate::trials::TrialBests::default())
        .into_iter()
        .filter(|s| s.district == crate::trials_island_layout::District::Clock)
        .map(|s| s.token)
        .collect();
    check_clock_corner_fits(&tokens).unwrap();
}

#[test]
fn check_clock_corner_fits_bites_on_one_trial_too_many() {
    let cap = crate::trials_island_layout::CLOCK_DOORWAYS;
    let five: Vec<&str> = ["a", "b", "c", "d", "e", "f"].into_iter().take(cap + 1).collect();
    assert!(check_clock_corner_fits(&five[..cap]).is_ok());
    let err = check_clock_corner_fits(&five).unwrap_err();
    assert!(err.contains("clock corner"), "{err}");
}
