//! Tier 3 S9-9 (plan §S9-9; Spec W §4.2, §7) — the joined Great Works window: a joined seat's Use on a Foundation
//! Stone, a Work Plaque or a Ribbon asks the server (`RemoteClient::open_work`, packet 85) and the window draws the body
//! it is sent, labels only. The stone's view is read-only. The window closes when the seat dies, walks out of the reach
//! a container open uses, the block goes, or the server answers `None`; closing it tells the server once.
//!
//! **The plaque (piece 2b).** The plaque's body is drawn by the local plaque window's own UI
//! (`works_plaque_ui::draw_plaque_ui`, from [`plaque_body`]: labels only, each person or thanks a slot of the server's
//! offer), and its buttons send `ItemAction::Work` under the view's `(opening, offer)`: "Give thanks" (`Thank`), "Leave
//! a garland" (`ThankWork`) and "Hang a ribbon", which arms seat 0 ([`crate::works_game::JoinedRibbon`]) with the view
//! kept open on the server; its next Use sends `HangRibbon` on the face it aims at, or puts it away at the sky.
//!
//! **The joined Raise (piece 2a).** In a Raise step (the stone's `PlaceView.works` state is `STATE_RAISING`) a joined
//! seat 0 holding Use on the stone, not sneaking, asks the server for a hold (`ItemAction::Work` `RaiseHold`) on the
//! press and every `works::raise::JOINED_REFRESH` ticks while held, and lets go (`RaiseLetGo`) on release
//! (`works::raise::joined_hold_step`); the server's 200-tick lease ends a hold whose refreshes stop. The window's
//! stone view shows the Raise's count and how to hold.

use crate::works::state::WorkKey;
use crate::works_wire::{WorkItemOp, WorkTarget};
use crate::GameState;

/// The stand-in key behind slot `i` of a joined body (never sent, never stored: the window hands it back and
/// [`slot_of`] reads the slot from it).
fn slot_key(i: usize) -> WorkKey {
    WorkKey::Npub(format!("slot {i}"))
}

fn slot_of(keys: impl Iterator<Item = WorkKey>, key: &WorkKey) -> Option<u8> {
    keys.into_iter().position(|k| k == *key).and_then(|i| u8::try_from(i).ok())
}

/// A joined plaque body as the local window's body: the server's labels, each slot a stand-in key.
pub fn plaque_body(body: &crate::works_wire::WorkBody) -> Option<crate::works::plaque::WorkBody> {
    let crate::works_wire::WorkBody::Plaque { name, finished_day, size_line, lines, thanks, to, parts, garlands, may_garland } = body else {
        return None;
    };
    let s = |t: &crate::works_wire::Line| t.as_str().unwrap_or_default().to_string();
    let to: Vec<(WorkKey, String)> = to.as_slice().iter().enumerate().map(|(i, l)| (slot_key(i), l.as_str().unwrap_or_default().to_string())).collect();
    let parts: Vec<(u8, String)> = parts.as_slice().iter().map(|(p, l)| (*p, l.as_str().unwrap_or_default().to_string())).collect();
    Some(crate::works::plaque::WorkBody {
        name: name.as_str().unwrap_or_default().to_string(),
        finished_day: *finished_day,
        size_line: size_line.as_str().unwrap_or_default().to_string(),
        lines: lines.as_slice().iter().map(s).collect(),
        thanks: thanks
            .as_slice()
            .iter()
            .enumerate()
            .map(|(i, (t, hung))| crate::works::plaque::ThanksLine { from: slot_key(i), text: s(t), hung: *hung })
            .collect(),
        offer: (!to.is_empty()).then_some(crate::works::plaque::Offer { rev: 0, to, parts }),
        garlands: usize::from(*garlands),
        may_garland: *may_garland,
    })
}

/// What a joined plaque window's outcome sends: the op (under the view's offer), or the thanks slot to arm.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JoinedPlaque {
    Send(WorkItemOp),
    Arm(u8),
}

