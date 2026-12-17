//! Tier 3 S12a (J3b-1) — the GameState side of riding a line: the gate trigger taken at the frame boundary
//! (`update_and_render`, beside `poll_online`; never inside a tick, since leaving tears the hosted server down),
//! the ride out (D9) and the way home (D8). The rules are `gate_travel`'s; this reads the state they ask about.
//!
//! Seams J3b-2 uses: [`GameState::host_lamp`] (the departing host's lamp and its line, D10 a), the
//! [`crate::gate_travel::Transit`] on `GameState::transit` (Go back and the Travelling screen read it), and
//! [`GameState::go_back_home`] (D9's "Go back": the same local reopen as the way home).
#![cfg(not(target_arch = "wasm32"))]

use crate::gate_travel::{self, Crossing, Departure, HostSide, Refused};
use crate::gate_travel_ui::{ArchPress, ArchView, TravelPress};
use crate::gates::{Cell, GateTrigger};
use std::collections::BTreeMap;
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
        working: crate::gates::is_working(world, keystone),
        moved,
        remote_connections: remote_connections(server),
        screen_seats,
    }
}

/// J4 — what the host's own Signal Lamp reads from files (`GameState::lamp_reads`): the household and
/// persona (`Here`), the book and Signet's blocks, with when and under which sign-in they were read.
pub(crate) struct LampReads {
    here: crate::join_rules::Here,
    book: Vec<crate::contacts::Contact>,
    blocks: crate::contacts::SignetBlocks,
    fresh: Freshness,
}

impl LampReads {
    fn now() -> LampReads {
        let generation = crate::signet::native_signer::generation();
        let stamp = Stamp::of(&lamp_inputs());
        let (book, blocks) = crate::contacts::load_local_book_with_blocks();
        let here = crate::join_rules::Here::now_with_book(generation, book.clone());
        let at = web_time::Instant::now();
        LampReads { here, book, blocks, fresh: Freshness { generation, read_at: at, looked_at: at, stamp } }
    }
}

#[cfg(test)]
impl LampReads {
    /// Test only: as if the files were last looked at `by` earlier, so the next read looks at them again.
    pub(crate) fn look_older(&mut self, by: std::time::Duration) {
        if let Some(at) = self.fresh.looked_at.checked_sub(by) {
            self.fresh.looked_at = at;
        }
    }
}

/// m7 — how often the lamp looks whether its files changed, and the longest it keeps a read even when none
/// did (the book and the household's limits also move with the clock: a Signet snapshot goes stale, a
/// grant's window closes). Presentation only: the ride out asks again, fresh (`host_lamp`).
pub(crate) const LOOK_EVERY: std::time::Duration = std::time::Duration::from_secs(2);
pub(crate) const READ_AT_LEAST_EVERY: std::time::Duration = std::time::Duration::from_secs(60);

/// m7 — one input file of the lamp as last seen: its length and modification time, absent, or not known
/// (it could not be looked at, so it counts as changed).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Seen {
    Missing,
    At(std::time::SystemTime, u64),
    Unknown,
}

/// m7 — the lamp's input files ([`lamp_inputs`]) as last seen, with the persona signed in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Stamp {
    owner: Option<String>,
    files: Vec<Seen>,
}

impl Stamp {
    fn of(paths: &[std::path::PathBuf]) -> Stamp {
        let files = paths
            .iter()
            .map(|p| match std::fs::metadata(p) {
                Ok(m) => m.modified().map_or(Seen::Unknown, |t| Seen::At(t, m.len())),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Seen::Missing,
                Err(_) => Seen::Unknown,
            })
            .collect();
        Stamp { owner: crate::save::current_owner_pubkey(), files }
    }

    /// The same files, each seen the same and none unknown.
    fn unchanged(&self, now: &Stamp) -> bool {
        self == now && !self.files.contains(&Seen::Unknown)
    }
}

/// m7 — every file the lamp's reads open: the household's records (`AdminPaths`) and the book's
/// ([`crate::contacts::book_inputs`]).
fn lamp_inputs() -> Vec<std::path::PathBuf> {
    let admin = crate::admin::AdminPaths::for_this_machine();
    let mut out: Vec<std::path::PathBuf> = admin.system.into_iter().chain([admin.user, admin.grants]).collect();
    out.extend(crate::contacts::book_inputs());
    out
}

/// m7 — whether a [`LampReads`] still stands, and when its files were last looked at.
pub(crate) struct Freshness {
    generation: u64,
    read_at: web_time::Instant,
    looked_at: web_time::Instant,
    stamp: Stamp,
}

impl Freshness {
    /// The reads stand while the sign-in is the same and either the files were looked at under
    /// [`LOOK_EVERY`] ago, or they are looked at now (`look`, only then) and none changed, and the read is
    /// under [`READ_AT_LEAST_EVERY`] old.
    fn stands(&mut self, generation: u64, now: web_time::Instant, look: impl FnOnce() -> Stamp) -> bool {
        if self.generation != generation {
            return false;
        }
        if now.saturating_duration_since(self.looked_at) < LOOK_EVERY {
            return true;
        }
        if now.saturating_duration_since(self.read_at) >= READ_AT_LEAST_EVERY {
            return false;
        }
        self.looked_at = now;
        self.stamp.unchanged(&look())
    }
}

