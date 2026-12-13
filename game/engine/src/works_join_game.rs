//! Tier 3 S9-9 (plan §S9-9; Spec W §4.2, §7) — the joined Great Works window: a joined seat's Use on a Foundation
//! Stone, a Work Plaque or a Ribbon asks the server (`RemoteClient::open_work`, packet 85) and the window draws the body
//! it is sent, labels only. The window closes when the seat dies, walks out of the reach
//! a container open uses, the block goes, or the server answers `None`; closing it tells the server once.
//!
//! **The stone.** With no Work chosen it lists them, each with "Choose" (`Pick`) or why not here; in a Build step one of
//! the place's people has "Build the <stage>" (`BuildStage`, under the view's `(opening, offer)`) beside what it locks
//! ([`stone_choices`], [`stone_build`]). The server judges both again and sends the window back as it then stands.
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

/// The Works a joined stone's `body` lists, as the local window's rows (empty: one is chosen, or the server is still
/// reading the site).
pub fn stone_choices(body: &crate::works_wire::WorkBody) -> Vec<crate::works_ui::Choice> {
    let crate::works_wire::WorkBody::Stone { choices, .. } = body else { return Vec::new() };
    choices
        .as_slice()
        .iter()
        .filter_map(|c| {
            let def = crate::works::def::work(c.id)?;
            let refusal = c.refusal.as_ref().map(|l| l.as_str().unwrap_or_default().to_string().into());
            Some(crate::works_ui::Choice { id: c.id, name: def.name.clone(), refusal })
        })
        .collect()
}

/// The stage build a joined stone's `body` offers: the button's words and the blocks it locks.
pub fn stone_build(body: &crate::works_wire::WorkBody) -> Option<(String, Vec<(crate::block::BlockId, u32)>)> {
    let crate::works_wire::WorkBody::Stone { build: Some(b), .. } = body else { return None };
    Some((b.label.as_str().ok()?.to_string(), b.rows.as_slice().to_vec()))
}

/// What a joined stone window asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JoinedStone {
    Pick(u8),
    Build,
}

/// What a joined plaque window's outcome sends: the op (under the view's offer), or the thanks slot to arm.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JoinedPlaque {
    Send(WorkItemOp),
    Arm(u8),
    /// Open the Library's shelf.
    Shelf,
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
        PlaqueOutcome::Shelf => Some(JoinedPlaque::Shelf),
        PlaqueOutcome::InProgress | PlaqueOutcome::Closed => None,
    }
}

/// The window's title for what it was opened on.
/// S9-10a carry-in (Codex S9-9 major 4) — the toast for a refused joined Work op: a plaque op (`on_plaque`: the op
/// sent was one, `WorkItemOp::at_plaque`, whatever stands at its cell when the refusal lands) refused `LookAgain` says the plaque changed; any other note
/// its own toast. A hold refused `LookAgain` (eight others hold) says nothing.
pub fn work_note_toast(note: crate::item_actions::ItemNote, on_plaque: bool) -> Option<&'static str> {
    match note {
        crate::item_actions::ItemNote::LookAgain if on_plaque => Some(crate::works::plaque::RibbonRefusal::LookAgain.line()),
        n => n.toast(),
    }
}

pub fn title(target: WorkTarget) -> &'static str {
    match target {
        WorkTarget::Stone(_) => crate::works_ui::TITLE,
        WorkTarget::Plaque(_) => "Work Plaque",
        WorkTarget::Ribbon(_) => "Ribbon",
        WorkTarget::Shelf(_) => crate::works_shelf_ui::TITLE,
    }
}

/// The line the window shows until the server's first answer.
pub const WAITING: &str = "Looking...";

/// Draw the joined stone window's `body`: whether it asked to close, and what was pressed. `ready` is whether a stage
/// build may go to the host this frame.
pub fn draw_joined_stone_ui(
    ctx: &egui::Context,
    viewport: &crate::screen::ViewportRect,
    player_index: usize,
    body: &crate::works_wire::WorkBody,
    registry: &crate::block::BlockRegistry,
    ready: bool,
    guide: Option<&crate::works_ui::guide::Guide>,
) -> (bool, Option<JoinedStone>) {
    let mut pressed = None;
    let target = WorkTarget::Stone([0; 3]);
    let closed = crate::works_ui::work_window(ctx, viewport, player_index, title(target), ("joined_work_window", "joined_work_body"), |ui| {
        draw_lines(ui, &body.texts(), guide);
        if let Some(id) = crate::works_ui::draw_choices(ui, &stone_choices(body)) {
            pressed = Some(JoinedStone::Pick(id));
        }
        if let Some((label, rows)) = stone_build(body)
            && crate::works_ui::draw_stage_start(ui, &label, &crate::plan_ui::ghost_price_line(&rows, registry), ready)
        {
            pressed = Some(JoinedStone::Build);
        }
        if let crate::works_wire::WorkBody::Stone { note: Some(note), .. } = body {
            ui.label(egui::RichText::new(note.as_str().unwrap_or_default()).weak());
        }
    });
    (closed, pressed)
}

