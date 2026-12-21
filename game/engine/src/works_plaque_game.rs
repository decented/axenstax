//! Tier 3 S9-8 — the client's half of the Work Plaque (plan §S9-8; Spec W §4.2, §4.3): opening the window from a
//! local seat's Use, keeping it the seat's while it is open (`works::holder::Holder`, opened on the Work's stone),
//! leaving a thanks or a garland, arming a Ribbon and hanging it with the next place-use, the waiting-thanks light,
//! and opening the window for each local seat present on raising day.
//!
//! Only a local seat opens it. A joined seat's window is `works_join_game`'s.

use crate::places::state::Cell;
use crate::works::holder::Holder;
use crate::works::names::Route;
use crate::works::plaque::{self, RibbonArm};
use crate::works_plaque_ui::PlaqueOutcome;
use crate::GameState;

/// A seat's open plaque window: who it belongs to, the plaque's cell, and the last line shown.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlaqueWindow {
    pub holder: Holder,
    pub plaque: Cell,
    pub note: Option<&'static str>,
    /// Opened on raising day (S9-9 carry-in): it stays while the seat is within the Raise's reach of the stone
    /// (`raise::HOLD_REACH`, the rule it was opened by), not the ordinary container reach of the plaque.
    pub raising_day: bool,
    /// A Library's plaque, its shelf open in the window (`works_shelf_game`).
    pub shelf: bool,
}

/// What a seat sees after hanging a Ribbon, and what it is told when it arms one.
pub const ARMED_TOAST: &str = "Use an empty space to hang the ribbon.";
pub const HUNG_TOAST: &str = "The ribbon is hung.";
pub const THANKED_NOTE: &str = "Your thanks is left at the plaque.";
pub const GARLAND_NOTE: &str = "You left a garland.";
/// What a seat is told when its armed Ribbon is put away by a Use that does not hang it.
pub const PUT_AWAY_TOAST: &str = "The ribbon is put away. Open the plaque to hang it.";

impl GameState {
    /// Local seat `pidx`'s Work participant key now (one sign-in read), for the plaque's body.
    fn plaque_viewer(&self, pidx: usize, at: usize) -> Option<crate::works::state::WorkKey> {
        let raw = crate::works::keys::local(pidx, crate::persona_bound::Stamp::at(pidx).1);
        crate::works::keys::participant(self.world.works.get(at)?, &raw)
    }

    /// Local seat `pidx` opens the plaque window at `cell` (a Use on a Work Plaque, or raising day). A new opening:
    /// an armed Ribbon of the seat drops with it (`RibbonArm::holds` reads the opening).
    pub(crate) fn open_work_plaque(&mut self, pidx: usize, cell: Cell) {
        self.open_work_plaque_as(pidx, cell, false);
    }

    fn open_work_plaque_as(&mut self, pidx: usize, cell: Cell, raising_day: bool) {
        let Some(stone) = plaque::at_plaque(&self.world, cell).and_then(|at| self.world.works.get(at)).map(|w| w.stone) else { return };
        self.works_windows.openings = self.works_windows.openings.wrapping_add(1);
        let holder = Holder::open(&self.world, pidx, stone, self.works_windows.openings, self.works_windows.visit);
        self.players[pidx].armed_ribbon = None;
        self.players[pidx].open_work_plaque = Some(Box::new(PlaqueWindow { holder, plaque: cell, note: None, raising_day, shelf: false }));
        if pidx == 0 {
            self.release_cursor();
        }
    }

    /// Seat `pidx`'s plaque window closes.
    pub(crate) fn close_work_plaque(&mut self, pidx: usize) {
        if self.players[pidx].open_work_plaque.take().is_some() && pidx == 0 {
            self.capture_cursor();
        }
    }

    /// Does seat `pidx`'s plaque window still belong to it (its holder holds, the plaque still stands for that Work)
    /// and is the plaque in reach?
    fn work_plaque_holds(&self, pidx: usize) -> bool {
        let Some(w) = self.players[pidx].open_work_plaque.as_ref() else { return false };
        let p = w.plaque;
        w.holder.holds(&self.world, pidx, self.works_windows.visit, self.players[pidx].combat.dead)
            && plaque::at_plaque(&self.world, p).and_then(|at| self.world.works.get(at)).is_some_and(|r| r.stone == w.holder.stone)
            && if w.raising_day {
                self.players[pidx].player.pos.distance(cell_centre(w.holder.stone)) <= crate::works::raise::HOLD_REACH
            } else {
                crate::container_window::container_in_reach(self.players[pidx].player.eye_pos(), [p.0, p.1, p.2])
            }
    }

