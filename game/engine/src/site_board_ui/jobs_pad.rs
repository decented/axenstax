//! Let the viewing seat tick, take off or add a job it actually saw on the board.
//! The rows are the board's jobs, then every job it could still add.
//! Changes made by the host can invalidate the previous selection.

use super::{BoardPad, DrawnBoard};
use crate::site_board::{Job, Op, Task, MAX_TASKS};
use egui::{Align, Color32, Context, Id, Stroke, StrokeKind, Ui};

/// What a row is, so a press acts only on what it was shown.
#[derive(Clone, Copy, PartialEq)]
enum Row {
    Job(Task),
    Add(Job),
}

fn row_at(tasks: &[Task], row: usize) -> Option<Row> {
    match tasks.get(row) {
        Some(&task) => Some(Row::Job(task)),
        None if tasks.len() < MAX_TASKS => Job::ALL.get(row - tasks.len()).copied().map(Row::Add),
        None => None,
    }
}

#[derive(Clone, Copy)]
struct Selection {
    row: usize,
    pass: u64,
    shown: Option<Row>,
}

pub(super) struct JobFocus {
    id: Id,
    next: Selection,
    /// The row A (`false`) or X (`true`, take it off) was pressed on.
    press: Option<(Row, bool)>,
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
        let pad = pad.filter(|_| !read_only)?;
        let last = tasks.len() + if tasks.len() < MAX_TASKS { Job::ALL.len() } else { 0 } - 1;
        let (row, press) = match (prior, pad.edit) {
            (None, true) => (0, None),
            (Some(prior), false) => {
                let row = prior.row.saturating_add_signed(isize::from(pad.rows)).min(last);
                let press = ((pad.confirm || pad.compare) && pad.rows == 0 && prior.row == row)
                    .then_some(prior.shown)
                    .flatten()
                    .map(|shown| (shown, pad.compare));
                (row, press)
            }
            _ => return None,
        };
        Some(Self { id, next: Selection { row, pass, shown: None }, press })
    }

    pub(super) fn paint(mut self, ui: &Ui, tasks: &[Task], drawn: &DrawnBoard) -> Option<Op> {
        let row = self.next.row;
        let now = row_at(tasks, row)?;
        let rect = match now {
            Row::Job(_) => drawn.jobs.get(row).map(|job| job.tick),
            // Not laid out in the frame the list of jobs opens.
            Row::Add(_) => drawn.picks.get(row - tasks.len()).copied(),
        };
        let visible = rect.is_some_and(|rect| ui.clip_rect().contains_rect(rect));
        if let Some(rect) = rect {
            ui.painter().rect_stroke(
                rect, 4.0, Stroke::new(2.0_f32, Color32::from_rgb(235, 194, 111)), StrokeKind::Inside,
            );
            if !visible {
                ui.scroll_to_rect(rect, Some(Align::Center));
            }
        }
        let op = match self.press.filter(|(shown, _)| visible && *shown == now) {
            Some((Row::Job(task), true)) => Some(Op::remove(row, task.job)),
            Some((Row::Job(task), false)) => Some(Op::toggle(row, task.job)),
            Some((Row::Add(job), false)) => Some(Op::add(job)),
            Some((Row::Add(_), true)) | None => None,
        };
        // A second press requires a freshly displayed row after the op.
        self.next.shown = (visible && op.is_none()).then_some(now);
        ui.ctx().data_mut(|data| data.insert_temp(self.id, self.next));
        op
    }
}
