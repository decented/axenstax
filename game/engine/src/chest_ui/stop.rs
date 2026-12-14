//! Select a job explicitly before committing. A pad may confirm only what
//! its own seat saw, even if a build finished between frames.

use super::Stop;
use crate::gamepad::GamepadState;
use crate::screen::ViewportRect;

pub(super) struct Controls<'a> {
    pub(super) choices: &'a [Stop],
    pub(super) pad: Option<&'a GamepadState>,
    pub(super) seat: usize,
    pub(super) viewport: &'a ViewportRect,
}

#[derive(Clone, Copy)]
struct Selection {
    shown: Stop,
    pass: u64,
    pad_selected: bool,
    visible: bool,
}

pub(super) fn dismiss(ctx: &egui::Context, id: egui::Id) {
    ctx.data_mut(|d| d.remove::<Selection>(id.with("stop-selection")));
}

impl crate::GameState {
    pub(crate) fn chest_pad(&self, seat: usize) -> Option<&GamepadState> {
        let pad = crate::local_join::owning_pad(seat, self.p1_gamepad, self.players.len())?;
        self.gamepad.gamepads().get(pad).filter(|gp| gp.connected)
    }

    /// Only the current owner's A belongs to this window. An unused
    /// controller remains available to join the game.
    pub(crate) fn chest_claims_pad(&self, pad: usize) -> bool {
        self.players.iter().enumerate().any(|(seat, p)| {
            p.open_chest.is_some()
                && crate::local_join::owning_pad(seat, self.p1_gamepad, self.players.len()) == Some(pad)
        })
    }
}

