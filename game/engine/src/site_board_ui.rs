//! Living world Tier 2 S7 — the Site Board window.
//!
//! Right-clicking a Site Board opens a small window with its job list: a tick
//! box and the job's words for each task, a button to take it off, and an
//! "Add a job" picker listing the twelve jobs (switched off at eight tasks).
//! There is no free text anywhere (call T9): a job is picked, never typed.
//!
//! Tier 3 S5 (T §4.7) — above the jobs, the asks of the Place the board stands in: one disabled,
//! unticked row per current ask and one disabled, ticked row per ask closed at the last recount,
//! worded as the Hearth words them (`hearth_ui::ask_words`). The rows are not tasks: they are not in
//! `board.tasks`, no op names one, and the job indices below them are the board's own. A joined
//! Strict seat's board is read-only (S5 decision 9): its job controls are drawn disabled, so no op
//! leaves the window. The rows, the jobs and the open picker scroll inside the seat; Done stays
//! below them, as the Hearth window's does.
//!
//! Pure render: it changes nothing. The caller reads the outcome and applies the
//! op, a local seat through `site_board::use_board` and a joiner by asking the
//! authority (`ItemAction::SiteBoard`); the list it draws is the world's copy
//! (a joiner's is the authority's, shown by a block view), and the asks are the
//! ones `site_board_client::board_rows` reads at the board's column.

use crate::site_board::{Job, Op, SiteBoard, MAX_TASKS};

mod crossings;
mod jobs_pad;

/// What the player did this frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SiteBoardUiOutcome {
    InProgress,
    Closed,
    /// Ask for this op on the board.
    Op(Op),
}

/// The words under the title on a board the seat may edit. A read-only board (a Strict seat's, S5
/// decision 9) shows none: it invites nothing the seat can do (review of the S5 diff, m9).
pub const HELP_LINE: &str = "Pick the jobs your crew is on. Anyone can tick one off.";
/// Shown instead of the picker on a read-only board that holds [`MAX_TASKS`].
pub const FULL_HEAD: &str = "The board is full.";
/// Shown instead of the picker when the board holds [`MAX_TASKS`].
pub const FULL_LINE: &str = "The board is full. Take a job off to add another.";
/// Shown when the board has nothing to show: no jobs, no asks, no ticked asks.
pub const EMPTY_LINE: &str = "Nothing on the board yet.";
/// The picker's heading.
pub const ADD_JOB: &str = "Add a job";

/// Title for a board.
pub const TITLE: &str = "Site Board";

/// The ask rows a board shows, in order: each current ask (unticked), then each ask closed at the
/// last recount (ticked), by id. An id with no words shows nothing.
pub fn ask_rows(asks: [u8; 3], closed: u16) -> Vec<(&'static str, bool)> {
    let current = asks.into_iter().filter_map(crate::hearth_ui::ask_words).map(|w| (w, false));
    let ticked = (1..16u8).filter(|id| closed & (1 << id) != 0).filter_map(crate::hearth_ui::ask_words).map(|w| (w, true));
    current.chain(ticked).collect()
}

/// Room the window's frame takes round its content, left and right together (points).
const WINDOW_MARGIN_W: f32 = 24.0;
/// A little to spare on the chrome's height (points), for rounding in egui's own layout.
const CHROME_SLACK: f32 = 4.0;
/// The gap the window code adds between the body and Done (points).
const DONE_GAP: f32 = 6.0;
/// The shortest the scrolling body may be (points), as the Hearth window's.
const MIN_SCROLL_H: f32 = 16.0;

/// Room the title bar, window frame, Done and the gaps between them take above and below the
/// scrolling body (points), from the style `ctx` draws with (the Hearth window's measure, with no
/// hint line: every line of the board is in the body).
fn chrome_height(ctx: &egui::Context) -> f32 {
    let style = ctx.global_style();
    let (heading, body) = ctx.fonts_mut(|f| {
        let mut height = |text: egui::RichText| text.font_height(f, &style);
        (
            height(egui::RichText::new(TITLE).text_style(egui::TextStyle::Heading)),
            height(egui::RichText::new("Done").text_style(egui::TextStyle::Button)),
        )
    });
    let spacing = &style.spacing;
    let frame = egui::Frame::window(&style);
    let title_bar = heading.max(spacing.interact_size.y) + frame.inner_margin.sum().y + frame.stroke.width;
    let done = (body + 2.0 * spacing.button_padding.y).max(spacing.interact_size.y);
    let gaps = 2.0 * spacing.item_spacing.y + DONE_GAP;
    frame.total_margin().sum().y + title_bar + gaps + done + CHROME_SLACK
}

