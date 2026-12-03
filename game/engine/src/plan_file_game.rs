//! Tier 3 S11 step H3b-2 — the client's half of the Drafting Table window and the Plan file actions for a
//! local seat: opening the window on a right-click at a table (a Builder's claim adds its commission), "Draw
//! from your folio" (`drafting::draw_from_folio`), "Open a Plan file" and "Save to file" through the OS picker
//! (`plan_file_action`: the request carries the seat, the world visit and the persona; the worker asks again
//! immediately before its I/O; an opened file is asked once more when it reaches the game).
//!
//! Native only. A joined client never opens the window (the table refuses first).
#![cfg(not(target_arch = "wasm32"))]

use std::sync::mpsc::{Receiver, TryRecvError};
use std::sync::Arc;

use web_time::{Duration, Instant};

use crate::admin::{AdminPaths, HouseholdStore};
use crate::drafting_ui::{TableOutcome, TableWindow};
use crate::native_file_dialog::{FileDialogRequest, FileDialogResult};
use crate::plan_copy::Seat;
use crate::plan_file_action::{self as action, Ask, Here, Watch, Way};
use crate::GameState;

/// The Plan file actions' state on the game: what the worker sees ([`Watch`]), the world visit, and the one
/// picker in flight with the request it carries.
#[derive(Default)]
pub(crate) struct PlanFiles {
    watch: Watch,
    visit: u64,
    pending: Option<(Ask, Receiver<FileDialogResult>)>,
}

impl PlanFiles {
    /// A world change: a new visit, so a picker opened in the last one changes nothing here.
    pub(crate) fn new_visit(&mut self) {
        self.visit = self.visit.wrapping_add(1);
        self.watch.lock().unwrap_or_else(|e| e.into_inner()).visit = self.visit;
    }
}

impl GameState {
    /// What the game is now, for the Plan file actions.
    pub(crate) fn plan_file_here(&self) -> Here {
        // S11b G3b (F1) — the sign-in generation read before the persona: a change after it is seen at the next check.
        let sign_in = crate::persona_bound::sign_in_now();
        Here { visit: self.plan_files.visit, live: self.live_world.is_some() && !self.joined(), signed_in: action::signed_in_now(), sign_in }
    }

    /// Publish [`Self::plan_file_here`] to a picker's worker (each frame), and act on a finished picker.
    pub(crate) fn tick_plan_files(&mut self) {
        let here = self.plan_file_here();
        *self.plan_files.watch.lock().unwrap_or_else(|e| e.into_inner()) = here;
        let Some((ask, rx)) = &self.plan_files.pending else { return };
        let ask = *ask;
        let result = match rx.try_recv() {
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => None,
            Ok(r) => Some(r),
        };
        self.plan_files.pending = None;
        let line = match result {
            None | Some(FileDialogResult::Cancelled) => None,
            Some(FileDialogResult::PlanSaved(path)) => Some(format!("{} ({})", action::SAVED_TO_FILE, path.display())),
            Some(FileDialogResult::PlanToOpen(read)) => Some(self.apply_opened_plan(ask, read)),
            Some(FileDialogResult::Refused(why)) => Some(why.to_string()),
            Some(FileDialogResult::Err(e)) => Some(e),
            Some(_) => None,
        };
        if let Some(line) = line.filter(|l| !l.is_empty()) {
            self.say_at_table_or_toast(ask.seat, line);
        }
    }

    fn say_at_table_or_toast(&mut self, pidx: usize, line: String) {
        match self.players.get_mut(pidx).and_then(|p| p.open_drafting.as_mut()) {
            Some(w) => w.line = Some(line),
            None => self.toast = Some((line, Instant::now() + Duration::from_secs(4))),
        }
    }

    /// The picked file's bytes reach the game: asked again here (`plan_file_action::open_bytes`), then held.
    fn apply_opened_plan(&mut self, ask: Ask, read: Result<Vec<u8>, crate::plan_file::FileRefusal>) -> String {
        let here = self.plan_file_here();
        let mut store = HouseholdStore::open(AdminPaths::for_this_machine());
        let mode = self.play_mode;
        let root = crate::data_dir::data_root();
        let outside = self.outside_now();
        let Some(slot) = self.players.get_mut(ask.seat) else { return action::SOMEONE_ELSE_NOW.to_string() };
        // Review m2 — the table the seat's window is open on, if it still is (checked before payment).
        let table = slot.open_drafting.as_ref().map(|w| w.cell);
        let seat = Seat::local(slot, ask.seat, mode);
        match action::open_picked(&mut self.world, seat, table, read, &ask, &here, store.household(), &outside, &root) {
            Ok(_) => action::OPENED_FROM_FILE.to_string(),
            Err(why) => why.to_string(),
        }
    }