/// Read a joined plaque window's outcome against the `body` it was drawn from, under `offer`.
pub fn joined_outcome(body: &crate::works::plaque::WorkBody, offer: u32, outcome: &crate::works_plaque_ui::PlaqueOutcome) -> Option<JoinedPlaque> {
    use crate::works_plaque_ui::PlaqueOutcome;
    match outcome {
        PlaqueOutcome::Thank { to, part } => {
            let to_slot = slot_of(body.offer.as_ref()?.to.iter().map(|(k, _)| k.clone()), to)?;
            Some(JoinedPlaque::Send(WorkItemOp::Thank { offer, to_slot, part: *part }))
        }
        PlaqueOutcome::Garland => Some(JoinedPlaque::Send(WorkItemOp::ThankWork)),
        PlaqueOutcome::Hang(from) => slot_of(body.thanks.iter().map(|t| t.from.clone()), from).map(JoinedPlaque::Arm),
        PlaqueOutcome::InProgress | PlaqueOutcome::Closed => None,
    }
}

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
        if pidx == 0
            && let Some(arm) = self.works_windows.joined_ribbon
        {
            let view = self.remote_client.as_ref().and_then(|rc| rc.work_target().zip(rc.work_opening_offer()));
            if self.players[0].is_dead() || view != Some((WorkTarget::Plaque(arm.plaque), (arm.opening, arm.offer))) {
                self.works_windows.joined_ribbon = None;
            } else if self.players[0].open_joined_work.is_none() {
                // Armed: the view stays open on the server until the Ribbon is hung or put away.
                return;
            }
        }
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
        if let WorkTarget::Plaque(plaque) = target
            && let Some(rc) = self.remote_client.as_ref()
            && let (Some(body), Some((opening, offer))) = (rc.work_body().and_then(plaque_body), rc.work_opening_offer())
        {
            let outcome = crate::works_plaque_ui::draw_plaque_ui(&self.renderer.egui.ctx, viewport, pidx, &body, None);
            if outcome == crate::works_plaque_ui::PlaqueOutcome::Closed {
                self.close_joined_work(pidx);
                return;
            }
            match joined_outcome(&body, offer, &outcome) {
                Some(JoinedPlaque::Send(op)) => {
                    self.send_work_op(pidx, plaque, opening, op);
                }
                Some(JoinedPlaque::Arm(thanks_slot)) => {
                    self.works_windows.joined_ribbon = Some(crate::works_game::JoinedRibbon { plaque, opening, offer, thanks_slot });
                    self.players[pidx].open_joined_work = None;
                    self.capture_cursor();
                    self.toast = Some((crate::works_plaque_game::ARMED_TOAST.to_string(), web_time::Instant::now() + web_time::Duration::from_secs(4)));
                }
                None => {}
            }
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

    /// Joined seat 0's Use while armed (S9-9 piece 2b): aimed at a face, `HangRibbon` goes under the armed view's
    /// `(opening, offer)` and the server hangs it or answers why not; at nothing it is put away. The arm drops either
    /// way, and the view closes at the next sync.
    pub(crate) fn use_joined_ribbon(&mut self, aimed: Option<([i32; 3], [i32; 3])>) {
        let Some(arm) = self.works_windows.joined_ribbon.take() else { return };
        match aimed.and_then(|(on, face)| crate::works_wire::face_of(face).map(|f| (on, f))) {
            Some((on, face)) => {
                self.send_work_op(0, arm.plaque, arm.opening, WorkItemOp::HangRibbon { offer: arm.offer, thanks_slot: arm.thanks_slot, cell: on, face });
            }
            None => {
                self.toast = Some((crate::works_plaque_game::PUT_AWAY_TOAST.to_string(), web_time::Instant::now() + web_time::Duration::from_secs(3)));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::works_plaque_ui::PlaqueOutcome;
    use crate::works_wire::{text, WorkBody};

    fn list<T, const N: usize>(v: Vec<T>) -> crate::action_wire::BoundedList<T, N> {
        crate::action_wire::BoundedList::new(v).expect("in bound")
    }

    /// The joined plaque window is the local window's UI over the server's labels; its buttons send the slot of the
    /// server's offer they stand for, and "Hang a ribbon" arms the thanks' slot.
    #[test]
    fn the_joined_plaque_buttons_send_the_slots_of_the_servers_offer() {
        let wire = WorkBody::Plaque {
            name: text("The Lighthouse"),
            finished_day: Some(9),
            size_line: text("A lesser raising."),
            lines: list(vec![text("Laid the footing: Ana, Bea")]),
            thanks: list(vec![(text("Thanks from Ana, for the footing, on day 4."), false), (text("Thanks from Cy."), true)]),
            to: list(vec![text("Bea (1)"), text("Bea (2)")]),
            parts: list(vec![(0, text("footing")), (1, text("tower"))]),
            garlands: 2,
            may_garland: false,
        };
        let body = plaque_body(&wire).expect("a plaque body");
        assert_eq!(body.offer.as_ref().map(|o| o.to.len()), Some(2));
        assert_eq!(body.thanks.len(), 2);
        assert!(body.thanks[1].hung && !body.may_garland && body.garlands == 2);
        let second = crate::works_plaque_ui::picked(body.offer.as_ref().unwrap(), 1, 1);
        assert_eq!(joined_outcome(&body, 7, &second), Some(JoinedPlaque::Send(WorkItemOp::Thank { offer: 7, to_slot: 1, part: 1 })), "the second Bea");
        assert_eq!(joined_outcome(&body, 7, &PlaqueOutcome::Garland), Some(JoinedPlaque::Send(WorkItemOp::ThankWork)));
        let hang = PlaqueOutcome::Hang(body.thanks[0].from.clone());
        assert_eq!(joined_outcome(&body, 7, &hang), Some(JoinedPlaque::Arm(0)));
        assert_eq!(joined_outcome(&body, 7, &PlaqueOutcome::Closed), None);
        assert!(plaque_body(&WorkBody::Ribbon { text: text("A ribbon.") }).is_none(), "only a plaque has buttons");
    }

    /// The arm is kept only while its view stands as it was armed, and the joined Use spends it (source pins: the
    /// sync and the Use arm live in the GPU-only `GameState`).
    #[test]
    fn the_joined_ribbon_arm_wiring() {
        let src = include_str!("works_join_game.rs");
        assert!(src.contains("if self.players[0].is_dead() || view != Some((WorkTarget::Plaque(arm.plaque), (arm.opening, arm.offer))) {"));
        let game = include_str!("game_loop.rs");
        assert!(game.contains("&& self.works_windows.joined_ribbon.is_some()\n            {\n                let face = self.players[pidx].target_face;"));
        assert!(game.contains("if self.works_windows.joined_ribbon.take().is_some() {\n            return true;"), "a back press drops it");
        assert!(include_str!("works_game.rs").contains("self.joined_ribbon = None;"), "a world change drops it");
    }
}