impl crate::GameState {
    /// J4 (D2, D10, spec B §5.3) — how the working arch's lamp in this machine's own world is drawn: the
    /// departure check ([`gate_travel::departure`], the one J3b-1 check) as [`gate_travel::lamp_look`], green
    /// when eligible, red when not, `None` (dark) on no working arch. The world side is asked every call;
    /// the files it reads come from [`LampReads`]. Never a promise the far host answers (D10).
    ///
    /// m7 — nothing is read while no seat of this machine can see the lamp (it is drawn dark there, out of
    /// sight); the files are read again only when one of them changed, the sign-in changed, or the last read
    /// is a minute old ([`Freshness::stands`]).
    ///
    /// S12b — one look per working arch in sight (a Station's place runs several), by keystone.
    pub(crate) fn own_lamp_looks(&mut self) -> BTreeMap<Cell, crate::gate_lamp::Look> {
        let seats: Vec<glam::Vec3> = self.players.iter().map(|p| p.player.pos).collect();
        let distance = self.effective_render_distance();
        let in_sight: Vec<(Cell, HostSide, crate::gates::Persona)> = crate::gates::working_arches(&self.world)
            .into_iter()
            .filter(|(keystone, _)| {
                crate::gates::lamp_cells(&self.world, *keystone).iter().any(|&lamp| crate::gate_lamp::in_sight(&seats, lamp, distance))
            })
            .map(|(keystone, line)| (keystone, self.host_side(keystone), line.destination))
            .collect();
        if in_sight.is_empty() {
            return BTreeMap::new();
        }
        let generation = crate::signet::native_signer::generation();
        let now = web_time::Instant::now();
        if !self.lamp_reads.as_mut().is_some_and(|r| r.fresh.stands(generation, now, || Stamp::of(&lamp_inputs()))) {
            self.lamp_reads = Some(LampReads::now());
        }
        let Some(r) = self.lamp_reads.as_ref() else { return BTreeMap::new() };
        in_sight
            .into_iter()
            .filter_map(|(keystone, side, destination)| {
                gate_travel::lamp_look(&gate_travel::departure(&side, &destination, &r.here, &r.book, &r.blocks)).map(|l| (keystone, l))
            })
            .collect()
    }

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
            Some(GateTrigger::Far { keystone, lamp, told }) => {
                // S12d — the line names this client: its way home (D8). Any other line: ride on, if it may.
                // Fix round 1: from what the ride itself carried, not the last packet 83.
                match gate_travel::far_ride(lamp, told) {
                    gate_travel::FarRide::Home => self.ride_home(),
                    gate_travel::FarRide::On(told) => self.ride_on(keystone, told),
                    gate_travel::FarRide::Nothing => log::info!("gate: the ride at {keystone:?} carried no line"),
                }
            }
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
        let transit = departure.transit(home);
        // S12c (spec B §5.3) — the way home survives an app restart: kept on disk, in the crossing persona's folder.
        self.transit_line = Self::keep_home_line(&transit);
        self.transit = Some(transit);
        self.crossing = Some(Crossing::Underway { to: departure.display_name.clone(), said: None });
        self.start_online_prep(departure.intent(), Some(departure.generation));
        // A preparation refused at once said why (`crossing_say`): the next frame's `poll_crossing` closes the
        // crossing with that reason on the Travelling screen.
    }

    /// D8 — the far host's server said this joined client rode the arch whose line names it: home, when the
    /// Transit says this visit is its crossing; otherwise [`gate_travel::IN_YOUR_LIST`] and nothing happens.
    ///
    /// S12c — with no Transit in memory (the app was closed while away), the signed-in persona's home line for
    /// the host this client is joined to (`home_lines`) is the way home, judged by the same rule.
    ///
    /// Fix round 1 — the line's world must still be the world that was left, recorded as the rider's own
    /// (`home_lines::check_home`); otherwise nothing is opened.
    fn ride_home(&mut self) {
        let joined = self.joined_host.as_ref().map(|h| h.persona);
        let generation = crate::signet::native_signer::generation();
        let signed_in = Self::owner_persona_bytes();
        // S12d fix round 1: a joiner's Transit (no home world) never stands in for a home line on the disk.
        let (transit, kept) = if let Some(transit) = self.transit.clone().filter(gate_travel::Transit::leads_home) {
            let kept = self.transit_kept(&transit);
            (transit, kept)
        } else {
            // From the disk: the signed-in persona's own file, the row for the host this client is joined to.
            let read = (|| {
                let (persona, far) = (signed_in?, joined?);
                let path = crate::home_lines::path_for(&persona)?;
                let line = crate::home_lines::home_at(&path, &far)?;
                let transit = gate_travel::Transit {
                    persona,
                    sign_in_generation: generation,
                    far_host: far,
                    home_world: Some(line.world.clone()),
                    came_from: None,
                };
                Some((transit, Some(crate::home_lines::Kept { path, far, line })))
            })();
            let Some(read) = read else { return self.say_in_your_list() };
            read
        };
        let home = transit
            .way_home(signed_in, generation, joined, |world| Self::home_is_there(world, &transit, kept.as_ref()))
            .map(str::to_string);
        match home {
            Ok(home) => {
                if self.leave_world(SaveChoice::Save, ExitTo::Lobby) {
                    self.reopen_home(home, transit.far_host, kept);
                }
            }
            Err(_) => self.say_in_your_list(),
        }
    }

    /// S12d — the joined client's check for a far line (its salt and tag as the ride told them, against this
    /// player's own book, `gate_travel::joiner_departure`), with the files read now.
    fn joiner_lamp(told: Option<([u8; 32], [u8; 32])>) -> Result<Departure, &'static str> {
        let (book, blocks) = crate::contacts::load_local_book_with_blocks();
        gate_travel::joiner_departure(told, &crate::join_rules::Here::now(), &book, &blocks)
    }

    /// S12d — the joined client's lamps at arches told `Lit` (a line that does not name it), by keystone: green
    /// when it may ride on ([`Self::joiner_lamp`]), red when not. The files come from [`LampReads`], as the
    /// host's own lamp reads them; only arches in sight are judged.
    pub(crate) fn joiner_lamp_looks(&mut self) -> BTreeMap<Cell, crate::gate_lamp::Look> {
        let Some(client) = self.remote_client.as_ref() else { return BTreeMap::new() };
        let seats: Vec<glam::Vec3> = self.players.iter().map(|p| p.player.pos).collect();
        let distance = self.effective_render_distance();
        let lit: Vec<(Cell, Option<([u8; 32], [u8; 32])>)> = client
            .remote_gates()
            .lit()
            .filter(|(_, lamp)| *lamp == crate::gates::Lamp::Lit)
            .filter(|(k, _)| crate::gates::lamp_cells(&self.world, *k).iter().any(|&l| crate::gate_lamp::in_sight(&seats, l, distance)))
            .map(|(k, _)| (k, client.remote_gates().tag_at(k)))
            .collect();
        if lit.is_empty() {
            return BTreeMap::new();
        }
        let generation = crate::signet::native_signer::generation();
        let now = web_time::Instant::now();
        if !self.lamp_reads.as_mut().is_some_and(|r| r.fresh.stands(generation, now, || Stamp::of(&lamp_inputs()))) {
            self.lamp_reads = Some(LampReads::now());
        }
        let Some(r) = self.lamp_reads.as_ref() else { return BTreeMap::new() };
        lit.into_iter()
            .map(|(k, told)| {
                let look = match gate_travel::joiner_departure(told, &r.here, &r.book, &r.blocks) {
                    Ok(_) => crate::gate_lamp::Look::Green,
                    Err(_) => crate::gate_lamp::Look::Red,
                };
                (k, look)
            })
            .collect()
    }

    /// S12d — the joined client's hover line at a far arch told `Lit`: why it may not ride on, from the reads
    /// its lamp last made ([`Self::joiner_lamp_looks`]; none yet: nothing to add).
    pub(crate) fn joiner_hover_line(&self, keystone: Cell) -> Option<&'static str> {
        let told = self.remote_client.as_ref()?.remote_gates().tag_at(keystone);
        let r = self.lamp_reads.as_ref()?;
        gate_travel::joiner_departure(told, &r.here, &r.book, &r.blocks).err()
    }

    /// S12d — this joined client rode the far arch at `keystone`, whose line does not name it: when the line runs
    /// to a contact of its own it may ride to (`joiner_lamp`), the player is asked "Ride on to <name>?" (fix
    /// round 2, R1-M3: nothing leaves without the press, so a host learns nothing from a guessed tag); at most
    /// one prompt is up, and none at that arch for a while after the last ([`gate_travel::FarRideAsk`]). Otherwise
    /// a toast, and nothing.
    ///
    /// The final security review: whether a prompt could be shown is asked first, so a ride told while one is up
    /// or in the quiet time reads no files (R3-L4); in the quiet time the player is told "Ride again in a moment."
    /// (L5).
    fn ride_on(&mut self, keystone: Cell, told: Option<([u8; 32], [u8; 32])>) {
        let now = web_time::Instant::now();
        let Some(came_from) = self.joined_host.as_ref().map(|h| h.persona) else {
            log::info!("gate: no verified host to ride on from");
            return;
        };
        match self.far_ride_ask.waits(came_from, keystone, now) {
            Some(gate_travel::FarRideWait::Open) => {
                log::info!("gate: a ride on was told while a prompt was up; not asked again");
                return;
            }
            Some(gate_travel::FarRideWait::Quiet) => {
                self.toast = Some((gate_travel::RIDE_AGAIN_SOON.to_string(), now + std::time::Duration::from_secs(4)));
                return;
            }
            None => {}
        }
        let departure = match Self::joiner_lamp(told) {
            Ok(departure) => departure,
            Err(why) => {
                self.toast = Some((why.to_string(), web_time::Instant::now() + std::time::Duration::from_secs(8)));
                return;
            }
        };
        if departure.destination == came_from {
            // The line runs back to the host being left: nothing to ride to.
            return;
        }
        let prompt = gate_travel::FarRidePrompt {
            keystone,
            told,
            destination: departure.destination,
            came_from,
            name: departure.display_name,
            shown: web_time::Instant::now(),
        };
        if !self.far_ride_ask.offer(prompt) {
            log::info!("gate: a ride on was told while a prompt was up or just answered; not asked again yet");
        }
    }

    /// Fix round 2 (R1-M3) — the player pressed Ride on: the ride is checked again now (still joined to the
    /// host it was told by, the line still running to that contact by this player's own book), then the joined
    /// world is left by the ordinary leave and the contact join to that contact is made `via_gate`, saying whose
    /// world it came from. Its Transit has no home world, and no home line is written.
    fn ride_on_pressed(&mut self) {
        let now = web_time::Instant::now();
        let Some(prompt) = self.far_ride_ask.take(now) else { return };
        if self.joined_host.as_ref().map(|h| h.persona) != Some(prompt.came_from) {
            return;
        }
        let departure = match Self::joiner_lamp(prompt.told) {
            Ok(departure) if departure.destination == prompt.destination => departure,
            Ok(_) => return,
            Err(why) => {
                self.toast = Some((why.to_string(), now + std::time::Duration::from_secs(8)));
                return;
            }
        };
        if !self.leave_world(SaveChoice::Save, ExitTo::Lobby) {
            log::info!("gate: the leave before riding on did not land; the rider stays");
            return;
        }
        self.transit = Some(departure.joiner_transit(prompt.came_from));
        self.crossing = Some(Crossing::Underway { to: departure.display_name.clone(), said: None });
        self.start_online_prep(departure.intent(), Some(departure.generation));
    }

    /// Fix round 2 (R1-M3) — once a frame while playing: the "Ride on to <name>?" prompt, drawn while one is up,
    /// goes when left unanswered or when this client is no longer joined to the host that told the ride; a press
    /// is acted on here.
    pub(crate) fn far_ride_frame(&mut self) {
        let now = web_time::Instant::now();
        let joined = self.remote_client.as_ref().and(self.joined_host.as_ref()).map(|h| h.persona);
        self.far_ride_ask.tick(joined, now);
        let Some(prompt) = self.far_ride_ask.open() else { return };
        let armed = now.saturating_duration_since(prompt.shown) >= gate_travel::FAR_RIDE_ARM;
        let line = gate_travel::ride_on_line(&prompt.name);
        // The final security review, L5: seat 0's controller answers too (A rides on, B stays), as the respawn
        // and plaque prompts take their pad's A; the press edge only, once the prompt is armed.
        let gi = crate::local_join::owning_pad(0, self.p1_gamepad, self.players.len())
            .filter(|&gi| self.gamepad.gamepads().get(gi).is_some_and(|g| g.connected));
        let pad = gi.and_then(|gi| self.gamepad.gamepads().get(gi)).map(|g| (g.a_pressed, g.b_pressed));
        let click = crate::gate_travel_ui::draw_far_ride(&self.renderer.egui.ctx, &line, !self.input.cursor_captured, armed, pad.is_some());
        let press = click.or_else(|| crate::gate_travel_ui::far_ride_pad_press(pad, armed));
        if let Some(gi) = gi
            && pad.is_some_and(|(a, b)| a || b)
        {
            // While the prompt is up its pad's A and B are the prompt's: they must not also jump or open the
            // inventory.
            self.gamepad.consume_menu_actions(gi);
        }
        self.answer_far_ride(press);
    }

    /// Act on the prompt's answer (`None`: no press this frame).
    pub(crate) fn answer_far_ride(&mut self, press: Option<crate::gate_travel_ui::FarRidePress>) {
        match press {
            Some(crate::gate_travel_ui::FarRidePress::RideOn) => self.ride_on_pressed(),
            Some(crate::gate_travel_ui::FarRidePress::Stay) => self.far_ride_ask.stay(web_time::Instant::now()),
            None => {}
        }
    }

    /// D9's "Go back" (J3b-2's button, in the lobby after a crossing failed): reopen the world the Transit left,
    /// locally, when it is still there and the same rider is signed in. Returns whether it was queued.
    pub(crate) fn go_back_home(&mut self) -> bool {
        let Some(transit) = self.transit.as_ref() else {
            return false;
        };
        let signed_in = Self::owner_persona_bytes();
        let generation = crate::signet::native_signer::generation();
        let kept = self.transit_kept(transit);
        let home = transit.home_world.clone().filter(|home| Self::home_is_there(home, transit, kept.as_ref()));
        let Some(home) = home.filter(|_| transit.survives(signed_in, generation)) else {
            // S12d: a joiner's crossing left no world of its own, so there is nothing to go back to.
            self.transit = None;
            self.transit_line = None;
            return false;
        };
        let far = transit.far_host;
        self.reopen_home(home, far, kept);
        true
    }

    /// Reopen `home` LOCALLY (D8, O-3 reversed: no listener, no invite) through the lobby's own Load, and spend
    /// the Transit. Called only once its save is known to exist (a missing world is never created fresh).
    ///
    /// S12c — the rider arrives in a cart at the arch that names `far` once the world is open, and the home
    /// line `kept` is spent then (`arrive_home_by_line`): carried with the queued load, so a failed or
    /// superseded open spends nothing and leaves no arrival for a later load.
    fn reopen_home(&mut self, home: String, far: crate::gates::Persona, kept: Option<crate::home_lines::Kept>) {
        self.transit = None;
        self.transit_line = None;
        self.crossing = None;
        // S12a-09: the save was there at the check; if it has gone by the open, nothing is made.
        self.way_home_load = Some(WayHomeLoad { home: home.clone(), far, kept });
        self.pending_menu_action = Some((
            crate::menu::MenuAction::LoadWorld(home, crate::spawn_pref::SpawnPref::default()),
            web_time::Instant::now(),
        ));
    }

    /// [`gate_travel::IN_YOUR_LIST`], said where the player is (m3): in the lobby (where Go back is pressed,
    /// and which draws no toast) as its notice; in a world (a ride home that cannot go home) as a toast.
    fn say_in_your_list(&mut self) {
        if let crate::GameMode::Menu(menu) = &mut self.mode {
            menu.notice = Some(gate_travel::IN_YOUR_LIST.to_string());
            return;
        }
        self.toast = Some((
            gate_travel::IN_YOUR_LIST.to_string(),
            web_time::Instant::now() + std::time::Duration::from_secs(8),
        ));
    }
}