    /// Seat `pidx` right-clicked the Drafting Table at `cell` (not joined): its window opens, with the folio of
    /// the persona it plays as, and `builder` (a Builder villager that has claimed the table) adds its commission.
    pub(crate) fn open_drafting_window(&mut self, pidx: usize, cell: (i32, i32, i32), builder: Option<hecs::Entity>) {
        let sign_in = crate::signet::native_signer::generation();
        let owner = crate::plan_tables::seat_owner(pidx);
        let signed_in = matches!(owner, crate::persona_store::Owner::Persona(_));
        let folio = crate::folio::load(&crate::data_dir::data_root(), owner);
        self.players[pidx].open_drafting = Some(TableWindow { cell, folio, signed_in, owner, sign_in, builder, line: None });
        if pidx == 0 {
            self.release_cursor();
        }
    }

    /// Ruling R-H3b2-4 — once a frame per seat: the Drafting Table window closes when its seat died, walked out
    /// of the reach a container window uses (`container_window::container_in_reach`, as the Hearth window's), or
    /// the table is gone. S11b (S11-04): and when the seat is no longer the persona it was opened for.
    pub(crate) fn sync_drafting_window(&mut self, pidx: usize) {
        let Some(cell) = self.players[pidx].open_drafting.as_ref().map(|w| w.cell) else { return };
        if !self.drafting_window_is_current(pidx) || !crate::drafting::table_at_hand(&self.world, &self.players[pidx], cell) {
            self.close_drafting_window(pidx);
        }
    }

    /// S11b (S11-04) — seat `pidx`'s table window is still the one it opened: the seat plays as the persona
    /// whose folio it lists, and (seat 0, the seat that signs in) nobody has signed in or out since.
    fn drafting_window_is_current(&self, pidx: usize) -> bool {
        self.players[pidx].open_drafting.as_ref().is_some_and(|w| {
            w.owner == crate::plan_tables::seat_owner(pidx) && (pidx != 0 || w.sign_in == crate::signet::native_signer::generation())
        })
    }

    pub(crate) fn close_drafting_window(&mut self, pidx: usize) {
        self.players[pidx].open_drafting = None;
        if pidx == 0 {
            self.capture_cursor();
        }
    }

    /// Draw seat `pidx`'s table window and act on it.
    pub(crate) fn draw_drafting_window(&mut self, pidx: usize, viewport: &crate::screen::ViewportRect) {
        let ctx = self.renderer.egui.ctx.clone();
        let Some(w) = self.players[pidx].open_drafting.as_ref() else { return };
        let outcome = crate::drafting_ui::show_table_window(&ctx, viewport, pidx, w);
        match outcome {
            TableOutcome::InProgress => {}
            TableOutcome::Closed => self.close_drafting_window(pidx),
            TableOutcome::Draw(i) => {
                let line = self.draw_folio_entry(pidx, i);
                if let Some(w) = self.players[pidx].open_drafting.as_mut() {
                    w.line = Some(line.to_string());
                }
            }
            TableOutcome::OpenFile => {
                let line = self.press_open_plan_file(pidx);
                if let Some(w) = self.players[pidx].open_drafting.as_mut() {
                    w.line = line.map(str::to_string);
                }
            }
            TableOutcome::Commission => {
                let (cell, builder) = match &self.players[pidx].open_drafting {
                    Some(w) => (w.cell, w.builder),
                    None => return,
                };
                self.players[pidx].open_drafting = None;
                if let Some(b) = builder {
                    // Spec 26 — the Builder's Commission dialog, as the right-click opened it before.
                    self.players[pidx].open_commission_villager = Some(b);
                    self.players[pidx].pending_commission = Some(crate::builder::CommissionDraft::new([cell.0, cell.1, cell.2]));
                }
            }
        }
    }

