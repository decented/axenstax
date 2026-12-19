//! Content checks for the bundled Trials: wording that misled players, the
//! length of Satoshi's opening line, and the act-two trials that need no engine
//! code (The Long Table, The Bookbinder, Common Ground).
use super::*;

/// Every authored text surface of one trial, desktop and touch.
fn corpus(token: &str, display: &str) -> String {
    let def = named_builtin_def(token).unwrap();
    let (tag, how) = challenge_help(token);
    let (intro, hint) = trial_satoshi(token);
    let (t_intro, t_hint) = trial_satoshi_touch(token);
    let mut parts = vec![
        display.to_string(),
        tag.to_string(),
        how.to_string(),
        intro.to_string(),
        hint.to_string(),
        t_intro.to_string(),
        t_hint.to_string(),
        trial_satoshi_end(token).to_string(),
        trial_satoshi_halfway(token).to_string(),
    ];
    parts.extend(trial_task_labels(token).iter().map(|s| s.to_string()));
    if let Some(u) = &def.unlock {
        parts.push(u.hint.clone());
    }
    parts.join("\n")
}

#[test]
fn first_light_desktop_steps_name_fuel_and_lighting() {
    let (_, steps) = challenge_help("onboarding");
    let (_, tip) = trial_satoshi("onboarding");
    for text in [steps, tip] {
        let lower = text.to_lowercase();
        assert!(lower.contains("fuel"), "no fuel in {text:?}");
        assert!(lower.contains("flint and steel"), "no flint and steel in {text:?}");
    }
    assert!(steps.to_lowercase().contains("light"), "the steps never say to light the fire: {steps:?}");
    // The task label and the steps agree on one word for what you build.
    assert!(trial_task_labels("onboarding")[2].contains("shelter"));
    assert!(steps.contains("shelter") && !steps.contains("low wall."), "{steps:?}");
}

#[test]
fn the_quarry_tip_is_not_its_halfway_line() {
    let (_, tip) = trial_satoshi("grey-quarry");
    let halfway = trial_satoshi_halfway("grey-quarry");
    assert!(!halfway.is_empty() && !tip.is_empty());
    assert_ne!(tip, halfway, "the Steps tip must not give away the halfway moment");
    assert!(!tip.contains("Something moved in"));
    assert_eq!(trial_satoshi_halfway("mine"), "");
    let display = named_builtin_def("grey-quarry").unwrap().display_name;
    assert_eq!(trial_satoshi_halfway_for_display(&display), halfway);
}

#[test]
fn no_trial_text_says_minecart() {
    for (token, display) in challenge_listing() {
        let hits = crate::copy_lint::banned_in(&corpus(token, &display), &["minecart", "minecarts"]);
        assert!(hits.is_empty(), "{token} says {hits:?}; the game calls it a cart");
    }
}

/// Satoshi's opening line is one short line (the long how-to lives in
/// `challenge_help`). 140 characters is two lines on the card.
#[test]
fn satoshi_opens_with_one_short_line() {
    for (token, _) in challenge_listing() {
        let (intro, _) = trial_satoshi(token);
        assert!(intro.chars().count() <= 140, "{token}: {} characters: {intro:?}", intro.chars().count());
    }
    for race in crate::trials::CATALOG {
        let (intro, _) = trial_satoshi(race.id);
        assert!(intro.chars().count() <= 140, "race {}: {intro:?}", race.id);
    }
}

fn play(token: &str, events: &[ChallengeEvent]) -> ScenarioState {
    let mut s = ScenarioState::new(named_builtin_def(token).unwrap());
    for ev in events {
        assert!(!s.is_ended(), "{token} ended before {ev:?}");
        s.on_event(ev.clone());
    }
    s
}

#[test]
fn the_long_table_ends_when_the_feast_is_held() {
    let table = ChallengeEvent::PlaceBlock { block: Some(crate::block::FEAST_TABLE) };
    // The feast alone is not enough: the table goes down first.
    assert!(!play("long-table", &[ChallengeEvent::HoldFeast]).is_ended());
    assert!(play("long-table", &[table.clone(), ChallengeEvent::HoldFeast]).is_ended());
    let def = named_builtin_def("long-table").unwrap();
    assert!(def.kit.iter().any(|k| k.name == "feast_table") && def.kit.iter().any(|k| k.name == "bread"));
    let villagers = def.arena.unwrap().mobs.iter().filter(|m| m.mob == "villager").map(|m| u32::from(m.count)).sum::<u32>();
    assert!(villagers >= 1, "a feast needs a guest");
}

