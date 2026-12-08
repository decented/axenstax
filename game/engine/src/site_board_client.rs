//! Living world Tier 2 S7 — the client half of the Site Board: where a window's
//! op goes. A local seat (single-player, a host's seat, split-screen) applies it
//! through the one rule, `site_board::use_board`, in the world it plays in (the
//! lent world on a lending host, so the authority and its joiners see the same
//! list); a joined client asks the authority and is shown the answer as a block
//! view. The surge a tick lifts rides `World::note_feast`, drained by
//! `feast_client::see_feasts` for the confetti and the bloom field.
//!
//! Tier 3 S5 — and which asks a board shows: [`board_rows`].

use crate::GameState;
use crate::places_client::RemotePlaces;
use crate::places_wire::PlaceView;
use crate::site_board::Op;
use crate::world::World;

/// The asks and closed-ask bits the Site Board at `cell` shows (T §4.7): those of the Place standing
/// at the BOARD's column, as the Hearth window reads its Place, never the seat's. A joined client
/// (`remote` is its Place views, packet 80) reads the live view there; a local seat reads its world's
/// table, leaving out a Removed Place (it keeps its footprint for three lived days, and packet 80
/// leaves it out too). Neither asks whether the turn is on: in Creative and in a pace-0 world a
/// standing Place's stored asks and ticks still show, on the board as at the Hearth. Outside every
/// Place, no rows.
pub fn board_rows(world: &World, remote: Option<&RemotePlaces<PlaceView>>, cell: (i32, i32, i32)) -> ([u8; 3], u16) {
    let (cx, cz) = (cell.0.div_euclid(16), cell.2.div_euclid(16));
    match remote {
        Some(places) => places.live_at_column(cx, cz).map(|(_, _, view)| (view.asks, view.closed_asks)),
        None => world.places.place_at_column(cx, cz).filter(|p| !p.removed()).map(|p| (p.asks, p.closed_asks)),
    }
    .unwrap_or_default()
}

/// Tier 3 S9-3 (W §3.3) — the Great Work rows the Site Board at `cell` shows: for each Work of the standing Place at
/// the board's column (this incarnation of it), "Raise <the Work>", ticked once it is raised. Derived from the
/// Work's row, so nobody can add, tick or remove one: it is never a task, and no `site_board::Op` names it. A
/// joined client (`remote` is its Place views) reads the live view at the board's column: its `works` slots
/// (S9-9), ticked from Raised lesser on.
pub fn work_rows(world: &World, remote: Option<&RemotePlaces<PlaceView>>, cell: (i32, i32, i32)) -> Vec<(String, bool)> {
    if let Some(places) = remote {
        let Some((_, _, view)) = places.live_at_column(cell.0.div_euclid(16), cell.2.div_euclid(16)) else {
            return Vec::new();
        };
        return view
            .works
            .iter()
            .enumerate()
            .filter_map(|(i, w)| {
                let w = w.as_ref()?;
                let def = crate::works::def::work(u8::try_from(i + 1).ok()?)?;
                Some((raise_line(&def.name), w.state >= crate::works_wire::STATE_RAISED_LESSER))
            })
            .collect();
    }
    if world.works.is_empty() {
        return Vec::new();
    }
    let Some(place) = world.places.place_at_column(cell.0.div_euclid(16), cell.2.div_euclid(16)).filter(|p| !p.removed()) else {
        return Vec::new();
    };
    world
        .works
        .iter()
        .filter(|w| w.place == place.key && w.incarnation == place.incarnation)
        .filter_map(|w| crate::works::def::work(w.id).map(|d| (raise_line(&d.name), !w.under_way())))
        .collect()
}

/// "Raise the Lighthouse" for "The Lighthouse".
pub fn raise_line(name: &str) -> String {
    match name.strip_prefix("The ") {
        Some(rest) => format!("Raise the {rest}"),
        None => format!("Raise {name}"),
    }
}

impl GameState {
    /// Player `pidx` asked for `op` on the Site Board at `cell`.
    pub(crate) fn apply_site_board_op(&mut self, pidx: usize, cell: (i32, i32, i32), op: Op) {
        // Out of reach is nothing to do (the window closes itself when its user walks
        // off; this covers an op that was already on its way).
        let eye = self.players[pidx].player.eye_pos();
        if !crate::container_window::container_in_reach(eye, [cell.0, cell.1, cell.2]) {
            return;
        }
        if self.joined() {
            self.send_site_board_op(pidx, [cell.0, cell.1, cell.2], op);
            return;
        }
        let tonight = self.night_calendar.tonight();
        // A refusal (a full board, a task gone) is a race with another seat and
        // changes nothing; the window redraws the list as it now stands.
        let _ = crate::site_board::use_board(&mut self.world, cell, op, tonight);
    }
}
