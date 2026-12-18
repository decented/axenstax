//! Comparing two drawings in this seat's bag is a reading action. No
//! parent detection, private store lookup, claim or placement lives here.

use super::InspectDialogOutcome;
use crate::{
    block::BlockRegistry,
    craft_ui::panel,
    gamepad::GamepadState,
    inventory::Inventory,
    item::Item,
    persona_bound::Stamp,
    plan::{DevelopState, PlanData, PlanKind},
    plan_drawing::{self, View},
    plan_wash,
    screen::ViewportRect,
};

/// One transient offer, bound before the button is drawn. Keep the exact
/// pair in this seat only, never in egui. Equality includes the mark and
/// ancestry. A marker placeholder can match a hash but has no drawing.
pub(crate) struct Study {
    seat: usize,
    whom: Stamp,
    left: (usize, PlanData),
    right: (usize, PlanData),
    more: bool,
    opened_at: Option<u64>,
    view: View,
}

fn held(bag: &Inventory, slot: usize) -> Option<&PlanData> {
    let stack = bag.slot(slot)?;
    let Item::Plan(plan) = &stack.item else {
        return None;
    };
    (stack.count == 1
        && plan.marker.is_none()
        && plan.kind == PlanKind::Building
        && plan.develop_state == DevelopState::Developed
        && (1..=crate::plan::NEWEST_PLAN_VERSION).contains(&plan.version)
        && (1..=plan_drawing::MAX_CELLS).contains(&plan.cells.len()))
    .then_some(plan)
}

fn readable(plan: &PlanData, registry: &BlockRegistry) -> bool {
    if !plan_wash::is_sound(plan, registry)
        || plan_wash::encoded_len(plan) > plan_wash::MAX_KEEPABLE_BYTES
    {
        return false;
    }
    let mut seen = ahash::AHashSet::default();
    plan.cells.iter().all(|c| seen.insert((c.rx, c.ry, c.rz)))
}

impl Study {
    pub(super) fn offer(
        seat: usize,
        whom: Stamp,
        slot: usize,
        bag: &Inventory,
        registry: &BlockRegistry,
    ) -> Option<Box<Self>> {
        let left = held(bag, slot)?;
        if !bag
            .slots_iter()
            .enumerate()
            .any(|(i, _)| i != slot && held(bag, i).is_some())
            || !readable(left, registry)
        {
            return None;
        }
        let mut others = bag.slots_iter().enumerate().filter_map(|(i, _)| {
            if i == slot {
                return None;
            }
            let p = held(bag, i)?;
            readable(p, registry).then_some((i, p))
        });
        let (other, right) = others.next()?;
        Some(Box::new(Self {
            seat,
            whom,
            left: (slot, left.clone()),
            right: (other, right.clone()),
            more: others.next().is_some(),
            opened_at: None,
            view: View::default(),
        }))
    }

    pub(super) fn matches(&self, seat: usize, whom: Stamp, slot: usize, bag: &Inventory) -> bool {
        self.seat == seat
            && self.whom == whom
            && self.left.0 == slot
            && held(bag, slot) == Some(&self.left.1)
            && held(bag, self.right.0) == Some(&self.right.1)
    }

    pub(crate) fn open(&self) -> bool {
        self.opened_at.is_some()
    }

    pub(crate) fn back(&mut self) -> bool {
        self.opened_at.take().is_some()
    }

    pub(super) fn button(&mut self, ui: &mut egui::Ui, pad: Option<&GamepadState>) {
        let label = if pad.is_some() { "X · Study" } else { "Study" };
        let pressed = ui
            .add_enabled(
                self.seat == 0,
                egui::Button::new(label).min_size(egui::vec2(96.0, 42.0)),
            )
            .clicked();
        if pressed || pad.is_some_and(|p| p.x_pressed) {
            self.opened_at = Some(ui.ctx().cumulative_pass_nr());
            self.view = View::default();
            if self.seat == 0 {
                crate::text_prompt::invalidate_draft();
            }
        }
    }

    /// Cycle through eligible partners only on request. A move never
    /// searches for a missing item or follows one into a different slot.
    fn change(&mut self, bag: &Inventory, registry: &BlockRegistry, forward: bool) {
        let n = bag.slots_iter().count();
        for step in 1..n {
            let slot = (self.right.0 + if forward { step } else { n - step }) % n;
            if slot != self.left.0
                && let Some(p) = held(bag, slot)
                && readable(p, registry)
            {
                self.right = (slot, p.clone());
                self.view = View::default();
                return;
            }
        }
        // A third Plan may have left the bag since Inspect opened.
        self.more = false;
    }

    pub(super) fn show(
        &mut self,
        ctx: &egui::Context,
        viewport: &ViewportRect,
        bag: &Inventory,
        registry: &BlockRegistry,
        pad: Option<&GamepadState>,
    ) -> InspectDialogOutcome {
        let id = egui::Id::new(("plan_study", self.seat));
        let keyboard = self.seat == 0;
        let back = panel::show(
            ctx,
            viewport,
            id,
            "Study Plans",
            if pad.is_some() { "B · Back" } else { "Back" },
            egui::vec2(650.0, 420.0),
            |ui| {
                panel::scroll(ui, false)
                    .id_salt(self.opened_at)
                    .show(ui, |ui| {
                        self.draw(ui, bag, registry, pad);
                    });
            },
        );
        if back && keyboard {
            self.back();
        }
        InspectDialogOutcome::InProgress
    }