impl Controls<'_> {
    pub(super) fn bounds(&self, ctx: &egui::Context) -> egui::Rect {
        crate::hearth_ui::window_placement(self.viewport, ctx.pixels_per_point()).1
    }

    pub(super) fn show(&self, ui: &mut egui::Ui, id: egui::Id) -> Option<Stop> {
        // The engine submits begin_pass/end_pass directly, so the frame
        // counter stays at zero. A missed pass disarms the selection.
        let pass = ui.ctx().cumulative_pass_nr();
        let state = id.with("stop-selection");
        let prior = ui.data_mut(|d| {
            let prior = d.get_temp::<Selection>(state);
            d.remove::<Selection>(state);
            prior
        });
        let index = prior
            .filter(|s| s.pass.saturating_add(1) == pass)
            .and_then(|s| self.choices.iter().position(|c| *c == s.shown));
        let pointer = self.seat == 0;
        let edge = self.pad.filter(|_| ui.ctx().current_pass_index() == 0);
        let next = edge.is_some_and(|p| p.dpad_right);
        let prev = edge.is_some_and(|p| p.dpad_left);
        let mut pointer_next = false;
        let mut pad_selected = index.is_some() && self.pad.is_some() && prior.is_some_and(|s| s.pad_selected);
        let mut confirm = false;
        let mut visible = false;
        let mut keep = false;
        let mut selected = index;
        if let Some(i) = index {
            let choice = self.choices[i];
            let [x, y, z] = match choice {
                Stop::Local(job) => job.anchor.into(),
                Stop::Joined(offer) => offer.anchor,
            };
            ui.label("Placed blocks stay. Unused blocks go into this chest.");
            ui.push_id(choice, |ui| {
                ui.horizontal_wrapped(|ui| {
                    let label = format!("Stop Auto at ({x}, {y}, {z})");
                    let stop = if pointer { ui.button(label) } else { ui.strong(label) };
                    visible = ui.is_visible() && ui.clip_rect().contains_rect(stop.rect);
                    if !visible && self.pad.is_some() {
                        stop.scroll_to_me(Some(egui::Align::Center));
                    }
                    if pointer {
                        confirm = stop.clicked();
                        if self.choices.len() > 1 {
                            pointer_next = ui.button("Next site").clicked();
                        }
                        keep = ui.button("Keep building").clicked();
                    }
                });
            });
            if pad_selected {
                ui.label("D-pad left/right • A stop • B close");
            } else if self.pad.is_some() {
                ui.label("D-pad left/right to choose • B close");
            }
        } else {
            if pointer && ui.button("Stop an Auto build…").clicked() {
                selected = Some(0);
            }
            if self.pad.is_some() {
                ui.label("Stop Auto • D-pad left/right to choose • B close");
            }
        }
        ui.separator();

        // First choose, then press. An A held while opening or switching
        // sites never acts, nor does a click aimed at a replaced job.
        if keep || self.pad.is_some_and(|p| p.b_pressed) {
            return None;
        }
        let len = self.choices.len();
        if prev || next || pointer_next {
            pad_selected = !pointer_next;
            selected = Some(match (index, prev) {
                (Some(i), true) => (i + len - 1) % len,
                (Some(i), false) => (i + 1) % len,
                (None, true) => len - 1,
                (None, false) => 0,
            });
        } else if let Some(i) = index
            && visible
            && prior.is_some_and(|s| s.visible)
            && (confirm || (pad_selected && edge.is_some_and(|p| p.a_pressed)))
        {
            return Some(self.choices[i]);
        }
        if let Some(i) = selected {
            ui.data_mut(|d| {
                d.insert_temp(
                    state,
                    Selection {
                        shown: self.choices[i],
                        pass,
                        pad_selected,
                        visible: visible && selected == index,
                    },
                )
            });
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chest_ui::{ChestUiResult, show_chest_dialog};
    use crate::plan_stop::{Job, Offer};

    const FIRST: Stop = Stop::Local(Job {
        anchor: (-8, 65, 9),
        generation: 7,
    });
    const SECOND: Stop = Stop::Local(Job {
        anchor: (20, 65, 0),
        generation: 9,
    });
    const JOINED: Stop = Stop::Joined(Offer {
        anchor: [-8, 65, 9],
        ticket: [41; 16],
    });

    fn frame(
        ctx: &egui::Context,
        seat: usize,
        stops: &[Stop],
        pad: Option<&GamepadState>,
        events: Vec<egui::Event>,
    ) -> (ChestUiResult, egui::FullOutput) {
        let chest = crate::chest::ChestData::new();
        let inv = crate::inventory::Inventory::new();
        let vp = if seat == 0 {
            ViewportRect::full(960, 540)
        } else {
            ViewportRect {
                x: 640,
                y: 360,
                width: 320,
                height: 180,
            }
        };
        let raw = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(960.0, 540.0))),
            events,
            ..Default::default()
        };
        let mut result = ChestUiResult::default();
        let out = ctx.run_ui(raw, |root| {
            result = show_chest_dialog(root.ctx(), &chest, &inv, (4, 65, 4), seat, &vp, stops, pad, None);
        });
        (result, out)
    }

    fn shown(out: &egui::FullOutput, line: &str) -> egui::Rect {
        out.shapes
            .iter()
            .find_map(|s| {
                let egui::Shape::Text(text) = &s.shape else { return None };
                let rect = text.galley.rect.translate(text.pos.to_vec2());
                (text.galley.text() == line && s.clip_rect.contains_rect(rect)).then_some(rect)
            })
            .unwrap_or_else(|| panic!("not visible: {line}"))
    }

    fn click(ctx: &egui::Context, stops: &[Stop], label: &str) -> ChestUiResult {
        for _ in 0..4 {
            let _ = frame(ctx, 0, stops, None, vec![]);
        }
        let pos = shown(&frame(ctx, 0, stops, None, vec![]).1, label).center();
        let _ = frame(ctx, 0, stops, None, vec![egui::Event::PointerMoved(pos)]);
        let button = |pressed| egui::Event::PointerButton {
            pos,
            pressed,
            button: egui::PointerButton::Primary,
            modifiers: Default::default(),
        };
        let _ = frame(ctx, 0, stops, None, vec![button(true)]);
        frame(ctx, 0, stops, None, vec![button(false)]).0
    }

    #[test]
    fn ordinary_and_joined_chest_buttons_require_an_explicit_site_click() {
        for choice in [FIRST, JOINED] {
            let ctx = egui::Context::default();
            let open = click(&ctx, &[choice], "Stop an Auto build…");
            assert!(open.stop.is_none() && open.clicks.is_empty());
            let result = click(&ctx, &[choice], "Stop Auto at (-8, 65, 9)");
            assert_eq!(result.stop, Some(choice));
            assert!(result.clicks.is_empty() && !result.close_requested);
        }
    }

    #[test]
    fn a_pad_selects_then_confirms_the_shown_job_in_a_small_seat() {
        for (seat, choices) in [(0, &[JOINED][..]), (1, &[FIRST, SECOND][..])] {
            let ctx = egui::Context::default();
            let mut gp = GamepadState::new_connected();
            let draw = |gp: &GamepadState, choices: &[Stop]| frame(&ctx, seat, choices, Some(gp), vec![]);
            for _ in 0..5 {
                let _ = draw(&gp, choices);
            }
            gp.a_pressed = true;
            assert_eq!(draw(&gp, choices).0.stop, None);
            gp.dpad_left = true;
            assert_eq!(draw(&gp, choices).0.stop, None, "selection alone");
            gp.reset_frame_flags();
            for _ in 0..4 {
                let _ = draw(&gp, choices);
            }
            let line = if seat == 0 {
                "Stop Auto at (-8, 65, 9)"
            } else {
                "Stop Auto at (20, 65, 0)"
            };
            let rect = shown(&draw(&gp, choices).1, line);
            if seat == 1 {
                assert!(rect.left() >= 640.0 && rect.top() >= 360.0, "{rect:?}");
            }
            gp.a_pressed = true;
            let stop = draw(&gp, choices).0;
            assert_eq!(stop.stop.as_ref(), choices.last());
            assert!(stop.clicks.is_empty());
            gp.b_pressed = true;
            let closed = draw(&gp, choices).0;
            assert!(closed.close_requested && closed.stop.is_none());
        }
    }

    #[test]
    fn reopening_a_chest_or_losing_its_offer_disarms_a_pad_selection() {
        for missing_offer in [false, true] {
            let ctx = egui::Context::default();
            let viewport = ViewportRect::full(960, 540);
            let chest = crate::chest::ChestData::new();
            let inv = crate::inventory::Inventory::new();
            let draw = |gp: &GamepadState, choices: Option<&[Stop]>| {
                // Exactly the engine's begin_pass/end_pass, which never
                // increments the frame counter used by Context::run_ui.
                ctx.begin_pass(egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(960.0, 540.0))),
                    ..Default::default()
                });
                let result = choices.and_then(|stops| {
                    show_chest_dialog(&ctx, &chest, &inv, (4, 65, 4), 0, &viewport, stops, Some(gp), None).stop
                });
                (result, ctx.end_pass())
            };
            let mut gp = GamepadState::new_connected();
            for _ in 0..4 {
                let _ = draw(&gp, Some(&[FIRST]));
            }
            gp.dpad_right = true;
            assert_eq!(draw(&gp, Some(&[FIRST])).0, None);
            gp.reset_frame_flags();
            for _ in 0..4 {
                let _ = draw(&gp, Some(&[FIRST]));
            }
            shown(&draw(&gp, Some(&[FIRST])).1, "Stop Auto at (-8, 65, 9)");
            let _ = draw(&gp, if missing_offer { Some(&[]) } else { None });
            for _ in 0..4 {
                let _ = draw(&gp, Some(&[FIRST]));
            }
            gp.a_pressed = true;
            assert_eq!(draw(&gp, Some(&[FIRST])).0, None);
        }
    }

    #[test]
    fn a_pointer_choice_cannot_arm_a_later_pad_confirmation() {
        let ctx = egui::Context::default();
        let mut gp = GamepadState::new_connected();
        let choices = &[JOINED];
        assert_eq!(click(&ctx, choices, "Stop an Auto build…").stop, None);
        let draw = |gp: &GamepadState| frame(&ctx, 0, choices, Some(gp), vec![]);
        for _ in 0..4 {
            let _ = draw(&gp);
        }
        shown(&draw(&gp).1, "Stop Auto at (-8, 65, 9)");
        gp.a_pressed = true;
        assert_eq!(draw(&gp).0.stop, None);
        gp.dpad_right = true;
        assert_eq!(draw(&gp).0.stop, None);
        gp.reset_frame_flags();
        for _ in 0..4 {
            let _ = draw(&gp);
        }
        gp.a_pressed = true;
        assert_eq!(draw(&gp).0.stop, Some(JOINED));
    }

    #[test]
    fn even_a_new_build_at_the_same_site_requires_a_fresh_selection() {
        let ctx = egui::Context::default();
        let mut gp = GamepadState::new_connected();
        let draw = |gp: &GamepadState, choice| frame(&ctx, 0, &[choice], Some(gp), vec![]).0;
        for _ in 0..5 {
            let _ = draw(&gp, FIRST);
        }
        gp.dpad_right = true;
        let _ = draw(&gp, FIRST);
        gp.reset_frame_flags();
        for _ in 0..4 {
            let _ = draw(&gp, FIRST);
        }
        gp.a_pressed = true;
        let replacement = Stop::Local(Job {
            anchor: (-8, 65, 9),
            generation: 8,
        });
        assert_eq!(draw(&gp, replacement).stop, None);
    }
}