impl crate::GameState {
    /// D9, R-J3b1-4 — note why the crossing under way is failing (what a toast or the lobby notice says), so
    /// the Travelling screen shows it. Every place a crossing's preparation or join stops calls this.
    pub(crate) fn crossing_say(&mut self, why: &str) {
        if let Some(crossing) = self.crossing.as_mut() {
            crossing.say(why);
        }
    }

    /// S11b (S12a-08) — a join the lobby started (a contact join or a Gate crossing) belongs to that lobby, as a
    /// Fray join does (`poll_fray`): once the player goes into another world (one opened from the list under
    /// the Travelling screen), its preparation and its call in flight are let go, and so is a landing staged
    /// in the same frame (`landed`: the client it attached, never entered). Then a late answer attaches
    /// nothing to the world being played, whose saves go on. A crossing under way ends with its Transit (the
    /// world it left is in the list). A Host preparation and a hosted world are not touched. Returns whether
    /// anything was let go.
    pub(crate) fn let_go_of_lobby_join(&mut self, landed: bool) -> bool {
        let prep = self.online_prep.as_ref().is_some_and(|p| matches!(p.intent, crate::online_prep::OnlineIntent::Join { .. }));
        if prep {
            self.online_prep = None;
        }
        let join = self.online_join.take();
        let called = join.is_some();
        crate::online_prep::retire(join);
        let client = if landed { self.remote_client.take() } else { None };
        let attached = client.is_some();
        drop(client);
        if attached {
            self.joined_host = None;
            self.joined_continuation = None;
        }
        if !(prep || called || attached) {
            return false;
        }
        // The router port the call asked for (a hosted world's own lease is never this one).
        if (called || attached)
            && self.online_host.is_none()
            && let Some(lease) = self.upnp_lease.take()
        {
            lease.release();
        }
        log::info!("[online] another world was opened, so the join under way was let go");
        self.transit = None;
        self.crossing = None;
        true
    }

