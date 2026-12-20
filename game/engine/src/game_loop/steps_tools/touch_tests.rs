//! Run both panels with real touch and emulated pointer events. Do not
//! change the process-wide touch-device flag in a parallel test suite.

use egui::{Event, Pos2, Rect, Shape, Vec2, pos2, vec2};

use super::Tool;
use crate::anim_set::AnimClip;
use crate::block::{BlockRegistry, OAK_PLANKS};
use crate::egui_integration::touch_events::{drag, tap};
use crate::rig_studio_ui::{RigStudioResult, RigStudioState, show_rig_studio};
use crate::touch_input::{TouchInput, objective_rect};

fn visible(shapes: &[egui::epaint::ClippedShape], label: &str) -> Option<Rect> {
    fn find(shape: &Shape, clip: Rect, label: &str) -> Option<Rect> {
        match shape {
            Shape::Text(t) if t.galley.text() == label => {
                let rect = t.galley.rect.translate(t.pos.to_vec2());
                clip.expand(1.0).contains_rect(rect).then_some(rect)
            }
            Shape::Vec(parts) => parts.iter().find_map(|s| find(s, clip, label)),
            _ => None,
        }
    }
    shapes
        .iter()
        .rev()
        .find_map(|s| find(&s.shape, s.clip_rect, label))
}

struct Screen {
    ctx: egui::Context,
    surface: Vec2,
    safe: Rect,
    scale: f32,
    shapes: Vec<egui::epaint::ClippedShape>,
}

fn screens() -> impl Iterator<Item = Screen> {
    [
        (vec2(2400.0, 1080.0), 3.0, [103.0, 0.0, 0.0, 72.0]),
        (vec2(1536.0, 1152.0), 2.0, [0.0, 0.0, 0.0, 48.0]),
        (vec2(1200.0, 720.0), 2.0, [0.0, 24.0, 40.0, 56.0]),
        (vec2(960.0, 2080.0), 3.0, [0.0, 85.0, 0.0, 75.0]),
    ]
    .into_iter()
    .map(|(surface, scale, [l, t, r, b])| {
        let ctx = egui::Context::default();
        crate::egui_integration::configure_style_for(&ctx, true);
        let safe = Rect::from_min_max(pos2(l, t), surface.to_pos2() - vec2(r, b));
        Screen {
            ctx,
            surface,
            safe,
            scale,
            shapes: Vec::new(),
        }
    })
}

impl Screen {
    fn frame<R>(&mut self, events: Vec<Event>, draw: impl FnOnce(&egui::Context) -> R) -> R {
        let mut input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, self.surface / self.scale)),
            safe_area_insets: Some(crate::ui_safe_area::egui_insets(
                self.surface,
                self.safe,
                self.scale,
            )),
            events,
            ..Default::default()
        };
        input
            .viewports
            .get_mut(&input.viewport_id)
            .unwrap()
            .native_pixels_per_point = Some(self.scale);
        self.ctx.begin_pass(input);
        let result = draw(&self.ctx);
        self.shapes = self.ctx.end_pass().shapes;
        result
    }

    fn centre(&self, label: &str) -> Pos2 {
        let rect = visible(&self.shapes, label)
            .unwrap_or_else(|| panic!("{label} missing or clipped in {:?}", self.safe));
        assert!(self.safe.contains_rect(Rect::from_min_max(
            (rect.min.to_vec2() * self.scale).to_pos2(),
            (rect.max.to_vec2() * self.scale).to_pos2(),
        )));
        rect.center()
    }

    fn steps(&mut self, events: Vec<Event>, tool: Tool, large: bool) -> bool {
        self.frame(events, |ctx| {
            let safe = ctx.content_rect();
            let panel = objective_rect(safe.width(), safe.height()).translate(safe.min.to_vec2());
            crate::hud_ui::draw_touch_steps(
                ctx,
                panel,
                "Trial",
                &"Read the next step.\n".repeat(20),
                "0 / 1",
                Some(tool.label()),
                large,
            ).0
        })
    }

    fn studio(
        &mut self,
        events: Vec<Event>,
        state: &RigStudioState,
        registry: &BlockRegistry,
        held: bool,
    ) -> RigStudioResult {
        self.frame(events, |ctx| {
            show_rig_studio(
                ctx,
                state,
                registry,
                held.then_some("Oak Planks"),
                &crate::keybindings::Bindings::defaults(),
            )
        })
    }

    fn tap_button(
        &mut self,
        label: &str,
        state: &RigStudioState,
        registry: &BlockRegistry,
        held: bool,
    ) -> RigStudioResult {
        self.tap_at(self.centre(label), state, registry, held)
    }

    fn tap_at(
        &mut self,
        point: Pos2,
        state: &RigStudioState,
        registry: &BlockRegistry,
        held: bool,
    ) -> RigStudioResult {
        let mut events = tap(point);
        let up = events.pop().unwrap();
        for frame in events {
            let r = self.studio(frame, state, registry, held);
            assert!(
                !r.spawn
                    && !r.close_requested
                    && r.set_part.is_none()
                    && r.set_clip.is_none()
                    && r.select.is_none()
            );
        }
        self.studio(up, state, registry, held)
    }
}

