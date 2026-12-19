//! The loop round a Trial. "Try again" gives a fresh trial (a Challenge in its
//! arena is relaunched through the same path as the gallery's Play,
//! `GameState::relaunch_in_fresh_arena`), "Keep playing" closes the end card
//! and leaves the finished run where it is, and "Next: <title>" launches the
//! next trial the gallery would show this player (`trials_unlock::next_trial`).
//! The HUD names a trial by its short title (`trial_title`).

use crate::scenario::ScenarioDef;
use crate::trials::{TrialBests, TrialRef, TRIAL_ORDER};
use crate::trials_unlock::{next_trial, ref_token, shown_tokens};

/// A trial's short title: its display name before the dash ("Bring the Wall
/// Down — blast open the raider's wall…" → "Bring the Wall Down"). The one
/// split every Trials surface uses: the badge, the start toast, the Steps
/// title, the end card, the gallery's cards, the J board and the home tile.
pub fn trial_title(display: &str) -> &str {
    trial_title_and_premise(display).0
}

/// A display name split at its dash into the short title and the premise after
/// it (`""` when there is no dash). See [`trial_title`].
pub fn trial_title_and_premise(display: &str) -> (&str, &str) {
    display.split_once(" \u{2014} ").map_or((display.trim(), ""), |(title, premise)| (title.trim(), premise))
}

/// The launchable def for a trial in `TRIAL_ORDER` (a challenge token or a
/// race id), as the gallery's Play launches it.
pub fn def_for(token: &str) -> Option<ScenarioDef> {
    let (_, tref) = TRIAL_ORDER.iter().find(|(_, r)| ref_token(r) == token)?;
    match *tref {
        TrialRef::Challenge(t) => crate::scenario::named_builtin_def(t),
        TrialRef::Race(id) => crate::trials::find_def(id).map(crate::trials::race_scenario_def),
    }
}

/// The short title of a trial in `TRIAL_ORDER`.
pub fn title_for(token: &str) -> Option<String> {
    def_for(token).map(|d| trial_title(&d.display_name).to_string())
}

/// The trial the end card's "Next" launches.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NextUp {
    pub token: &'static str,
    pub title: String,
}

/// What the end card offers beyond the run, worked out once when it shows.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Settled {
    pub next: Option<NextUp>,
    /// Short titles of the trials this run made appear, in `TRIAL_ORDER` order.
    pub new_trials: Vec<String>,
}

impl Settled {
    /// The end card's one line about what this run unlocked.
    pub fn new_line(&self) -> Option<String> {
        match self.new_trials.as_slice() {
            [] => None,
            [one] => Some(format!("New trial: {one}")),
            many => Some(format!("New trials: {}", many.join(", "))),
        }
    }
}

/// Work out Next and the fresh unlocks for a finished run of `token` (`None`
/// for a trial that is not bundled), given what the gallery showed when the
/// run began.
pub fn settle(token: Option<&str>, shown_before: &[&str], bests: &TrialBests, show_all: bool) -> Settled {
    let fresh: Vec<&'static str> =
        shown_tokens(bests, show_all).into_iter().filter(|t| !shown_before.contains(t)).collect();
    let next = next_trial(token.unwrap_or(""), bests, show_all, &fresh)
        .and_then(|t| title_for(t).map(|title| NextUp { token: t, title }));
    Settled { next, new_trials: fresh.iter().filter_map(|t| title_for(t)).collect() }
}

/// What the end card offers in this session: in a networked one (hosting for
/// others, or joined) there is no Next, as there is no arena hop there without
/// dropping people (review 2026-12-19, #2).
pub fn offered(mut settled: Settled, networked: bool) -> Settled {
    if networked {
        settled.next = None;
    }
    settled
}

/// The token "Play again" remembers for a launched `def`: a bundled race's id,
/// or a bundled challenge's token from its display name. `None` for anything
/// else (Satori Rush, Dig Dash, the island, an outside def).
pub fn play_again_token(def: &ScenarioDef) -> Option<&'static str> {
    match &def.trial_race {
        Some(id) => crate::postcard::token_for_race(id),
        None => crate::postcard::token_for_challenge(&def.display_name),
    }
}

/// The end card's state for one run, held on `GameState` (reset whenever a
/// scenario starts or the world changes).
#[derive(Clone, Debug, Default)]
pub struct EndCard {
    /// "Keep playing" was pressed: the card stays closed for this run.
    pub closed: bool,
    /// What the gallery showed when the run began.
    shown_before: Vec<&'static str>,
    settled: Option<Settled>,
}

impl EndCard {
    /// A run starting now.
    pub fn begin(bests: &TrialBests, show_all: bool) -> Self {
        Self { closed: false, shown_before: shown_tokens(bests, show_all), settled: None }
    }

    /// What the card worked out, once it has shown.
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn settled(&self) -> Option<&Settled> {
        self.settled.as_ref()
    }

    /// Next and the fresh unlocks, worked out on the card's first frame (after
    /// the run is marked done) and kept for the card's life.
    pub fn settle(&mut self, token: Option<&str>, bests: &TrialBests, show_all: bool) -> &Settled {
        let before = &self.shown_before;
        self.settled.get_or_insert_with(|| settle(token, before, bests, show_all))
    }
}

/// The gallery's per-device "Show every trial" switch, as the end card reads it.
pub(crate) fn show_every_trial() -> bool {
    crate::graphics_settings::show_every_trial()
}

impl crate::GameState {
    /// Is a Challenge end card up: the run has ended on a blocking card and
    /// "Keep playing" has not closed it.
    pub(crate) fn scenario_end_card_up(&self) -> bool {
        !self.trial_end.closed && self.scenario.as_ref().is_some_and(|s| s.shows_blocking_end_card())
    }