    /// Whether a crossing's preparation, call or landing is still in flight.
    fn crossing_in_flight(&self) -> bool {
        let prep = self.online_prep.as_ref().is_some_and(|p| matches!(p.intent, crate::online_prep::OnlineIntent::Join { via_gate: true, .. }));
        let join = self.online_join.as_ref().is_some_and(|(j, _)| j.via_gate());
        prep || join || self.pending_online_world.is_some() || self.remote_client.is_some()
    }

    /// Once a frame, at the boundary: act on a Travelling-screen press, and move the screen on. A crossing whose
    /// Transit went (a sign-in change, another join) goes with it; one that reached the far world is done; one
    /// back in the lobby with nothing in flight has closed (with why, if something said why).
    pub(crate) fn poll_crossing(&mut self) {
        if let Some(press) = self.travel_press.take() {
            match press {
                TravelPress::Cancel => {
                    // D8, D9 — the player stops it: nothing in flight is kept, and the screen offers Go back.
                    self.stop_online();
                    self.remote_client = None;
                    self.crossing = self.crossing.as_ref().map(|_| Crossing::Closed { why: None });
                }
                TravelPress::GoBack => {
                    if !self.go_back_home() {
                        self.crossing = None;
                        self.say_in_your_list();
                    }
                }
                TravelPress::Close => {
                    // D8 "cancel": the Transit goes (S12c: and the home line ITS ride out wrote; S12d fix round 1:
                    // a joiner's Transit wrote none, so no row is spent), and the world stays in the list.
                    if let Some(t) = self.transit.take()
                        && let Some(kept) = self.transit_kept(&t)
                    {
                        kept.spend();
                    }
                    self.transit_line = None;
                    self.crossing = None;
                }
            }
        }
        let Some(crossing) = self.crossing.as_ref() else { return };
        if self.transit.is_none() {
            self.crossing = None;
            return;
        }
        let in_lobby = matches!(self.mode, crate::GameMode::Menu(_));
        if !in_lobby {
            // In the far world (Loading, then Playing): the crossing arrived.
            if self.remote_client.as_ref().is_some_and(|c| matches!(c.state, crate::remote_client::ConnectionState::Connected { .. })) {
                self.crossing = None;
                // S12e: the crossing landed, so the home line its ride out wrote is a way home that survives a
                // restart from now on (a row whose crossing never landed is none, and is cleaned away later).
                if let Some(kept) = self.transit.as_ref().and_then(|t| self.transit_kept(t)) {
                    kept.land();
                }
                // S12d fix round 1: a joiner's Transit ends here (nothing to go back to; the way home is the disk's).
                if self.transit.as_ref().is_some_and(gate_travel::Transit::ends_on_arrival) {
                    self.transit = None;
                }
            }
            return;
        }
        if matches!(crossing, Crossing::Underway { .. }) && !self.crossing_in_flight() {
            // Back in the lobby with nothing in flight: what the lobby says (a refusal the far world sent, a
            // preparation's reason) is the crossing's reason when nothing else said why.
            let notice = match &self.mode {
                crate::GameMode::Menu(menu) => menu.notice.clone(),
                _ => None,
            }
            .or_else(|| self.toast.as_ref().map(|(text, _)| text.clone()))
            .filter(|why| ![crate::online_prep::PREPARING, crate::online_prep::AWAITING_TAP].contains(&why.as_str()));
            if let Some(notice) = notice {
                self.crossing_say(&notice);
            }
            self.crossing = self.crossing.as_ref().map(Crossing::closed);
        }
    }