#[test]
fn touch_steps_scroll_never_opens_an_editor_or_moves_the_player() {
    for (tool, large) in [Tool::Studio, Tool::Paint].into_iter().flat_map(|t| [(t, false), (t, true)]) {
        for mut screen in screens() {
            for _ in 0..6 {
                assert!(!screen.steps(vec![], tool, large));
            }
            let button = screen.centre(tool.label());
            let from = screen.centre("Trial");
            let mut input = TouchInput::new();
            input.set_safe_rect(screen.safe, screen.scale);
            input.objective = Some(true);
            let start = from.to_vec2() * screen.scale;
            let end = button.to_vec2() * screen.scale;
            input.on_touch_start(1, start.x, start.y);
            input.on_touch_move(1, end.x, end.y);
            let intent = input.to_intent();
            assert_eq!((intent.move_forward, intent.move_right), (0.0, 0.0));
            assert_eq!(input.look_delta(), (0.0, 0.0));
            assert!(!intent.break_block && !intent.place_block && !intent.jump_held);
            input.on_touch_end(1);
            for (a, b) in [(from, button), (button, from)] {
                for frame in drag(a, b, 8) {
                    assert!(!screen.steps(frame, tool, large));
                }
            }
            let low = from + vec2(0.0, 42.0);
            for frame in drag(low, from - vec2(0.0, 18.0), 10) {
                assert!(!screen.steps(frame, tool, large));
            }
            assert!(
                visible(&screen.shapes, "Trial").is_none(),
                "text must scroll"
            );
            assert_eq!(button, screen.centre(tool.label()));
            let presses: Vec<_> = tap(button)
                .into_iter()
                .map(|frame| screen.steps(frame, tool, large))
                .collect();
            assert_eq!(presses, [false, false, true]);
        }
    }
}

#[test]
fn large_guide_text_keeps_controls_and_editor_shortcuts_inside_the_safe_area() {
    use crate::controls::{ControlsLayout, show_controls_card};
    let keys = crate::keybindings::Bindings::defaults();
    for mut screen in screens() {
        for _ in 0..6 {
            assert!(!screen.steps(vec![], Tool::Studio, false));
        }
        let before = screen.centre("Rig Studio");
        for _ in 0..6 {
            assert!(!screen.steps(vec![], Tool::Studio, true));
        }
        assert_eq!(before, screen.centre("Rig Studio"));
        screen.centre("Trial");
        let card = |ctx: &egui::Context| show_controls_card(ctx, ControlsLayout::Touch, &keys, None, true);
        for _ in 0..6 {
            assert!(!screen.frame(vec![], card));
        }
        let close = screen.centre("Got it");
        let guide = screen.centre("Survival field guide");
        for events in tap(guide) {
            assert!(!screen.frame(events, card));
        }
        for _ in 0..25 {
            assert!(!screen.frame(vec![], card));
        }
        screen.centre("Gather wood, make a crafting table and tools, then find stone and food.");
        assert_eq!(close, screen.centre("Got it"));
        let presses: Vec<_> = tap(close).into_iter().map(|events| screen.frame(events, card)).collect();
        assert_eq!(presses, [false, false, true]);
    }
}

