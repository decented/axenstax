//! The touch-only shortcut on a local Trial's Steps. The button is a way
//! into the existing editors. Assigning a block, painting and completing
//! the Trial still go through their normal gameplay paths.

use std::sync::OnceLock;

use crate::local_routing::SessionMode;
use crate::scenario::{ScenarioDef, ScenarioState, named_builtin_def};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Tool {
    Studio,
    Paint,
}

impl Tool {
    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Studio => "Rig Studio",
            Self::Paint => "Paint",
        }
    }
}

fn trial_tool(run: &ScenarioState, fresh: bool, session: SessionMode) -> Option<Tool> {
    if !fresh || session.networked() || run.is_ended() {
        return None;
    }
    // Community scenarios may use the same display name. Compare the
    // complete bundled definitions, parsing each at most once.
    static BOUNCER: OnceLock<Option<ScenarioDef>> = OnceLock::new();
    static FRESH_COAT: OnceLock<Option<ScenarioDef>> = OnceLock::new();
    if BOUNCER
        .get_or_init(|| named_builtin_def("bouncer"))
        .as_ref()
        == Some(run.def())
    {
        Some(Tool::Studio)
    } else if FRESH_COAT
        .get_or_init(|| named_builtin_def("fresh-coat"))
        .as_ref()
        == Some(run.def())
    {
        Some(Tool::Paint)
    } else {
        None
    }
}

impl crate::GameState {
    fn local_trial_tool(&self) -> Option<Tool> {
        if !matches!(self.mode, crate::GameMode::Playing)
            || self.active_trial.is_some()
            || self.players.first().is_none_or(|p| p.is_dead())
            || self.handover_holds_play()
            || self.director_active()
        {
            return None;
        }
        trial_tool(
            self.scenario.as_ref()?,
            self.scenario_fresh_arena,
            self.session_mode(),
        )
    }

    pub(super) fn studio_trial_active(&self) -> bool {
        self.local_trial_tool() == Some(Tool::Studio)
    }

    pub(super) fn steps_tool(&self) -> Option<Tool> {
        if !self.show_objective || self.touch_suspended() {
            return None;
        }
        self.local_trial_tool()
            .filter(|tool| *tool != Tool::Paint || self.touch_paint_ready())
    }

    pub(super) fn open_steps_tool(&mut self, tool: Tool) {
        // The world or a modal may have changed since drawing Steps.
        if self.steps_tool() != Some(tool) {
            return;
        }
        match tool {
            Tool::Studio => {
                self.show_objective = false;
                self.satoshi_brief = None;
                self.touch.release_all();
                self.toggle_rig_studio(true);
            }
            Tool::Paint => {
                self.open_touch_paint_panel();
            }
        }
    }

    pub(super) fn toggle_rig_studio(&mut self, from_steps: bool) {
        self.rig_studio_open = !self.rig_studio_open;
        self.rig_studio.from_steps = from_steps && self.rig_studio_open;
        if self.rig_studio_open {
            self.release_cursor();
        } else if !self.touch_suspended() && !self.handover_holds_play() {
            self.capture_cursor();
        }
    }
}

#[cfg(test)]
mod touch_tests;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steps_tools_belong_only_to_the_live_local_bundled_trial() {
        use SessionMode::{ExternallyHosted, Joined, LocalAuthority, LocalStandalone};
        for (token, tool) in [("bouncer", Tool::Studio), ("fresh-coat", Tool::Paint)] {
            let mut def = named_builtin_def(token).unwrap();
            let run = ScenarioState::new(def.clone());
            assert_eq!(trial_tool(&run, true, LocalStandalone), Some(tool));
            assert_eq!(trial_tool(&run, true, LocalAuthority), Some(tool));
            assert_eq!(trial_tool(&run, true, Joined), None);
            assert_eq!(trial_tool(&run, true, ExternallyHosted), None);
            assert_eq!(trial_tool(&run, false, LocalStandalone), None);
            def.kit.clear();
            assert_eq!(
                trial_tool(&ScenarioState::new(def), true, LocalStandalone),
                None
            );
        }
        let mut run = ScenarioState::new(named_builtin_def("bouncer").unwrap());
        run.on_event(crate::scenario::ChallengeEvent::SpawnRig);
        assert!(run.is_ended());
        assert_eq!(trial_tool(&run, true, LocalStandalone), None);
        let other = ScenarioState::new(named_builtin_def("onboarding").unwrap());
        assert_eq!(trial_tool(&other, true, LocalStandalone), None);
    }
}