/// One ask row as it was laid out.
#[derive(Clone, Debug, PartialEq)]
pub struct DrawnAsk {
    pub words: &'static str,
    pub ticked: bool,
    pub enabled: bool,
    pub rect: egui::Rect,
}

/// Tier 3 S9-3 — one Great Work row as it was laid out ("Raise the Lighthouse"): derived from the Place's Work, never
/// a task, never enabled, never an op.
#[derive(Clone, Debug, PartialEq)]
pub struct DrawnWork {
    pub words: String,
    pub ticked: bool,
    pub enabled: bool,
    pub rect: egui::Rect,
}

/// One job row as it was laid out: its tick box and its Remove button.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DrawnJob {
    pub tick: egui::Rect,
    pub remove: egui::Rect,
    pub enabled: bool,
}

/// What one frame of the window drew, for the layout and click tests (points).
#[derive(Clone, Debug)]
pub struct DrawnBoard {
    pub outcome: SiteBoardUiOutcome,
    /// The visible part of the scrolling body.
    pub body: Option<egui::Rect>,
    pub asks: Vec<DrawnAsk>,
    /// Tier 3 S9-3 — the Great Work rows.
    pub works: Vec<DrawnWork>,
    pub jobs: Vec<DrawnJob>,
    /// The "Add a job" heading, when the board is not full.
    pub picker: Option<egui::Rect>,
    /// The picker's job buttons, when it is open, in `Job::ALL` order.
    pub picks: Vec<egui::Rect>,
    /// Local drawings are available to readers, even on a full board.
    pub crossings: Option<egui::Rect>,
    /// The lines drawn: the help line, the empty line, the full line.
    pub lines: Vec<&'static str>,
    pub done: Option<egui::Rect>,
}

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct BoardPad {
    pub(crate) scroll: f32,
    compare: bool,
    route: i8,
    length: i8,
    rows: i8,
    edit: bool,
    confirm: bool,
}

impl BoardPad {
    pub(crate) fn from_gamepad(pad: &crate::gamepad::GamepadState, dt: f32) -> Self {
        let rows = i8::from(pad.dpad_down) - i8::from(pad.dpad_up);
        let stick = crate::gamepad::apply_deadzone(pad.right_y);
        Self {
            scroll: f32::from(rows) * 96.0 - stick * dt * 320.0,
            compare: pad.x_pressed,
            route: i8::from(pad.dpad_right) - i8::from(pad.dpad_left),
            length: i8::from(pad.rb_pressed) - i8::from(pad.lb_pressed),
            rows,
            edit: pad.y_pressed,
            confirm: pad.a_pressed && !pad.b_pressed,
        }
    }
}

/// Draw the window for `board` in seat `player_index`'s `viewport` (physical pixels), with the
/// Place's `asks` and `closed` bits and its Great Work rows (`works`: words and done, Tier 3 S9-3) above the jobs.
/// `read_only` draws every job control disabled. `Closed` on Done or the window's close button.
#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_site_board_ui(
    ctx: &egui::Context,
    viewport: &crate::screen::ViewportRect,
    player_index: usize,
    board: &SiteBoard,
    asks: [u8; 3],
    closed: u16,
    works: &[(String, bool)],
    read_only: bool,
    pad: Option<BoardPad>,
) -> SiteBoardUiOutcome {
    draw_site_board_ui_measured(ctx, viewport, player_index, board, asks, closed, works, read_only, pad).outcome
}

