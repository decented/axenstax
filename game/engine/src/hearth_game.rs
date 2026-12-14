//! Tier 3 S1 — the client's half of the Hearth window (spec §11.3, §11.4): opening it through the
//! existing `Action::Use` path, keeping it true while it is open, and closing it.
//!
//! A local seat (standalone, a lending host's, `--solo-hosted`, split-screen included) reads the
//! authority's own Place table and builds the body in place with `places::standing::view_body`,
//! the function the authority builds a joiner's reply with, and sends no packet. A joined seat
//! asks the server (`RemoteClient::open_hearth`) and shows the body it is sent. The window shows
//! only for a Hearth that a standing Place names: any other Hearth is an ordinary block.

use crate::hearth_ui::{self, HearthUiOutcome};
use crate::hearth_wire::{GuestToken, HearthViewBody};
use crate::places::standing::{guests_of, local_seat_name, standing_key, standing_on, view_body, welcome, Actor, Body, Candidate, ViewInputs};
use crate::works_wire::{WorkView, STATE_RAISING, STATE_UNDER_WAY, WORKS_PER_PLACE};
use crate::GameState;

/// How long after a joined seat's attempt to break a Hearth the Hearth coming back counts as the
/// server refusing that break (seconds).
const REFUSED_BREAK_WINDOW_SECS: u64 = 5;

/// Does a live Place a joined client was told of contain the cell's column and have a Hearth at
/// this height? The Place is the map's live-at-column lookup, never the key of the cell's own
/// column: a village's Hearth may stand outside its anchor column. The authority checks the exact
/// cell when it is asked.
pub(crate) fn joined_hearth_named(places: &crate::places_client::RemotePlaces<crate::places_wire::PlaceView>, cell: [i32; 3]) -> bool {
    places
        .live_at_column(cell[0].div_euclid(16), cell[2].div_euclid(16))
        .is_some_and(|(_, _, v)| v.hearth_y != i16::MIN && i32::from(v.hearth_y) == cell[1])
}

/// Could a place at `stage` with these Works begin a Great Work? The Place half of the Cornerstone's own rule
/// (`works::site::check_place`): a Town, with no Work under way, and a Work it has not raised that such a world may
/// begin. The ground is the Cornerstone's to judge.
pub(crate) fn could_begin_a_work(stage: u8, works: &[Option<WorkView>; WORKS_PER_PLACE], always_on: bool) -> bool {
    let under_way = works.iter().flatten().any(|w| matches!(w.state, STATE_UNDER_WAY | STATE_RAISING));
    let left = |def: &crate::works::def::WorkDef| {
        usize::from(def.id).checked_sub(1).and_then(|slot| works.get(slot)).is_some_and(Option::is_none) && (always_on || !def.site.needs_always_on)
    };
    stage >= crate::places::state::Stage::Town as u8 && !under_way && crate::works::def::bundled().iter().any(left)
}

/// The bodies that might be guests, for an authority that may be a game's own `HostedServer`: the
/// server's players when there is one (so a host seat sees joiner guests and can welcome them), else
/// the game's own seats as `(position, alive)` (`Seat { seat }` under `AuthorKey::Local(seat)`, no roster
/// name). A free function so both branches are testable without a window (`GameState::hearth_guest_candidates`
/// is its one caller).
pub(crate) fn guest_candidates_for(hosted: Option<&crate::hosted_server::HostedServer>, seats: &[(glam::Vec3, bool)]) -> Vec<Candidate> {
    if let Some(hs) = hosted {
        return hs.guest_candidates();
    }
    seats
        .iter()
        .enumerate()
        .filter_map(|(i, &(pos, alive))| {
            let seat = u8::try_from(i).ok()?;
            let name = local_seat_name(None, seat, seats.len());
            Some(Candidate { key: standing_key(Body::Seat(seat)), token: GuestToken::Seat { seat }, name, pos, alive })
        })
        .collect()
}