#[test]
fn touch_rig_studio_assigns_and_spawns_only_a_built_part_on_release() {
    let registry = BlockRegistry::new();
    for mut screen in screens() {
        let mut state = RigStudioState {
            from_steps: true,
            ..Default::default()
        };
        for _ in 0..6 {
            screen.studio(vec![], &state, &registry, false);
        }
        let close = screen.centre("Close");
        let spawn = screen.centre("Spawn");
        assert!(!screen.tap_button("Spawn", &state, &registry, false).spawn);
        assert!(
            screen
                .tap_button("Head", &state, &registry, false)
                .set_part
                .is_none()
        );
        assert!(
            screen
                .tap_button("Close", &state, &registry, false)
                .close_requested
        );
        for _ in 0..3 {
            screen.studio(vec![], &state, &registry, true);
        }
        assert!(!screen.tap_button("Spawn", &state, &registry, true).spawn);
        let part = screen
            .tap_button("Head", &state, &registry, true)
            .set_part
            .unwrap();
        assert_eq!(Some(part), state.skeleton.part_index("head"));
        state.assign(part, OAK_PLANKS);
        screen.studio(vec![], &state, &registry, true);
        screen.centre("Head\nOak Planks");
        for clip in [AnimClip::Idle, AnimClip::Walk, AnimClip::Bounce] {
            let result = screen.tap_button(clip.name(), &state, &registry, true);
            assert_eq!(result.set_clip, Some(clip));
            state.clip = clip;
            screen.studio(vec![], &state, &registry, true);
        }
        assert!(screen.tap_button("Spawn", &state, &registry, true).spawn);
        let from = screen.centre("Head\nOak Planks");
        for events in drag(from, spawn, 8) {
            let r = screen.studio(events, &state, &registry, true);
            assert!(!r.spawn && !r.close_requested && r.set_part.is_none());
        }
        for _ in 0..25 {
            screen.studio(vec![], &state, &registry, true);
        }
        // Text can snap to a neighbouring pixel while the panel settles.
        // Both original touch points must still work after scrolling.
        for (label, point) in [("Close", close), ("Spawn", spawn)] {
            let pixels = screen.centre(label).distance(point) * screen.scale;
            assert!(pixels <= 1.01, "{label} shifted {pixels} pixels");
        }
        assert!(screen.tap_at(spawn, &state, &registry, true).spawn);
        assert!(
            screen
                .tap_at(close, &state, &registry, true)
                .close_requested
        );
        let chosen = screen
            .tap_button("Fish", &state, &registry, true)
            .select
            .unwrap();
        assert_eq!(chosen, crate::skeleton::SkeletonKind::Fish);
        state.set_skeleton(chosen);
        assert!(state.to_rig().is_none());
        screen.studio(vec![], &state, &registry, true);
        assert!(!screen.tap_button("Spawn", &state, &registry, true).spawn);
        assert!(
            screen
                .tap_button("Close", &state, &registry, true)
                .close_requested
        );
    }
}