    /// "Draw" pressed for the folio entry at `index` (decision 9): `drafting::draw_from_folio`. What to say.
    pub(crate) fn draw_folio_entry(&mut self, pidx: usize, index: usize) -> &'static str {
        if self.joined() {
            return "";
        }
        // S11b (S11-04) — a window opened for another persona (or before a sign-in or sign-out) draws nothing.
        if self.players[pidx].open_drafting.is_some() && !self.drafting_window_is_current(pidx) {
            return action::SOMEONE_ELSE_NOW;
        }
        let Some((entry, owner)) =
            self.players[pidx].open_drafting.as_ref().and_then(|w| Some((w.folio.entries().get(index).cloned()?, w.owner)))
        else {
            return "";
        };
        let root = crate::data_dir::data_root();
        let mode = self.play_mode;
        let outside = self.outside_now();
        let seat = Seat::local(&mut self.players[pidx], pidx, mode);
        let drawn = crate::drafting::draw_from_folio(&mut self.world, seat, &entry, &outside, &root, owner);
        // The window lists the folio as it now stands (the draw's entry now names the drawn body).
        if let Some(w) = self.players[pidx].open_drafting.as_mut() {
            w.folio = crate::folio::load(&root, owner);
        }
        match drawn {
            Ok(_) => crate::drafting::DRAWN,
            Err(r) => r.words(),
        }
    }

    /// "Open a Plan file" pressed (decision 10): asked now, then the picker, whose worker asks again
    /// immediately before it reads. `Some` is a refusal to show.
    pub(crate) fn press_open_plan_file(&mut self, pidx: usize) -> Option<&'static str> {
        if !crate::drafting_ui::FILE_ACTIONS || self.plan_files.pending.is_some() {
            return None;
        }
        let here = self.plan_file_here();
        let ask = here.ask(pidx, Way::In);
        let paths = AdminPaths::for_this_machine();
        let mut store = HouseholdStore::open(paths.clone());
        match action::open_request(ask, &here, store.household(), self.plan_files_watch(), paths) {
            Err(why) => Some(why),
            Ok(gate) => {
                let rx = crate::native_file_dialog::spawn_dialog(FileDialogRequest::OpenPlan { gate });
                self.plan_files.pending = Some((ask, rx));
                None
            }
        }
    }

    /// "Save to file" pressed on seat `pidx`'s inspect window for the Plan in bag slot `slot` (decision 10).
    pub(crate) fn press_save_to_file(&mut self, pidx: usize, slot: usize) {
        if !crate::drafting_ui::FILE_ACTIONS || self.plan_files.pending.is_some() {
            return;
        }
        let Some(crate::item::Item::Plan(plan)) = self.players[pidx].inventory.slot(slot).map(|s| s.item.clone()) else {
            return;
        };
        let here = self.plan_file_here();
        let ask = here.ask(pidx, Way::Out);
        let paths = AdminPaths::for_this_machine();
        let mut store = HouseholdStore::open(paths.clone());
        match action::save_request(&plan, &self.world, ask, &here, store.household(), self.plan_files_watch(), paths) {
            Err(why) => self.toast = Some((why.to_string(), Instant::now() + Duration::from_secs(4))),
            Ok((bytes, gate)) => {
                let rx = crate::native_file_dialog::spawn_dialog(FileDialogRequest::SavePlan { bytes, gate });
                self.plan_files.pending = Some((ask, rx));
            }
        }
    }

    /// H4 (decisions 11, 12) — this world's `<world dir>/refused-marks.txt`.
    pub(crate) fn refused_marks_path(&self) -> std::path::PathBuf {
        crate::refused_marks::path(&crate::save::world_dir(&self.world_name))
    }

    /// H4 — the gate a Plan from outside passes, as it is at this action: the host's `plans_from_outside` and
    /// the refused marks read again now (a file past its bound, or unreadable, keeps the last good list).
    pub(crate) fn outside_now(&mut self) -> crate::plans_from_outside::Outside {
        let path = self.refused_marks_path();
        let refused = self.refused_marks.now(&path).clone();
        crate::plans_from_outside::Outside { policy: self.plans_from_outside, refused }
    }

    /// H4 (decision 12) — the host adds `refusal` to this world's list (the hosting panel's entry box, the
    /// plaque window's button). What to tell the host.
    pub(crate) fn refuse_mark(&mut self, refusal: crate::refused_marks::Refusal) -> &'static str {
        let path = self.refused_marks_path();
        match crate::refused_marks::add(&mut self.refused_marks, &path, refusal) {
            Ok(said) | Err(said) => said,
        }
    }

    /// H4 — the hosting panel's two Plan rows, from the game's state: the refused list read again each frame the
    /// panel is drawn (bounded; past its bound or unreadable, the last good list, or with none the notice that
    /// nothing is refused: review m1).
    pub(crate) fn hosting_plan_rows(&mut self) -> crate::hosting_panel::PlanRows {
        let path = self.refused_marks_path();
        let refused = self.refused_marks.now(&path).lines().iter().map(crate::refused_marks::Refusal::shown).collect();
        crate::hosting_panel::PlanRows {
            policy: self.plans_from_outside,
            draft: self.refuse_draft.0.clone(),
            refused,
            line: self.refuse_draft.1,
            notice: self.refused_marks.notice(),
            asked: false,
        }
    }

    /// H4 — the rows back from a frame of the panel: the policy chosen, the box's text, and a "Refuse" press
    /// (two words or hex added to this world's list; anything else is answered and changes nothing).
    pub(crate) fn apply_hosting_plan_rows(&mut self, rows: crate::hosting_panel::PlanRows) {
        self.plans_from_outside = rows.policy;
        self.refuse_draft.0 = rows.draft;
        if rows.asked {
            let said = match crate::refused_marks::parse_line(&self.refuse_draft.0) {
                Some(refusal) => self.refuse_mark(refusal),
                None => crate::refused_marks::NOT_A_MARK,
            };
            if said == crate::refused_marks::ADDED {
                self.refuse_draft.0.clear();
            }
            self.refuse_draft.1 = Some(said);
        }
    }

    fn plan_files_watch(&self) -> Watch {
        Arc::clone(&self.plan_files.watch)
    }
}

/// A fresh [`Watch`] (tests).
#[cfg(test)]
pub(crate) fn watch(here: Here) -> Watch {
    Arc::new(std::sync::Mutex::new(here))
}
