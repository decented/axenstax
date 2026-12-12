//! Press the drawn controls with a real egui finger down, drag and lift.
//! The viewport includes a camera inset and a navigation strip.
use super::*;
use crate::egui_integration::{configure_style_for, touch_events};
use egui::{Rect, pos2};

const SIZES: [(f32, f32, f32); 7] = [
    (765.0, 344.0, 3.0),
    (866.0, 387.0, 2.75),
    (580.0, 320.0, 2.0),
    (768.0, 576.0, 1.5),
    (1024.0, 768.0, 2.0),
    (768.0, 1024.0, 2.0),
    (320.0, 480.0, 2.0),
];

struct Panel {
    ctx: egui::Context,
    safe: Rect,
    ppp: f32,
    session: SkinPaintSession,
    registry: BlockRegistry,
    out: egui::FullOutput,
}

impl Panel {
    fn new((w, h, ppp): (f32, f32, f32)) -> Self {
        let ctx = egui::Context::default();
        configure_style_for(&ctx, true);
        let mut panel = Self {
            ctx,
            safe: Rect::from_min_size(pos2(34.0, 8.0), vec2(w, h)),
            ppp,
            session: crate::skin_paint_session_tests::session(0),
            registry: BlockRegistry::new(),
            out: Default::default(),
        };
        for _ in 0..6 {
            panel.frame(vec![]);
        }
        panel
    }

    fn frame(&mut self, events: Vec<egui::Event>) -> SkinPanelResult {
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
        let mut result = SkinPanelResult::default();
        self.out = self.ctx.run_ui(input, |root| {
            result = draw(root.ctx(), &viewport, &mut self.session, &self.registry);
        });
        result
    }

    // Look for the complete hit area behind the caption, not a sliver.
    fn target(&self, label: &str) -> Option<(Rect, Rect)> {
        let shapes = &self.out.shapes;
        let text = shapes.iter().find_map(|s| {
            let egui::Shape::Text(t) = &s.shape else { return None };
            let rect = t.galley.rect.translate(t.pos.to_vec2());
            (t.galley.text() == label && s.clip_rect.contains_rect(rect)).then_some(rect)
        })?;
        shapes.iter().find_map(|s| {
            let egui::Shape::Rect(r) = &s.shape else { return None };
            (r.rect.contains_rect(text)
                && (43.0..=46.0).contains(&r.rect.height())
                && r.rect.width() >= 43.0
                && self.safe.contains_rect(r.rect)
                && s.clip_rect.contains_rect(r.rect))
            .then_some((r.rect, s.clip_rect))
        })
    }

    fn shown(&self, label: &str) -> Rect {
        self.target(label)
            .unwrap_or_else(|| panic!("missing or clipped {label:?} at {:?}", self.safe))
            .0
    }

    fn tap(&mut self, label: &str) -> SkinPanelResult {
        let mut out = SkinPanelResult::default();
        for events in touch_events::tap(self.shown(label).center()) {
            out = self.frame(events);
        }
        self.frame(vec![]);
        out
    }
}

#[test]
fn fresh_coat_paints_without_a_keyboard_and_keeps_close_and_pin_in_reach() {
    for size in SIZES {
        let mut p = Panel::new(size);
        let buttons = ["Close", "Pin", "Undo", "Redo"].map(|label| p.shown(label));
        for (index, rect) in buttons.iter().enumerate() {
            assert!(buttons[..index].iter().all(|other| !other.intersects(*rect)));
        }
        assert!(!p.tap("Undo").close && !p.tap("Redo").close);
        assert!(!p.tap("Red").close);
        assert_eq!(
            p.session.picked_color,
            dye_skin_color(crate::item::MaterialId::RedDye, &p.registry)
        );
        assert_eq!(p.session.recent.len(), 1);
        let close = p.tap("Close");
        assert!(close.close && !close.pin);
        // A stroke makes Undo active. Redo follows an undo.
        p.session.begin_stroke();
        p.frame(vec![]);
        let undo = p.tap("Undo");
        assert!(undo.close && undo.undo && !undo.pin);
        assert!(p.session.undo_step());
        p.frame(vec![]);
        let redo = p.tap("Redo");
        assert!(redo.close && redo.redo && !redo.pin);
        assert!(p.session.redo_step());
        let pin = p.tap("Pin");
        assert!(pin.close && pin.pin && !pin.undo && !pin.redo);
    }
}

#[test]
fn fresh_coat_scrolls_to_limbs_and_arm_style_without_moving_the_actions() {
    for size in SIZES {
        let mut p = Panel::new(size);
        let close = p.shown("Close");
        let pin = p.shown("Pin");
        let (_, clip) = p.target("White").unwrap();
        for _ in 0..16 {
            if p.target("Slim arms").is_some() {
                break;
            }
            // A controlled upward drag with a pause at the end to stop inertia.
            let dy = vec2(0.0, 43.0);
            let mut drag = touch_events::drag(clip.center() + dy, clip.center() - dy, 10);
            let end = drag.pop().unwrap();
            for frame in drag {
                assert!(!p.frame(frame).close);
            }
            for _ in 0..12 {
                assert!(!p.frame(vec![]).close);
            }
            assert!(!p.frame(end).close);
            for _ in 0..12 {
                p.frame(vec![]);
            }
        }
        assert_eq!(close, p.shown("Close"));
        assert_eq!(pin, p.shown("Pin"));
        assert!(!p.tap("Slim arms").close);
        assert_eq!(p.session.arm_model, ArmModel::Slim);
        assert!(!p.tap("Limbs apart").close);
        assert!(p.session.limbs_apart);
        assert!(p.tap("Pin").pin);
    }
}
