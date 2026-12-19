//! Place trials and the turn (Tier 3): what a trial needs from the Places
//! system, kept apart from the bloom half in `place_trial.rs`.
//!
//! - **The pace of a trial world.** `WorldMeta.pace` is fixed when a world is
//!   made. A trial that founds a Place (First Hearth) names a pace in its
//!   tuning, and the fresh-arena launch writes it into the new world's meta
//!   through [`set_trial_world_pace`], the one named path for trial worlds
//!   (`pace_lint::only_the_named_paths_write_the_pace` lists it). Nothing writes
//!   it again: there is no command, and the `/scenario` overlay makes no world.
//! - **The tempo of the turn.** A Places step runs once every 20 ticks. In a
//!   fresh trial arena a scenario may run it several times on each of those
//!   ticks ([`effective_place_steps`]), the Places twin of the Grey Quarry's
//!   `bloom_time_scale`, so a Camp is minutes away rather than an hour.
//! - **The two trial events.** [`founded`] says whether a judged Hearth edit
//!   founded a new Place (the local placement arm fires
//!   `ChallengeEvent::FoundPlace` on it), and the per-tick glue fires
//!   `ChallengeEvent::PlaceCamp` once a Place in the trial world is a Camp.
//! - **Blight in a trial.** Every trial keeps blight off (`World::trial_running`)
//!   except one whose fresh arena asks for it (The Blight).
//!
//! Hard lines (CLAUDE.md, Tier 3): the turn belongs to a place, never a person,
//! so `PlaceCamp` is the place's fact and nothing here counts what anyone did.

use crate::places::state::{Places, Stage};
use crate::places_edit::HearthEdit;
use crate::scenario::ScenarioDef;

/// The most Places steps a trial may run per Places tick. Twenty steps a tick
/// is a twentieth of a second of the world's time per tick of the game's: past
/// that the step's own per-run work (three scan slots, the rungs) is wasted.
pub const MAX_PLACE_STEPS: u32 = 20;

/// The pace a trial may name in its tuning (`"world_pace": "sprint"`): the
/// three the create dialog offers, as their words.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TrialPace {
    Sprint,
    Steady,
    Saga,
}

impl TrialPace {
    /// `WorldMeta.pace`'s value for it (T §2.1: 1 Sprint, 2 Steady, 3 Saga).
    pub const fn value(self) -> u8 {
        match self {
            Self::Sprint => 1,
            Self::Steady => 2,
            Self::Saga => 3,
        }
    }
}

/// The pace a trial's fresh arena world is made with: its tuning's, or 0 (no
/// turn) when it names none. A Creative trial gets no turn, as the create
/// dialog gives a Creative world none.
pub fn trial_pace(def: &ScenarioDef) -> u8 {
    if def.game_mode.as_deref() == Some("creative") {
        return 0;
    }
    def.tuning.world_pace.map_or(0, TrialPace::value)
}

/// The fresh-arena launch's write of a trial world's pace (the menu's
/// `PlayScenario` arm, which makes the world's meta). The only trial path that
/// writes a pace.
pub fn set_trial_world_pace(meta: &mut crate::save::WorldMeta, def: &ScenarioDef) {
    meta.pace = trial_pace(def);
}

/// How many Places steps to run on this Places tick. A scenario's own
/// `place_steps` counts ONLY in a fresh trial arena; everywhere else (the
/// `/scenario` overlay, a world with no scenario) it is 1, so a trial can never
/// change the tempo of the player's own world.
pub fn effective_place_steps(scenario_steps: Option<u32>, fresh_arena: bool) -> u32 {
    match scenario_steps {
        Some(n) if fresh_arena => n.clamp(1, MAX_PLACE_STEPS),
        _ => 1,
    }
}

/// Did this judged Hearth edit found a new Place, now true in `places`? Only a
/// founding counts (`Placement::Found`): a restored Place or a village's hearth
/// is not one. Asked after `places_edit::apply`, which may drop a judgement that
/// no longer holds.
pub fn founded(edit: HearthEdit, places: &Places, cell: crate::places::state::Cell) -> bool {
    let HearthEdit::Place(crate::places::hearth::Placement::Found(key)) = edit else { return false };
    places.places.get(&key).is_some_and(|p| !p.removed() && p.hearth == Some(cell))
}

/// Is any standing Place in `places` a Camp or more (Food Plentiful)?
pub fn any_camp(places: &Places) -> bool {
    places.places.values().any(|p| !p.removed() && p.stage() >= Stage::Camp)
}