/// Local seat `seat` welcomes the guest `token` names at the Hearth at `cell` (T §7.3): a direct
/// call, no packet, to the one authority function (`places::standing::welcome`) with this
/// authority's candidates ([`guest_candidates_for`]), the seat's own standing key and `eye`, and the
/// local reach (the Hearth window's own, not a joiner's slack). `tick` is the authority's tick
/// counter. `true` when it landed. A free function of only what it needs, so the actor and the
/// candidate list are tested without a window (`GameState::welcome_as_local_seat` is its one caller).
pub(crate) fn welcome_for_local_seat(
    world: &mut crate::world::World,
    hosted: Option<&crate::hosted_server::HostedServer>,
    seats: &[(glam::Vec3, bool)],
    seat: usize,
    eye: glam::Vec3,
    cell: [i32; 3],
    token: GuestToken,
    tick: u64,
) -> bool {
    let Ok(seat) = u8::try_from(seat) else { return false };
    let actor = Actor { key: standing_key(Body::Seat(seat)), eye, joiner: false };
    let candidates = guest_candidates_for(hosted, seats);
    let today = crate::shelf::day_of_tick(tick);
    welcome(world, cell, &actor, token, &candidates, today).is_ok()
}

/// A Welcome's answer reached a joined seat (the client's outcome arm): when the answered request
/// was a Welcome, the seat's window state takes it (that guest's button stops waiting, and an
/// accepted one is hidden) and `true` comes back, so the caller does nothing else with the
/// outcome; any other request leaves the state alone and answers `false`. A free function of what it
/// touches, so the arm is tested without a window (`apply_item_action_outcome` is its one caller).
pub(crate) fn note_welcome_outcome(kind: &crate::joiner_actions::Asked, state: &mut hearth_ui::WelcomeState, accepted: bool, now: web_time::Instant) -> bool {
    let crate::joiner_actions::Asked::Welcome { token } = *kind else { return false };
    state.on_outcome(token, accepted, now);
    true
}

impl GameState {
    /// Does a standing Place name the Hearth at `cell`, as far as this client knows? A local
    /// seat reads the table itself; a joined seat reads the Places it has been told of (the
    /// authority decides again when it is asked).
    pub(crate) fn hearth_names_a_place(&self, cell: [i32; 3]) -> bool {
        match self.remote_client.as_ref() {
            Some(rc) => joined_hearth_named(rc.remote_places(), cell),
            None => crate::places::protect::standing_hearth_at(&self.world.places, (cell[0], cell[1], cell[2])).is_some(),
        }
    }

    /// Seat `pidx` uses the Hearth at `cell`: its window opens (a joined seat asks the server and
    /// the window shows when the body arrives).
    pub(crate) fn open_hearth_window(&mut self, pidx: usize, cell: [i32; 3]) {
        self.players[pidx].open_hearth = Some((cell[0], cell[1], cell[2]));
        self.players[pidx].hearth_welcome = hearth_ui::WelcomeState::default();
        if self.joined()
            && pidx == 0
            && let Some(rc) = self.remote_client.as_mut()
        {
            rc.open_hearth(cell);
        }
        if pidx == 0 {
            self.release_cursor();
        }
    }

    /// Seat `pidx`'s Hearth window closes (a joined seat tells the server).
    pub(crate) fn close_hearth_window(&mut self, pidx: usize) {
        self.players[pidx].open_hearth = None;
        self.players[pidx].hearth_welcome = hearth_ui::WelcomeState::default();
        if pidx == 0 {
            if let Some(rc) = self.remote_client.as_mut() {
                rc.close_hearth();
            }
            self.capture_cursor();
        }
    }

    /// Seat `pidx` pressed back/inventory (B on a controller, E on the keyboard): an open Hearth
    /// window closes and the press is spent (it must not also open the inventory). The window has
    /// no controller navigation of its own, so without this a controller seat could neither
    /// dismiss it nor walk away.
    pub(crate) fn hearth_back_press(&mut self, pidx: usize) -> bool {
        if self.players[pidx].open_hearth.is_none() {
            return false;
        }
        self.close_hearth_window(pidx);
        true
    }

    /// Once a frame per seat: close the window when its seat died, walked out of the reach a
    /// container open uses, or lost the Hearth (a block gone, or no standing Place naming it any
    /// more, or the server answering `None`); and tell the server when the window is gone.
    pub(crate) fn sync_hearth_window(&mut self, pidx: usize) {
        let joined = self.joined() && pidx == 0;
        let Some((x, y, z)) = self.players[pidx].open_hearth else {
            // Esc and the like clear the seat's cell without telling the server.
            if joined && let Some(rc) = self.remote_client.as_mut() {
                rc.close_hearth();
            }
            return;
        };
        let cell = [x, y, z];
        let in_reach = crate::container_window::container_in_reach(self.players[pidx].player.eye_pos(), cell);
        let stands = self.world.get_block(x, y, z) == crate::block::HEARTH
            && if joined {
                // The server's answer decides: it closes the view when the place goes.
                self.remote_client.as_ref().is_some_and(|rc| rc.hearth_open_cell() == Some(cell))
            } else {
                self.hearth_names_a_place(cell)
            };
        if self.players[pidx].is_dead() || !in_reach || !stands {
            self.close_hearth_window(pidx);
        }
    }

