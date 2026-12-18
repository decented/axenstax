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
    /// Tier 3 S14 — the maker's name being signed on their phone, before the picker opens.
    naming: Option<NameJob>,
}

/// Tier 3 S14 — "Save to file with my name" while the phone is asked: the request, the Plan as pressed, who
/// signs, the design and mark the statement must name, and the signer's answer (the statement's JSON).
pub(crate) struct NameJob {
    ask: Ask,
    plan: crate::plan::PlanData,
    owner: [u8; 32],
    design: crate::plan_tables::DesignHash,
    mark: crate::plan_mark::MarkKey,
    rx: Receiver<Result<String, String>>,
}

/// How long the phone has to answer.
const NAME_SIGN_WAIT: std::time::Duration = std::time::Duration::from_secs(120);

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
        self.tick_plan_name();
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
        // Tier 3 S14 — a name the file carries that checks out against this Plan, shown as the reader knows them.
        let named = read.as_ref().ok().and_then(|bytes| crate::plan_name::named_by(bytes));
        match action::open_picked(&mut self.world, seat, table, read, &ask, &here, store.household(), &outside, &root) {
            Ok(_) => match named {
                Some(persona) => {
                    let who = crate::plan_name::reader_name(&crate::contacts::load_local_book(), &persona);
                    format!("{} {}", action::OPENED_FROM_FILE, crate::plan_name::DRAWN_BY.replace("{}", &who))
                }
                None => action::OPENED_FROM_FILE.to_string(),
            },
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
            TableOutcome::DrawReadyMade(i) => {
                let line = self.draw_ready_made(pidx, i);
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

    /// Spec B §5.8 — "Draw" pressed for the ready-made Plan at `index` (`drafting::draw_ready_made`). What to say.
    pub(crate) fn draw_ready_made(&mut self, pidx: usize, index: usize) -> &'static str {
        if self.joined() || self.players[pidx].open_drafting.is_none() {
            return "";
        }
        let Some((plan, _)) = crate::station_plan::ready_made().into_iter().nth(index) else { return "" };
        let mode = self.play_mode;
        let seat = Seat::local(&mut self.players[pidx], pidx, mode);
        match crate::drafting::draw_ready_made(seat, &plan) {
            Ok(()) => crate::drafting::DRAWN_READY_MADE,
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

    /// Tier 3 S14 — "Save to file with my name" pressed on seat `pidx`'s inspect window for the Plan in bag slot
    /// `slot`: asked now (the file limit, the maker, `NameTravels`, the signer is the seat's persona), then the
    /// phone is asked to sign the statement off the game loop; [`Self::tick_plan_name`] takes the answer.
    pub(crate) fn press_save_with_name(&mut self, pidx: usize, slot: usize) {
        if let Err(why) = self.start_name_job(pidx, slot) {
            self.toast = Some((why.to_string(), Instant::now() + Duration::from_secs(5)));
        }
    }

    fn start_name_job(&mut self, pidx: usize, slot: usize) -> Result<(), &'static str> {
        if !crate::drafting_ui::FILE_ACTIONS || self.plan_files.pending.is_some() || self.plan_files.naming.is_some() {
            return Ok(());
        }
        let Some(crate::item::Item::Plan(plan)) = self.players[pidx].inventory.slot(slot).map(|s| s.item.clone()) else {
            return Ok(());
        };
        let here = self.plan_file_here();
        let ask = here.ask(pidx, Way::Out);
        let mut store = HouseholdStore::open(AdminPaths::for_this_machine());
        action::still_holds(&ask, &here, store.household())?;
        let persona = here.persona(pidx).ok_or(crate::plan_name::NOT_SIGNED)?;
        if !crate::plan_name::may_name_now(&persona) {
            return Err(crate::plan_name::NAMES_OFF);
        }
        // The design and mark a reader will recompute: this Plan as its file admits it.
        let bytes = crate::plan_file::encode(&plan, &self.world.plan_tables).map_err(|r| r.words())?;
        let admitted =
            crate::plan_file::admit(crate::plan_file::decode(&bytes).map_err(|r| r.words())?).map_err(|r| r.words())?;
        let mark = admitted.mark.map(|m| m.key).ok_or(crate::plan_name::NOT_SIGNED)?;
        if !self.keeps_mark_secret(pidx, mark) {
            return Err(crate::plan_name::NOT_SIGNED);
        }
        let design = crate::plan_wash::design_hash(&admitted.plan);
        // Review blocker — the mark's own secret says this persona made it (`plan_mark::name_message`).
        let root = crate::data_dir::data_root();
        let secrets = crate::plan_mark::MarkSecrets::load(&crate::plan_mark::secrets_path(&root, &persona.to_bytes()));
        let secret = secrets.secret_for(&mark).ok_or(crate::plan_name::NOT_SIGNED)?;
        let proof = crate::plan_mark::sign_name(secret, &design, &persona.to_bytes()).map_err(|_| crate::plan_name::NOT_SIGNED)?;
        let signer = match crate::signet::native_signer::restore_signer() {
            Ok(Some(s)) if s.owner == persona.to_bytes() => s,
            _ => return Err(crate::plan_name::NOT_SIGNED),
        };
        let owner = signer.owner;
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::Builder::new()
            .name("plan-name-sign".into())
            .spawn(move || {
                let res = (|| -> Result<String, String> {
                    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().map_err(|e| e.to_string())?;
                    let unsigned = crate::plan_name::statement(persona, &design, &mark, &proof)?;
                    // Review blocker — the timeout is made inside the runtime (a timer outside one panics).
                    let signed = rt
                        .block_on(async { tokio::time::timeout(NAME_SIGN_WAIT, unsigned.sign(&signer.session)).await })
                        .map_err(|_| "the phone did not answer".to_string())?
                        .map_err(|e| e.to_string())?;
                    Ok(nostr::JsonUtil::as_json(&signed))
                })();
                let _ = tx.send(res);
            })
            .map_err(|_| crate::plan_name::NOT_SIGNED)?;
        self.plan_files.naming = Some(NameJob { ask, plan: *plan, owner, design, mark, rx });
        self.toast = Some((crate::plan_name::ASKING_THE_PHONE.to_string(), Instant::now() + Duration::from_secs(8)));
        Ok(())
    }

    /// Tier 3 S14 — the phone answered: the statement must name this Plan's design and mark and be signed by the
    /// persona that asked, and the request must still hold; then the picker opens with the named file.
    fn tick_plan_name(&mut self) {
        let Some(job) = &self.plan_files.naming else { return };
        let answer = match job.rx.try_recv() {
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => Err("the signer stopped".to_string()),
            Ok(r) => r,
        };
        let Some(job) = self.plan_files.naming.take() else { return };
        let line = match self.finish_name_job(job, answer) {
            Ok(()) => return,
            Err(why) => why,
        };
        self.toast = Some((line.to_string(), Instant::now() + Duration::from_secs(6)));
    }

    fn finish_name_job(&mut self, job: NameJob, answer: Result<String, String>) -> Result<(), &'static str> {
        let json = answer.map_err(|e| {
            log::info!("plan name: not signed: {e}");
            crate::plan_name::NOT_SIGNED
        })?;
        if crate::plan_name::signer_of(&json, &job.design, Some(&job.mark)) != Some(job.owner) {
            log::warn!("plan name: the signed statement does not name this Plan as its maker");
            return Err(crate::plan_name::NOT_SIGNED);
        }
        if self.plan_files.pending.is_some() {
            return Err(crate::plan_name::NOT_SIGNED);
        }
        let here = self.plan_file_here();
        let paths = AdminPaths::for_this_machine();
        let mut store = HouseholdStore::open(paths.clone());
        action::still_holds(&job.ask, &here, store.household())?;
        let persona = here.persona(job.ask.seat).filter(|p| p.to_bytes() == job.owner).ok_or(action::SOMEONE_ELSE_NOW)?;
        // Review major — `NameTravels` asked again when the phone answers, and at the write itself.
        if !crate::plan_name::may_name(store.household(), &persona) {
            return Err(crate::plan_name::NAMES_OFF);
        }
        let bytes = crate::plan_file::encode_named(&job.plan, &self.world.plan_tables, &json).map_err(|r| r.words())?;
        let gate = action::named_gate(job.ask, persona, self.plan_files_watch(), paths);
        let rx = crate::native_file_dialog::spawn_dialog(FileDialogRequest::SavePlan { bytes, gate });
        self.plan_files.pending = Some((job.ask, rx));
        Ok(())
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