#[test]
fn the_bookbinder_ends_on_a_book_and_quill_and_never_asks_for_writing() {
    let book = ChallengeEvent::CraftItem { item: Some(crate::item_kind::ItemKind::Material(MaterialId::Book)) };
    let quill = ChallengeEvent::CraftItem { item: Some(crate::item_kind::ItemKind::Book) };
    assert!(!play("bookbinder", &[quill.clone()]).is_ended(), "the Book comes first");
    assert!(play("bookbinder", &[book, quill]).is_ended());
    let def = named_builtin_def("bookbinder").unwrap();
    // Only crafting counts: nothing in the objective is a sign or a book being written.
    let Objective::Sequence { steps } = &def.objective else { panic!("a sequence") };
    assert!(steps.iter().all(|s| matches!(s, Objective::Action { event: ChallengeEvent::CraftItem { .. }, .. })));
    let text = corpus("bookbinder", &def.display_name).to_lowercase();
    let hits = crate::copy_lint::banned_in(&text, &["chat", "message", "messages", "messaging", "social", "safe", "write", "writing", "sign"]);
    assert!(hits.is_empty(), "the Bookbinder's words never ask for writing or call a book chat: {hits:?}");
}

#[test]
fn common_ground_ends_after_a_commons_and_eight_blocks() {
    let place = ChallengeEvent::PlaceBlock { block: Some(crate::block::OAK_PLANKS) };
    let mut evs = vec![ChallengeEvent::ClaimCommons];
    evs.extend(std::iter::repeat_n(place.clone(), 7));
    assert!(!play("common-ground", &evs).is_ended());
    evs.push(place);
    assert!(play("common-ground", &evs).is_ended());
    // Blocks first do not count: the stone comes first.
    let early: Vec<_> = std::iter::repeat_n(ChallengeEvent::PlaceBlock { block: None }, 8).collect();
    assert!(!play("common-ground", &early).is_ended());
}

#[test]
fn the_act_two_trials_keep_to_the_hard_lines() {
    for token in ["long-table", "common-ground", "bookbinder"] {
        let display = named_builtin_def(token).unwrap().display_name;
        let text = corpus(token, &display).to_lowercase();
        // No number of people, no rank or score, never "safe".
        let hits = crate::copy_lint::banned_in(&text, &["safe", "score", "rank", "points", "leaderboard"]);
        assert!(hits.is_empty(), "{token}: {hits:?}");
    }
}

#[test]
fn the_bookbinders_kit_makes_a_book_then_a_quill_and_the_events_match_what_is_made() {
    use crate::crafting::{match_recipe, CraftSlot, BOOK_PATTERN};
    use crate::item_kind::ItemKind;
    let def = named_builtin_def("bookbinder").unwrap();
    let kit: Vec<_> = def
        .kit
        .iter()
        .map(|k| crate::commands::builtins::give::resolve_item(&k.name, k.count).unwrap())
        .collect();
    let has = |m: MaterialId, n: u8| kit.iter().any(|s| s.item == crate::item::Item::Material(m) && s.count >= n);
    assert!(has(MaterialId::PapyrusSheet, 3) && has(MaterialId::Leather, 1));
    assert!(has(MaterialId::Feather, 1) && has(MaterialId::BlackDye, 1));
    // The Book, laid as the recipe card shows it, is what the first step asks for.
    let book = match_recipe(&BOOK_PATTERN).expect("the Book recipe");
    let want_book = ItemKind::Material(MaterialId::Book);
    assert_eq!(ItemKind::of(&book.item), want_book);
    // Then the Book, the Feather and the Black Dye in one row.
    let e = CraftSlot::Empty;
    let m = CraftSlot::Material;
    let row = [m(MaterialId::Book), m(MaterialId::Feather), m(MaterialId::BlackDye)];
    let quill = match_recipe(&[row, [e; 3], [e; 3]]).expect("the Book and Quill recipe");
    assert_eq!(ItemKind::of(&quill.item), ItemKind::Book);
    let Objective::Sequence { steps } = &def.objective else { panic!("a sequence") };
    let wants: Vec<_> = steps
        .iter()
        .map(|s| match s {
            Objective::Action { event: ChallengeEvent::CraftItem { item: Some(k) }, .. } => *k,
            other => panic!("not a craft step: {other:?}"),
        })
        .collect();
    assert_eq!(wants, vec![want_book, ItemKind::Book]);
}
