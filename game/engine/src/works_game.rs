//! Tier 3 S9-3 — the client's half of the Foundation Stone window (plan §S9-3): opening it from a local seat's Use,
//! keeping it its seat's while it is open (`works::holder::Holder`), the pick, and closing it.
//!
//! Only a local seat opens it (standalone, a host's own seats, `--solo-hosted`, split-screen). A joined seat is told
//! "Great Works are raised on the host's own screen for now." (`works::joined_use_refusal`) until S9-9. The window
//! reads the world it plays in (the host's lent world on a lending host, which is the authority's) and writes the
//! pick there through `works::pick::commit_local`.

use crate::places::state::Cell;
use crate::works::holder::Holder;
use crate::works::pick::{self, PickRefusal, Request};
use crate::works_ui::{Choice, StoneOutcome, StoneView};
use crate::GameState;

/// A seat's open Foundation Stone window: who it belongs to, what each Work's site said at the opening, and the
/// last refusal shown.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StoneWindow {
    pub holder: Holder,
    /// Each Work's site rule as it stood at the opening (worked out once: the ground check reads every cell of the
    /// site), `None` when it passed.
    pub sites: Vec<(u8, Option<&'static str>)>,
    pub note: Option<&'static str>,
}

/// The windows' counters on the game: the world visit (bumped at every world change and leave) and the opening
/// number (bumped at every opening, so a close and a reopen in one frame is a new holder).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WorksWindows {
    pub visit: u64,
    pub openings: u64,
}

impl WorksWindows {
    /// A world change or a leave: a window opened in the last visit belongs to nobody now.
    pub fn new_visit(&mut self) {
        self.visit = self.visit.wrapping_add(1);
    }
}

impl GameState {
    /// Each Work's site rule at `stone`, for local seat `pidx`.
    fn work_sites(&self, pidx: usize, stone: Cell) -> Vec<(u8, Option<&'static str>)> {
        let Ok(seat) = u8::try_from(pidx) else { return Vec::new() };
        let standing = crate::authorship::AuthorKey::Local(seat);
        crate::works::def::bundled()
            .iter()
            .map(|def| (def.id, crate::works::site::check(&self.world, &self.registry, def, stone, &standing).err().map(|w| w.line())))
            .collect()
    }

    /// Local seat `pidx` opens the Foundation Stone window at `cell` (a Use on the stone).
    pub(crate) fn open_work_stone(&mut self, pidx: usize, cell: [i32; 3]) {
        self.works_windows.openings = self.works_windows.openings.wrapping_add(1);
        let stone = (cell[0], cell[1], cell[2]);
        let holder = Holder::open(&self.world, pidx, stone, self.works_windows.openings, self.works_windows.visit);
        let sites = if pick::asleep() { Vec::new() } else { self.work_sites(pidx, stone) };
        self.players[pidx].open_work_stone = Some(Box::new(StoneWindow { holder, sites, note: None }));
        if pidx == 0 {
            self.release_cursor();
        }
    }

    /// Seat `pidx`'s Foundation Stone window closes.
    pub(crate) fn close_work_stone(&mut self, pidx: usize) {
        if self.players[pidx].open_work_stone.take().is_some() && pidx == 0 {
            self.capture_cursor();
        }
    }

    /// Seat `pidx`'s back/inventory press (a controller's B, or E): its open Cornerstone window closes (fix round,
    /// review major 4: a split-screen seat's B was spent on the workstation no-op and left the window open). True
    /// when a window was open, so the press opens nothing else.
    pub(crate) fn work_stone_back_press(&mut self, pidx: usize) -> bool {
        if self.players[pidx].open_work_stone.is_none() {
            return false;
        }
        self.close_work_stone(pidx);
        true
    }

    /// Does seat `pidx`'s window still belong to it this frame (`Holder::holds`), and is its stone still in reach?
    pub(crate) fn work_stone_holds(&self, pidx: usize) -> bool {
        let Some(w) = self.players[pidx].open_work_stone.as_ref() else { return false };
        let s = w.holder.stone;
        w.holder.holds(&self.world, pidx, self.works_windows.visit, self.players[pidx].combat.dead)
            && crate::container_window::container_in_reach(self.players[pidx].player.eye_pos(), [s.0, s.1, s.2])
    }

    /// What seat `pidx`'s window shows now.
    pub(crate) fn work_stone_view(&self, pidx: usize) -> Option<StoneView> {
        let w = self.players[pidx].open_work_stone.as_ref()?;
        if pick::asleep() {
            return Some(StoneView::Asleep);
        }
        let row = self.world.works.at_stone(w.holder.stone).and_then(|at| self.world.works.get(at));
        Some(match row {
            Some(r) => StoneView::Chosen {
                id: r.id,
                name: crate::works::def::work(r.id).map_or_else(|| "A Great Work".to_string(), |d| d.name.clone()),
                chosen_day: r.started_day,
                stage: r.stage,
                raised: !r.under_way(),
                note: w.note,
            },
            None => StoneView::Choose {
                choices: w
                    .sites
                    .iter()
                    .filter_map(|&(id, refusal)| crate::works::def::work(id).map(|d| Choice { id, name: d.name.clone(), refusal }))
                    .collect(),
                note: w.note,
            },
        })
    }

    /// Seat `pidx` chose Work `id` in its open window (the window's "Choose" button). The pick is made inside the
    /// seat's sign-in check against what the window was opened on; a refusal is shown in the window.
    pub(crate) fn choose_work(&mut self, pidx: usize, id: u8) -> Result<usize, PickRefusal> {
        let Some(holder) = self.players[pidx].open_work_stone.as_ref().map(|w| w.holder.clone()) else {
            return Err(PickRefusal::LookAgain);
        };
        let owner = crate::save::load_world_meta(&self.world_name).owner_pubkey;
        let req = Request {
            id,
            stone: holder.stone,
            owner: crate::works::keys::owner_npub(owner.as_deref()),
            tick: self.tick_counter,
            day: crate::shelf::day_of_tick(self.tick_counter),
        };
        let out = pick::commit_local(&mut self.world, &self.registry, pidx, &holder, &req);
        match out {
            Ok(_) => {
                // A new holder on the Work just chosen: the window goes on, showing it.
                self.open_work_stone(pidx, [holder.stone.0, holder.stone.1, holder.stone.2]);
            }
            Err(why) => {
                if let Some(w) = self.players[pidx].open_work_stone.as_mut() {
                    w.note = Some(why.line());
                }
            }
        }
        out
    }

    /// Draw seat `pidx`'s Foundation Stone window, or close it when it is no longer the seat's.
    pub(crate) fn draw_work_stone_window(&mut self, pidx: usize, viewport: &crate::screen::ViewportRect) {
        if !self.work_stone_holds(pidx) {
            self.close_work_stone(pidx);
            return;
        }
        let Some(view) = self.work_stone_view(pidx) else { return };
        match crate::works_ui::draw_stone_ui(&self.renderer.egui.ctx, viewport, pidx, &view) {
            StoneOutcome::InProgress => {}
            StoneOutcome::Closed => self.close_work_stone(pidx),
            StoneOutcome::Pick(id) => {
                let _ = self.choose_work(pidx, id);
            }
        }
    }
}