/// A window's title line, the raised Work's guide under it, then its lines.
fn draw_lines(ui: &mut egui::Ui, lines: &[String], guide: Option<&crate::works_ui::guide::Guide>) {
    for (i, l) in lines.iter().enumerate() {
        if i == 0 {
            ui.heading(l);
            if let Some(guide) = guide {
                guide.draw(ui);
            }
        } else {
            ui.label(l);
        }
    }
}

/// Draw the joined window's lines; true when it asked to close.
pub fn draw_joined_work_ui(
    ctx: &egui::Context,
    viewport: &crate::screen::ViewportRect,
    player_index: usize,
    target: WorkTarget,
    lines: &[String],
    guide: Option<&crate::works_ui::guide::Guide>,
) -> bool {
    crate::works_ui::work_window(ctx, viewport, player_index, title(target), ("joined_work_window", "joined_work_body"), |ui| {
        draw_lines(ui, lines, guide);
    })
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
            kind: crate::joiner_actions::Asked::Work { stone, plaque: op.at_plaque() },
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
        if pidx != 0 {
            // The window is the connection's, which is seat 0's.
            self.toast = Some((crate::works_shelf_game::FIRST_VISITOR.to_string(), web_time::Instant::now() + web_time::Duration::from_secs(3)));
            return;
        }
        if matches!(target, WorkTarget::Shelf(_)) {
            // A copy read in one opening is taken only in it (`PlayerSlot::copy_window`).
            self.players[pidx].plaque_opening = self.players[pidx].plaque_opening.wrapping_add(1);
            #[cfg(not(target_arch = "wasm32"))]
            {
                self.works_windows.shelf.said = None;
            }
        }
        self.players[pidx].open_joined_work = Some(target);
        if let Some(rc) = self.remote_client.as_mut() {
            rc.open_work(target);
        }
        self.release_cursor();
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
            WorkTarget::Plaque(_) | WorkTarget::Shelf(_) => crate::block::WORK_PLAQUE,
            WorkTarget::Ribbon(_) => crate::block::RIBBON,
        };
        !self.players[pidx].is_dead()
            && block == kind
            && crate::works_wire::view_in_reach(
                target,
                self.players[pidx].player.eye_pos(),
                self.players[pidx].player.pos,
                self.remote_client.as_ref().and_then(|rc| joined_plaque_stone(rc.remote_places(), target)),
                false,
            )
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
        let guide = self.work_guide(pidx, target);
        if let WorkTarget::Plaque(plaque) = target
            && let Some(rc) = self.remote_client.as_ref()
            && let (Some(body), Some((opening, offer))) = (rc.work_body().and_then(plaque_body), rc.work_opening_offer())
        {
            let outcome = crate::works_plaque_ui::draw_plaque_ui(&self.renderer.egui.ctx, viewport, pidx, &body, None, guide.as_ref());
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
                Some(JoinedPlaque::Shelf) => self.open_joined_work(pidx, WorkTarget::Shelf(plaque)),
                None => {}
            }
            return;
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let WorkTarget::Shelf(plaque) = target
            && self.draw_joined_shelf(plaque, viewport)
        {
            return;
        }
        if let WorkTarget::Stone(stone) = target
            && let Some(rc) = self.remote_client.as_ref()
            && let (Some(body), Some((opening, offer))) = (rc.work_body().cloned(), rc.work_opening_offer())
        {
            let ready = self.stage_start_ready();
            let (closed, pressed) = draw_joined_stone_ui(&self.renderer.egui.ctx, viewport, pidx, &body, &self.registry, ready, guide.as_ref());
            match pressed {
                Some(JoinedStone::Pick(id)) => {
                    self.send_work_op(pidx, stone, opening, WorkItemOp::Pick(id));
                }
                Some(JoinedStone::Build) => self.press_stage_start(stone, opening, offer, &body),
                None => {}
            }
            if closed {
                self.close_joined_work(pidx);
            }
            return;
        }
        let lines = self
            .remote_client
            .as_ref()
            .and_then(|rc| rc.work_body())
            .map_or_else(|| vec![title(target).to_string(), WAITING.to_string()], crate::works_wire::WorkBody::texts);
        if draw_joined_work_ui(&self.renderer.egui.ctx, viewport, pidx, target, &lines, guide.as_ref()) {
            self.close_joined_work(pidx);
        }
    }

    /// May the joined seat start a stage this frame: nothing it sent earlier is still waiting to go?
    fn stage_start_ready(&self) -> bool {
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.stage_build_may_go()
        }
        #[cfg(target_arch = "wasm32")]
        {
            false
        }
    }

    /// Press "Build the <stage>" on the stone window's `body`.
    #[cfg_attr(target_arch = "wasm32", expect(unused_variables, reason = "the web build joins no world"))]
    pub(crate) fn press_stage_start(&mut self, stone: [i32; 3], opening: u32, offer: u32, body: &crate::works_wire::WorkBody) {
        #[cfg(not(target_arch = "wasm32"))]
        if let Some((_, rows)) = stone_build(body) {
            self.send_stage_build(stone, opening, offer, rows);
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

/// The Works a joined client sees turn raised (S9-9 piece 3): each `(stone, id)` in `now` (stone, id, state, read
/// from `PlaceView.works`) whose last-seen state was Under way or Raising and is now Raised lesser or full. A Work
/// seen for the first time is not news (a join, a walk into interest). `seen` becomes `now`'s states.
pub fn newly_raised(seen: &mut Vec<([i32; 3], u8)>, now: &[([i32; 3], u8, u8)]) -> Vec<([i32; 3], u8)> {
    use crate::works_wire::STATE_RAISED_LESSER;
    let out = now
        .iter()
        .filter(|(stone, _, state)| {
            *state >= STATE_RAISED_LESSER && seen.iter().any(|(s, was)| s == stone && *was < STATE_RAISED_LESSER)
        })
        .map(|(stone, id, _)| (*stone, *id))
        .collect();
    seen.clear();
    seen.extend(now.iter().map(|(stone, _, state)| (*stone, *state)));
    out
}

/// Every Work in a joined client's views: (stone, id, state).
fn view_works(places: &crate::places_client::RemotePlaces<crate::places_wire::PlaceView>) -> Vec<([i32; 3], u8, u8)> {
    places
        .live()
        .flat_map(|(_, _, v)| {
            v.works.iter().enumerate().filter_map(|(i, w)| w.map(|w| (w.stone, (i + 1) as u8, w.state)))
        })
        .collect()
}

/// The stone of the Work in view whose plaque `target` names, as the server's `PlaceView` tells it (none for any
/// other target).
pub fn joined_plaque_stone(
    places: &crate::places_client::RemotePlaces<crate::places_wire::PlaceView>,
    target: WorkTarget,
) -> Option<[i32; 3]> {
    let (WorkTarget::Plaque(c) | WorkTarget::Shelf(c)) = target else { return None };
    view_works(places)
        .into_iter()
        .find(|(stone, id, _)| crate::works::plaque::plaque_cell_of(*id, (stone[0], stone[1], stone[2])) == Some((c[0], c[1], c[2])))
        .map(|(stone, _, _)| stone)
}

/// The plaques a joined seat 0 (feet at `feet`) sees a light on: within `works::plaque::LIGHT_REACH` blocks, the
/// view flagging a thanks to it waiting (`FLAG_THANKS_FOR_YOU`, the server's per-viewer word).
pub fn joined_lights(
    places: &crate::places_client::RemotePlaces<crate::places_wire::PlaceView>,
    feet: glam::Vec3,
) -> Vec<crate::places::state::Cell> {
    places
        .live()
        .flat_map(|(_, _, v)| v.works.iter().enumerate().filter_map(|(i, w)| w.map(|w| ((i + 1) as u8, w))))
        .filter(|(_, w)| w.flags & crate::works_wire::FLAG_THANKS_FOR_YOU != 0)
        .filter_map(|(id, w)| crate::works::plaque::plaque_cell_of(id, (w.stone[0], w.stone[1], w.stone[2])))
        .filter(|c| glam::Vec3::new(c.0 as f32 + 0.5, c.1 as f32, c.2 as f32 + 0.5).distance(feet) <= crate::works::plaque::LIGHT_REACH)
        .collect()
}

impl GameState {
    /// Each tick on a joined client (S9-9 piece 3): a Work in view that turns raised throws its confetti for anyone
    /// near, and opens seat 0's plaque window (thanks first) when seat 0 is alive within the Raise's 12 blocks of the
    /// stone; a seat with another window open has it waiting until that window closes. No push: the client sees the
    /// state change in its `PlaceView`.
    pub(crate) fn refresh_joined_plaques(&mut self) {
        let Some(rc) = self.remote_client.as_ref() else { return };
        let now = view_works(rc.remote_places());
        for (stone, id) in newly_raised(&mut self.works_windows.joined_seen, &now) {
            let at = glam::Vec3::new(stone[0] as f32 + 0.5, stone[1] as f32 + 1.1, stone[2] as f32 + 0.5);
            if self.players.iter().any(|s| s.player.pos.distance_squared(at) < 96.0 * 96.0) {
                let seed = (stone[0] as u64).wrapping_mul(0x9E37_79B9) ^ (stone[2] as u64).wrapping_mul(0x85EB_CA6B) ^ self.tick_counter;
                self.particles.burst_confetti(at, 70, seed);
            }
            let centre = glam::Vec3::new(stone[0] as f32 + 0.5, stone[1] as f32 + 0.5, stone[2] as f32 + 0.5);
            if let Some(p) = self.players.first()
                && !p.combat.dead
                && p.player.pos.distance(centre) <= crate::works::raise::HOLD_REACH
                && let Some(cell) = crate::works::plaque::plaque_cell_of(id, (stone[0], stone[1], stone[2]))
            {
                self.works_windows.raising_queue[0] = Some(cell);
            }
        }
        if self.players.is_empty() || self.players[0].combat.dead {
            self.works_windows.raising_queue[0] = None;
            return;
        }
        if !self.seat_modal_open(0)
            && self.players[0].open_joined_work.is_none()
            && let Some(c) = self.works_windows.raising_queue[0].take()
        {
            self.open_joined_work(0, WorkTarget::Plaque([c.0, c.1, c.2]));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::works_plaque_ui::PlaqueOutcome;
    use crate::works_wire::{text, WorkBody};

    /// S9-10a carry-in (Codex S9-9 major 4): a refused plaque op's `LookAgain` reaches the joined player as a toast;
    /// a hold's (eight others hold the stone) stays quiet; other notes keep their own toast.
    #[test]
    fn a_refused_plaque_op_says_look_again() {
        use crate::item_actions::ItemNote;
        assert_eq!(work_note_toast(ItemNote::LookAgain, true), Some("The plaque changed. Open it again."));
        assert_eq!(work_note_toast(ItemNote::LookAgain, false), None);
        assert_eq!(work_note_toast(ItemNote::OutOfReach, false), Some("That's too far away."));
    }

    /// S9 merge review (Codex minor 5): the toast is keyed to the op that was sent, never to what stands at its cell
    /// when the refusal lands, so a stale thanks or Ribbon whose plaque has gone still says to look again.
    #[test]
    fn a_stale_plaque_op_whose_plaque_has_gone_still_says_look_again() {
        use crate::item_actions::ItemNote;
        for op in [WorkItemOp::Thank { offer: 1, to_slot: 0, part: 0 }, WorkItemOp::ThankWork, WorkItemOp::HangRibbon { offer: 1, thanks_slot: 0, cell: [0; 3], face: 0 }, WorkItemOp::TakeDown { offer: 1, slot: 0 }] {
            assert!(op.at_plaque(), "{op:?}");
            assert_eq!(work_note_toast(ItemNote::LookAgain, op.at_plaque()), Some("The plaque changed. Open it again."));
        }
        for op in [WorkItemOp::RaiseHold, WorkItemOp::RaiseLetGo, WorkItemOp::Pick(1), WorkItemOp::BuildStage { offer: 1 }, WorkItemOp::RaiseAgain] {
            assert!(!op.at_plaque(), "{op:?}");
        }
        let src = include_str!("game_loop.rs");
        let arm = src.find("crate::joiner_actions::Asked::Work { plaque, .. } => {").expect("the Work arm reads the op's kind");
        let body = &src[arm..arm + 200];
        assert!(body.contains("work_note_toast(note, plaque)") && !body.contains("get_block"), "not the cell");
        let send = include_str!("works_join_game.rs");
        assert!(send.contains("Asked::Work { stone, plaque: op.at_plaque() }"), "the kind is stamped where the op is sent");
    }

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

    /// S9-9 piece 3 — a Work seen Under way or Raising that turns Raised is news once; one first seen raised, or
    /// still raised, is not.
    #[test]
    fn a_work_turning_raised_is_seen_once_and_a_first_sight_is_not_news() {
        use crate::works_wire::{STATE_RAISED_FULL, STATE_RAISED_LESSER, STATE_RAISING, STATE_UNDER_WAY};
        let (a, b, c) = ([1, 2, 3], [4, 5, 6], [7, 8, 9]);
        let mut seen = Vec::new();
        assert!(newly_raised(&mut seen, &[(a, 1, STATE_RAISING), (b, 2, STATE_RAISED_FULL)]).is_empty(), "first sight");
        assert_eq!(newly_raised(&mut seen, &[(a, 1, STATE_RAISED_LESSER), (b, 2, STATE_RAISED_FULL), (c, 1, STATE_UNDER_WAY)]), vec![(a, 1)]);
        assert!(newly_raised(&mut seen, &[(a, 1, STATE_RAISED_LESSER), (c, 1, STATE_UNDER_WAY)]).is_empty(), "still raised");
        assert_eq!(newly_raised(&mut seen, &[(c, 1, STATE_RAISED_FULL)]), vec![(c, 1)], "straight from Under way");
        assert_eq!(seen, vec![(c, STATE_RAISED_FULL)], "seen holds only what is in view");
    }

    /// S9-9 piece 3 — the joined client's light and halo read only `PlaceView.works`: a thanks-for-you flag lights the
    /// plaque within 8 blocks; a raised Work's halo covers the columns its gift reaches; the Site Board ticks it.
    #[test]
    fn the_joined_light_halo_and_board_rows_read_place_view_works() {
        use crate::places::state::PlaceKey;
        use crate::places_wire::{PlaceStatePacket, PlaceView};
        use crate::works_wire::{WorkView, FLAG_THANKS_FOR_YOU, STATE_RAISED_FULL, STATE_RAISING};
        let stone = [40, 80, 40];
        let def = crate::works::def::work(1).expect("Work 1");
        let plaque = crate::works::plaque::plaque_cell_of(1, (40, 80, 40)).unwrap();
        let view = |state, flags| PlaceView {
            cx: 2, cz: 2, incarnation: 1, hearth_y: 70, stage: 2, village: false, alive: true, plentiful: 0, free: 0,
            safe: true, fed: false, turning: 0, step: 0, you_are_member: false, asks: [0; 3], closed_asks: 0,
            works: [Some(WorkView { stone, state, flags }), None, None, None],
        };
        let mut places = crate::places_client::RemotePlaces::default();
        places.receive(crate::places_wire::to_delivery(PlaceStatePacket { seq: 1, full: true, places: vec![view(STATE_RAISING, FLAG_THANKS_FOR_YOU)], gone: vec![] }));
        let near = glam::Vec3::new(plaque.0 as f32 + 0.5, plaque.1 as f32, plaque.2 as f32 + 2.5);
        assert_eq!(joined_lights(&places, near), vec![plaque], "the flag lights its plaque");
        assert!(joined_lights(&places, near + glam::Vec3::new(9.0, 0.0, 0.0)).is_empty(), "not past 8 blocks");
        let far_x = (2 + 4 + 3) * 16 + 8;
        assert_eq!(crate::places_client::safe_at(&places, far_x, 40), None, "no halo while raising");
        let rows = crate::site_board_client::work_rows(&crate::world::World::new(), Some(&places), (40, 80, 40));
        assert_eq!(rows, vec![(crate::site_board_client::raise_line(&def.name), false)]);
        places.receive(crate::places_wire::to_delivery(PlaceStatePacket { seq: 2, full: false, places: vec![view(STATE_RAISED_FULL, 0)], gone: vec![] }));
        let reach = 4 + i32::from(def.gift_full.as_ref().expect("a full gift").extra_chunks);
        assert_eq!(crate::places_client::safe_at(&places, (2 + reach) * 16 + 8, 40), Some(PlaceKey::new(2, 2)), "the halo's edge");
        assert_eq!(crate::places_client::safe_at(&places, (3 + reach) * 16 + 8, 40), None, "one past it");
        assert!(crate::site_board_client::work_rows(&crate::world::World::new(), Some(&places), (40, 80, 40))[0].1, "ticked");
        assert!(joined_lights(&places, near).is_empty(), "no flag, no light");
    }
}
