//! Navigation for the top of Create. A spatial arrow can land in an
//! optional text field or skip a wrapped world choice. Only the pad steps
//! between the header and the two choice groups in reading order.

use egui::{Context, Id};

#[derive(Clone, Default)]
pub(super) struct Choices {
    buttons: [Option<Id>; 4],
    len: usize,
    selected: usize,
}

impl Choices {
    pub(super) fn add(&mut self, id: Id, selected: bool) {
        if let Some(slot) = self.buttons.get_mut(self.len) {
            *slot = Some(id);
            if selected {
                self.selected = self.len;
            }
            self.len += 1;
        }
    }

    fn index(&self, id: Id) -> Option<usize> {
        self.buttons.iter().position(|button| *button == Some(id))
    }

    fn neighbour(&self, id: Id, left: bool) -> Option<Id> {
        let index = self.index(id)?;
        let step = if left { self.len - 1 } else { 1 };
        self.buttons[(index + step) % self.len]
    }
}

#[derive(Clone)]
struct Layout {
    pass: u64,
    header: [Id; 2],
    mode: Choices,
    world: Choices,
}

pub(super) fn header(ctx: &Context, confirm: Id, cancel: Id) {
    ctx.data_mut(|d| d.insert_temp(Id::new("pad_create_header"), [confirm, cancel]));
}

pub(super) fn record(ctx: &Context, mode: Choices, world: Choices) {
    let pass = ctx.cumulative_pass_nr();
    let reveal = ctx.data_mut(|d| {
        let header = d.get_temp::<[Id; 2]>(Id::new("pad_create_header"))?;
        d.insert_temp(
            Id::new("pad_create_layout"),
            Layout {
                pass,
                header,
                mode,
                world,
            },
        );
        d.get_temp::<(u64, Id)>(Id::new("pad_create_scroll"))
    });
    if let Some((when, target)) = reveal
        && when == pass
        && let Some(button) = ctx.read_response(target)
        && button.has_focus()
    {
        button.scroll_to_me_animation(None, egui::style::ScrollAnimation::none());
    }
}

/// Unhandled moves (including moving down to pace and commands) keep the
/// usual egui navigation. Never activate a button as a side effect of focus.
pub(crate) fn navigate(ctx: &Context, (up, down, left, right): (bool, bool, bool, bool)) -> bool {
    let Some(focused) = ctx.memory(|m| m.focused()) else {
        return false;
    };
    let Some(layout) = ctx.data(|d| d.get_temp::<Layout>(Id::new("pad_create_layout"))) else {
        return false;
    };
    let pass = ctx.cumulative_pass_nr();
    if layout.pass + 1 != pass {
        return false;
    }
    let Layout {
        header, mode, world, ..
    } = layout;
    let target = if down && header.contains(&focused) || up && world.index(focused).is_some() {
        mode.buttons[mode.selected]
    } else if up && mode.index(focused).is_some() {
        Some(header[0])
    } else if down && mode.index(focused).is_some() {
        world.buttons[world.selected]
    } else if left != right {
        if header.contains(&focused) {
            Some(header[usize::from(focused == header[0])])
        } else {
            mode.neighbour(focused, left).or_else(|| world.neighbour(focused, left))
        }
    } else {
        None
    };
    let Some(id) = target else { return false };
    ctx.memory_mut(|m| m.request_focus(id));
    if !header.contains(&id) {
        ctx.data_mut(|d| d.insert_temp(Id::new("pad_create_scroll"), (pass, id)));
    }
    true
}
