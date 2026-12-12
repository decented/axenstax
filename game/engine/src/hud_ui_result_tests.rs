//! Exercise the actual result buttons with touch events in an inset viewport.
use super::*;
use crate::egui_integration::{configure_style_for, touch_events};
use crate::scenario::{self, ChallengeEvent, ScenarioState};

const SIZES: [(f32, f32, f32); 8] = [
    (765.0, 344.0, 3.0),
    (866.0, 387.0, 2.75),
    (580.0, 320.0, 2.0),
    (768.0, 576.0, 1.5),
    (1024.0, 768.0, 2.0),
    (768.0, 1024.0, 2.0),
    (320.0, 480.0, 2.0),
    (387.0, 866.0, 2.75),
];
const READY: PostcardSlot = PostcardSlot::Ready(egui::TextureId::User(47));

struct Screen<F> {
    ctx: egui::Context,
    safe: Rect,
    ppp: f32,
    slot: PostcardSlot,
    draw: F,
    out: egui::FullOutput,
}

impl<T, F: FnMut(&egui::Context, &ViewportRect, PostcardSlot) -> T> Screen<F> {
    fn new((w, h, ppp): (f32, f32, f32), draw: F) -> Self {
        let ctx = egui::Context::default();
        configure_style_for(&ctx, true);
        let mut screen = Self {
            ctx,
            safe: Rect::from_min_size(pos2(34.0, 8.0), vec2(w, h)),
            ppp,
            slot: PostcardSlot::Developing,
            draw,
            out: egui::FullOutput::default(),
        };
        for _ in 0..8 {
            screen.frame(Vec::new());
        }
        screen
    }

    fn frame(&mut self, events: Vec<egui::Event>) -> T {
        let full = self.safe.max.to_vec2() + vec2(8.0, 24.0);
        let mut input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, full)),
            safe_area_insets: Some(crate::ui_safe_area::egui_insets(full, self.safe, 1.0)),
            events,
            ..Default::default()
        };
        input
            .viewports
            .get_mut(&input.viewport_id)
            .unwrap()
            .native_pixels_per_point = Some(self.ppp);
        let viewport = ViewportRect::full((full.x * self.ppp) as u32, (full.y * self.ppp) as u32);
        let mut result = None;
        self.out = self.ctx.run_ui(input, |root| {
            result = Some((self.draw)(root.ctx(), &viewport, self.slot))
        });
        result.unwrap()
    }

    fn visible(&self, words: &str) -> Option<(Rect, Rect)> {
        self.out.shapes.iter().find_map(|s| {
            let egui::Shape::Text(t) = &s.shape else { return None };
            let rect = t.galley.rect.translate(t.pos.to_vec2());
            (t.galley.text() == words && self.safe.contains_rect(rect) && s.clip_rect.contains_rect(rect))
                .then_some((rect, s.clip_rect))
        })
    }

    fn shown(&self, words: &str) -> Rect {
        self.visible(words)
            .unwrap_or_else(|| panic!("missing or clipped {words:?} at {:?}", self.safe))
            .0
    }

    fn button(&self, words: &str) -> Rect {
        let text = self.shown(words);
        self.out
            .shapes
            .iter()
            .find_map(|s| {
                let egui::Shape::Rect(r) = &s.shape else { return None };
                (r.rect.contains_rect(text)
                    && (47.0..=50.0).contains(&r.rect.height())
                    && s.clip_rect.contains_rect(r.rect)
                    && self.safe.contains_rect(r.rect))
                .then_some(r.rect)
            })
            .unwrap_or_else(|| panic!("no full button behind {words:?} at {:?}", self.safe))
    }

    fn tap(&mut self, rect: Rect) -> T {
        let mut result = None;
        for events in touch_events::tap(rect.center()) {
            result = Some(self.frame(events));
        }
        self.frame(vec![]);
        result.unwrap()
    }

    fn capture(&mut self) -> [Rect; 2] {
        let buttons = [self.button("Back to Trials"), self.button("Try again")];
        assert!(!buttons[0].intersects(buttons[1]));
        let developing = self.shown("Developing…");
        self.slot = READY;
        self.frame(vec![]);
        assert!(self.visible("Developing…").is_none());
        let photo = self
            .out
            .shapes
            .iter()
            .find_map(|s| {
                let egui::Shape::Rect(r) = &s.shape else { return None };
                ((r.rect.width() / r.rect.height() - 16.0 / 9.0).abs() < 0.001
                    && r.rect.contains_rect(developing)
                    && self.safe.contains_rect(r.rect)
                    && s.clip_rect.contains_rect(r.rect))
                .then_some(r.rect)
            })
            .expect("the actual 16:9 postcard occupies its reserved slot");
        for button in buttons {
            assert!(!button.intersects(photo));
        }
        assert_eq!(buttons, [self.button("Back to Trials"), self.button("Try again")]);
        buttons
    }
}