    /// Draw seat `pidx`'s plaque window, or close it when it is no longer the seat's.
    pub(crate) fn draw_work_plaque_window(&mut self, pidx: usize, viewport: &crate::screen::ViewportRect) {
        if !self.work_plaque_holds(pidx) {
            self.close_work_plaque(pidx);
            return;
        }
        let Some(mut win) = self.players[pidx].open_work_plaque.as_ref().map(|w| (**w).clone()) else { return };
        if win.shelf {
            return self.draw_local_shelf(pidx, win.plaque, win.note, viewport);
        }
        let Some(at) = plaque::at_plaque(&self.world, win.plaque) else { return };
        let viewer = self.plaque_viewer(pidx, at);
        let Some(body) = plaque::view_body(&self.world, at, viewer.as_ref(), Route::Local) else { return };
        // A press is judged against the Work as it is drawn here, not as it was at the opening: raising day opens a
        // window for every seat at once, and one seat's thanks changes the Work under the others' windows.
        win.holder.rev = self.world.works.rev(at);
        let (x, y, z) = win.plaque;
        let guide = self.work_guide(pidx, crate::works_wire::WorkTarget::Plaque([x, y, z]));
        let outcome = crate::works_plaque_ui::draw_plaque_ui(&self.renderer.egui.ctx, viewport, pidx, &body, win.note, guide.as_ref());
        let note = match outcome {
            PlaqueOutcome::InProgress => return,
            PlaqueOutcome::Closed => {
                self.close_work_plaque(pidx);
                return;
            }
            PlaqueOutcome::Shelf => {
                if let Some(w) = self.players[pidx].open_work_plaque.as_mut() {
                    (w.shelf, w.note) = (true, None);
                }
                return;
            }
            PlaqueOutcome::Thank { to, part } => {
                let name = self.world_name.clone();
                let day = crate::shelf::day_of_tick(self.tick_counter);
                match plaque::thank(&mut self.world, pidx, &win.holder, &to, part, day, || crate::works::pick::saved_owner(&name)) {
                    Ok(()) => {
                        // A new holder on the row as it is now: the window goes on (by the reach it opened with).
                        self.open_work_plaque_as(pidx, win.plaque, win.raising_day);
                        THANKED_NOTE
                    }
                    Err(why) => why.line(),
                }
            }
            PlaqueOutcome::Garland => match plaque::give_garland(&mut self.world, pidx, &win.holder) {
                Ok(()) => GARLAND_NOTE,
                Err(why) => why.line(),
            },
            PlaqueOutcome::Hang(from) => {
                self.players[pidx].armed_ribbon = Some(Box::new(RibbonArm { holder: win.holder.clone(), from }));
                self.players[pidx].open_work_plaque = None;
                if pidx == 0 {
                    self.capture_cursor();
                }
                self.toast = Some((ARMED_TOAST.to_string(), web_time::Instant::now() + web_time::Duration::from_secs(4)));
                return;
            }
        };
        if let Some(w) = self.players[pidx].open_work_plaque.as_mut() {
            w.note = Some(note);
        }
    }

    /// Seat `pidx`'s Use while armed (S9-9 carry-in: it takes the seat's next Use, whatever it aims at): aimed at a
    /// face (`aimed`: the block hit and the cell beside it) the Ribbon is hung there or refused; at nothing (the sky) it is put away. The
    /// arm drops either way.
    pub(crate) fn use_armed_ribbon(&mut self, pidx: usize, aimed: Option<(Cell, Cell)>) {
        let Some(arm) = self.players[pidx].armed_ribbon.take() else { return };
        let line = if !arm.holds(&self.world, pidx, self.works_windows.visit, self.players[pidx].combat.dead) {
            plaque::RibbonRefusal::LookAgain.line()
        } else if let Some((on, cell)) = aimed {
            let gate = plaque::RibbonEdit { creative: self.is_creative, edit: self.play_mode.can_edit_world(), on };
            match plaque::place_ribbon(&mut self.world, pidx, &arm, cell, gate) {
                Ok(()) => {
                    self.rebuild_chunk_at(cell.0, cell.1, cell.2);
                    self.seat_cue(pidx, crate::game_sounds::actions::ATTACH);
                    HUNG_TOAST
                }
                Err(why) => why.line(),
            }
        } else {
            PUT_AWAY_TOAST
        };
        self.toast = Some((line.to_string(), web_time::Instant::now() + web_time::Duration::from_secs(3)));
    }

