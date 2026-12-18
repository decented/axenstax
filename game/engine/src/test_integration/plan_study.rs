//! Two ordinary purchases. Neither designer needs to be here to study the
//! difference and no plaque or private store can stand in for a held copy.

use super::{
    plan_copy::{buy, paper, paper_held, plans, plaque, seat_at, window},
    plan_keep::{design, host},
};
use crate::{
    block::{self, BlockRegistry},
    item::{Item, ItemStack},
    persona_bound::Stamp,
    plan::{PendingCapture, PlanCaptureCandidate, PlanData, marker},
    plan_ui::{InspectDialogOutcome, InspectMaker, NameDraft, show_inspect_dialog},
    player_slot::PlayerSlot,
    screen::ViewportRect,
};

#[test]
fn two_paid_drawings_remain_readable_after_the_plaques_go_but_neither_is_a_parent() {
    let _root = crate::save::WorldsRootGuard::new("plan-study-two-paid");
    let mut h = host();
    let cell = (8, 80, 8);
    let mut s = seat_at(cell);
    s.inventory.set_slot(5, Some(paper(3)));
    for (name, size) in [("Private first", 3), ("Private second", 5)] {
        let award = plaque(&mut h, &design(name, size), cell);
        assert_eq!(buy(&mut h, &mut s, cell).1, Ok(()));
        h.set_block(cell.0, cell.1, cell.2, block::AIR);
        h.server.world.architect_plaques.remove(&cell);
        crate::plan_keep::unbind(&mut h.server.world, cell);
        assert!(h.server.world.plan_keep.stored(&marker(&award)).is_none());
    }
    assert_eq!(paper_held(&s), 1);
    let held = plans(&s);
    assert_eq!(held.len(), 2);
    assert!(held.iter().all(|p| !p.is_master));
    let before = window(&s);
    let ctx = egui::Context::default();
    let registry = BlockRegistry::new();
    let frame = |s: &mut PlayerSlot, events| {
        let draft = NameDraft::for_window(&mut s.name_draft, Stamp::of(0, None, 0), 0);
        let input = egui::RawInput {
            events,
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(900.0, 600.0),
            )),
            ..Default::default()
        };
        let mut result = InspectDialogOutcome::InProgress;
        let output = ctx.run_ui(input, |root| {
            result = show_inspect_dialog(
                root.ctx(),
                &ViewportRect::full(900, 600),
                0,
                &held[0],
                &s.inventory,
                false,
                &registry,
                &InspectMaker::default(),
                draft,
                &mut s.plan_study,
                None,
            );
        });
        (result, output)
    };
    let press = |s: &mut PlayerSlot, key| {
        for pressed in [true, false] {
            let (result, _) = frame(
                s,
                vec![egui::Event::Key {
                    key,
                    physical_key: Some(key),
                    pressed,
                    repeat: false,
                    modifiers: egui::Modifiers::NONE,
                }],
            );
            assert_eq!(result, InspectDialogOutcome::InProgress);
        }
    };
    for _ in 0..3 {
        let _ = frame(&mut s, vec![]);
    }
    let mut focused = false;
    for _ in 0..12 {
        press(&mut s, egui::Key::Tab);
        let (_, output) = frame(&mut s, vec![]);
        let focus = ctx
            .memory(|m| m.focused())
            .and_then(|id| ctx.read_response(id));
        if let Some(widget) = focus
            && output.shapes.iter().any(|shape| {
                matches!(&shape.shape, egui::Shape::Text(t) if t.galley.text() == "Study"
                && widget.interact_rect.contains(t.galley.rect.translate(t.pos.to_vec2()).center()))
            })
        {
            focused = true;
            break;
        }
    }
    assert!(focused, "Tab must reach Study");
    press(&mut s, egui::Key::Enter);
    for _ in 0..3 {
        let _ = frame(&mut s, vec![]);
    }
    let lines = |output: egui::FullOutput| {
        output
            .shapes
            .iter()
            .filter_map(|s| match &s.shape {
                egui::Shape::Text(t) => Some(t.galley.text().to_owned()),
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    let (result, output) = frame(&mut s, vec![]);
    let text = lines(output);
    assert_eq!(result, InspectDialogOutcome::InProgress);
    assert!(
        text.iter()
            .any(|l| l == "3 kept · 0 changed · 2 added · 0 removed"),
        "{text:?}"
    );
    assert!(
        !text
            .iter()
            .any(|l| l.contains("Private") || l == "Master" || l == "Place in world")
    );
    assert_eq!(window(&s), before);
    for data in &held {
        let mut pending = PendingCapture::begin(
            PlanCaptureCandidate {
                data: data.clone(),
                tile_positions: vec![(8, 80, 8)],
            },
            &s.inventory,
        );
        assert!(!pending.mark_as_derivative && pending.take_parent(&s.inventory).is_none());
    }

    // The real paid body remains in this profile's private store. An
    // otherwise matching marker in the same slot must close, never fetch.
    assert_eq!(
        crate::plan_store::resolve(marker(&held[1])).as_ref(),
        Some(&held[1])
    );
    let missing = PlanData::marker_placeholder(marker(&held[1]), true);
    s.inventory.set_slot(
        1,
        Some(ItemStack {
            item: Item::Plan(Box::new(missing)),
            count: 1,
        }),
    );
    let (result, output) = frame(&mut s, vec![]);
    let text = lines(output);
    assert_eq!(result, InspectDialogOutcome::Closed);
    assert!(
        !text
            .iter()
            .any(|l| l.contains("kept") || l.contains("Slot "))
    );
    assert_eq!(paper_held(&s), 1);
}