impl crate::GameState {
    /// The Places steps for this Places tick (see [`effective_place_steps`]).
    pub(crate) fn place_steps_now(&self) -> u32 {
        effective_place_steps(self.scenario.as_ref().map(|s| s.def().tuning.place_steps), self.scenario_fresh_arena)
    }

    /// May blight run although a trial is running? Only in the fresh arena of a
    /// trial that asks for it.
    pub(crate) fn trial_lets_blight_run(&self) -> bool {
        self.scenario_fresh_arena && self.scenario.as_ref().is_some_and(|s| s.def().tuning.blight)
    }

    /// Per tick, while a scenario runs in a world with a pace: fire
    /// `PlaceCamp` once, the first Places tick a Place here is a Camp.
    /// Never on a joined client: the host's Places it hears of are not this
    /// client's run (review 2026-12-19, #6).
    pub(crate) fn tick_place_turn_events(&mut self) {
        if self.joined() || self.world.pace == 0 || !crate::places_phase::is_step_tick(self.tick_counter) {
            return;
        }
        let Some(scn) = self.scenario.as_ref() else { return };
        if scn.is_ended() || scn.place_track().camp_told || !any_camp(&self.world.places) {
            return;
        }
        if let Some(scn) = self.scenario.as_mut() {
            scn.place_track_mut().camp_told = true;
        }
        self.fire_challenge(crate::scenario::ChallengeEvent::PlaceCamp);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scenario::named_builtin_def;

    #[test]
    fn a_trial_names_its_pace_and_creative_gets_none() {
        let mut def = named_builtin_def("grey-quarry").expect("bundled");
        assert_eq!(trial_pace(&def), 0, "no pace named: no turn");
        def.tuning.world_pace = Some(TrialPace::Sprint);
        assert_eq!(trial_pace(&def), 1);
        def.tuning.world_pace = Some(TrialPace::Saga);
        assert_eq!(trial_pace(&def), 3);
        // The words a trial writes, and every one is a pace the save knows.
        for (word, pace) in [("\"sprint\"", TrialPace::Sprint), ("\"steady\"", TrialPace::Steady), ("\"saga\"", TrialPace::Saga)] {
            assert_eq!(serde_json::from_str::<TrialPace>(word).unwrap(), pace);
            assert_eq!(crate::save::pace_from_word(word.trim_matches('"')), Some(pace.value()));
        }
        assert!(serde_json::from_str::<TrialPace>("\"fast\"").is_err(), "a word that is no pace does not parse");
        def.tuning.world_pace = Some(TrialPace::Steady);
        def.game_mode = Some("creative".into());
        assert_eq!(trial_pace(&def), 0, "a Creative world has no turn");
        let mut meta = crate::save::WorldMeta::new("t");
        def.game_mode = Some("survival".into());
        set_trial_world_pace(&mut meta, &def);
        assert_eq!(meta.pace, 2);
    }

    #[test]
    fn the_places_tempo_counts_only_in_a_fresh_arena_and_is_capped() {
        assert_eq!(effective_place_steps(Some(12), true), 12);
        assert_eq!(effective_place_steps(Some(12), false), 1, "the overlay");
        assert_eq!(effective_place_steps(None, true), 1);
        assert_eq!(effective_place_steps(Some(0), true), 1);
        assert_eq!(effective_place_steps(Some(1_000), true), MAX_PLACE_STEPS);
    }

    #[test]
    fn only_a_founding_that_stands_is_a_founding() {
        use crate::authorship::AuthorKey;
        use crate::places::hearth::{judge_placement, apply_placement, Placement};
        let mut places = Places::default();
        let cell = (8, 64, 8);
        let key = AuthorKey::Local(0);
        let p = judge_placement(&places, 1, cell, Some(&key), 0, false).expect("judged").expect("a founding");
        assert!(matches!(p, Placement::Found(_)));
        // Judged, not yet applied: nothing stands.
        assert!(!founded(HearthEdit::Place(p), &places, cell));
        assert!(apply_placement(&mut places, p, cell, Some(&key), 0, false));
        assert!(founded(HearthEdit::Place(p), &places, cell));
        assert!(!founded(HearthEdit::Place(p), &places, (9, 64, 8)), "another cell");
        assert!(!founded(HearthEdit::None, &places, cell));
        // A fresh Place is Wild, not yet a Camp.
        assert!(!any_camp(&places));
    }
}