    /// Seat `pidx`'s Back or Escape (S9-9 carry-in, every path): its armed Ribbon drops. `true` when one did.
    pub(crate) fn drop_armed_ribbon(&mut self, pidx: usize) -> bool {
        let joined = pidx == 0 && self.works_windows.joined_ribbon.take().is_some();
        self.players.get_mut(pidx).and_then(|p| p.armed_ribbon.take()).is_some() || joined
    }

    /// Each tick (local seats): an armed Ribbon that no longer holds drops; a raising queued since the last tick
    /// opens its plaque window for each local seat alive within the Raise's reach of the stone (thanks page first),
    /// and a seat with another window open has it waiting until that window closes (S9-9 carry-in).
    pub(crate) fn refresh_work_plaques(&mut self) {
        if self.joined() {
            self.refresh_joined_plaques();
            return;
        }
        for pidx in 0..self.players.len() {
            let drop = self.players[pidx].armed_ribbon.as_ref().is_some_and(|arm| {
                !arm.holds(&self.world, pidx, self.works_windows.visit, self.players[pidx].combat.dead)
            });
            if drop {
                self.players[pidx].armed_ribbon = None;
            }
        }
        for stone in self.world.works_holds.take_raised() {
            let Some(cell) = self.world.works.at_stone(stone).and_then(|at| self.world.works.get(at)).and_then(plaque::plaque_cell) else { continue };
            for pidx in 0..self.players.len().min(self.works_windows.raising_queue.len()) {
                let p = &self.players[pidx];
                if !p.combat.dead && p.player.pos.distance(cell_centre(stone)) <= crate::works::raise::HOLD_REACH {
                    self.works_windows.raising_queue[pidx] = Some(cell);
                }
            }
        }
        for pidx in 0..self.players.len().min(self.works_windows.raising_queue.len()) {
            if self.works_windows.raising_queue[pidx].is_some() && !self.seat_modal_open(pidx) && self.players[pidx].open_work_plaque.is_none() {
                let Some(cell) = self.works_windows.raising_queue[pidx].take() else { continue };
                if !self.players[pidx].combat.dead {
                    self.open_work_plaque_as(pidx, cell, true);
                }
            }
        }
    }

    /// Seat `pidx`'s waiting-thanks light (S9-9 carry-in): a small mark over each plaque with a thanks to the seat's
    /// person waiting, drawn in that seat's own viewport only (the particle buffer is shared by every viewport).
    pub(crate) fn draw_plaque_lights(&mut self, pidx: usize, viewport: &crate::screen::ViewportRect) {
        if self.players[pidx].combat.dead {
            return;
        }
        let cells = match self.remote_client.as_ref() {
            // S9-9 piece 3 — a joined seat 0: the plaques its views flag "thanks for you" (`FLAG_THANKS_FOR_YOU`).
            Some(rc) if pidx == 0 => crate::works_join_game::joined_lights(rc.remote_places(), self.players[0].player.pos),
            Some(_) => Vec::new(),
            None if self.world.works.is_empty() => Vec::new(),
            None => plaque::lights(&self.world, pidx, self.players[pidx].player.pos),
        };
        if cells.is_empty() {
            return;
        }
        let ctx = &self.renderer.egui.ctx;
        let ppp = ctx.pixels_per_point().max(1.0);
        let (x, y) = (viewport.x as f32 / ppp, viewport.y as f32 / ppp);
        let (w, h) = (viewport.width as f32 / ppp, viewport.height as f32 / ppp);
        let view_proj = self.players[pidx].camera.view_projection_matrix();
        let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Background, egui::Id::new(("plaque_lights", pidx))))
            .with_clip_rect(egui::Rect::from_min_size(egui::pos2(x, y), egui::vec2(w, h)));
        let pulse = 3.0 + (self.tick_counter % 20) as f32 * 0.1;
        for cell in cells {
            let at = glam::Vec3::new(cell.0 as f32 + 0.5, cell.1 as f32 + 1.2, cell.2 as f32 + 0.5);
            let Some((sx, sy)) = crate::standing_show::project_to_viewport(view_proj, at, x, y, w, h) else { continue };
            painter.circle_filled(egui::pos2(sx, sy), pulse, egui::Color32::from_rgba_unmultiplied(255, 220, 140, 200));
        }
    }
}

/// The centre of block `c`.
fn cell_centre(c: Cell) -> glam::Vec3 {
    glam::Vec3::new(c.0 as f32 + 0.5, c.1 as f32 + 0.5, c.2 as f32 + 0.5)
}