    /// D13 — whether Use on a Gate Arch opens its window: the host's seat in the player's own world.
    pub(crate) fn arch_window_opens(&self, pidx: usize) -> bool {
        pidx == 0 && self.live_world == Some(WorldKind::Local) && self.remote_client.is_none()
    }

    /// Open the arch window at `keystone` for seat `pidx`, its view read now.
    pub(crate) fn open_arch_window(&mut self, pidx: usize, keystone: Cell) {
        self.players[pidx].open_arch = Some(keystone);
        self.arch_view = Some((keystone, self.arch_view_of(keystone), web_time::Instant::now()));
    }

    /// What the arch window shows: the lamp's line (`host_lamp`), the line's far end and the host's Kin and
    /// Kith contacts by their pet names here (the book's full contact-join rule, minus blocks; unreadable
    /// Signet blocks list nobody: fail closed).
    ///
    /// Tier 3 S13: and the world's letters (their holders may be named by a line too), with a letter offered
    /// to each verified player here who is neither a contact that counts nor a holder.
    fn arch_view_of(&self, keystone: Cell) -> ArchView {
        let (book, blocks) = crate::contacts::load_local_book_with_blocks();
        let approvals = crate::persona_gate::approvals_now();
        let now = crate::letters::now_secs();
        let letters = crate::letters::read(&self.letters_path()).unwrap_or_default();
        let letter_name = |pk: &[u8; 32]| {
            letters.letter_of(pk, now).map(|l| l.name.clone()).filter(|n| !n.trim().is_empty())
        };
        let mut counted = crate::gates::LineContacts::default();
        let mut contacts: Vec<([u8; 32], String)> = match &blocks {
            crate::contacts::SignetBlocks::Known(blocked) => {
                counted = crate::gates_host::line_contacts(&book, blocked, &approvals);
                let list = crate::gates_host::with_letters(&counted, &letters.holders(now), blocked, &approvals);
                list.keys()
                    .iter()
                    .map(|pk| {
                        let name = if counted.holds(pk) { pet_name(&book, pk) } else { letter_name(pk).unwrap_or_else(|| pet_name(&book, pk)) };
                        (*pk, name)
                    })
                    .collect()
            }
            crate::contacts::SignetBlocks::Unreadable => Vec::new(),
        };
        contacts.sort_by_key(|c| c.1.to_lowercase());
        let letter_rows = letters
            .live(now)
            .filter_map(|l| {
                let pk = l.key()?;
                let name = if l.name.trim().is_empty() { pet_name(&book, &pk) } else { l.name.clone() };
                Some((pk, crate::letters::HOLDS_A_LETTER.replace("{name}", &name).replace("{days}", &l.days_left(now).to_string())))
            })
            .collect();
        let write_to = self
            .hosted_server
            .as_ref()
            .map(|server| server.remote_personas())
            .unwrap_or_default()
            .into_iter()
            .filter(|(pk, _)| !counted.holds(pk) && !letters.holds(pk, now))
            .collect();
        let line = self.world.gates.line_at(keystone);
        let lamp_line = match (&line, self.host_lamp(keystone)) {
            (None, _) | (Some(_), Ok(_) | Err(Refused::Off)) => None,
            (Some(_), Err(Refused::Dark(why) | Refused::Red(why))) => Some(why),
        };
        let line_to = line.map(|l| letter_name(&l.destination).filter(|_| !counted.holds(&l.destination)).unwrap_or_else(|| pet_name(&book, &l.destination)));
        // Rail polish — an arch that is not laid out lists what it needs (and whether a contact is chosen).
        let checks = if crate::gates::layout_of(&self.world, keystone).is_none() {
            let mut checks = crate::gate_checklist::layout_checks(&self.world, keystone);
            checks.push(crate::gate_checklist::Check { need: crate::gate_checklist::Need::Contact, ok: line.is_some() });
            checks
        } else {
            Vec::new()
        };
        ArchView { lamp_line, line_to, contacts, letters: letter_rows, write_to, letters_off: !crate::letters::may_write_now(), checks }
    }

