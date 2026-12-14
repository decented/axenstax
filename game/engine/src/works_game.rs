//! Tier 3 S9-3 — the client's half of the Foundation Stone window (plan §S9-3): opening it from a local seat's Use,
//! keeping it its seat's while it is open (`works::holder::Holder`), the pick, and closing it.
//!
//! Only a local seat opens it (standalone, a host's own seats, `--solo-hosted`, split-screen). A joined seat's window is
//! `works_join_game`'s. The window
//! reads the world it plays in (the host's lent world on a lending host, which is the authority's) and writes the
//! pick there through `works::pick::commit_local`.

use crate::places::state::Cell;
use crate::works::holder::Holder;
use crate::works::pick::{self, PickRefusal};
use crate::works::build::{self, StageStart, StartRefusal, StopRefusal};
use crate::works_ui::{BuildOffer, Choice, StoneOutcome, StoneView};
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
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WorksWindows {
    pub visit: u64,
    pub openings: u64,
    /// S9-9 carry-in — per local seat, a raising-day plaque window waiting for another window of the seat to close
    /// (the newest raising wins; dropped at a world change).
    pub raising_queue: [Option<crate::places::state::Cell>; 4],
    /// S9-9 piece 2a — a joined client's seat-0 hold: the stone and tick of its last `RaiseHold` (dropped, unsent,
    /// at a world change: the server's hold is bound to the old connection's visit and lapses with the lease).
    pub joined_hold: Option<([i32; 3], u64)>,
    /// S9-9 piece 2b — a joined client's seat 0 armed to hang a Ribbon: the plaque view it was armed from (which stays
    /// open on the server while armed) and the thanks' slot in that view's offer.
    pub joined_ribbon: Option<JoinedRibbon>,
    /// S9-9 piece 3 — a joined client's last-seen Work states from `PlaceView.works` (stone, state), to see a Work
    /// turn raised (`works_join_game::newly_raised`). Bounded by the views in interest (four Works each).
    pub joined_seen: Vec<([i32; 3], u8)>,
    /// A Hearth placed in this world has been told that the world has no pace (`places::hearth::no_pace_line`). Kept
    /// here because a world change clears it.
    pub told_no_pace: bool,
    /// Seat 0 at a Library's shelf: its own drawings, and one on its way there.
    #[cfg(not(target_arch = "wasm32"))]
    pub shelf: crate::works_shelf_client::ShelfDesk,
}

/// A joined seat's armed Ribbon (S9-9 piece 2b): dropped when its view's opening or offer changes, at death, at a
/// back press or Escape, and at a world change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct JoinedRibbon {
    pub plaque: [i32; 3],
    pub opening: u32,
    pub offer: u32,
    pub thanks_slot: u8,
}

impl WorksWindows {
    /// A world change or a leave: a window opened in the last visit belongs to nobody now.
    pub fn new_visit(&mut self) {
        self.visit = self.visit.wrapping_add(1);
        self.raising_queue = [None; 4];
        self.joined_hold = None;
        self.joined_ribbon = None;
        self.joined_seen.clear();
        self.told_no_pace = false;
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.shelf = Default::default();
        }
    }
}

impl GameState {
    /// Tier 3 S9-7 — the local seats' bodies the Raise reads at a works beat; on a host (S9-9 piece 2a) also its
    /// joiners' bodies as its server holds them, so the window's count matches what the server's beat counts.
    pub(crate) fn works_seat_bodies(&self) -> Vec<crate::works::raise::SeatBody> {
        #[allow(unused_mut)]
        let mut bodies: Vec<crate::works::raise::SeatBody> = self
            .players
            .iter()
            .enumerate()
            .map(|(seat, p)| crate::works::raise::SeatBody { seat, feet: p.player.pos, alive: !p.combat.dead && p.combat.health > 0.0, joined: None })
            .collect();
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(hs) = self.network_host() {
            bodies.extend(hs.server.works_bodies().into_iter().filter(|b| b.joined.is_some()));
        }
        bodies
    }

    /// Tier 3 S9-7 — each local seat's hold this tick: holding Use (the press or the held button, cursor captured,
    /// not sneaking, alive, no panel open) with the crosshair on a Foundation Stone whose Work is in its Raise step
    /// takes or refreshes its hold (`works::raise::hold_local`); any other seat releases its own. A joined client keeps
    /// no Works (its server does): its seat 0 asks the server instead (S9-9 piece 2a, `refresh_joined_hold`).
    pub(crate) fn refresh_raise_holds(&mut self, intents: &[crate::player_intent::PlayerIntent]) {
        if self.joined() {
            self.refresh_joined_hold(intents);
            return;
        }
        if self.world.works.is_empty() {
            return;
        }
        for (pidx, intent) in intents.iter().enumerate().take(self.players.len()) {
            let p = &self.players[pidx];
            let holding = (intent.place_block || intent.use_held) && intent.cursor_captured && !intent.sneak && !p.combat.dead && !self.seat_modal_open(pidx);
            let stone = p.target_block.map(|b| (b[0], b[1], b[2])).filter(|c| self.world.get_block(c.0, c.1, c.2) == crate::block::WORK_STONE);
            let held = match stone {
                Some(stone) if holding => {
                    let name = self.world_name.clone();
                    crate::works::raise::hold_local(&mut self.world, pidx, stone, self.players[pidx].player.pos, self.tick_counter, || pick::saved_owner(&name))
                }
                _ => false,
            };
            if !held {
                crate::works::raise::release_local(&mut self.world, pidx);
            }
        }
    }

