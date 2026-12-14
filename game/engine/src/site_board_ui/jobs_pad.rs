//! Let the viewing seat tick a job it actually saw on the board.
//! Changes made by the host can invalidate the previous selection.

use super::{BoardPad, DrawnJob};
use crate::site_board::{Op, Task};
use egui::{Align, Color32, Context, Id, Stroke, StrokeKind, Ui};

#[derive(Clone, Copy)]
struct Selection {
    row: usize,
    pass: u64,
    shown: Option<Task>,
}

pub(super) struct JobFocus {
    id: Id,
    next: Selection,
    confirm: Option<Task>,
}

impl JobFocus {
    pub(super) fn for_pass(
        ctx: &Context,
        seat: usize,
        pad: Option<BoardPad>,
        tasks: &[Task],
        read_only: bool,
    ) -> Option<Self> {
        let id = Id::new(("site-board-job-focus", seat));
        let pass = ctx.cumulative_pass_nr();
        let prior = ctx.data_mut(|data| {
            let prior = data.get_temp::<Selection>(id);
            data.remove::<Selection>(id);
            prior.filter(|p| pass.saturating_sub(p.pass) <= 1)
        });
        let pad = pad.filter(|_| !read_only && !tasks.is_empty())?;
        let (row, confirm) = match (prior, pad.edit) {
            (None, true) => (0, None),
            (Some(prior), false) => {
                let row = prior.row.saturating_add_signed(isize::from(pad.rows)).min(tasks.len() - 1);
                let confirm = (pad.confirm && pad.rows == 0 && prior.row == row)
                    .then_some(prior.shown)
                    .flatten();
                (row, confirm)
            }
            _ => return None,
        };
        Some(Self { id, next: Selection { row, pass, shown: None }, confirm })
    }

    pub(super) fn paint(mut self, ui: &Ui, tasks: &[Task], drawn: &[DrawnJob]) -> Option<Op> {
        let row = self.next.row;
        let task = *tasks.get(row)?;
        let rect = drawn.get(row)?.tick;
        let visible = ui.clip_rect().contains_rect(rect);
        ui.painter().rect_stroke(
            rect, 4.0, Stroke::new(2.0_f32, Color32::from_rgb(235, 194, 111)), StrokeKind::Inside,
        );
        if !visible {
            ui.scroll_to_rect(rect, Some(Align::Center));
        }
        let op = (visible && self.confirm == Some(task)).then(|| Op::toggle(row, task.job));
        // A second press requires a freshly displayed row after the op.
        self.next.shown = (visible && op.is_none()).then_some(task);
        ui.ctx().data_mut(|data| data.insert_temp(self.id, self.next));
        op
    }
}
