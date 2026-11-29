//! Tier 3 S12a (J3b-1) — the GameState side of riding a line: the gate trigger taken at the frame boundary
//! (`update_and_render`, beside `poll_online`; never inside a tick, since leaving tears the hosted server down),
//! the ride out (D9) and the way home (D8). The rules are `gate_travel`'s; this reads the state they ask about.
//!
//! Seams J3b-2 uses: [`GameState::host_lamp`] (the departing host's lamp and its line, D10 a), the
//! [`crate::gate_travel::Transit`] on `GameState::transit` (Go back and the Travelling screen read it), and
//! [`GameState::go_back_home`] (D9's "Go back": the same local reopen as the way home).
#![cfg(not(target_arch = "wasm32"))]

use crate::gate_travel::{self, Departure, HostSide, Refused};
use crate::gates::{Cell, GateTrigger};
use crate::world_exit::{ExitTo, SaveChoice, WorldKind};

/// D10 — the remote connections live in a hosted world (none when not hosting): one of the two occupancy
/// checks, read the same way at the lamp and at departure.
pub(crate) fn remote_connections(server: Option<&crate::hosted_server::HostedServer>) -> usize {
    server.map_or(0, crate::hosted_server::HostedServer::remote_connections)
}

/// What the departing host's machine knows about the arch at `keystone` in `world` (`gate_travel::HostSide`):
/// `own_world` and `moved` from the game state, the layout and the working arch from the world, the remote
/// connections from its hosted world, and its screen seats.
pub(crate) fn host_side_of(
    world: &crate::world::World,
    keystone: Cell,
    own_world: bool,
    moved: bool,
    server: Option<&crate::hosted_server::HostedServer>,
    screen_seats: usize,
) -> HostSide {
    HostSide {
        own_world,
        layout_valid: crate::gates::layout_valid(world, keystone),
        working: crate::gates::working_arch(world).is_some_and(|(cell, _)| cell == keystone),
        moved,
        remote_connections: remote_connections(server),
        screen_seats,
    }
}

impl crate::GameState {
    /// What this machine knows about its own world and the arch at `keystone`.
    fn host_side(&self, keystone: Cell) -> HostSide {
        host_side_of(
            &self.world,
            keystone,
            self.live_world == Some(WorldKind::Local) && self.remote_client.is_none(),
            self.source_handover_retired(),
            self.hosted_server.as_ref(),
            self.players.len(),
        )
    }

    /// D1, D2, D9, D10, D11 — the departing host's lamp for the arch at `keystone`, asked now (a, and again at
    /// departure b): `Ok` is green (eligible to attempt; never a promise the far host answers).
    pub(crate) fn host_lamp(&self, keystone: Cell) -> Result<Departure, Refused> {
        let Some(line) = self.world.gates.line_at(keystone) else {
            return Err(Refused::Off);
        };
        let side = self.host_side(keystone);
        let (book, blocks) = crate::contacts::load_local_book_with_blocks();
        gate_travel::departure(&side, &line.destination, &crate::join_rules::Here::now(), &book, &blocks)
    }

    /// Act on a ride through a working arch, once a frame, outside the tick.
    pub(crate) fn act_on_gate_trigger(&mut self) {
        match self.take_gate_trigger() {
            Some(GateTrigger::Own { keystone }) => self.ride_out(keystone),
            Some(GateTrigger::Far { .. }) => self.ride_home(),
            None => {}
        }
    }

    /// D9 — the host's seat rode its own world's working arch: asked again (b), then a saving leave that must
    /// land, then the Transit and the contact join with `via_gate`. A failed save keeps the rider home (the
    /// leave said why) and starts nothing; the trigger is spent, so the retry is the next ride.
    fn ride_out(&mut self, keystone: Cell) {
        let departure = match self.host_lamp(keystone) {
            Ok(departure) => departure,
            Err(Refused::Off) => return,
            Err(Refused::Dark(why) | Refused::Red(why)) => {
                self.toast = Some((why.to_string(), web_time::Instant::now() + std::time::Duration::from_secs(8)));
                return;
            }
        };
        let home = self.world_name.clone();
        if !self.leave_world(SaveChoice::Save, ExitTo::Lobby) {
            log::info!("gate: the save before a ride out failed; the rider stays home");
            return;
        }
        self.transit = Some(departure.transit(home));
        self.start_online_prep(departure.intent(), Some(departure.generation));
        if self.online_prep.is_none() {
            // The preparation refused at once (its own toast says why): the line closed, the world is saved.
            if let crate::GameMode::Menu(menu) = &mut self.mode {
                menu.notice = Some(gate_travel::LINE_CLOSED.to_string());
            }
        }
    }

    /// D8 — the far host's server said this joined client rode the arch whose line names it: home, when the
    /// Transit says this visit is its crossing; otherwise [`gate_travel::IN_YOUR_LIST`] and nothing happens.
    fn ride_home(&mut self) {
        let Some(transit) = self.transit.as_ref() else {
            return self.say_in_your_list();
        };
        let joined = self.joined_host.as_ref().map(|h| h.persona);
        let home = transit
            .way_home(
                Self::owner_persona_bytes(),
                crate::signet::native_signer::generation(),
                joined,
                crate::save::world_exists,
            )
            .map(str::to_string);
        match home {
            Ok(home) => {
                if self.leave_world(SaveChoice::Save, ExitTo::Lobby) {
                    self.reopen_home(home);
                }
            }
            Err(_) => self.say_in_your_list(),
        }
    }

    /// D9's "Go back" (J3b-2's button, in the lobby after a crossing failed): reopen the world the Transit left,
    /// locally, when it is still there and the same rider is signed in. Returns whether it was queued.
    #[cfg_attr(not(test), allow(dead_code))] // BRIDGE: J3b-2's Go back button is the caller; remove the allow then.
    pub(crate) fn go_back_home(&mut self) -> bool {
        let Some(transit) = self.transit.as_ref() else {
            return false;
        };
        let signed_in = Self::owner_persona_bytes();
        let generation = crate::signet::native_signer::generation();
        if !transit.survives(signed_in, generation) || !crate::save::world_exists(&transit.home_world) {
            self.transit = None;
            return false;
        }
        let home = transit.home_world.clone();
        self.reopen_home(home);
        true
    }

    /// Reopen `home` LOCALLY (D8, O-3 reversed: no listener, no invite) through the lobby's own Load, and spend
    /// the Transit. Called only once its save is known to exist (a missing world is never created fresh).
    fn reopen_home(&mut self, home: String) {
        self.transit = None;
        self.pending_menu_action = Some((
            crate::menu::MenuAction::LoadWorld(home, crate::spawn_pref::SpawnPref::default()),
            web_time::Instant::now(),
        ));
    }

    fn say_in_your_list(&mut self) {
        self.toast = Some((
            gate_travel::IN_YOUR_LIST.to_string(),
            web_time::Instant::now() + std::time::Duration::from_secs(8),
        ));
    }
}