    /// Tier 3 S13 — this world's letters file.
    pub(crate) fn letters_path(&self) -> std::path::PathBuf {
        crate::letters::path_for_world(&self.world_name)
    }

    /// Tier 3 S13 — write (or renew) a letter to `persona` (a verified player here, called `name`), when the
    /// household lets this player write letters; then the hosted world hears the new list at once.
    pub(crate) fn write_letter(&mut self, persona: [u8; 32], name: &str) -> Result<(), &'static str> {
        if !crate::letters::may_write_now() {
            return Err(crate::letters::LETTERS_OFF);
        }
        let now = crate::letters::now_secs();
        crate::letters::change(&self.letters_path(), |l| l.write(&persona, name, now))?;
        self.push_letters();
        Ok(())
    }

    /// Tier 3 S13 — tear up `persona`'s letter (always allowed: it only narrows); a holder here is sent out
    /// at the push, as a dropped contact is.
    pub(crate) fn tear_up_letter(&mut self, persona: [u8; 32]) -> Result<(), &'static str> {
        let now = crate::letters::now_secs();
        crate::letters::change(&self.letters_path(), |l| {
            l.tear_up(&persona, now);
            Ok(())
        })?;
        self.push_letters();
        Ok(())
    }

    /// Tier 3 S13 — a book push, so the online host's allowlist and the hosted world's line list read the
    /// letters as they are now.
    fn push_letters(&mut self) {
        let (book, blocks) = crate::contacts::load_local_book_with_blocks();
        crate::game_loop::push_book_to_hosted_world(self.online_host.as_mut(), self.hosted_server.as_mut(), &book, &blocks);
    }

    /// Draw seat `pidx`'s arch window and act on its press: the change goes through the one setter both host
    /// paths use (`gates_host::set_line_here`, `gates::clear_line_as`), as the host's seat.
    pub(crate) fn draw_arch_window(&mut self, pidx: usize, keystone: Cell, viewport: &crate::screen::ViewportRect) {
        if self.world.get_block(keystone.0, keystone.1, keystone.2) != crate::block::GATE_ARCH || !self.arch_window_opens(pidx) {
            self.players[pidx].open_arch = None;
            if pidx == 0 {
                self.capture_cursor();
            }
            return;
        }
        let stale = self.arch_view.as_ref().is_none_or(|(at, _, read)| *at != keystone || read.elapsed() > std::time::Duration::from_secs(2));
        if stale {
            self.arch_view = Some((keystone, self.arch_view_of(keystone), web_time::Instant::now()));
        }
        let Some((_, view, _)) = self.arch_view.as_ref() else { return };
        let press = crate::gate_travel_ui::draw_arch_window(&self.renderer.egui.ctx, viewport, pidx, view);
        self.press_arch(pidx, keystone, press);
    }

    /// Act on a press in the arch window (the window's buttons, and tests).
    pub(crate) fn press_arch(&mut self, pidx: usize, keystone: Cell, press: Option<ArchPress>) {
        let seat = crate::gates::Seat { slot: pidx, local_seats: self.players.len() };
        match press {
            None => return,
            Some(ArchPress::Done) => {
                self.players[pidx].open_arch = None;
                if pidx == 0 {
                    self.capture_cursor();
                }
                return;
            }
            Some(ArchPress::WriteLetter(persona)) => {
                let name = self
                    .hosted_server
                    .as_ref()
                    .and_then(|server| server.remote_personas().into_iter().find(|(pk, _)| *pk == persona))
                    .map(|(_, name)| name);
                match name {
                    Some(name) => {
                        if let Err(why) = self.write_letter(persona, &name) {
                            log::info!("letters: not written: {why}");
                            self.toast = Some((why.to_string(), web_time::Instant::now() + std::time::Duration::from_secs(4)));
                        }
                    }
                    None => log::info!("letters: that player has left"),
                }
            }
            Some(ArchPress::TearUp(persona)) => {
                if let Err(why) = self.tear_up_letter(persona) {
                    log::info!("letters: not torn up: {why}");
                    self.toast = Some((why.to_string(), web_time::Instant::now() + std::time::Duration::from_secs(4)));
                }
            }
            Some(ArchPress::Set(persona)) => {
                let letters = crate::letters::holders_at(&self.letters_path(), crate::letters::now_secs());
                if let Err(why) = crate::gates_host::set_line_here(&mut self.world, seat, keystone, &persona, &letters) {
                    log::info!("gate: the line was not set: {why:?}");
                }
            }
            Some(ArchPress::Clear) => {
                if let Err(why) = crate::gates::clear_line_as(&mut self.world, seat, keystone) {
                    log::info!("gate: the line was not cleared: {why:?}");
                }
            }
        }
        self.arch_view = Some((keystone, self.arch_view_of(keystone), web_time::Instant::now()));
    }
}