    fn draw(
        &mut self,
        ui: &mut egui::Ui,
        bag: &Inventory,
        registry: &BlockRegistry,
        pad: Option<&GamepadState>,
    ) {
        let controls = ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().interact_size.y = ui.spacing().interact_size.y.max(40.0);
            if self.seat != 0 {
                ui.disable();
            }
            if self.more {
                let previous = ui.button("Previous").clicked() || pad.is_some_and(|g| g.dpad_left);
                let next = ui.button("Next").clicked() || pad.is_some_and(|g| g.dpad_right);
                if previous || next {
                    self.change(bag, registry, next);
                }
            }
            let height = self.left.1.height.max(self.right.1.height);
            plan_drawing::view_controls(ui, &mut self.view, height, pad);
        });
        let titles = [
            format!("Slot {}", self.left.0 + 1),
            format!("Slot {}", self.right.0 + 1),
        ];
        plan_drawing::draw_pair(
            ui,
            [&self.left.1, &self.right.1],
            [&titles[0], &titles[1]],
            self.view,
            controls.response.rect.height(),
            |block| registry.color(block),
        );
        if self.more {
            ui.weak("Previous and Next change the right Plan.");
        }
        if pad.is_some() {
            ui.label("X turns both · Y switches layers · D-pad up or down picks a layer.");
            if self.more {
                ui.label("D-pad left or right picks a Plan.");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::item::ItemStack;

    fn put(bag: &mut Inventory, slot: usize, plan: PlanData) {
        bag.set_slot(
            slot,
            Some(ItemStack {
                item: Item::Plan(Box::new(plan)),
                count: 1,
            }),
        );
    }

    #[test]
    fn plan_study_requires_two_complete_distinct_slots_in_this_bag() {
        let registry = BlockRegistry::new();
        let owner = Stamp::of(0, None, 1);
        let pair = |bag: &Inventory| Study::offer(0, owner, 0, bag, &registry);
        let mut bag = Inventory::new();
        let mut other = Inventory::new();
        let p = PlanData::debug_3x3_stone();
        put(&mut bag, 0, p.clone());
        put(&mut other, 2, p.clone());
        assert!(pair(&bag).is_none());
        let mut overlap = p.clone();
        overlap.cells.push(p.cells[0]);
        let mut beyond = p.clone();
        beyond.cells[0].rx = beyond.width;
        for plan in [
            PlanData::placeholder(),
            PlanData::marker_placeholder(crate::plan::marker(&p), true),
            PlanData {
                marker: Some(crate::plan::marker(&p)),
                ..p.clone()
            },
            PlanData {
                kind: PlanKind::Art,
                ..p.clone()
            },
            PlanData {
                develop_state: DevelopState::Latent { exposure_ticks: 1 },
                ..p.clone()
            },
            PlanData {
                version: crate::plan::NEWEST_PLAN_VERSION + 1,
                ..p.clone()
            },
            PlanData {
                cells: vec![p.cells[0]; plan_drawing::MAX_CELLS + 1],
                ..p.clone()
            },
            overlap,
            beyond,
        ] {
            put(&mut bag, 1, plan);
            assert!(pair(&bag).is_none());
            assert!(Study::offer(0, owner, 1, &bag, &registry).is_none());
        }
        bag.set_slot(1, other.take_slot(2));
        assert!(
            pair(&bag).is_some(),
            "two real copies may have identical contents"
        );
    }

    #[test]
    fn plan_study_checks_both_original_slots_seat_and_sign_in_on_each_draw() {
        let registry = BlockRegistry::new();
        let owner = Stamp::of(0, Some([7; 32]), 1);
        let mut bag = Inventory::new();
        let p = PlanData::debug_3x3_stone();
        let copy = plan_wash::washed(&p);
        put(&mut bag, 3, p.clone());
        put(&mut bag, 15, copy.clone());
        let pair = Study::offer(0, owner, 3, &bag, &registry).unwrap();
        assert!(pair.matches(0, owner, 3, &bag));
        assert!(!pair.matches(1, owner, 3, &bag));
        assert!(!pair.matches(0, owner, 15, &bag));
        assert!(!pair.matches(0, Stamp::of(0, Some([7; 32]), 3), 3, &bag));
        assert!(!pair.matches(0, Stamp::of(0, Some([8; 32]), 1), 3, &bag));
        let mut changed = copy.clone();
        changed.derivation_chain[0].plan_name.push('!');
        assert_eq!(
            crate::plan::content_hash(&copy),
            crate::plan::content_hash(&changed)
        );
        put(&mut bag, 15, changed);
        assert!(!pair.matches(0, owner, 3, &bag));
        put(&mut bag, 15, copy);
        let mut marked = p.clone();
        marked.set_mark(crate::plan_mark::MarkKey([4; 32]));
        put(&mut bag, 3, marked);
        assert!(!pair.matches(0, owner, 3, &bag));
        put(
            &mut bag,
            3,
            PlanData::marker_placeholder(crate::plan::marker(&p), true),
        );
        assert!(!pair.matches(0, owner, 3, &bag));
    }
}