    /// The window's body for a local seat: the same function the authority builds a joiner's with.
    /// On a lending host the roll's names come from the authority's roster too.
    pub(crate) fn local_hearth_body(&self, pidx: usize, cell: [i32; 3]) -> Option<HearthViewBody> {
        let place = crate::places::protect::standing_hearth_at(&self.world.places, (cell[0], cell[1], cell[2]))?;
        let viewer = standing_key(Body::Seat(pidx as u8));
        let hosted = self.hosted_server.as_ref();
        let names = |key: &crate::authorship::AuthorKey| hosted.and_then(|hs| hs.roster_name(key));
        let guests = guests_of(place, &self.hearth_guest_candidates()).into_iter().map(|g| (g.token, g.name)).collect();
        Some(view_body(
            place,
            &ViewInputs {
                viewer: viewer.as_ref(), current_name: &names, guests,
                standing_on: standing_on(&self.world),
                irrigated: crate::works::irrigation::reaches(&self.world, place.key),
            },
        ))
    }

    /// The bodies that might be guests (T §11.3), from this authority's one candidate source: a
    /// game with a `HostedServer` (a lending host, `--solo-hosted`, `--no-lend`) asks the server's
    /// players, so a host seat sees joiner guests and can welcome them; a standalone game lists its
    /// own seats (`Seat { seat }` under `AuthorKey::Local(seat)`, no roster name). `guests_of` is the
    /// one rule that picks guests from them.
    pub(crate) fn hearth_guest_candidates(&self) -> Vec<Candidate> {
        let seats: Vec<(glam::Vec3, bool)> = self.players.iter().map(|slot| (slot.player.pos, !slot.combat.dead)).collect();
        guest_candidates_for(self.hosted_server.as_ref(), &seats)
    }

    /// A local seat welcomes the guest `token` names at the Hearth at `cell` (T §7.3): the seat's
    /// own eye and this authority's candidates, through [`welcome_for_local_seat`]. `true` when it landed.
    pub(crate) fn welcome_as_local_seat(&mut self, pidx: usize, cell: [i32; 3], token: GuestToken) -> bool {
        let seats: Vec<(glam::Vec3, bool)> = self.players.iter().map(|slot| (slot.player.pos, !slot.combat.dead)).collect();
        let eye = self.players[pidx].player.eye_pos();
        welcome_for_local_seat(&mut self.world, self.hosted_server.as_ref(), &seats, pidx, eye, cell, token, self.tick_counter)
    }

    /// A Welcome button was pressed in seat `pidx`'s window. A joined seat asks the server and its
    /// button waits for the answer; a local seat's call lands (or is refused) at once.
    pub(crate) fn press_welcome(&mut self, pidx: usize, cell: [i32; 3], token: GuestToken) {
        let now = web_time::Instant::now();
        if self.joined() && pidx == 0 {
            if self.players[pidx].hearth_welcome.is_waiting(token) {
                return;
            }
            if self.send_welcome_request(pidx, cell, token) {
                self.players[pidx].hearth_welcome.begin_wait(token, now);
            }
            return;
        }
        let state = &mut self.players[pidx].hearth_welcome;
        state.refused_at = None;
        if !self.welcome_as_local_seat(pidx, cell, token) {
            self.players[pidx].hearth_welcome.refused_at = Some(now);
        }
    }

    /// Draw seat `pidx`'s Hearth window. A joined seat shows nothing until the server's body
    /// arrives.
    pub(crate) fn draw_hearth_window(&mut self, pidx: usize, cell: (i32, i32, i32), viewport: &crate::screen::ViewportRect) {
        let c = [cell.0, cell.1, cell.2];
        let body = if self.joined() && pidx == 0 {
            self.remote_client.as_ref().and_then(|rc| rc.hearth_body().cloned())
        } else {
            self.local_hearth_body(pidx, c)
        };
        let Some(mut body) = body else { return };
        if self.joined() && !self.edits_reach_server() {
            body.free = 0;
        }
        let mut welcome = self.players[pidx].hearth_welcome.view(&body, web_time::Instant::now());
        welcome.great_work = self.great_work_could_begin(pidx, c, body.stage);
        let outcome = hearth_ui::draw_hearth_ui(&self.renderer.egui.ctx, viewport, pidx, &body, self.input.bindings(), &welcome);
        match outcome {
            HearthUiOutcome::Closed => self.close_hearth_window(pidx),
            HearthUiOutcome::Welcome(token) => self.press_welcome(pidx, c, token),
            HearthUiOutcome::InProgress => {}
        }
    }