/// [`draw_site_board_ui`], and where everything was laid out.
#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_site_board_ui_measured(
    ctx: &egui::Context,
    viewport: &crate::screen::ViewportRect,
    player_index: usize,
    board: &SiteBoard,
    asks: [u8; 3],
    closed: u16,
    works: &[(String, bool)],
    read_only: bool,
    pad: Option<BoardPad>,
) -> DrawnBoard {
    let mut drawn = DrawnBoard {
        outcome: SiteBoardUiOutcome::InProgress,
        body: None,
        asks: Vec::new(),
        works: Vec::new(),
        jobs: Vec::new(),
        picker: None,
        picks: Vec::new(),
        crossings: None,
        lines: Vec::new(),
        done: None,
    };
    let (_, bounds) = crate::hearth_ui::window_placement(viewport, ctx.pixels_per_point());
    let bounds = bounds.intersect(ctx.content_rect());
    let content_w = (bounds.width() - WINDOW_MARGIN_W).max(1.0);
    let compare = board.tasks.iter().any(|task| task.job == Job::BuildBridge && !task.done);
    let pad = pad.map(|p| if ctx.current_pass_index() == 0 { p } else { BoardPad::default() });
    let jobs = jobs_pad::JobFocus::for_pass(ctx, player_index, pad, &board.tasks, read_only);
    let reading = pad.filter(|_| jobs.is_none());
    let pad_hint = if jobs.is_some() {
        "Up/down select · A tick or add · X take off · Y reading · B close"
    } else if !read_only && compare {
        "Up/down scroll · X compare crossings · Y jobs · B close"
    } else if !read_only {
        "Up/down scroll · Y jobs · B close"
    } else if compare {
        "Up/down scroll · X compare crossings · B close"
    } else {
        "Right stick or D-pad up/down to scroll · B close"
    };
    let hint_h = if pad.is_some() {
        let font = egui::TextStyle::Body.resolve(&ctx.global_style());
        ctx.fonts_mut(|f| f.layout(pad_hint.into(), font, egui::Color32::WHITE, content_w))
            .size().y + ctx.global_style().spacing.item_spacing.y
    } else {
        0.0
    };
    let scroll_h = (bounds.height() - chrome_height(ctx) - hint_h).max(MIN_SCROLL_H);
    let mut window_open = true;

    egui::Window::new(TITLE)
        .id(egui::Id::new(("site_board_window", player_index)))
        .open(&mut window_open)
        .resizable(false)
        .collapsible(false)
        .pivot(egui::Align2::CENTER_CENTER)
        .fixed_pos(bounds.center())
        .constrain_to(bounds)
        .max_width(content_w + WINDOW_MARGIN_W)
        .max_height(bounds.height())
        .show(ctx, |ui| {
            ui.set_min_width(300.0_f32.min(content_w));
            ui.set_max_width(content_w);
            // The rows, the jobs and the picker scroll within the seat's height; Done stays below.
            if pad.is_some() {
                ui.weak(pad_hint);
            }
            let top = ui.cursor().min.y;
            let salt = ("site_board_body", player_index);
            let mut scroll_area = egui::ScrollArea::vertical()
                .id_salt(salt)
                .max_height(scroll_h)
                // Its full height at once, as `works_ui::work_window`: a long board must not slide under a press.
                .min_scrolled_height(scroll_h)
                .auto_shrink([true, true]);
            if let Some(delta) = reading.map(|p| p.scroll).filter(|delta| *delta != 0.0) {
                let id = ui.make_persistent_id(egui::Id::new(salt));
                let offset = egui::scroll_area::State::load(ctx, id).unwrap_or_default().offset.y;
                scroll_area = scroll_area.vertical_scroll_offset((offset + delta).max(0.0));
            }
            let scroll = scroll_area.show(ui, |ui| {
                draw_body(ui, player_index, board, (asks, closed), works, read_only, reading, jobs.is_some(), &mut drawn);
                if let Some(job) = jobs
                    && let Some(op) = job.paint(ui, &board.tasks, &drawn)
                    && drawn.outcome == SiteBoardUiOutcome::InProgress
                {
                    drawn.outcome = SiteBoardUiOutcome::Op(op);
                }
            });
            // The part of the body on screen: what the scroll area took of the window.
            let inner = scroll.inner_rect;
            drawn.body = Some(egui::Rect::from_x_y_ranges(inner.x_range(), top..=ui.min_rect().max.y));

            ui.add_space(DONE_GAP);
            let done = ui.button("Done");
            drawn.done = Some(done.rect);
            if done.clicked() {
                drawn.outcome = SiteBoardUiOutcome::Closed;
            }
        });

    if !window_open {
        drawn.outcome = SiteBoardUiOutcome::Closed;
    }
    drawn
}

