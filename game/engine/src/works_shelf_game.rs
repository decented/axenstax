//! The Library shelf's window in play (Spec W §3.7a), opened from a raised Library's Work Plaque: a joined seat 0 sees
//! the server's body (packet 85), copies by a plaque copy's read and take (packet 81) and leaves a drawing by an upload
//! it signs for (packet 86); a local seat reads this computer's own world and saves it as it leaves one. The words and
//! the buttons are `works_shelf_ui`'s, the rules `works::library_shelf`'s.

use crate::places::state::Cell;
use crate::plan_copy::{CopyRefusal, Seat};
use crate::works::library_shelf::{take, view, Library};
use crate::works_shelf_ui::{Copies, ShelfOutcome, View};
use crate::GameState;

/// What a split-screen visitor other than the first is told at a Great Work.
pub(crate) const FIRST_VISITOR: &str = "On a visit, the first player looks at Great Works.";
/// What a local seat other than the first is told about leaving a drawing.
pub(crate) const FIRST_LEAVES: &str = "The first player leaves drawings here.";
/// What the browser is told about leaving a drawing: it keeps no marks.
#[cfg(any(test, target_arch = "wasm32"))]
pub(crate) const ON_THE_DESKTOP: &str = "Drawings are left from the desktop game.";

impl GameState {
    /// Why seat `pidx` cannot pay for or carry a copy now.
    fn copy_blocked(&self, pidx: usize, free: bool) -> Option<&'static str> {
        let p = &self.players[pidx];
        if p.inventory.free_slot_count() == 0 {
            Some(CopyRefusal::NoRoom.words())
        } else if !free && crate::plan_copy::paper_at(p).is_none() {
            Some(CopyRefusal::NoPaper.words())
        } else {
            None
        }
    }

    /// Draw local seat `pidx`'s shelf window at the Library whose plaque is at `plaque`.
    pub(crate) fn draw_local_shelf(&mut self, pidx: usize, plaque: Cell, note: Option<&'static str>, viewport: &crate::screen::ViewportRect) {
        let Some(library) = crate::works::library::at_plaque(&self.world, plaque) else { return self.close_work_plaque(pidx) };
        #[cfg(not(target_arch = "wasm32"))]
        let (persona, barred) = match crate::plan_tables::seat_owner(pidx) {
            crate::persona_store::Owner::Persona(p) => (Some(p), None),
            _ => (None, (pidx != 0).then_some(FIRST_LEAVES)),
        };
        #[cfg(target_arch = "wasm32")]
        let (persona, barred) = (None, Some(if pidx == 0 { ON_THE_DESKTOP } else { FIRST_LEAVES }));
        // This computer keeps the world, so its first player is the owner, as at `may_refuse_marks`.
        let owner = cfg!(not(target_arch = "wasm32")) && pidx == 0;
        let who = view::Looker { persona: persona.as_ref(), owner, here: true, creative: self.is_creative, barred };
        let (shelf, designs) = match view::shelf(&self.world, &library, &who) {
            Ok(found) => found,
            Err(why) => {
                self.shelf_toast(why.words());
                return self.close_work_plaque(pidx);
            }
        };
        let copies = if crate::plan_copy::offered(pidx, cfg!(target_arch = "wasm32")) {
            Copies::Offered { blocked: self.copy_blocked(pidx, shelf.free) }
        } else {
            Copies::None
        };
        #[cfg(not(target_arch = "wasm32"))]
        let own = if shelf.may_leave {
            self.works_windows.shelf.own(&self.players[pidx], &crate::data_dir::data_root(), crate::plan_tables::seat_owner(pidx))
        } else {
            Vec::new()
        };
        #[cfg(target_arch = "wasm32")]
        let own: Vec<crate::works_shelf_ui::Own> = Vec::new();
        let shown = View { shelf: &shelf, copies, said: note, own: &own, leaving: false };
        let said = match crate::works_shelf_ui::draw(&self.renderer.egui.ctx, viewport, pidx, &shown) {
            ShelfOutcome::InProgress => return,
            ShelfOutcome::Closed => return self.close_work_plaque(pidx),
            ShelfOutcome::Copy(at) => designs.get(at).and_then(|design| self.take_shelf_copy(pidx, &library, design, shelf.free).err()).map(CopyRefusal::words),
            #[cfg(not(target_arch = "wasm32"))]
            ShelfOutcome::Leave(slot) => Some(match self.leave_drawing_here(pidx, &library, slot) {
                Ok(()) => crate::works_shelf_client::LEFT,
                Err(why) => why.words(),
            }),
            #[cfg(not(target_arch = "wasm32"))]
            ShelfOutcome::TakeDown(at) => designs.get(at).map(|design| self.take_drawing_down_here(&library, design)),
            #[cfg(target_arch = "wasm32")]
            ShelfOutcome::Leave(_) | ShelfOutcome::TakeDown(_) => None,
        };
        if let Some(w) = self.players[pidx].open_work_plaque.as_mut() {
            w.note = said.filter(|s| !s.is_empty());
        }
    }

    /// Local seat `pidx` takes a copy of the drawing of `design` at the price its window showed.
    fn take_shelf_copy(&mut self, pidx: usize, library: &Library, design: &[u8; 32], shown_free: bool) -> Result<(), CopyRefusal> {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let path = self.refused_marks_path();
            let mark = crate::works::library_shelf::named(&self.world, library, design).map_err(|_| CopyRefusal::LookAgain)?.1;
            if mark.is_some_and(|key| self.refused_marks.now(&path).refuses_recorded(&self.world, key)) {
                return Err(CopyRefusal::RefusedMark);
            }
        }
        let seat = Seat::local(&mut self.players[pidx], pidx, self.play_mode);
        let copy = take::take_local(&mut self.world, library, seat, design, shown_free)?;
        #[cfg(not(target_arch = "wasm32"))]
        {
            let entry = crate::folio::entry_for(&copy, copy.mark, &self.world.plan_tables);
            crate::folio::record(&crate::data_dir::data_root(), crate::plan_tables::seat_owner(pidx), entry);
        }
        #[cfg(target_arch = "wasm32")]
        let _ = copy;
        self.audio.play_gem_pickup();
        Ok(())
    }

    fn shelf_toast(&mut self, words: &str) {
        self.toast = Some((words.to_string(), web_time::Instant::now() + web_time::Duration::from_secs(3)));
    }
}

#[cfg(not(target_arch = "wasm32"))]
#[path = "works_shelf_native.rs"]
mod native;
