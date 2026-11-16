//! Tier 3 S1 — the client's half of the Hearth window (spec §11.3, §11.4): opening it through the
//! existing `Action::Use` path, keeping it true while it is open, and closing it.
//!
//! A local seat (standalone, a lending host's, `--solo-hosted`, split-screen included) reads the
//! authority's own Place table and builds the body in place with `places::standing::view_body`,
//! the function the authority builds a joiner's reply with, and sends no packet. A joined seat
//! asks the server (`RemoteClient::open_hearth`) and shows the body it is sent. The window shows
//! only for a Hearth that a standing Place names: any other Hearth is an ordinary block.

use crate::hearth_ui::{self, HearthUiOutcome};
use crate::hearth_wire::HearthViewBody;
use crate::places::standing::{standing_key, view_body, Body, ViewInputs};
use crate::GameState;

/// How long after a joined seat's attempt to break a Hearth the Hearth coming back counts as the
/// server refusing that break (seconds).
const REFUSED_BREAK_WINDOW_SECS: u64 = 5;

impl GameState {
    /// Does a standing Place name the Hearth at `cell`, as far as this client knows? A local
    /// seat reads the table itself; a joined seat reads the Places it has been told of (the
    /// authority decides again when it is asked).
    pub(crate) fn hearth_names_a_place(&self, cell: [i32; 3]) -> bool {
        match self.remote_client.as_ref() {
            Some(rc) => {
                let key = crate::places::state::PlaceKey::new(cell[0].div_euclid(16), cell[2].div_euclid(16));
                rc.remote_places()
                    .view(key)
                    .is_some_and(|(_, v)| i32::from(v.hearth_y) == cell[1])
            }
            None => crate::places::protect::standing_hearth_at(&self.world.places, (cell[0], cell[1], cell[2])).is_some(),
        }
    }

    /// Seat `pidx` uses the Hearth at `cell`: its window opens (a joined seat asks the server and
    /// the window shows when the body arrives).
    pub(crate) fn open_hearth_window(&mut self, pidx: usize, cell: [i32; 3]) {
        self.players[pidx].open_hearth = Some((cell[0], cell[1], cell[2]));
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
        if pidx == 0 {
            if let Some(rc) = self.remote_client.as_mut() {
                rc.close_hearth();
            }
            self.capture_cursor();
        }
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
        // S2 fills the guests; S1's list is empty.
        Some(view_body(place, &ViewInputs { viewer: viewer.as_ref(), current_name: &names, guests: Vec::new() }))
    }

    /// Draw seat `pidx`'s Hearth window. A joined seat shows nothing until the server's body
    /// arrives.
    pub(crate) fn draw_hearth_window(&mut self, pidx: usize, cell: (i32, i32, i32)) {
        let c = [cell.0, cell.1, cell.2];
        let body = if self.joined() && pidx == 0 {
            self.remote_client.as_ref().and_then(|rc| rc.hearth_body().cloned())
        } else {
            self.local_hearth_body(pidx, c)
        };
        let Some(body) = body else { return };
        let outcome = hearth_ui::draw_hearth_ui(&self.renderer.egui.ctx, pidx, &body, self.input.bindings());
        if outcome == HearthUiOutcome::Closed {
            self.close_hearth_window(pidx);
        }
    }

    /// A joined seat is breaking the Hearth at `cell`: remember it, so a Hearth the server sends
    /// back there is read as a refusal and says why.
    pub(crate) fn note_hearth_break_tried(&mut self, pidx: usize, cell: [i32; 3]) {
        self.players[pidx].hearth_break_tried = Some((cell, web_time::Instant::now()));
    }

    /// The server sent a Hearth into `cell`, where this client's copy holds none: when this seat
    /// tried to break it a moment ago, that was refused, and the line is picked from what the
    /// client knows of the place (`hearth_ui::break_refused_line`).
    pub(crate) fn note_hearth_sent_back(&mut self, cell: [i32; 3]) {
        let Some(p) = self.players.first_mut() else { return };
        let Some((tried, at)) = p.hearth_break_tried else { return };
        if tried != cell || at.elapsed().as_secs() >= REFUSED_BREAK_WINDOW_SECS {
            return;
        }
        p.hearth_break_tried = None;
        // From the window it was shown, else from what it was told of the place (`PlaceState`).
        let known = self.remote_client.as_ref().and_then(|rc| {
            rc.hearth_known(cell).or_else(|| {
                let key = crate::places::state::PlaceKey::new(cell[0].div_euclid(16), cell[2].div_euclid(16));
                rc.remote_places().view(key).map(|(_, v)| crate::hearth_wire::Known { stage: v.stage, you_are_member: v.you_are_member })
            })
        });
        self.toast = Some((
            hearth_ui::break_refused_line(known).to_string(),
            web_time::Instant::now() + std::time::Duration::from_secs(2),
        ));
    }
}
