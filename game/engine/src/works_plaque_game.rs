//! Tier 3 S9-8 — the client's half of the Work Plaque (plan §S9-8; Spec W §4.2, §4.3): opening the window from a
//! local seat's Use, keeping it the seat's while it is open (`works::holder::Holder`, opened on the Work's stone),
//! leaving a thanks or a garland, arming a Ribbon and hanging it with the next place-use, the waiting-thanks light,
//! and opening the window for each local seat present on raising day.
//!
//! Only a local seat opens it. A joined seat is told "Great Works are raised on the host's own screen for now."
//! (`works::joined_use_refusal`) until S9-9.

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
}

/// What a seat sees after hanging a Ribbon, and what it is told when it arms one.
pub const ARMED_TOAST: &str = "Use an empty space to hang the ribbon.";
pub const HUNG_TOAST: &str = "The ribbon is hung.";
pub const THANKED_NOTE: &str = "Your thanks is left at the plaque.";
pub const GARLAND_NOTE: &str = "You left a garland.";

impl GameState {
    /// Local seat `pidx`'s Work participant key now (one sign-in read), for the plaque's body.
    fn plaque_viewer(&self, pidx: usize, at: usize) -> Option<crate::works::state::WorkKey> {
        let raw = crate::works::keys::local(pidx, crate::persona_bound::Stamp::at(pidx).1);
        crate::works::keys::participant(self.world.works.get(at)?, &raw)
    }

    /// Local seat `pidx` opens the plaque window at `cell` (a Use on a Work Plaque, or raising day). A new opening:
    /// an armed Ribbon of the seat drops with it (`RibbonArm::holds` reads the opening).
    pub(crate) fn open_work_plaque(&mut self, pidx: usize, cell: Cell) {
        let Some(stone) = plaque::at_plaque(&self.world, cell).and_then(|at| self.world.works.get(at)).map(|w| w.stone) else { return };
        self.works_windows.openings = self.works_windows.openings.wrapping_add(1);
        let holder = Holder::open(&self.world, pidx, stone, self.works_windows.openings, self.works_windows.visit);
        self.players[pidx].armed_ribbon = None;
        self.players[pidx].open_work_plaque = Some(Box::new(PlaqueWindow { holder, plaque: cell, note: None }));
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
            && crate::container_window::container_in_reach(self.players[pidx].player.eye_pos(), [p.0, p.1, p.2])
    }

    /// Draw seat `pidx`'s plaque window, or close it when it is no longer the seat's.
    pub(crate) fn draw_work_plaque_window(&mut self, pidx: usize, viewport: &crate::screen::ViewportRect) {
        if !self.work_plaque_holds(pidx) {
            self.close_work_plaque(pidx);
            return;
        }
        let Some(win) = self.players[pidx].open_work_plaque.as_ref().map(|w| (**w).clone()) else { return };
        let Some(at) = plaque::at_plaque(&self.world, win.plaque) else { return };
        let viewer = self.plaque_viewer(pidx, at);
        let Some(body) = plaque::view_body(&self.world, at, viewer.as_ref(), Route::Local) else { return };
        let outcome = crate::works_plaque_ui::draw_plaque_ui(&self.renderer.egui.ctx, viewport, pidx, &body, win.note);
        let note = match outcome {
            PlaqueOutcome::InProgress => return,
            PlaqueOutcome::Closed => {
                self.close_work_plaque(pidx);
                return;
            }
            PlaqueOutcome::Thank { to, part } => {
                let name = self.world_name.clone();
                let day = crate::shelf::day_of_tick(self.tick_counter);
                match plaque::thank(&mut self.world, pidx, &win.holder, &to, part, day, || crate::works::pick::saved_owner(&name)) {
                    Ok(()) => {
                        // A new holder on the row as it is now: the window goes on.
                        self.open_work_plaque(pidx, win.plaque);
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
                self.toast = Some((ARMED_TOAST.to_string(), std::time::Instant::now() + std::time::Duration::from_secs(4)));
                return;
            }
        };
        if let Some(w) = self.players[pidx].open_work_plaque.as_mut() {
            w.note = Some(note);
        }
    }

    /// Seat `pidx`'s armed Ribbon is hung at `cell` (its place-use), or refused; the arm drops either way.
    pub(crate) fn hang_armed_ribbon(&mut self, pidx: usize, cell: Cell) {
        let Some(arm) = self.players[pidx].armed_ribbon.take() else { return };
        let line = if !arm.holds(&self.world, pidx, self.works_windows.visit, self.players[pidx].combat.dead, self.works_windows.openings) {
            plaque::RibbonRefusal::LookAgain.line()
        } else {
            match plaque::place_ribbon(&mut self.world, pidx, &arm, cell, self.is_creative) {
                Ok(()) => {
                    self.rebuild_chunk_at(cell.0, cell.1, cell.2);
                    self.audio.play_place();
                    HUNG_TOAST
                }
                Err(why) => why.line(),
            }
        };
        self.toast = Some((line.to_string(), std::time::Instant::now() + std::time::Duration::from_secs(3)));
    }

    /// Each tick (local seats): an armed Ribbon that no longer holds drops; a raising queued since the last tick
    /// opens its plaque window for each local seat alive within the Raise's reach of the stone (thanks page first).
    pub(crate) fn refresh_work_plaques(&mut self) {
        if self.joined() {
            return;
        }
        for pidx in 0..self.players.len() {
            let drop = self.players[pidx].armed_ribbon.as_ref().is_some_and(|arm| {
                !arm.holds(&self.world, pidx, self.works_windows.visit, self.players[pidx].combat.dead, self.works_windows.openings)
            });
            if drop {
                self.players[pidx].armed_ribbon = None;
            }
        }
        for stone in self.world.works_holds.take_raised() {
            let Some(cell) = self.world.works.at_stone(stone).and_then(|at| self.world.works.get(at)).and_then(plaque::plaque_cell) else { continue };
            let centre = glam::Vec3::new(stone.0 as f32 + 0.5, stone.1 as f32 + 0.5, stone.2 as f32 + 0.5);
            for pidx in 0..self.players.len() {
                let p = &self.players[pidx];
                if !p.combat.dead && p.player.pos.distance(centre) <= crate::works::raise::HOLD_REACH && !self.seat_modal_open(pidx) {
                    self.open_work_plaque(pidx, cell);
                }
            }
        }
    }

    /// The plaques local seat `pidx` sees its waiting-thanks light on (draw time), as a few sparkles each.
    pub(crate) fn draw_plaque_lights(&mut self, pidx: usize) {
        if self.joined() || self.world.works.is_empty() || !self.tick_counter.is_multiple_of(10) {
            return;
        }
        for cell in plaque::lights(&self.world, pidx, self.players[pidx].player.pos) {
            let at = glam::Vec3::new(cell.0 as f32 + 0.5, cell.1 as f32 + 1.1, cell.2 as f32 + 0.5);
            self.particles.puff(at, glam::Vec3::Y, 1, self.tick_counter ^ (cell.0 as u64).wrapping_mul(0x9E37_79B9));
        }
    }
}
