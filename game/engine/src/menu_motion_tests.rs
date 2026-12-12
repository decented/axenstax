//! Reach the comfort controls from the real Pause UI using egui events.
//! The phone and tablet exercises keep the same context across the two panels.
use super::*;

#[test]
fn reduce_motion_is_reachable_from_pause_by_touch_without_moving_any_other_dial() {
    for size in [
        egui::vec2(580.0, 320.0),
        egui::vec2(765.0, 344.0),
        egui::vec2(766.0, 336.0),
        egui::vec2(866.0, 387.0),
        egui::vec2(768.0, 576.0),
        egui::vec2(576.0, 768.0),
        SMALL_PORTRAIT,
        egui::vec2(320.0, 580.0),
    ] {
        let mut pause = PauseRig::phone(size, false);
        pause.reveal_by_touch("Settings");
        for label in leave_labels() {
            assert!(pause.on_screen(&label), "missing {label} at {size:?}");
        }
        pause.touch_tap("Settings");
        assert_eq!(pause.clicked, PAUSE_OPEN_SETTINGS, "{size:?}");
        let mut rig = SettingsRig::build(pause.ctx, size, Some(true), true, false);
        let mut expected = rig.gfx.clone();
        for enabled in [true, false] {
            for label in ["Reduce motion", "Left-handed controls", "Back"] {
                assert!(rig.on_screen(label), "{label} clipped at {size:?}");
            }
            rig.changed_seen = false;
            let at = placed(&rig.output, "Reduce motion").unwrap().0.center();
            rig.play(touch_events::tap(at));
            assert!(rig.changed_seen, "missing persistence action at {size:?}");
            expected.reduce_motion = enabled;
            assert_eq!(rig.gfx, expected, "{size:?}");
        }
        for enabled in [true, false] {
            assert!(rig.on_screen("Sound captions"), "captions clipped at {size:?}");
            rig.changed_seen = false;
            let at = placed(&rig.output, "Sound captions").unwrap().0.center();
            rig.play(touch_events::tap(at));
            assert!(rig.changed_seen, "missing persistence action at {size:?}");
            expected.sound_captions = enabled;
            assert_eq!(rig.gfx, expected, "{size:?}");
        }
        for enabled in [true, false] {
            assert!(rig.on_screen("Large guide text"), "guide text clipped at {size:?}");
            rig.changed_seen = false;
            let at = placed(&rig.output, "Large guide text").unwrap().0.center();
            rig.play(touch_events::tap(at));
            assert!(rig.changed_seen, "missing persistence action at {size:?}");
            expected.large_guide_text = enabled;
            assert_eq!(rig.gfx, expected, "{size:?}");
        }
        let back = placed(&rig.output, "Back").unwrap().0.center();
        let mut closed = false;
        for frame in touch_events::tap(back) {
            rig.frame(frame);
            closed |= rig.action == SettingsPanelAction::Back;
        }
        assert!(closed, "cannot return to Pause at {size:?}");
    }
}