    /// Each Work's site rule at `stone`, for local seat `pidx`.
    fn work_sites(&self, pidx: usize, stone: Cell) -> Vec<(u8, Option<&'static str>)> {
        let Ok(seat) = u8::try_from(pidx) else { return Vec::new() };
        let standing = crate::authorship::AuthorKey::Local(seat);
        crate::works::def::bundled()
            .iter()
            .map(|def| (def.id, crate::works::site::check(&self.world, &self.registry, def, stone, &standing).err().map(|w| w.line_for(def.id))))
            .collect()
    }

    /// Tier 3 S9-5 — the placement arm's Keystone judge for local seat `pidx` placing into `cell`
    /// (`works::sockets::judge_local`, the world's saved owner read only when the home credit could bind).
    pub(crate) fn judge_keystone(&mut self, pidx: usize, cell: Cell) -> Option<Result<crate::works::sockets::Judged, crate::works::sockets::Refusal>> {
        let name = self.world_name.clone();
        crate::works::sockets::judge_local(&mut self.world, pidx, cell, || pick::saved_owner(&name))
    }

    /// Local seat `pidx` opens the Foundation Stone window at `cell` (a Use on the stone).
    pub(crate) fn open_work_stone(&mut self, pidx: usize, cell: [i32; 3]) {
        self.works_windows.openings = self.works_windows.openings.wrapping_add(1);
        let stone = (cell[0], cell[1], cell[2]);
        let holder = Holder::open(&self.world, pidx, stone, self.works_windows.openings, self.works_windows.visit);
        // S9-9 carry-in — a new window at this seat drops its armed Ribbon (another seat's never does).
        self.players[pidx].armed_ribbon = None;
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
                build: self.work_build_offer(pidx, r, &w.holder),
                keystones: self.world.works.at_stone(w.holder.stone).and_then(|at| crate::works::sockets::view(&self.world, at, Some((&w.holder.key, pidx)))),
                garden: self.world.works.at_stone(w.holder.stone).and_then(|at| crate::works::garden::view(&self.world, at)),
                raise: self
                    .world
                    .works
                    .at_stone(w.holder.stone)
                    .and_then(|at| crate::works::raise::view(&self.world, at, self.tick_counter, &self.works_seat_bodies())),
                note: w.note,
            },
            None => StoneView::Choose {
                choices: w
                    .sites
                    .iter()
                    .filter_map(|&(id, refusal)| crate::works::def::work(id).map(|d| Choice { id, name: d.name.clone(), refusal: refusal.map(Into::into) }))
                    .collect(),
                note: w.note,
            },
        })
    }

    /// The Build step's row for the Work `r` the window `holder` of seat `pidx` is open on (S9-4): "Build the
    /// <stage>" with its quote, or the build under way, whether the place's crew is raising it, and Stop for the seat
    /// that paid only (judged by the key the window was opened with; the commit judges again by the persona it is
    /// handed).
    fn work_build_offer(&self, pidx: usize, r: &crate::works::state::SavedWork, holder: &Holder) -> Option<BuildOffer> {
        let def = crate::works::def::work(r.id)?;
        build::current_build(def, r)?;
        if r.stage_anchor.is_some() {
            let may_stop = build::local_payer(pidx).is_some_and(|payer| build::may_stop(&self.world, holder.stone, &payer, &holder.key).unwrap_or(false));
            let crew = r.stage_anchor.is_some_and(|a| self.world.construction_anchors.get(&a).is_some_and(|d| crate::places::crews::boosted(&self.world, a, d)));
            return Some(BuildOffer::UnderWay { may_stop, crew });
        }
        let quote = build::stage_quote(&self.world, holder.stone)?;
        let price = crate::plan_ui::ghost_price_line(&quote, &self.registry);
        Some(BuildOffer::Start { label: crate::works_ui::build_label(def, r.stage), quote, price })
    }

    /// Every local body's block position (none may stand inside a stage build).
    fn local_body_cells(&self) -> Vec<(i32, i32, i32)> {
        self.players
            .iter()
            .map(|p| (p.player.pos.x.floor() as i32, p.player.pos.y.floor() as i32, p.player.pos.z.floor() as i32))
            .collect()
    }

    /// Seat `pidx` starts the stage build from its open window at the quote it showed (`quoted`), S9-4: inside the
    /// seat's sign-in check against what the window was opened on. On success, or a refusal that means the window
    /// is stale, it is opened again on the Work as it stands; a refusal is shown in the window.
    pub(crate) fn start_work_stage(&mut self, pidx: usize, quoted: &[(crate::block::BlockId, u32)]) -> Result<Cell, StartRefusal> {
        let Some(holder) = self.players[pidx].open_work_stone.as_ref().map(|w| w.holder.clone()) else {
            return Err(StartRefusal::LookAgain);
        };
        let positions = self.local_body_cells();
        let mode = if self.is_creative { "creative" } else { "survival" };
        let owner = pick::saved_owner(&self.world_name);
        let s = StageStart { stone: holder.stone, mode, quoted, positions: &positions, owner };
        let inv = &mut self.players[pidx].inventory;
        let out = build::commit_start_local(&mut self.world, &self.registry, pidx, &holder, inv, &s);
        let stone = [holder.stone.0, holder.stone.1, holder.stone.2];
        match &out {
            Ok(_) => self.open_work_stone(pidx, stone),
            Err(why) => {
                if matches!(why, StartRefusal::LookAgain | StartRefusal::Start(crate::plan::BuildStartError::PriceChanged(_))) {
                    self.open_work_stone(pidx, stone);
                }
                if let Some(w) = self.players[pidx].open_work_stone.as_mut() {
                    w.note = Some(why.line());
                }
            }
        }
        out
    }

    /// Seat `pidx` stops the stage build from its open window (the starter only, S9-4): the lock comes back to its bag
    /// and what does not fit is spilled at the anchor.
    pub(crate) fn stop_work_stage(&mut self, pidx: usize) -> Result<Cell, StopRefusal> {
        let Some(holder) = self.players[pidx].open_work_stone.as_ref().map(|w| w.holder.clone()) else {
            return Err(StopRefusal::LookAgain);
        };
        let inv = &mut self.players[pidx].inventory;
        let out = build::commit_stop_local(&mut self.world, pidx, &holder, inv);
        let stone = [holder.stone.0, holder.stone.1, holder.stone.2];
        match out {
            Ok((anchor, rest)) => {
                crate::plan::spill_leftovers(&mut self.ecs, anchor, rest);
                self.open_work_stone(pidx, stone);
                Ok(anchor)
            }
            Err(why) => {
                if why == StopRefusal::LookAgain {
                    self.open_work_stone(pidx, stone);
                }
                if let Some(w) = self.players[pidx].open_work_stone.as_mut() {
                    w.note = Some(why.line());
                }
                Err(why)
            }
        }
    }

    /// Seat `pidx` chose Work `id` in its open window (the window's "Choose" button). The pick is made inside the
    /// seat's sign-in check against what the window was opened on; a refusal is shown in the window.
    pub(crate) fn choose_work(&mut self, pidx: usize, id: u8) -> Result<usize, PickRefusal> {
        let Some(holder) = self.players[pidx].open_work_stone.as_ref().map(|w| w.holder.clone()) else {
            return Err(PickRefusal::LookAgain);
        };
        let req = pick::request_for(&self.world_name, id, holder.stone, self.tick_counter);
        let out = pick::commit_local(&mut self.world, &self.registry, pidx, &holder, &req);
        match out {
            Ok(_) => {
                // A new holder on the Work just chosen: the window goes on, showing it.
                self.open_work_stone(pidx, [holder.stone.0, holder.stone.1, holder.stone.2]);
            }
            Err(why) => {
                if let Some(w) = self.players[pidx].open_work_stone.as_mut() {
                    w.note = Some(why.line_for(id));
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
        let guide = self.players[pidx].open_work_stone.as_ref().and_then(|window| {
            let (x, y, z) = window.holder.stone;
            self.work_guide(pidx, crate::works_wire::WorkTarget::Stone([x, y, z]))
        });
        match crate::works_ui::draw_stone_ui(&self.renderer.egui.ctx, viewport, pidx, &view, guide.as_ref()) {
            StoneOutcome::InProgress => {}
            StoneOutcome::Closed => self.close_work_stone(pidx),
            StoneOutcome::Pick(id) => {
                let _ = self.choose_work(pidx, id);
            }
            StoneOutcome::Build => {
                if let StoneView::Chosen { build: Some(BuildOffer::Start { quote, .. }), .. } = &view {
                    let quote = quote.clone();
                    let _ = self.start_work_stage(pidx, &quote);
                }
            }
            StoneOutcome::Stop => {
                let _ = self.stop_work_stage(pidx);
            }
        }
    }
}
