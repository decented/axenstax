//! A controller uses the slot grid or the Stop picker. Changing focus
//! never transfers an item or confirms a job on the same press.

use crate::{container_window::ContainerClick, gamepad::GamepadState};

const COLUMNS: usize = 9;

#[derive(Clone, Copy)]
struct Selection {
    slot: Option<usize>,
    pass: u64,
    visible: bool,
}

pub(super) struct Grid {
    slot: Option<usize>,
    visible: bool,
    confirm: bool,
    pass: u64,
}

impl Grid {
    pub(super) fn start(
        ctx: &egui::Context,
        window: egui::Id,
        pad: &GamepadState,
        slot_count: usize,
        has_jobs: bool,
    ) -> Self {
        let pass = ctx.cumulative_pass_nr();
        let current = ctx.data(|d| d.get_temp::<Selection>(window.with("slot-selection")))
            .filter(|s| pass.saturating_sub(s.pass) <= 1);
        let previous = current.and_then(|s| s.slot);
        let edge = ctx.current_pass_index() == 0;
        let initial = current.map_or_else(|| (!has_jobs).then_some(0), |s| s.slot);
        let (slot, moved) = if !edge {
            (initial, false)
        } else if has_jobs && pad.y_pressed {
            (None, true)
        } else {
            let across = i32::from(pad.dpad_right) - i32::from(pad.dpad_left);
            let down = i32::from(pad.dpad_down) - i32::from(pad.dpad_up);
            let moved = across != 0 || down != 0;
            let selected = match initial {
                Some(at) => Some(step(at, across, down, slot_count)),
                None if down != 0 => Some(0),
                None => None,
            };
            (selected, moved)
        };
        Self {
            slot,
            visible: false,
            confirm: edge && pad.a_pressed && !pad.b_pressed && !moved
                && previous.is_some() && previous == slot && current.is_some_and(|s| s.visible),
            pass,
        }
    }

    pub(super) fn slot_is_focused(&self, slot: usize) -> bool {
        self.slot == Some(slot)
    }

    pub(super) fn has_focus(&self) -> bool {
        self.slot.is_some()
    }

    pub(super) fn visit(&mut self, ui: &egui::Ui, slot: usize, response: &egui::Response) -> bool {
        if !self.slot_is_focused(slot) {
            return false;
        }
        self.visible = ui.is_visible() && ui.clip_rect().contains_rect(response.rect);
        if !self.visible {
            response.scroll_to_me(Some(egui::Align::Center));
        }
        self.confirm && self.visible
    }

    pub(super) fn store(self, ctx: &egui::Context, window: egui::Id) {
        ctx.data_mut(|d| d.insert_temp(window.with("slot-selection"), Selection {
            slot: self.slot,
            pass: self.pass,
            visible: self.visible,
        }));
    }
}

pub(super) fn dismiss(ctx: &egui::Context, window: egui::Id) {
    ctx.data_mut(|d| d.remove::<Selection>(window.with("slot-selection")));
}

pub(super) fn transfer(slot: usize, chest_slots: usize) -> ContainerClick {
    if slot < chest_slots {
        ContainerClick::Withdraw { slot, all: true }
    } else {
        ContainerClick::Deposit { slot: slot - chest_slots, all: true }
    }
}

fn step(slot: usize, across: i32, down: i32, slots: usize) -> usize {
    let columns = COLUMNS as i32;
    let row = slot as i32 / columns;
    let col = slot as i32 % columns;
    let last_row = (slots.saturating_sub(1) / COLUMNS) as i32;
    let next = (row + down).clamp(0, last_row) * columns + (col + across).clamp(0, columns - 1);
    (next as usize).min(slots.saturating_sub(1))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chest_controller_focus_crosses_the_boundary_without_wrapping_rows() {
        let slots = 27 + 36;
        assert_eq!(step(0, -1, -1, slots), 0);
        assert_eq!(step(8, 1, 0, slots), 8);
        assert_eq!(step(18, 0, 1, slots), 27);
        assert_eq!(step(27, 0, -1, slots), 18);
        assert_eq!(step(62, 1, 1, slots), 62);
        assert_eq!(transfer(26, 27), ContainerClick::Withdraw { slot: 26, all: true });
        assert_eq!(transfer(37, 27), ContainerClick::Deposit { slot: 10, all: true });
    }
}