#[test]
fn reduce_motion_takes_keyboard_focus_from_pause_and_space_switches_it() {
    let press = |key| {
        [true, false].map(|pressed| {
            vec![egui::Event::Key {
                key,
                physical_key: Some(key),
                pressed,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }]
        })
    };
    let focused = |ctx: &egui::Context, out: &egui::FullOutput, label: &str| {
        let Some((text, clip)) = placed(out, label) else {
            return false;
        };
        let focus = ctx.memory(|m| m.focused());
        clip.contains_rect(text)
            && focus
                .and_then(|id| ctx.read_response(id))
                .is_some_and(|r| r.interact_rect.contains(text.center()))
    };
    let mut pause = PauseRig::with(DESKTOP, false, false);
    for _ in 0..24 {
        if focused(&pause.ctx, &pause.output, "Settings") {
            break;
        }
        for frame in press(egui::Key::Tab) {
            pause.frame(frame);
        }
    }
    assert!(focused(&pause.ctx, &pause.output, "Settings"));
    for frame in press(egui::Key::Enter) {
        pause.frame(frame);
    }
    assert_eq!(pause.clicked, PAUSE_OPEN_SETTINGS);
    let mut rig = SettingsRig::build(pause.ctx, DESKTOP, Some(false), false, false);
    for _ in 0..6 {
        if focused(&rig.ctx, &rig.output, "Reduce motion") {
            break;
        }
        for frame in press(egui::Key::Tab) {
            rig.frame(frame);
        }
    }
    assert!(focused(&rig.ctx, &rig.output, "Reduce motion"));
    for frame in press(egui::Key::Space) {
        rig.frame(frame);
    }
    assert!(rig.gfx.reduce_motion && rig.changed_seen);
    for frame in press(egui::Key::Tab) {
        rig.frame(frame);
    }
    assert!(focused(&rig.ctx, &rig.output, "Sound captions"));
    rig.changed_seen = false;
    for frame in press(egui::Key::Space) {
        rig.frame(frame);
    }
    assert!(rig.gfx.sound_captions && rig.changed_seen && rig.gfx.reduce_motion);
    for frame in press(egui::Key::Tab) {
        rig.frame(frame);
    }
    assert!(focused(&rig.ctx, &rig.output, "Large guide text"));
    rig.changed_seen = false;
    for frame in press(egui::Key::Space) {
        rig.frame(frame);
    }
    assert!(rig.gfx.large_guide_text && rig.changed_seen && rig.gfx.sound_captions && rig.gfx.reduce_motion);
    assert!(rig.on_screen("Back"));
}

#[test]
fn trial_pause_reaches_only_the_comfort_controls_and_escape_returns_to_pause() {
    for size in [
        egui::vec2(580.0, 320.0),
        egui::vec2(765.0, 344.0),
        egui::vec2(768.0, 576.0),
        SMALL_PORTRAIT,
    ] {
        let mut pause = PauseRig::phone(size, true);
        for label in ["Difficulty", "Save", "Switch to Creative"] {
            assert!(placed(&pause.output, label).is_none());
        }
        pause.reveal_by_touch("Settings");
        for label in ["Resume", "Try Again", "Leave", "Controls", "Performance"] {
            assert!(pause.on_screen(label), "missing {label} at {size:?}");
        }
        pause.touch_tap("Settings");
        assert_eq!(pause.clicked, PAUSE_OPEN_SETTINGS);
        let mut rig = SettingsRig::build(pause.ctx, size, Some(true), true, true);
        #[cfg(not(target_arch = "wasm32"))]
        {
            // Ignore a panel left open on another visit to the full Settings sheet.
            rig.state.admin_open = true;
            rig.frame(vec![]);
        }
        for label in ["Back", "Reduce motion", "Left-handed controls", "Sound captions"] {
            assert!(rig.on_screen(label), "missing {label} at {size:?}");
        }
        let point = placed(&rig.output, "Reduce motion").unwrap().0.center();
        rig.play(touch_events::tap(point));
        assert!(rig.changed_seen && rig.gfx.reduce_motion);
        let point = placed(&rig.output, "Sound captions").unwrap().0.center();
        rig.changed_seen = false;
        rig.play(touch_events::tap(point));
        assert!(rig.changed_seen && rig.gfx.sound_captions && rig.gfx.reduce_motion);
        assert!(rig.on_screen("Large guide text"));
        let point = placed(&rig.output, "Large guide text").unwrap().0.center();
        rig.changed_seen = false;
        rig.play(touch_events::tap(point));
        assert!(rig.changed_seen && rig.gfx.large_guide_text);
        rig.scroll_to_end();
        assert!(rig.on_screen("More settings are on the home screen."));
        for label in ["Render distance", "Online", "Controls", "Grown-up panel (F3)"] {
            assert!(placed(&rig.output, label).is_none());
        }
        let mut mode = GameMode::Paused {
            confirm_quit: false,
            confirm_creative: false,
        };
        assert!(escape_closes_settings(&mut mode, &mut rig.state));
        assert!(matches!(mode, GameMode::Paused { .. }) && !rig.state.open);
    }
}