/// What this machine calls `persona`: its book's pet name, else a short npub (drawn only here, D5).
fn pet_name(book: &[crate::contacts::Contact], persona: &crate::gates::Persona) -> String {
    crate::contacts::find(book, persona)
        .and_then(|row| row.display_name.clone())
        .filter(|n| !n.trim().is_empty())
        .unwrap_or_else(|| {
            nostr::PublicKey::from_slice(persona)
                .ok()
                .and_then(|pk| nostr::ToBech32::to_bech32(&pk).ok())
                .map_or_else(String::new, |npub| crate::friends_ui::short_npub(&npub))
        })
}

#[cfg(test)]
mod tests {
    use super::{Freshness, Seen, Stamp, LOOK_EVERY, READ_AT_LEAST_EVERY};
    use std::time::{Duration, UNIX_EPOCH};

    fn at(secs: u64) -> Seen {
        Seen::At(UNIX_EPOCH + Duration::from_secs(secs), 10)
    }

    fn stamp(owner: &str, files: Vec<Seen>) -> Stamp {
        Stamp { owner: Some(owner.to_string()), files }
    }

    /// m7 — the host lamp's reads stand while nothing changed: under two seconds after the last look the
    /// files are not even looked at; after that they are looked at once (a stat each), and the reads stand
    /// when every file is seen as before. They are read again when a file changed, appeared or went, could not
    /// be looked at, the persona or the sign-in changed (at once, without a look), or the read is a minute
    /// old (without a look).
    #[test]
    fn the_lamp_reads_its_files_again_only_when_one_changed() {
        let t0 = web_time::Instant::now();
        let was = || stamp("p", vec![at(1), Seen::Missing]);
        let fresh = || Freshness { generation: 7, read_at: t0, looked_at: t0, stamp: was() };
        let no_look = || -> Stamp { panic!("the files were looked at") };

        let mut f = fresh();
        assert!(f.stands(7, t0 + LOOK_EVERY - Duration::from_millis(1), no_look), "inside two seconds: no look");
        let mut looks = 0;
        assert!(f.stands(7, t0 + LOOK_EVERY, || {
            looks += 1;
            was()
        }));
        assert_eq!(looks, 1, "looked at once, and nothing changed");
        assert!(f.stands(7, t0 + LOOK_EVERY + Duration::from_secs(1), no_look), "two seconds from that look");

        let later = t0 + LOOK_EVERY + Duration::from_secs(1);
        for (why, now) in [
            ("a file changed", stamp("p", vec![at(2), Seen::Missing])),
            ("a file appeared", stamp("p", vec![at(1), at(3)])),
            ("a file went", stamp("p", vec![Seen::Missing, Seen::Missing])),
            ("a file could not be looked at", stamp("p", vec![Seen::Unknown, Seen::Missing])),
            ("another persona", stamp("q", vec![at(1), Seen::Missing])),
        ] {
            assert!(!fresh().stands(7, later, || now), "{why}: read again");
        }
        let unknown = || stamp("p", vec![Seen::Unknown, Seen::Missing]);
        let mut f = Freshness { stamp: unknown(), ..fresh() };
        assert!(!f.stands(7, later, unknown), "a file not known is never the same");
        assert!(!fresh().stands(8, t0, no_look), "a new sign-in: read again at once");
        assert!(!fresh().stands(7, t0 + READ_AT_LEAST_EVERY, no_look), "a minute old: read again");
    }

    /// m7 — the stamp carries the persona signed in when the files were looked at (fix-1 mutation 15).
    #[test]
    fn the_lamp_stamp_names_the_persona_signed_in() {
        let as_p = |p: &str| crate::save::with_signed_in_persona(Some(p), || Stamp::of(&[]));
        assert!(as_p("p").unchanged(&as_p("p")), "the same persona, no files: the same stamp");
        assert!(!as_p("p").unchanged(&as_p("q")), "the stamp names the persona signed in");
    }
}