/// The native harness has no touch device. Drive the Steps surface explicitly,
/// then send the rest of the finger events through the running game's egui
/// frames. The editor and the event that completes Bouncer are both real.
#[cfg(not(target_arch = "wasm32"))]
#[test]
#[ignore = "requires a GPU adapter with room for the block atlas"]
fn game_harness_bouncer_steps_and_keyboard_share_the_rig_studio() {
    use crate::GameMode;
    use crate::local_routing::LocalRouting;
    use crate::test_game_harness::HeadlessGame;
    use crate::touch_input::{ButtonKind, layout_buttons};
    use winit::keyboard::KeyCode;

    fn key(game: &mut HeadlessGame, key: KeyCode) {
        game.state.press_key(key);
        game.ticks(1);
        game.state.input.key_released(key);
        game.state.input.end_frame();
    }

    fn press(game: &mut HeadlessGame, label: &str) {
        let rect = visible(&game.state.renderer.egui.last_shapes, label)
            .unwrap_or_else(|| panic!("missing {label}"));
        for events in tap(rect.center()) {
            game.state.renderer.egui.headless_events = events;
            game.tickless_frames(1);
        }
    }

    fn open(game: &mut HeadlessGame, screen: &mut Screen) {
        let tool = game.state.steps_tool().unwrap();
        assert_eq!(tool, Tool::Studio);
        for _ in 0..6 {
            assert!(!screen.steps(vec![], tool, game.state.graphics.large_guide_text));
        }
        for events in tap(screen.centre(tool.label())) {
            if screen.steps(events, tool, game.state.graphics.large_guide_text) {
                game.state.open_steps_tool(tool);
            }
        }
        assert!(game.state.rig_studio_open && game.state.rig_studio.from_steps);
        assert!(!game.state.show_objective && game.state.touch_suspended());
        assert!(game.state.steps_tool().is_none());
        game.tickless_frames(6);
    }

    let _root = crate::save::WorldsRootGuard::new("bouncer-touch");
    let mut game =
        HeadlessGame::boot_into_world_sized("bouncer-touch", 766, 336, LocalRouting::Standalone);
    game.state.is_creative = true;
    game.state.players[0].inventory.clear();
    let def = crate::scenario::named_builtin_def("bouncer").unwrap();
    game.state.pending_scenario_launch = Some(crate::scenario::PendingScenarioLaunch::new(def));
    game.ticks(1);
    let slot = (0..9)
        .find(|&i| game.state.players[0].inventory.hotbar_placeable_id(i) == Some(OAK_PLANKS))
        .unwrap();
    game.state.players[0].hotbar_slot = slot;
    assert_eq!(game.state.steps_tool(), Some(Tool::Studio));
    game.state.mode = GameMode::Paused {
        confirm_quit: false,
        confirm_creative: false,
    };
    game.state.open_steps_tool(Tool::Studio);
    assert!(!game.state.rig_studio_open);
    game.state.mode = GameMode::Playing;
    game.state.controls_card_open = true;
    game.state.open_steps_tool(Tool::Studio);
    assert!(!game.state.rig_studio_open);
    game.state.controls_card_open = false;
    key(&mut game, KeyCode::KeyY);
    assert!(game.state.rig_studio_open && !game.state.rig_studio.from_steps);
    key(&mut game, KeyCode::KeyY);
    assert!(!game.state.rig_studio_open);

    let mut screen = screens().next().unwrap();
    game.state.touch.set_safe_rect(screen.safe, screen.scale);
    let (_, jump) = layout_buttons(screen.safe.width(), screen.safe.height(), screen.scale)
        .into_iter()
        .find(|(kind, _)| *kind == ButtonKind::Jump)
        .unwrap();
    game.state.touch.on_touch_start(
        2,
        screen.safe.left() + (jump.x0 + jump.x1) * 0.5,
        screen.safe.top() + (jump.y0 + jump.y1) * 0.5,
    );
    assert!(game.state.touch.jump_down);
    open(&mut game, &mut screen);
    assert!(!game.state.touch.take_tick_intent().jump_pressed);
    press(&mut game, "Head");
    press(&mut game, "Bounce");
    press(&mut game, "Close");
    assert!(!game.state.rig_studio_open && game.state.world.rigs.is_empty());
    assert!(!game.state.scenario.as_ref().unwrap().is_ended());
    assert_eq!(game.state.steps_tool(), None);
    key(&mut game, KeyCode::KeyH);
    open(&mut game, &mut screen);
    assert!(game.state.close_topmost_ui_panel());
    assert!(!game.state.rig_studio_open && !game.state.rig_studio.from_steps);
    key(&mut game, KeyCode::KeyH);
    open(&mut game, &mut screen);
    press(&mut game, "Spawn");
    assert!(!game.state.rig_studio_open);
    assert_eq!(game.state.world.rigs.len(), 1);
    let placed = &game.state.world.rigs[0];
    assert_eq!(placed.clip, AnimClip::Bounce);
    assert_eq!(placed.rig.parts.len(), 1);
    assert_eq!(placed.rig.parts[0].micro_model_block, OAK_PLANKS);
    assert_eq!(
        Some(placed.rig.parts[0].skeleton_part),
        placed.rig.skeleton.part_index("head")
    );
    assert!(game.state.scenario.as_ref().unwrap().is_ended());
    assert!(!game.state.input.cursor_captured);
}
