//! Tier 3 S9-9 (plan §S9-9; Spec W §4.2, §7) — the joined Great Works window: a joined seat's Use on a Foundation
//! Stone, a Work Plaque or a Ribbon asks the server (`RemoteClient::open_work`, packet 85) and the window draws the body
//! it is sent, labels only. The stone's view is read-only. The window closes when the seat dies, walks out of the reach
//! a container open uses, the block goes, or the server answers `None`; closing it tells the server once.
//!
//! Piece 1 draws the body's lines; the plaque's thanks, Ribbon and garland buttons come with S9-9 piece 2b.
//!
//! **The joined Raise (piece 2a).** In a Raise step (the stone's `PlaceView.works` state is `STATE_RAISING`) a joined
//! seat 0 holding Use on the stone, not sneaking, asks the server for a hold (`ItemAction::Work` `RaiseHold`) on the
//! press and every `works::raise::JOINED_REFRESH` ticks while held, and lets go (`RaiseLetGo`) on release
//! (`works::raise::joined_hold_step`); the server's 200-tick lease ends a hold whose refreshes stop. The window's
//! stone view shows the Raise's count and how to hold.

use crate::works_wire::WorkTarget;
use crate::GameState;

/// The window's title for what it was opened on.
pub fn title(target: WorkTarget) -> &'static str {
    match target {
        WorkTarget::Stone(_) => crate::works_ui::TITLE,
        WorkTarget::Plaque(_) => "Work Plaque",
        WorkTarget::Ribbon(_) => "Ribbon",
    }
}

/// The line the window shows until the server's first answer.
pub const WAITING: &str = "Looking...";

/// Draw the joined window's lines; true when it asked to close.
pub fn draw_joined_work_ui(ctx: &egui::Context, viewport: &crate::screen::ViewportRect, player_index: usize, target: WorkTarget, lines: &[String]) -> bool {
    let (centre, bounds) = crate::hearth_ui::window_placement(viewport, ctx.pixels_per_point());
    let mut open = true;
    let mut closed = false;
    egui::Window::new(title(target))
        .id(egui::Id::new(("joined_work_window", player_index)))
        .open(&mut open)
        .resizable(false)
        .collapsible(false)
        .pivot(egui::Align2::CENTER_CENTER)
        .fixed_pos(centre)
        .constrain_to(bounds)
        .max_width(bounds.width())
        .max_height(bounds.height())
        .show(ctx, |ui| {
            ui.set_max_width((bounds.width() - 24.0).max(1.0));
            egui::ScrollArea::vertical()
                .id_salt(("joined_work_body", player_index))
                .max_height((bounds.height() - 96.0).max(16.0))
                .show(ui, |ui| {
                    for (i, l) in lines.iter().enumerate() {
                        if i == 0 {
                            ui.heading(l);
                        } else {
                            ui.label(l);
                        }
                    }
                });
            ui.add_space(6.0);
            if ui.button("Done").clicked() {
                closed = true;
            }
        });
    closed || !open
}

impl GameState {
    /// Is the Work whose stone is at `stone` in its Raise step, as the joined client's Places say (`PlaceView.works`)?
    pub(crate) fn joined_raising_at(&self, stone: [i32; 3]) -> bool {
        self.remote_client.as_ref().is_some_and(|rc| {
            rc.remote_places()
                .live()
                .any(|(_, _, v)| v.works.iter().flatten().any(|w| w.stone == stone && w.state == crate::works_wire::STATE_RAISING))
        })
    }

    /// The joined Raise (S9-9 piece 2a): seat 0 (the connection's) holding Use on a raising stone, as a local seat
    /// would (`refresh_raise_holds`), asks the server for its hold; a release lets go.
    pub(crate) fn refresh_joined_hold(&mut self, intents: &[crate::player_intent::PlayerIntent]) {
        let held = intents.first().zip(self.players.first()).and_then(|(intent, p)| {
            let holding = (intent.place_block || intent.use_held) && intent.cursor_captured && !intent.sneak && !p.combat.dead && !self.seat_modal_open(0);
            let stone = p.target_block.filter(|c| holding && self.world.get_block(c[0], c[1], c[2]) == crate::block::WORK_STONE)?;
            self.joined_raising_at(stone).then_some(stone)
        });
        if let Some((stone, op)) = crate::works::raise::joined_hold_step(&mut self.works_windows.joined_hold, held, self.tick_counter) {
            self.send_work_op(0, stone, 0, op);
        }
    }