    /// "Play again" remembers a trial once it has started in its own world:
    /// called from the one install of a launched trial, so a refused or failed
    /// launch remembers nothing, and Next and Try again count as well as the
    /// gallery, the island and the J board. An overlay run is never remembered.
    pub(crate) fn note_trial_started(&mut self, def: &ScenarioDef) {
        let Some(token) = play_again_token(def) else { return };
        crate::graphics_settings::set_last_trial(token);
        #[cfg(test)]
        self.trials_started.push(token);
    }

    /// The end card's "Keep playing": close the card and leave the finished
    /// run in place. The scenario stays ended, so nothing fires again; the
    /// badge reads "Done", and the pause menu's Leave is the way out.
    pub(crate) fn keep_playing(&mut self) {
        self.trial_end.closed = true;
        if !self.p0_ui_modal_open() {
            self.capture_cursor();
        }
    }

    /// The end card's "Next: <title>": launch that trial in a fresh arena,
    /// exactly as the gallery's Play would.
    pub(crate) fn play_next_trial(&mut self, token: &'static str) {
        if self.handover_blocks_world_action() {
            return;
        }
        // The card offers no Next online (`offered`); this holds whatever asks.
        if self.networked() {
            self.toast = Some((
                crate::world_exit::ARENA_ONLINE_REFUSAL.to_string(),
                web_time::Instant::now() + std::time::Duration::from_secs(5),
            ));
            return;
        }
        let Some(def) = def_for(token) else { return };
        self.relaunch_in_fresh_arena(def, Some(token));
    }

    /// The pause menu's "Try Again": the same restart as the end card's (a
    /// race re-arms in place; a Challenge in its arena gets a fresh one).
    pub(crate) fn pause_try_again(&mut self) {
        if let Some(id) = self.active_trial.as_ref().map(|at| at.id.clone()) {
            self.trial_try_again(&id);
        } else {
            self.scenario_try_again();
        }
        // Still here (an in-place restart, or a save that failed): play on.
        if matches!(self.mode, crate::GameMode::Paused { .. }) {
            self.mode = crate::GameMode::Playing;
            self.reset_tick_timing();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_short_title_is_the_part_before_the_dash() {
        assert_eq!(trial_title("Bring the Wall Down \u{2014} blast open the wall"), "Bring the Wall Down");
        assert_eq!(trial_title("The Sprint"), "The Sprint");
        for (_, display) in crate::scenario::challenge_listing() {
            let title = trial_title(&display);
            assert!(!title.is_empty() && !title.contains('\u{2014}'), "{display:?}");
        }
    }

    #[test]
    fn every_trial_in_the_order_has_a_def_and_a_title() {
        for (_, r) in TRIAL_ORDER {
            let t = ref_token(r);
            assert!(def_for(t).is_some(), "{t}");
            assert!(title_for(t).is_some_and(|s| !s.is_empty()), "{t}");
        }
        assert!(def_for("trials-island").is_none());
    }

    #[test]
    fn a_run_that_unlocks_a_trial_says_so_and_offers_it_next() {
        let mut bests = TrialBests::default();
        let card = EndCard::begin(&bests, false);
        // The run caught a fish: the fishing trial appears.
        crate::trials_unlock::record_event_in(
            crate::trials_unlock::catalogue(),
            &mut bests,
            &crate::scenario::ChallengeEvent::CatchFish,
        );
        let mut card = card;
        let settled = card.settle(Some("onboarding"), &bests, false).clone();
        let fish = title_for("fish").unwrap();
        assert_eq!(settled.new_trials, vec![fish.clone()]);
        assert_eq!(settled.new_line(), Some(format!("New trial: {fish}")));
        assert_eq!(settled.next, Some(NextUp { token: "fish", title: fish }));
        // Worked out once: later changes do not move the card.
        bests.mark_challenge_done(&crate::scenario::named_builtin_def("fish").unwrap().display_name);
        assert_eq!(card.settle(Some("onboarding"), &bests, false), &settled);
    }

    /// Review 2026-12-19 #2: a networked end card offers no Next.
    #[test]
    fn a_networked_end_card_offers_no_next() {
        let bests = TrialBests::default();
        let mut card = EndCard::begin(&bests, false);
        let settled = card.settle(Some("mine"), &bests, false).clone();
        assert!(settled.next.is_some());
        assert_eq!(offered(settled.clone(), false), settled);
        let online = offered(settled.clone(), true);
        assert!(online.next.is_none(), "no Next while networked");
        assert_eq!(online.new_trials, settled.new_trials, "the unlock line stays");
    }

    /// Review 2026-12-19 #17: "Play again" remembers the token of what was
    /// launched, a race or a challenge, through every path.
    #[test]
    fn play_again_names_the_launched_trial() {
        for (_, r) in TRIAL_ORDER {
            let t = ref_token(r);
            assert_eq!(play_again_token(&def_for(t).unwrap()), Some(t), "{t}");
        }
        for other in ["satori-rush", "dig-dash", "trials-island"] {
            assert_eq!(play_again_token(&crate::scenario::named_builtin_def(other).unwrap()), None, "{other}");
        }
    }

    #[test]
    fn a_run_that_unlocks_nothing_offers_the_next_in_order() {
        let bests = TrialBests::default();
        let mut card = EndCard::begin(&bests, false);
        let settled = card.settle(Some("mine"), &bests, false);
        assert!(settled.new_trials.is_empty() && settled.new_line().is_none());
        assert_eq!(settled.next.as_ref().map(|n| n.token), Some("craft"));
    }
}