    /// Could the Town whose Hearth is at `cell` begin a Great Work ([`could_begin_a_work`])? A local seat asks the
    /// world it plays in. A joined one asks the Place views it was sent, which do not say whether that world stays on
    /// without its owner, so a Library alone is never hinted at there.
    fn great_work_could_begin(&self, pidx: usize, cell: [i32; 3], stage: u8) -> bool {
        if self.joined() && pidx == 0 {
            let column = (cell[0].div_euclid(16), cell[2].div_euclid(16));
            let places = self.remote_client.as_ref().map(|rc| rc.remote_places());
            return places.and_then(|p| p.live_at_column(column.0, column.1)).is_some_and(|(_, _, v)| could_begin_a_work(stage, &v.works, false));
        }
        if crate::works::pick::asleep() {
            return false;
        }
        crate::places::protect::standing_hearth_at(&self.world.places, (cell[0], cell[1], cell[2])).is_some_and(|place| {
            let works = crate::works_wire::place_works(&self.world, place.key, place.incarnation, None, None);
            could_begin_a_work(stage, &works, self.world.works.always_on())
        })
    }

    /// A Mirror seat is breaking the Hearth at `cell`: remember it (its own most recent break
    /// only), so a Hearth the server sends back there is read as a refusal and says why. Strict
    /// needs no such guess: its refusal is a receipt (`note_hearth_break_refused`).
    pub(crate) fn note_hearth_break_tried(&mut self, pidx: usize, cell: [i32; 3]) {
        if self.remote_client.as_ref().is_some_and(|rc| rc.inventory_mode == crate::action_identity::InventoryMode::Mirror) {
            self.players[pidx].hearth_break_tried = Some((cell, web_time::Instant::now()));
        }
    }

    /// The server sent a Hearth into `cell`, where this Mirror client's copy holds none: when this
    /// seat tried to break exactly that cell a moment ago, that was refused. Mirror has no refusal
    /// identity, so this is a heuristic (it can be wrong when another player restores a Hearth at
    /// the same cell within five seconds of a successful break; T §15).
    pub(crate) fn note_hearth_sent_back(&mut self, cell: [i32; 3]) {
        let Some(p) = self.players.first_mut() else { return };
        let Some((tried, at)) = p.hearth_break_tried else { return };
        if tried != cell || at.elapsed().as_secs() >= REFUSED_BREAK_WINDOW_SECS {
            return;
        }
        p.hearth_break_tried = None;
        self.say_hearth_break_refused(cell);
    }

    /// A Strict seat's typed Hearth break was refused (its action's `Refused` receipt retired).
    pub(crate) fn note_hearth_break_refused(&mut self, cell: [i32; 3]) {
        self.say_hearth_break_refused(cell);
    }

    /// The line, picked from what the client knows of the place: the open view or the last one it
    /// was shown (for the same incarnation, unless a newer `PlaceState` says more), else the
    /// `PlaceState` view (`RemoteClient::hearth_known`).
    fn say_hearth_break_refused(&mut self, cell: [i32; 3]) {
        let known = self.remote_client.as_ref().and_then(|rc| rc.hearth_known(cell));
        self.toast = Some((
            hearth_ui::break_refused_line(known).to_string(),
            web_time::Instant::now() + std::time::Duration::from_secs(2),
        ));
    }
}

/// Drain the refused Stone Mill placements a Strict client holds and show their refusal line, at most one
/// toast, only for a cell whose reason `places::works::strict_refusal_line` gives (Tier 3 S3 §5.3, [D]
/// (S3, review of C2g, 2026-11-18): the receipt drain and the display are one function, which
/// `GameState::release_retired_requests` calls in one line, so the tests drive what the loop runs).
pub(crate) fn show_refused_stone_mills_from(
    client: Option<&mut crate::remote_client::RemoteClient>,
    toast: &mut Option<(String, web_time::Instant)>,
    world: &crate::world::World,
) {
    let Some(client) = client else { return };
    let targets = std::mem::take(&mut client.refused_stone_mills);
    if let Some(line) = targets.iter().find_map(|&t| crate::places::works::strict_refusal_line(world, t)) {
        *toast = Some((line.to_string(), web_time::Instant::now() + std::time::Duration::from_secs(3)));
    }
}