    /// Send joined seat `pidx`'s Great Works op (`ItemAction::Work`; seat 0 is the connection's). `opening` is the
    /// open window's (0 for an op that names no offer, like a hold). Claims nothing, takes nothing.
    pub(crate) fn send_work_op(&mut self, pidx: usize, stone: [i32; 3], opening: u32, op: crate::works_wire::WorkItemOp) -> bool {
        if pidx != 0 || !self.joined() || self.pack_window_frozen(pidx) {
            return false;
        }
        let pending = crate::joiner_actions::Pending {
            kind: crate::joiner_actions::Asked::Work { stone },
            mob: None,
            hotbar_slot: self.players[pidx].hotbar_slot,
            held: None,
            hand: crate::hands::Hand::Main,
        };
        let action = crate::protocol::ItemAction::Work { stone, opening, op };
        let no_prediction = {
            let p = &self.players[pidx];
            crate::strict_requests::NoPrediction::begin(self.remote_client.as_ref(), &p.crafting_ui, &p.inventory, &p.armour_slots, &p.offhand, "work")
        };
        self.route_item_request(pidx, pending, action);
        let p = &self.players[pidx];
        crate::strict_requests::NoPrediction::check(no_prediction, &p.crafting_ui, &p.inventory, &p.armour_slots, &p.offhand);
        true
    }

    /// Joined seat `pidx` uses a Great Works block: its window opens and asks the server (seat 0 is the connection's).
    pub(crate) fn open_joined_work(&mut self, pidx: usize, target: WorkTarget) {
        self.players[pidx].open_joined_work = Some(target);
        if pidx == 0 {
            if let Some(rc) = self.remote_client.as_mut() {
                rc.open_work(target);
            }
            self.release_cursor();
        }
    }

    /// Seat `pidx`'s joined window closes: the server is told once.
    pub(crate) fn close_joined_work(&mut self, pidx: usize) {
        self.players[pidx].open_joined_work = None;
        if pidx == 0 {
            if let Some(rc) = self.remote_client.as_mut() {
                rc.close_work();
            }
            self.capture_cursor();
        }
    }

    /// Does seat `pidx`'s joined window still stand this frame: alive, in reach, the block there, and the server's view
    /// still open on it?
    fn joined_work_stands(&self, pidx: usize, target: WorkTarget) -> bool {
        let c = target.cell();
        let block = self.world.get_block(c[0], c[1], c[2]);
        let kind = match target {
            WorkTarget::Stone(_) => crate::block::WORK_STONE,
            WorkTarget::Plaque(_) => crate::block::WORK_PLAQUE,
            WorkTarget::Ribbon(_) => crate::block::RIBBON,
        };
        !self.players[pidx].is_dead()
            && block == kind
            && crate::container_window::container_in_reach(self.players[pidx].player.eye_pos(), c)
            && self.remote_client.as_ref().is_some_and(|rc| rc.work_target() == Some(target))
    }

    /// Once a frame per seat: a window cleared without telling the server (a back press, Esc, a world change) is
    /// closed there too; and one that no longer stands closes.
    pub(crate) fn sync_joined_work(&mut self, pidx: usize) {
        match self.players[pidx].open_joined_work {
            None if pidx == 0 => {
                if let Some(rc) = self.remote_client.as_mut()
                    && rc.work_target().is_some()
                {
                    rc.close_work();
                }
            }
            Some(target) if !self.joined_work_stands(pidx, target) => self.close_joined_work(pidx),
            _ => {}
        }
    }

    /// Draw seat `pidx`'s joined window (closing it first when it no longer stands).
    pub(crate) fn draw_joined_work_window(&mut self, pidx: usize, viewport: &crate::screen::ViewportRect) {
        let Some(target) = self.players[pidx].open_joined_work else { return };
        if !self.joined_work_stands(pidx, target) {
            self.close_joined_work(pidx);
            return;
        }
        let lines = self
            .remote_client
            .as_ref()
            .and_then(|rc| rc.work_body())
            .map_or_else(|| vec![title(target).to_string(), WAITING.to_string()], crate::works_wire::WorkBody::texts);
        if draw_joined_work_ui(&self.renderer.egui.ctx, viewport, pidx, target, &lines) {
            self.close_joined_work(pidx);
        }
    }
}