/// S12c (fix round 1) — a reopen queued by the way home (or Go back), carried with its queued load.
#[derive(Clone, Debug)]
pub(crate) struct WayHomeLoad {
    /// The home world's folder: the open must find its save.
    pub home: String,
    /// The far host whose arch's line the rider arrives at.
    pub far: crate::gates::Persona,
    /// The home line to spend once the world has opened.
    pub kept: Option<crate::home_lines::Kept>,
}

impl crate::GameState {
    /// S12c (fix round 1) — write the home line for a crossing whose saving leave just landed: into the file of
    /// the persona that crossed, only while it is still signed in under the sign-in it crossed with (a sign-in
    /// change in between writes nothing; the Transit does not survive it either), and only for a world
    /// recorded as that persona's. The row is returned even when the write failed, so this run's way home still
    /// checks the world's identity.
    fn keep_home_line(transit: &gate_travel::Transit) -> Option<crate::home_lines::Kept> {
        if !transit.survives(Self::owner_persona_bytes(), crate::signet::native_signer::generation()) {
            log::info!("gate: the sign-in changed during the ride out; no way home is written");
            return None;
        }
        // S12d: a joiner's Transit (no home world) writes no home line.
        let home_world = transit.home_world.as_deref()?;
        let path = crate::home_lines::path_for(&transit.persona)?;
        let line = match crate::home_lines::departing_line(home_world, &transit.persona) {
            Ok(line) => line,
            Err(why) => {
                log::warn!("gate: no way home is written to disk ({why}); it is kept for this run only");
                return None;
            }
        };
        if let Err(why) = crate::home_lines::keep_at(&path, &transit.far_host, &line) {
            log::warn!("gate: the way home was not written to disk ({why}); it is kept for this run only");
        }
        Some(crate::home_lines::Kept { path, far: transit.far_host, line })
    }

    /// The row the standing Transit's ride out wrote, if it is that crossing's.
    fn transit_kept(&self, transit: &gate_travel::Transit) -> Option<crate::home_lines::Kept> {
        let path = crate::home_lines::path_for(&transit.persona);
        self.transit_line.clone().filter(|k| transit.owns_row(k, path.as_deref()))
    }

    /// Whether the home world is there to reopen: with a home line, the world it names, still recorded as the
    /// rider's (`home_lines::check_home`); without one (its write was refused), a save in the folder.
    fn home_is_there(world: &str, transit: &gate_travel::Transit, kept: Option<&crate::home_lines::Kept>) -> bool {
        match kept {
            Some(kept) => match crate::home_lines::check_home(&kept.line, &transit.persona) {
                Ok(()) => true,
                Err(why) => {
                    log::warn!("gate: the way home does not open '{world}': {why}");
                    false
                }
            },
            None => crate::home_lines::under_worlds_root(world) && crate::save::world_exists(world),
        }
    }

    /// S12c (spec B §5.3) — once a world reopened by the way home is loaded (`begin_load`'s common tail), put
    /// seat 0 in a fresh cart on the run-up of the arch whose line names the far host, two cells out from the
    /// buffer and rolling away from the arch to brake by the lamp, the rider held seated (as the far side's
    /// arrival, `gates::spawn_arrival_cart`); else on the buffer when a body can stand there; else on ground near
    /// the arch (`gates::arrival_ground`); else at its spawn point. Nothing when this load is not one.
    pub(crate) fn arrive_home_by_line(&mut self, way_home: WayHomeLoad) {
        let WayHomeLoad { home, far, kept } = way_home;
        if self.joined() || self.joined_push_only || self.world_name != home {
            return;
        }
        // The home world has opened: the way home is used.
        if let Some(kept) = kept {
            kept.spend();
        }
        let line = self.world.gates.lines().find(|(_, l)| l.destination == far).map(|(c, _)| c);
        let Some(keystone) = line else {
            log::info!("gate: no arch here names the far host now; home at the spawn point");
            let spawn = self.players[0].spawn_pos;
            self.place_player0_and_pregen(spawn);
            return;
        };
        let (bx, by, bz) = crate::gates::buffer_of(keystone);
        let buffer = glam::Vec3::new(bx as f32 + 0.5, by as f32, bz as f32 + 0.5);
        // Brings in the columns round the arch first (its run-up's first cells are within two columns).
        self.place_player0_and_pregen(buffer);
        let (world, registry) = (&self.world, &self.registry);
        let cart = crate::gates::spawn_arrival_cart(world, &mut self.ecs, keystone, |at| {
            crate::spawn_safety::can_stand_exactly(world, registry, at)
        });
        if let Some(cart) = cart {
            let seat = &mut self.players[0];
            seat.riding = Some(cart);
            seat.let_go_grapple();
            crate::riding::mount(&mut self.ecs, cart, &mut seat.ride);
            let _ = crate::riding::follow(&self.ecs, cart, &mut seat.player);
        } else if !crate::spawn_safety::can_stand_exactly(&self.world, &self.registry, buffer) {
            // Rail polish (spec B §5.4) — no deck under the arch: on ground near it, never dropped from a height;
            // only when nothing near the arch holds a body, the spawn point.
            let (world, registry) = (&self.world, &self.registry);
            let near = crate::gates::layout_of(world, keystone)
                .and_then(|layout| crate::gates::arrival_ground_in(world, registry, &layout));
            let at = near.unwrap_or(self.players[0].spawn_pos);
            self.place_player0_and_pregen(at);
        }
    }
}