#[test]
fn race_result_keeps_the_picture_time_and_both_touch_actions() {
    let time = "01:23.45   new best!\nYou beat Builder's ghost!";
    for size in SIZES {
        let mut s = Screen::new(size, |ctx, vp, slot| {
            draw_trial_complete(ctx, vp, "Sprint", time, true, slot)
        });
        let developing = s.button("Back to Trials");
        assert_eq!(s.tap(developing), TrialDoneAction::BackToTrials);
        let [back, again] = s.capture();
        s.shown("Well done!");
        s.shown("Sprint");
        s.shown(time);
        assert_eq!(s.tap(back), TrialDoneAction::BackToTrials);
        assert_eq!(s.tap(again), TrialDoneAction::TryAgain);
        s.slot = PostcardSlot::None;
        s.frame(vec![]);
        let back = s.button("Back to Trials");
        let again = s.button("Try again");
        assert_eq!(s.tap(back), TrialDoneAction::BackToTrials);
        assert_eq!(s.tap(again), TrialDoneAction::TryAgain);
    }
}

#[test]
fn trial_result_keeps_its_route_and_both_challenge_actions() {
    let mut trial = ScenarioState::new(scenario::named_builtin_def("bucket").unwrap());
    trial.on_event(ChallengeEvent::UseBucket);
    trial.on_event(ChallengeEvent::UseBucket);
    assert!(trial.shows_blocking_end_card());
    for size in SIZES {
        let mut s = Screen::new(size, |ctx, vp, slot| draw_scenario_end_screen(ctx, vp, 0, &trial, slot));
        let [back, again] = s.capture();
        s.shown(trial.display_name());
        s.shown("Challenge complete!");
        s.shown("You did it by: Carry the pond");
        assert_eq!(s.tap(again), ScenarioEndAction::TryAgain);
        assert_eq!(s.tap(back), ScenarioEndAction::BackToTrials);
    }
}

#[test]
fn a_finger_reaches_the_quarry_sentence_and_end_line_without_moving_the_actions() {
    let mut trial = ScenarioState::new(scenario::named_builtin_def("grey-quarry").unwrap());
    trial.complete_place(
        0,
        &crate::bloom::ProbeState {
            level: 0.6,
            target: 0.6,
            eco: 0.7,
            people: 0.0,
            stage: crate::bloom::Stage::Alive,
            held_secs: 20.0,
            scanned: true,
        },
    );
    let sentence = trial.place_recovery().unwrap().sentence();
    let end = scenario::trial_satoshi_end("grey-quarry");
    for size in SIZES {
        let mut s = Screen::new(size, |ctx, vp, slot| draw_scenario_end_screen(ctx, vp, 0, &trial, slot));
        let [back, again] = s.capture();
        let (_, clip) = s.visible(trial.display_name()).expect("trial named at the top");
        if size.1 <= 344.0 {
            assert!(s.visible(end).is_none());
        }
        for _ in 0..6 {
            if s.visible(end).is_some() {
                break;
            }
            let dy = vec2(0.0, clip.height() * 0.30);
            for events in touch_events::drag(clip.center() + dy, clip.center() - dy, 8) {
                assert_eq!(s.frame(events), ScenarioEndAction::None);
            }
            for _ in 0..24 {
                s.frame(vec![]);
            }
        }
        s.shown(sentence);
        s.shown(end);
        assert_eq!(back, s.button("Back to Trials"));
        assert_eq!(again, s.button("Try again"));
        assert_eq!(s.tap(back), ScenarioEndAction::BackToTrials);
        assert_eq!(s.tap(again), ScenarioEndAction::TryAgain);
    }
}

#[test]
fn an_experience_result_has_only_the_menu_route() {
    let mut def = scenario::hash_dash_def();
    def.objective = scenario::Objective::Timed { ticks: 1 };
    let mut run = ScenarioState::new(def);
    assert!(run.tick());
    for size in SIZES {
        let mut s = Screen::new(size, |ctx, vp, _| {
            draw_scenario_end_screen(ctx, vp, 1, &run, PostcardSlot::None)
        });
        assert!(s.visible("Back to Trials").is_none() && s.visible("Try again").is_none());
        s.shown("Time's up!");
        s.shown("0 work done");
        let back = s.button("Back to Menu");
        assert_eq!(s.tap(back), ScenarioEndAction::BackToMenu);
    }
}