/// The scrolling body: the help line, the ask rows, the jobs and the picker.
#[allow(clippy::too_many_arguments)]
fn draw_body(
    ui: &mut egui::Ui,
    player_index: usize,
    board: &SiteBoard,
    (asks, closed): ([u8; 3], u16),
    works: &[(String, bool)],
    read_only: bool,
    pad: Option<BoardPad>,
    jobs: bool,
    drawn: &mut DrawnBoard,
) {
    if !read_only {
        ui.label(egui::RichText::new(HELP_LINE).size(12.0).italics().weak());
        drawn.lines.push(HELP_LINE);
        ui.add_space(6.0);
    }

    // The Place's asks: never a task, never enabled, never an op.
    let rows = ask_rows(asks, closed);
    for &(words, ticked) in &rows {
        let mut shown = ticked;
        let r = ui.add_enabled(false, egui::Checkbox::new(&mut shown, words));
        drawn.asks.push(DrawnAsk { words, ticked, enabled: r.enabled(), rect: r.rect });
    }
    // Tier 3 S9-3 — the Place's Great Work: a derived row, ticked by the authority when the Work is raised.
    for (words, ticked) in works {
        let mut shown = *ticked;
        let r = ui.add_enabled(false, egui::Checkbox::new(&mut shown, words.as_str()));
        drawn.works.push(DrawnWork { words: words.clone(), ticked: *ticked, enabled: r.enabled(), rect: r.rect });
    }
    if board.tasks.is_empty() && rows.is_empty() && works.is_empty() {
        ui.label(egui::RichText::new(EMPTY_LINE).weak());
        drawn.lines.push(EMPTY_LINE);
    }

    ui.add_enabled_ui(!read_only, |ui| {
        for (i, task) in board.tasks.iter().enumerate() {
            ui.horizontal(|ui| {
                let mut done = task.done;
                let tick = ui.checkbox(&mut done, task.job.label());
                if tick.changed() {
                    drawn.outcome = SiteBoardUiOutcome::Op(Op::toggle(i, task.job));
                }
                let remove = ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| ui.small_button("Remove")).inner;
                if remove.clicked() {
                    drawn.outcome = SiteBoardUiOutcome::Op(Op::remove(i, task.job));
                }
                drawn.jobs.push(DrawnJob { tick: tick.rect, remove: remove.rect, enabled: tick.enabled() && remove.enabled() });
            });
        }

        ui.add_space(8.0);
        ui.separator();
        if board.tasks.len() >= MAX_TASKS {
            let full = if read_only { FULL_HEAD } else { FULL_LINE };
            ui.label(egui::RichText::new(full).weak());
            drawn.lines.push(full);
        } else {
            let header = egui::CollapsingHeader::new(ADD_JOB).id_salt(("site_board_add", player_index)).open(jobs.then_some(true)).show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    for job in Job::ALL {
                        let pick = ui.button(job.label());
                        drawn.picks.push(pick.rect);
                        if pick.clicked() {
                            drawn.outcome = SiteBoardUiOutcome::Op(Op::add(job));
                        }
                    }
                });
            });
            drawn.picker = Some(header.header_response.rect);
        }
    });

    // A proposal gives a purpose to a shared job. Trying a different
    // footprint is private and never sends a board op or a build request.
    if board.tasks.iter().any(|task| task.job == Job::BuildBridge && !task.done) {
        drawn.crossings = Some(crossings::show(ui, player_index, pad));
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::screen::ViewportRect;
    use crate::site_board::Task;

    const SEAT: ViewportRect = ViewportRect { x: 0, y: 0, width: 1280, height: 720 };

    pub(crate) fn board_of(n: usize) -> SiteBoard {
        let mut board = SiteBoard::default();
        for job in Job::ALL.iter().take(n) {
            crate::site_board::apply(&mut board, Op::add(*job)).unwrap();
        }
        board
    }

    /// Run one frame of the window on a 1280 x 720 seat and return what it said.
    fn frame(board: &SiteBoard) -> SiteBoardUiOutcome {
        let ctx = egui::Context::default();
        let mut out = SiteBoardUiOutcome::InProgress;
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            out = draw_site_board_ui(ctx, &SEAT, 0, board, [0; 3], 0, &[], false, None);
        });
        out
    }

    #[test]
    fn an_untouched_window_asks_for_nothing() {
        let mut board = SiteBoard::default();
        assert_eq!(frame(&board), SiteBoardUiOutcome::InProgress);
        for job in Job::ALL.iter().take(MAX_TASKS) {
            crate::site_board::apply(&mut board, Op::add(*job)).unwrap();
        }
        assert_eq!(frame(&board), SiteBoardUiOutcome::InProgress, "a full board draws too");
    }

    #[test]
    fn every_job_has_words_the_picker_can_show() {
        for job in Job::ALL {
            assert!(!job.label().is_empty());
            assert!(!job.label().contains("genesis:"));
        }
    }

    #[test]
    fn site_board_controller_ticks_only_a_visible_job_the_seat_saw() {
        let screen = egui::vec2(800.0, 600.0);
        let seat = ViewportRect::full(800, 600);
        let mut board = SiteBoard::default();
        for job in [Job::BuildBridge, Job::Decorate] {
            crate::site_board::apply(&mut board, Op::add(job)).unwrap();
        }
        let mut rig = Rig::new(seat, 1.0, false, board, [0; 3], 0, false);
        let mut press = |pad: BoardPad| rig.pass_board_pad(screen, vec![], Some(pad));
        assert_eq!(press(BoardPad { edit: true, confirm: true, ..BoardPad::default() }), SiteBoardUiOutcome::InProgress);
        assert_eq!(press(BoardPad { rows: 1, confirm: true, ..BoardPad::default() }), SiteBoardUiOutcome::InProgress);
        assert_eq!(press(BoardPad::default()), SiteBoardUiOutcome::InProgress);
        assert_eq!(press(BoardPad { confirm: true, ..BoardPad::default() }), SiteBoardUiOutcome::Op(Op::toggle(1, Job::Decorate)));

        assert_eq!(press(BoardPad::default()), SiteBoardUiOutcome::InProgress);
        // The host changed the row while it was on screen.
        rig.board.tasks[1].done = true;
        assert_eq!(rig.pass_board_pad(screen, vec![], Some(BoardPad { confirm: true, ..BoardPad::default() })), SiteBoardUiOutcome::InProgress);

        rig.read_only = true;
        assert_eq!(rig.pass_board_pad(screen, vec![], Some(BoardPad { edit: true, ..BoardPad::default() })), SiteBoardUiOutcome::InProgress);
        assert_eq!(rig.pass_board_pad(screen, vec![], Some(BoardPad { confirm: true, ..BoardPad::default() })), SiteBoardUiOutcome::InProgress);
    }

    /// From an empty board, with a controller alone: every job can be reached and added until the board is full, and one
    /// taken off again, in a small seat.
    #[test]
    fn site_board_controller_adds_jobs_and_takes_one_off() {
        let screen = egui::vec2(320.0, 240.0);
        let mut rig = Rig::new(ViewportRect::full(320, 240), 1.0, false, SiteBoard::default(), [0; 3], 0, false);
        let idle = BoardPad::default();
        let mut press = |rig: &mut Rig, pad: BoardPad| {
            let did = rig.pass_board_pad(screen, vec![], Some(pad));
            for _ in 0..30 {
                assert_eq!(rig.pass_board_pad(screen, vec![], Some(idle)), SiteBoardUiOutcome::InProgress);
            }
            did
        };
        assert_eq!(press(&mut rig, BoardPad { edit: true, ..idle }), SiteBoardUiOutcome::InProgress);
        assert_eq!(press(&mut rig, BoardPad { compare: true, ..idle }), SiteBoardUiOutcome::InProgress, "nothing to take off");
        for job in Job::ALL {
            if rig.board.tasks.len() == MAX_TASKS {
                break;
            }
            let SiteBoardUiOutcome::Op(op) = press(&mut rig, BoardPad { confirm: true, ..idle }) else { panic!("{job:?}") };
            assert_eq!(op, Op::add(job));
            crate::site_board::apply(&mut rig.board, op).unwrap();
            // The new job pushed the list down one, and the next to add is one further.
            press(&mut rig, BoardPad { rows: 1, ..idle });
            press(&mut rig, BoardPad { rows: 1, ..idle });
        }
        assert_eq!(rig.board.tasks.len(), MAX_TASKS.min(Job::ALL.len()));
        for _ in 0..40 {
            press(&mut rig, BoardPad { rows: -1, ..idle });
        }
        assert_eq!(press(&mut rig, BoardPad { compare: true, ..idle }), SiteBoardUiOutcome::Op(Op::remove(0, Job::ALL[0])));
    }

    #[test]
    fn site_board_controller_scroll_moves_the_body_without_editing_jobs() {
        let screen = egui::vec2(320.0, 180.0);
        let mut board = SiteBoard::default();
        for job in Job::ALL.iter().take(MAX_TASKS) {
            crate::site_board::apply(&mut board, Op::add(*job)).unwrap();
        }
        let mut rig = Rig::new(ViewportRect::full(320, 180), 1.0, false, board, [0; 3], 0, true);
        for _ in 0..2 {
            rig.pass_with_pad(screen, vec![], Some(0.0));
        }
        let first_before = rig.drawn().jobs[0].tick.center().y;
        assert_eq!(rig.pass_with_pad(screen, vec![], Some(96.0)), SiteBoardUiOutcome::InProgress);
        assert!(rig.drawn().jobs[0].tick.center().y < first_before, "one D-pad press moves the body");
        // Use the stick to see each row in turn. A page jump can skip
        // past the last row if there are controls below it.
        let mut last_visible = false;
        for _ in 0..24 {
            assert_eq!(rig.pass_with_pad(screen, vec![], Some(16.0)), SiteBoardUiOutcome::InProgress);
            let drawn = rig.drawn();
            assert!(drawn.done.unwrap().bottom() <= screen.y);
            if drawn.body.unwrap().contains(drawn.jobs.last().unwrap().tick.center()) {
                last_visible = true;
                break;
            }
        }
        assert!(last_visible, "could not reach the last row: {:?}", rig.drawn());
    }

    #[test]
    fn the_ask_rows_are_the_current_asks_then_the_ticks_worded_as_the_hearth_words_them() {
        let rows = ask_rows([4, 0, 11], (1 << 2) | (1 << 12) | (1 << 15) | 1);
        let words = |id| crate::hearth_ui::ask_words(id).unwrap();
        assert_eq!(rows, vec![(words(4), false), (words(11), false), (words(2), true), (words(12), true)], "bit 0 and bit 15 name no ask");
        assert!(ask_rows([0; 3], 0).is_empty());
    }

    /// A settled frame stream on one context: `pass` runs one frame with `events`.
    pub(crate) struct Rig {
        ctx: egui::Context,
        seat: ViewportRect,
        ppp: f32,
        board: SiteBoard,
        asks: [u8; 3],
        closed: u16,
        pub(crate) works: Vec<(String, bool)>,
        read_only: bool,
        last: Option<DrawnBoard>,
    }

    impl Rig {
        pub(crate) fn new(seat: ViewportRect, ppp: f32, touch: bool, board: SiteBoard, asks: [u8; 3], closed: u16, read_only: bool) -> Self {
            let ctx = egui::Context::default();
            crate::egui_integration::configure_style_for(&ctx, touch);
            ctx.set_pixels_per_point(ppp);
            let mut rig = Rig { ctx, seat, ppp, board, asks, closed, works: Vec::new(), read_only, last: None };
            for _ in 0..6 {
                rig.pass(vec![]);
            }
            rig
        }

        fn pass(&mut self, events: Vec<egui::Event>) -> SiteBoardUiOutcome {
            let screen = egui::vec2((self.seat.x + self.seat.width) as f32 / self.ppp, (self.seat.y + self.seat.height) as f32 / self.ppp);
            self.pass_with_pad(screen, events, None)
        }

        fn pass_with_pad(&mut self, screen: egui::Vec2, events: Vec<egui::Event>, pad_scroll: Option<f32>) -> SiteBoardUiOutcome {
            self.pass_board_pad(screen, events, pad_scroll.map(|scroll| BoardPad { scroll, ..BoardPad::default() }))
        }

        fn pass_board_pad(&mut self, screen: egui::Vec2, events: Vec<egui::Event>, pad: Option<BoardPad>) -> SiteBoardUiOutcome {
            let raw = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, screen)), events, ..Default::default() };
            let mut drawn = None;
            let _ = self.ctx.run(raw, |ctx| {
                drawn = Some(draw_site_board_ui_measured(ctx, &self.seat, 0, &self.board, self.asks, self.closed, &self.works, self.read_only, pad));
            });
            let drawn = drawn.expect("drawn");
            let out = drawn.outcome;
            self.last = Some(drawn);
            out
        }

        /// One frame with no input (after a field of the rig changed).
        pub(crate) fn redraw(&mut self) {
            self.pass(vec![]);
            self.pass(vec![]);
        }

        pub(crate) fn drawn(&self) -> &DrawnBoard {
            self.last.as_ref().expect("a frame ran")
        }

        fn bounds(&self) -> egui::Rect {
            crate::hearth_ui::window_placement(&self.seat, self.ppp).1
        }

        /// A press and release at `at`; the op any of those frames asked for.
        fn click(&mut self, at: egui::Pos2) -> SiteBoardUiOutcome {
            let button = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
            let mut outs = vec![self.pass(vec![egui::Event::PointerMoved(at)]), self.pass(vec![button(true)]), self.pass(vec![button(false)])];
            outs.retain(|o| *o != SiteBoardUiOutcome::InProgress);
            let out = outs.pop().unwrap_or(SiteBoardUiOutcome::InProgress);
            self.pass(vec![egui::Event::PointerGone]);
            out
        }

        /// Wheel over the body until the middle of `rect_of` is inside it, where a click lands (it scrolls
        /// down). On the smallest seat in the phone's style the body is shorter than one 44-point row.
        fn scroll_to(&mut self, rect_of: impl Fn(&DrawnBoard) -> Option<egui::Rect>) -> egui::Rect {
            for _ in 0..60 {
                let body = self.drawn().body.expect("a body");
                if let Some(r) = rect_of(self.drawn())
                    && body.contains(r.center())
                {
                    return r;
                }
                let at = body.center();
                self.pass(vec![
                    egui::Event::PointerMoved(at),
                    egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: egui::vec2(0.0, -20.0), phase: egui::TouchPhase::Move, modifiers: Default::default() },
                ]);
                self.pass(vec![]);
            }
            panic!("never scrolled into the body: {:?}", self.drawn());
        }

        /// The window and Done inside the seat, Done inside the window and below the body.
        fn assert_fits(&self, case: &str) {
            let bounds = self.bounds();
            let area = self.ctx.memory(|m| m.area_rect(egui::Id::new(("site_board_window", 0)))).expect("shown");
            assert!(bounds.contains_rect(area), "{case}: window {area:?} leaves the seat {bounds:?}");
            let done = self.drawn().done.expect("Done was laid out");
            assert!(bounds.contains_rect(done), "{case}: Done {done:?} leaves the seat {bounds:?}");
            assert!(area.contains_rect(done), "{case}: Done {done:?} is outside its window {area:?}");
            let body = self.drawn().body.expect("a body");
            assert!(body.max.y <= done.min.y, "{case}: Done {done:?} is below the body {body:?}");
        }
    }

    /// (viewport x, y, width, height in pixels; pixels per point): the Hearth window's cases. The
    /// smallest supported seat is 320 x 180 points, at the origin and as the bottom-right seat of a
    /// four-seat split at two pixels per point.
    const CASES: [((u32, u32, u32, u32), f32); 6] = [
        ((0, 0, 260, 300), 1.0),
        ((0, 0, 320, 180), 1.0),
        ((640, 360, 640, 360), 2.0),
        ((0, 0, 640, 360), 1.0),
        ((0, 0, 1280, 720), 1.0),
        ((0, 0, 920, 415), 1.0),
    ];

    fn cases() -> impl Iterator<Item = (bool, ViewportRect, f32)> {
        [false, true].into_iter().flat_map(|touch| {
            CASES.into_iter().map(move |((x, y, width, height), ppp)| (touch, ViewportRect { x, y, width, height }, ppp))
        })
    }

    #[test]
    fn a_bridge_proposal_can_be_read_without_changing_any_job() {
        for (touch, seat, ppp) in cases() {
            for read_only in [false, true] {
                let mut board = board_of(7);
                crate::site_board::apply(&mut board, Op::add(Job::BuildBridge)).unwrap();
                let mut rig = Rig::new(seat, ppp, touch, board.clone(), [0; 3], 0, read_only);
                let heading = rig.scroll_to(|d| d.crossings);
                assert_eq!(rig.click(heading.center()), SiteBoardUiOutcome::InProgress);
                for _ in 0..18 {
                    rig.redraw();
                }
                rig.assert_fits("the drawing stays inside the board");
                assert_eq!(rig.board, board);
                let done = rig.drawn().done.unwrap();
                assert_eq!(rig.click(done.center()), SiteBoardUiOutcome::Closed);
                crate::site_board::apply(&mut board, Op::toggle(7, Job::BuildBridge)).unwrap();
                let rig = Rig::new(seat, ppp, touch, board, [0; 3], 0, read_only);
                assert!(rig.drawn().crossings.is_none());
            }
        }
    }

    /// Three current asks, three ticked (three Life asks closing as three Food asks appear) and eight
    /// jobs: fourteen rows. On every seat, the smallest included, in egui's style and the phone's, the
    /// window and Done stay inside the seat, and the eighth job scrolls into the body.
    #[test]
    fn the_site_board_with_fourteen_rows_fits_the_smallest_seat() {
        for (touch, seat, ppp) in cases() {
            let mut rig = Rig::new(seat, ppp, touch, board_of(8), [4, 5, 6], (1 << 1) | (1 << 2) | (1 << 3), false);
            let case = format!("seat {}x{} px at {ppp} px/pt, touch {touch}", seat.width, seat.height);
            assert_eq!(rig.drawn().asks.len(), 6, "{case}: six ask rows");
            assert_eq!(rig.drawn().jobs.len(), 8, "{case}: eight jobs");
            rig.assert_fits(&case);
            let eighth = rig.scroll_to(|d| d.jobs.get(7).map(|j| j.tick));
            assert!(rig.bounds().contains(eighth.center()), "{case}: the eighth job {eighth:?} is reachable inside the seat");
            rig.assert_fits(&format!("{case}, scrolled"));
        }
    }

    /// Seven jobs and six ask rows with the picker open: its twelve buttons scroll inside the body,
    /// the last one reachable, and the window and Done stay inside every seat.
    #[test]
    fn the_open_job_picker_on_a_board_of_seven_jobs_fits_the_smallest_seat() {
        for (touch, seat, ppp) in cases() {
            let mut rig = Rig::new(seat, ppp, touch, board_of(7), [4, 5, 6], (1 << 1) | (1 << 2) | (1 << 3), false);
            let case = format!("seat {}x{} px at {ppp} px/pt, touch {touch}", seat.width, seat.height);
            let header = rig.scroll_to(|d| d.picker);
            rig.click(header.center());
            for _ in 0..10 {
                rig.pass(vec![]);
            }
            assert_eq!(rig.drawn().picks.len(), Job::ALL.len(), "{case}: the picker is open with every job");
            rig.assert_fits(&format!("{case}, picker open"));
            let last = rig.scroll_to(|d| d.picks.last().copied());
            assert!(rig.bounds().contains(last.center()), "{case}: the last pick {last:?} is reachable inside the seat");
            rig.assert_fits(&format!("{case}, scrolled to the last pick"));
        }
    }

    /// A click on an ask row is no op; a click on the job below it toggles that job at its own index;
    /// the picker's last button adds its job.
    #[test]
    fn an_ask_row_is_no_control_and_the_jobs_below_keep_their_indices() {
        let board = board_of(3);
        let mut rig = Rig::new(SEAT, 1.0, false, board.clone(), [4, 5, 6], 1 << 2, false);
        for row in rig.drawn().asks.clone() {
            assert!(!row.enabled, "{}: an ask row is never enabled", row.words);
            assert_eq!(rig.click(row.rect.center()), SiteBoardUiOutcome::InProgress, "{}: a click on it asks for nothing", row.words);
        }
        let job = rig.drawn().jobs[2].tick;
        assert_eq!(rig.click(job.center()), SiteBoardUiOutcome::Op(Op::toggle(2, board.tasks[2].job)), "the third job toggles at index 2");
        let remove = rig.drawn().jobs[0].remove;
        assert_eq!(rig.click(remove.center()), SiteBoardUiOutcome::Op(Op::remove(0, board.tasks[0].job)));
        let header = rig.drawn().picker.expect("the picker");
        rig.click(header.center());
        for _ in 0..10 {
            rig.pass(vec![]);
        }
        let last = *rig.drawn().picks.last().expect("open");
        assert_eq!(rig.click(last.center()), SiteBoardUiOutcome::Op(Op::add(Job::ALL[Job::ALL.len() - 1])));
    }

    /// S5 decision 9: read-only draws every control disabled and nothing it draws asks for an op; it
    /// shows no help line at all (review of the S5 diff, m9: "Pick the jobs your crew is on" invited an
    /// action the seat cannot take), and the full line keeps its first sentence. With the flag off the
    /// same clicks ask.
    #[test]
    fn a_read_only_board_sends_no_op_and_drops_the_two_lines() {
        for read_only in [true, false] {
            let board = board_of(7);
            let mut rig = Rig::new(SEAT, 1.0, false, board.clone(), [4, 0, 0], 0, read_only);
            let lines = rig.drawn().lines.clone();
            assert_eq!(lines, if read_only { vec![] } else { vec![HELP_LINE] }, "read-only {read_only}");
            let expect = |op| if read_only { SiteBoardUiOutcome::InProgress } else { SiteBoardUiOutcome::Op(op) };
            let job = rig.drawn().jobs[1];
            assert_eq!(job.enabled, !read_only);
            assert_eq!(rig.click(job.tick.center()), expect(Op::toggle(1, board.tasks[1].job)), "read-only {read_only}: tick");
            assert_eq!(rig.click(job.remove.center()), expect(Op::remove(1, board.tasks[1].job)), "read-only {read_only}: remove");
            let header = rig.drawn().picker.expect("the picker heading");
            rig.click(header.center());
            for _ in 0..10 {
                rig.pass(vec![]);
            }
            if read_only {
                assert!(rig.drawn().picks.is_empty(), "the picker does not open");
            } else {
                let first = rig.drawn().picks[0];
                assert_eq!(rig.click(first.center()), SiteBoardUiOutcome::Op(Op::add(Job::ALL[0])));
            }
            let full = Rig::new(SEAT, 1.0, false, board_of(8), [0; 3], 0, read_only);
            let want = if read_only { FULL_HEAD } else { FULL_LINE };
            assert!(full.drawn().lines.contains(&want), "read-only {read_only}: {:?}", full.drawn().lines);
            assert!(full.drawn().picker.is_none());
        }
    }

    /// The empty-board line shows only with no jobs, no asks and no ticked asks.
    #[test]
    fn the_empty_line_shows_only_on_a_board_with_nothing_to_show() {
        let shows = |board: SiteBoard, asks, closed| Rig::new(SEAT, 1.0, false, board, asks, closed, true).drawn().lines.contains(&EMPTY_LINE);
        assert!(shows(SiteBoard::default(), [0; 3], 0));
        assert!(!shows(SiteBoard::default(), [3, 0, 0], 0), "an ask");
        assert!(!shows(SiteBoard::default(), [0; 3], 1 << 3), "a ticked ask");
        assert!(!shows(SiteBoard { tasks: vec![Task { job: Job::ALL[0], done: false }] }, [0; 3], 0), "a job");
    }
}
