//! The driver: what the tool does to the game, one step after each frame.
//!
//! Boot (the lobby and the signed-in persona) → open the world through the lobby's Play (or a fresh world
//! with `--create`) → set up its arch → a host leaves to the lobby and hosts online by the lobby's own
//! action; a rider waits for `ride`. A ride boards the cart at the start of the arch's run-up with the
//! real right-click (camera aimed, main hand empty) and lets the game do everything after.
//!
//! What is a stand-in, and only in the rider's OWN world (a local world, where the client is the authority
//! and a player could do the same by hand): the fixture arch (`--build-arch`, as `test_integration::gate_join`
//! lays one out), a parked cart put at the run-up's start when none stands there, and the body set down beside
//! it (a player walks there). At a far host nothing is stood in: the arrival cart rolls out to the run-up's
//! start and parks, the game's own ride end puts the rider on its feet, and the click asks the far server to
//! seat it (`InteractKind::Mount`), which checks reach, the seat and the cart as for any joiner.

use std::time::{Duration, Instant};

use glam::Vec3;
use serde_json::{json, Value};

use super::events::{self, cell, event, npub, Observer};
use super::{Command, Opts, Role};
use crate::gates::{self, Cell, Persona};
use crate::GameMode;

/// How long a ride may take to leave, and to land, before the tool says it went nowhere.
const RIDE_DEADLINE: Duration = Duration::from_secs(300);
/// How long a world may take to open, or a host to start (a first host may wait on the phone).
const START_DEADLINE: Duration = Duration::from_secs(300);
/// How many clicks boarding tries before it gives up.
const BOARD_TRIES: u32 = 5;

enum Phase {
    /// Waiting for the lobby and the signed-in persona.
    Boot { since: Instant, said_waiting: bool },
    /// The world is being opened.
    Opening { since: Instant },
    /// In the world: find or lay out the arch, set the line.
    Setup,
    /// A host has left its world to host it online: waiting for the lobby.
    ToLobby { since: Instant },
    /// A host's online start is under way.
    Hosting { since: Instant, queued: bool },
    /// Waiting for commands.
    Ready,
    /// A rider boarding the cart at the run-up's start.
    Board(Board),
    /// A rider on its way: until it lands, comes home, or the crossing closes.
    Riding { since: Instant, from: Option<Persona>, left: bool },
    /// A visit by invite.
    Visiting { since: Instant, queued: bool, joined: Option<Instant> },
    /// Leaving to exit with `code`.
    Leaving { code: i32 },
}

impl Phase {
    fn name(&self) -> &'static str {
        match self {
            Phase::Boot { .. } => "boot",
            Phase::Opening { .. } => "opening",
            Phase::Setup => "setup",
            Phase::ToLobby { .. } | Phase::Hosting { .. } => "hosting",
            Phase::Ready => "ready",
            Phase::Board(_) => "boarding",
            Phase::Riding { .. } => "riding",
            Phase::Visiting { .. } => "visiting",
            Phase::Leaving { .. } => "leaving",
        }
    }
}

/// Boarding, step by step.
/// How many frames a joined board waits for the cart at the run-up's start to read free (about two seconds).
const PREPARE_WAIT_FRAMES: u32 = 120;

struct Board {
    stage: Stage,
    since: Instant,
    tries: u32,
    keystone: Cell,
    start: Cell,
    /// One step along the run-up towards the arch.
    toward: (i32, i32),
    joined: bool,
    last_pos: Vec3,
    /// Since when the body has not moved (a seated rider: its cart has stopped).
    still_since: Instant,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Stage {
    /// Seated in a cart still rolling: wait for it to stop (a parked cart ends an ordinary ride by itself; the
    /// Gate's arrival cart stops by the lamp and holds its rider).
    WaitStill,
    /// Seated in a cart that has stopped: get off with Jump, the key held until off.
    GetOff { pressed: bool },
    /// Cart, place and hand ready. `waited`: frames spent waiting, joined, for the cart the rider just got out
    /// of to read free (the authority's word on it can come a tick after the word that the rider is off).
    Prepare { waited: u32 },
    /// The right-click is down until a click arm takes it.
    Click { held_frames: u32 },
    /// Waiting to be seated.
    WaitSeat { since: Instant },
}

pub(crate) struct Driver {
    opts: Opts,
    started: Instant,
    phase: Phase,
    out: Vec<Value>,
    seen: Observer,
    /// The arch in this machine's own world.
    keystone: Option<Cell>,
    exit: Option<i32>,
}

impl Driver {
    pub(crate) fn new(opts: Opts) -> Driver {
        let started = Instant::now();
        let mut d = Driver { opts, started, phase: Phase::Boot { since: started, said_waiting: false }, out: Vec::new(), seen: Observer::default(), keystone: None, exit: None };
        d.emit(
            "started",
            json!({ "marker": super::MARKER, "role": d.opts.role.name(), "version": env!("CARGO_PKG_VERSION"), "protocol": crate::protocol::PROTOCOL_VERSION }),
        );
        d
    }

    fn emit(&mut self, name: &str, fields: Value) {
        self.out.push(event(self.started, name, fields));
    }

    pub(crate) fn say_error(&mut self, what: &str, text: &str) {
        self.emit("error", json!({ "what": what, "text": text }));
    }

    fn fatal(&mut self, what: &str, text: &str, code: i32) -> Phase {
        self.say_error(what, text);
        self.exit = Some(code);
        Phase::Ready
    }

    /// The events since the last call.
    pub(crate) fn drain(&mut self) -> Vec<Value> {
        std::mem::take(&mut self.out)
    }

    /// Set once the tool should exit, with this code.
    pub(crate) fn exit_code(&self) -> Option<i32> {
        self.exit
    }

    /// Whether the driver is waiting for a command (tests).
    #[cfg(test)]
    pub(crate) fn is_ready(&self) -> bool {
        matches!(self.phase, Phase::Ready) && self.exit.is_none()
    }

    fn home(&self) -> Option<String> {
        (self.opts.role == Role::Ride).then(|| self.opts.world.clone()).flatten()
    }

    /// Read the game after a frame, report what changed, and take the next step.
    pub(crate) fn after_frame(&mut self, s: &mut crate::GameState) {
        let home = self.home();
        self.seen.observe(s, home.as_deref(), self.started, &mut self.out);
        let phase = std::mem::replace(&mut self.phase, Phase::Ready);
        self.phase = self.step(phase, s);
    }

    fn step(&mut self, phase: Phase, s: &mut crate::GameState) -> Phase {
        let in_lobby = matches!(s.mode, GameMode::Menu(_));
        let playing = matches!(s.mode, GameMode::Playing);
        match phase {
            Phase::Boot { since, said_waiting } => {
                if !(in_lobby || playing) {
                    return Phase::Boot { since, said_waiting };
                }
                match events::owner() {
                    Some(me) => {
                        self.emit("signed_in", json!({ "npub": npub(&me) }));
                        match self.opts.role {
                            Role::Visit => Phase::Visiting { since: Instant::now(), queued: false, joined: None },
                            Role::Host | Role::Ride => self.open_world(s),
                        }
                    }
                    None if since.elapsed() > self.opts.signin_timeout => {
                        self.fatal("sign_in", crate::online_prep::NOT_SIGNED_IN, 2)
                    }
                    None => {
                        if !said_waiting && since.elapsed() > Duration::from_secs(2) {
                            self.emit("waiting_for_sign_in", json!({ "status": format!("{:?}", crate::native_signin::status()) }));
                        }
                        Phase::Boot { since, said_waiting: said_waiting || since.elapsed() > Duration::from_secs(2) }
                    }
                }
            }
            Phase::Opening { since } => {
                let name = self.opts.world.clone().unwrap_or_default();
                if playing && s.world_name == name {
                    return Phase::Setup;
                }
                let refused = in_lobby && s.pending_menu_action.is_none() && since.elapsed() > Duration::from_secs(3);
                if refused || since.elapsed() > START_DEADLINE {
                    let text = lobby_notice(s).unwrap_or_else(|| format!("The world {name:?} did not open."));
                    return self.fatal("world", &text, 2);
                }
                Phase::Opening { since }
            }
            Phase::Setup => self.setup(s),
            Phase::ToLobby { since } => {
                if in_lobby {
                    return Phase::Hosting { since: Instant::now(), queued: false };
                }
                if since.elapsed() > START_DEADLINE {
                    return self.fatal("host", "The world did not close to the lobby.", 3);
                }
                Phase::ToLobby { since }
            }
            Phase::Hosting { since, queued } => self.hosting(s, since, queued),
            Phase::Ready => Phase::Ready,
            Phase::Board(b) => self.board(s, b),
            Phase::Riding { since, from, left } => self.riding(s, since, from, left),
            Phase::Visiting { since, queued, joined } => self.visiting(s, since, queued, joined),
            Phase::Leaving { code } => {
                if !playing {
                    self.exit = Some(code);
                }
                Phase::Leaving { code }
            }
        }
    }

    /// Open the world: the lobby's Play when it exists, else (with `--create`) a fresh world as a new world is
    /// entered. A world already being played is taken as it is (tests).
    fn open_world(&mut self, s: &mut crate::GameState) -> Phase {
        let name = self.opts.world.clone().unwrap_or_default();
        if matches!(s.mode, GameMode::Playing) && s.world_name == name {
            return Phase::Setup;
        }
        // In memory only: the first-spawn controls card is a modal that freezes the seat (the harness does the
        // same).
        s.graphics.controls_card_seen = true;
        if crate::save::world_exists(&name) {
            s.pending_menu_action = Some((crate::menu::MenuAction::LoadWorld(name, crate::spawn_pref::SpawnPref::Default), web_time::Instant::now()));
        } else if self.opts.create {
            // As the lobby's Create does with its defaults: the world's meta written, then its Play.
            if let Err(e) = crate::save::save_world_meta(&name, &crate::save::WorldMeta::new(&name)) {
                return self.fatal("world", &format!("The world could not be made: {e}"), 2);
            }
            s.pending_menu_action = Some((crate::menu::MenuAction::LoadWorld(name, crate::spawn_pref::SpawnPref::Default), web_time::Instant::now()));
        } else {
            return self.fatal("world", &format!("There is no world {name:?} here (--create makes one)."), 2);
        }
        Phase::Opening { since: Instant::now() }
    }

    /// Find the arch (`--arch`, else the world's working arch, else `--build-arch` lays one out), set the line,
    /// then: a rider is ready; a host leaves to the lobby to host the world online.
    fn setup(&mut self, s: &mut crate::GameState) -> Phase {
        let found = self.opts.arch.or_else(|| gates::working_arches(&s.world).first().map(|(k, _)| *k)).or_else(|| {
            s.world.gates.lines().map(|(k, _)| k).find(|k| gates::layout_valid(&s.world, *k))
        });
        let keystone = match (found, self.opts.fixture) {
            (Some(k), _) => k,
            (None, true) => {
                let at = s.players[0].player.pos;
                let k = build_arch(&mut s.world, (at.x.floor() as i32 + 3, at.y.floor() as i32 + 30, at.z.floor() as i32));
                self.emit("setup", json!({ "what": "arch_built", "keystone": cell(k) }));
                k
            }
            (None, false) => return self.fatal("arch", "This world has no arch with a line (--fixture lays one out, --arch X,Y,Z names one).", 2),
        };
        self.keystone = Some(keystone);
        if let Some(to) = self.opts.line {
            self.set_line(s, to);
        }
        let line_to = s.world.gates.line_at(keystone).map(|l| npub(&l.destination));
        self.emit("arch", json!({ "keystone": cell(keystone), "layout_valid": gates::layout_valid(&s.world, keystone), "line_to": line_to }));
        match self.opts.role {
            Role::Ride => {
                let (lamp, text) = lamp_of(s, keystone);
                self.emit("home_ready", json!({ "world": s.world_name, "keystone": cell(keystone), "lamp": lamp, "text": text }));
                Phase::Ready
            }
            _ => {
                use crate::world_exit::{ExitTo, SaveChoice};
                if !s.leave_world(SaveChoice::Save, ExitTo::Lobby) {
                    return self.fatal("host", &lobby_notice(s).unwrap_or_else(|| "The world could not be saved.".into()), 3);
                }
                Phase::ToLobby { since: Instant::now() }
            }
        }
    }

    /// The lobby's Host online for the world, then wait for the online host to be up.
    fn hosting(&mut self, s: &mut crate::GameState, since: Instant, queued: bool) -> Phase {
        let name = self.opts.world.clone().unwrap_or_default();
        if !queued {
            s.graphics.controls_card_seen = true;
            s.pending_menu_action = Some((crate::menu::MenuAction::HostWorldOnline(name), web_time::Instant::now()));
            return Phase::Hosting { since: Instant::now(), queued: true };
        }
        if matches!(s.mode, GameMode::Playing) && s.online_host.is_some() && s.hosted_server.is_some() {
            let keystone = self.keystone.unwrap_or_default();
            let line_to = s.world.gates.line_at(keystone).map(|l| npub(&l.destination));
            let me = events::owner().map(|p| npub(&p));
            self.emit("hosting_started", json!({ "npub": me, "world": s.world_name, "keystone": cell(keystone), "line_to": line_to }));
            if self.opts.print_invite {
                match s.online_host.as_ref().map(|h| h.invite_link(crate::keeps::unix_now())) {
                    Some(Ok(link)) => self.emit("invite", json!({ "link": link })),
                    Some(Err(why)) => self.say_error("invite", why),
                    None => {}
                }
            }
            return Phase::Ready;
        }
        let idle = matches!(s.mode, GameMode::Menu(_)) && s.pending_menu_action.is_none() && s.online_prep.is_none();
        if (idle && since.elapsed() > Duration::from_secs(3)) || since.elapsed() > START_DEADLINE {
            let text = lobby_notice(s).or_else(|| s.toast.as_ref().map(|t| t.0.clone())).unwrap_or_else(|| "The online host did not start.".into());
            return self.fatal("host", &text, 3);
        }
        Phase::Hosting { since, queued }
    }

    /// Act on a command.
    pub(crate) fn command(&mut self, cmd: Command, s: &mut crate::GameState) {
        match cmd {
            Command::Status => {
                let host = s.joined_host.as_ref().map(|h| npub(&h.persona));
                self.emit(
                    "status",
                    json!({ "phase": self.phase.name(), "mode": mode_name(&s.mode), "world": s.world_name, "joined": host, "keystone": self.keystone.map(cell) }),
                );
            }
            Command::Quit => {
                use crate::world_exit::{ExitTo, SaveChoice};
                if matches!(s.mode, GameMode::Playing) && !s.leave_world(SaveChoice::Save, ExitTo::Lobby) {
                    // The leave said why (a toast or notice); the world stays open, and quit may be sent again.
                    return self.say_error("quit", "The world was not saved, so it was not left.");
                }
                self.emit("quit", json!({}));
                self.phase = Phase::Leaving { code: 0 };
            }
            Command::Ride => {
                if self.opts.role != Role::Ride || !matches!(self.phase, Phase::Ready) || !matches!(s.mode, GameMode::Playing) {
                    let phase = self.phase.name();
                    return self.say_error("ride", &format!("Not ready to ride (role {}, {phase}).", self.opts.role.name()));
                }
                match self.board_start(s) {
                    Ok(b) => self.phase = Phase::Board(b),
                    Err(why) => self.say_error("ride", &why),
                }
            }
            Command::SetLine(to) => {
                if self.own_world_open(s) {
                    self.set_line(s, to);
                } else {
                    self.say_error("set_line", "Lines are set only in this machine's own world, by its own seat.");
                }
            }
            Command::ClearLine => {
                if !self.own_world_open(s) {
                    return self.say_error("clear_line", "Lines are set only in this machine's own world, by its own seat.");
                }
                let keystone = self.keystone.unwrap_or_default();
                let seat = gates::Seat { slot: 0, local_seats: s.players.len() };
                match gates::clear_line_as(&mut s.world, seat, keystone) {
                    Ok(_) => self.emit("line_cleared", json!({ "keystone": cell(keystone) })),
                    Err(r) => self.emit("error", json!({ "what": "clear_line", "refusal": format!("{r:?}"), "text": refusal_text(r) })),
                }
            }
            Command::GoBack => {
                // Only where the Travelling screen offers it: in the lobby, after a crossing that closed. Pressed
                // as its button is (`TravelPress::GoBack`, acted on at the next frame boundary).
                let closed = matches!(s.crossing, Some(crate::gate_travel::Crossing::Closed { .. }));
                if !(closed && matches!(s.mode, GameMode::Menu(_))) {
                    return self.say_error("go_back", "Go back is offered only in the lobby after a crossing that closed.");
                }
                s.travel_press = Some(crate::gate_travel_ui::TravelPress::GoBack);
            }
        }
    }

    fn own_world_open(&self, s: &crate::GameState) -> bool {
        self.keystone.is_some() && matches!(s.mode, GameMode::Playing) && s.remote_client.is_none() && s.world_name == self.opts.world.clone().unwrap_or_default()
    }

    /// The arch window's Set, as the host's seat (local seat 0): the one setter (`gates_host::set_line_here`,
    /// which `GameState::press_arch` calls), with this world's letters, so its refusal can be reported.
    fn set_line(&mut self, s: &mut crate::GameState, to: Persona) {
        let Some(keystone) = self.keystone else { return };
        let seat = gates::Seat { slot: 0, local_seats: s.players.len() };
        let letters = crate::letters::holders_at(&s.letters_path(), crate::letters::now_secs());
        match crate::gates_host::set_line_here(&mut s.world, seat, keystone, &to, &letters) {
            Ok(ordinal) => {
                self.emit("line_set", json!({ "keystone": cell(keystone), "to": npub(&to), "ordinal": ordinal }));
                if self.opts.role == Role::Ride {
                    let (lamp, text) = lamp_of(s, keystone);
                    self.emit("lamp", json!({ "keystone": cell(keystone), "lamp": lamp, "text": text }));
                }
            }
            Err(r) => self.emit("error", json!({ "what": "set_line", "to": npub(&to), "refusal": format!("{r:?}"), "text": refusal_text(r) })),
        }
    }

    /// The arch a ride boards at, and its run-up's start: the own world's arch at home, the arch landed under
    /// when joined.
    fn board_start(&mut self, s: &crate::GameState) -> Result<Board, String> {
        let joined = s.remote_client.is_some();
        let keystone = if joined { self.seen.far_arch() } else { self.keystone };
        let keystone = keystone.ok_or(if joined {
            "No landing here was confirmed (no landed event): the next ride boards at the arch landed under."
        } else {
            "No arch is known here."
        })?;
        let layout = gates::layout_of(&s.world, keystone).ok_or("The arch's run-up is not laid out (or not loaded) here.")?;
        let (b, (dx, dz)) = (layout.buffer, layout.out);
        let start = (b.0 + dx * layout.cells, b.1, b.2 + dz * layout.cells);
        let now = Instant::now();
        Ok(Board { stage: Stage::WaitStill, since: now, tries: 0, keystone, start, toward: (-dx, -dz), joined, last_pos: s.players[0].player.pos, still_since: now })
    }

    fn board(&mut self, s: &mut crate::GameState, mut b: Board) -> Phase {
        let seated = s.players[0].riding.is_some() || s.players[0].mirror_mount.is_some();
        let pos = s.players[0].player.pos;
        if pos.distance(b.last_pos) >= 1e-3 {
            b.still_since = Instant::now();
        }
        b.last_pos = pos;
        if b.since.elapsed() > Duration::from_secs(90) {
            self.say_error("ride", "Boarding did not finish.");
            release(s);
            return Phase::Ready;
        }
        match b.stage {
            Stage::WaitStill => {
                if !seated {
                    b.stage = Stage::Prepare { waited: 0 };
                } else if b.still_since.elapsed() > Duration::from_millis(1500) {
                    b.stage = Stage::GetOff { pressed: false };
                }
            }
            Stage::GetOff { pressed } => {
                // The player's own binding for Jump, as their key would press it: a cart is left by a jump, at home
                // and joined alike (`riding::steer`), and the Gate's arrival cart holds its rider until one.
                let action = crate::keybindings::Action::Jump;
                let crate::keybindings::Binding::Key(key) = s.input.bindings().binding_for(action) else {
                    self.say_error("ride", "Jump is bound to a mouse button here; the tool presses keys only.");
                    return Phase::Ready;
                };
                s.input.cursor_captured = true;
                if seated {
                    if !pressed {
                        s.input.key_pressed(key);
                        b.stage = Stage::GetOff { pressed: true };
                    }
                } else {
                    s.input.key_released(key);
                    b.stage = Stage::Prepare { waited: 0 };
                }
            }
            Stage::Prepare { waited } if b.joined && waited < PREPARE_WAIT_FRAMES && s.remote_mobs.parked_cart_at(b.start).is_none() => {
                b.stage = Stage::Prepare { waited: waited + 1 };
            }
            Stage::Prepare { .. } => match self.prepare(s, &b) {
                Ok(()) => b.stage = Stage::Click { held_frames: 0 },
                Err(why) => {
                    self.say_error("ride", &why);
                    release(s);
                    return Phase::Ready;
                }
            },
            Stage::Click { held_frames } => {
                aim(s, &b);
                s.input.cursor_captured = true;
                if held_frames == 0 {
                    s.players[0].place_cooldown = 0;
                    s.input.right_held = true;
                } else if s.players[0].place_cooldown > 0 || held_frames > 120 {
                    // A click arm took it (it sets the cooldown), or nothing did: let go either way.
                    s.input.right_held = false;
                    b.stage = Stage::WaitSeat { since: Instant::now() };
                }
                if let Stage::Click { held_frames } = &mut b.stage {
                    *held_frames += 1;
                }
            }
            Stage::WaitSeat { since } => {
                aim(s, &b);
                if seated {
                    self.emit("boarded", json!({ "keystone": cell(b.keystone), "cell": cell(b.start), "joined": b.joined }));
                    let from = s.joined_host.as_ref().map(|h| h.persona);
                    return Phase::Riding { since: Instant::now(), from, left: false };
                }
                if since.elapsed() > Duration::from_secs(3) {
                    b.tries += 1;
                    if b.tries >= BOARD_TRIES {
                        release(s);
                        self.say_error("ride", "The cart at the run-up's start never took the rider.");
                        return Phase::Ready;
                    }
                    b.stage = Stage::Prepare { waited: 0 };
                }
            }
        }
        Phase::Board(b)
    }

    /// The cart, the body and the hand, ready for the click. At home (the rider's own world): a parked cart is
    /// put at the start if none stands there, and the body is set down beside it. Joined: both must already be
    /// so (the arrival cart stopped there, by the lamp, and the rider got off beside it).
    fn prepare(&mut self, s: &mut crate::GameState, b: &Board) -> Result<(), String> {
        let target = target_of(b.start);
        if b.joined {
            if s.remote_mobs.parked_cart_at(b.start).is_none() {
                return Err("No parked cart stands at the run-up's start.".into());
            }
            if s.players[0].player.eye_pos().distance(target) > 4.0 {
                return Err("The rider stands too far from the cart at the run-up's start.".into());
            }
        } else {
            let parked = s.ecs.query::<&crate::cart::CartData>().iter().any(|(_, c)| c.cell == b.start && c.speed <= 0.0);
            let far = s.players[0].player.eye_pos().distance(target) > 3.0;
            if !self.opts.fixture && (!parked || far) {
                // Without --fixture the world is left as it is: the cart and the rider must already be there.
                return Err(if parked {
                    "The rider is not beside the cart at the run-up's start (--fixture sets it down there).".into()
                } else {
                    "No parked cart stands at the run-up's start (--fixture puts one there).".into()
                });
            }
            if !parked {
                if crate::cart::cart_here(&s.ecs, b.start) {
                    return Err("A cart is still rolling at the run-up's start.".into());
                }
                crate::cart::spawn_cart(&mut s.ecs, b.start);
                self.emit("setup", json!({ "what": "cart_placed", "cell": cell(b.start) }));
            }
            if far {
                let stand = stand_cell(&s.world, b).ok_or("There is nowhere to stand beside the run-up's start.")?;
                let p = &mut s.players[0].player;
                p.pos = Vec3::new(stand.0 as f32 + 0.5, stand.1 as f32, stand.2 as f32 + 0.5);
                p.velocity = Vec3::ZERO;
                p.fall_distance = 0.0;
                self.emit("setup", json!({ "what": "stood_beside_run_up", "cell": cell(stand) }));
            }
        }
        let seat = &mut s.players[0];
        if seat.held_for_use(crate::hands::Hand::Main).is_some() {
            let empty = (0..9).find(|&i| seat.inventory.hotbar_slot(i).is_none()).ok_or("The rider needs an empty hotbar slot to board.")?;
            seat.hotbar_slot = empty;
        }
        Ok(())
    }

    fn riding(&mut self, s: &mut crate::GameState, since: Instant, from: Option<Persona>, mut left: bool) -> Phase {
        // A ride on asks first ("Ride on to <name>?"): the rider answers Ride on once the prompt takes a press.
        if s.far_ride_ask.open().is_some_and(|p| p.shown.elapsed() >= crate::gate_travel::FAR_RIDE_ARM) {
            self.emit("ride_on_asked", json!({}));
            s.answer_far_ride(Some(crate::gate_travel_ui::FarRidePress::RideOn));
        }
        let connected_to = if self.seen.connected() { s.joined_host.as_ref().map(|h| h.persona) } else { None };
        let playing = matches!(s.mode, GameMode::Playing);
        left |= match from {
            None => s.remote_client.is_some() || !playing,
            Some(h) => connected_to != Some(h),
        };
        if matches!(s.crossing, Some(crate::gate_travel::Crossing::Closed { .. })) {
            return Phase::Ready;
        }
        let home = self.home().unwrap_or_default();
        let arrived = playing && self.seen.connected() && self.seen.landed();
        let at_home = playing && s.remote_client.is_none() && s.world_name == home;
        if left && (arrived || at_home) {
            return Phase::Ready;
        }
        if left && self.seen.unconfirmed() {
            self.say_error("ride", "Arrived in the far world, but not in an arrival cart on a told arch.");
            return Phase::Ready;
        }
        if since.elapsed() > RIDE_DEADLINE || (!left && since.elapsed() > Duration::from_secs(60)) {
            self.say_error("ride", if left { "The ride left but never landed." } else { "The ride went nowhere." });
            return Phase::Ready;
        }
        Phase::Riding { since, from, left }
    }

    fn visiting(&mut self, s: &mut crate::GameState, since: Instant, queued: bool, joined: Option<Instant>) -> Phase {
        if !queued {
            if !matches!(s.mode, GameMode::Menu(_)) {
                return Phase::Visiting { since, queued, joined };
            }
            let link = self.opts.invite.clone().unwrap_or_default();
            s.graphics.controls_card_seen = true;
            s.pending_menu_action = Some((crate::menu::MenuAction::JoinByInvite(link), web_time::Instant::now()));
            return Phase::Visiting { since: Instant::now(), queued: true, joined };
        }
        if let Some(at) = joined {
            if at.elapsed() > Duration::from_secs(5) {
                use crate::world_exit::{ExitTo, SaveChoice};
                let host = s.joined_host.as_ref().map(|h| npub(&h.persona));
                s.leave_world(SaveChoice::Save, ExitTo::Lobby);
                self.emit("visited", json!({ "host": host }));
                return Phase::Leaving { code: 0 };
            }
            return Phase::Visiting { since, queued, joined };
        }
        if self.seen.connected() && matches!(s.mode, GameMode::Playing) {
            return Phase::Visiting { since, queued, joined: Some(Instant::now()) };
        }
        let idle = matches!(s.mode, GameMode::Menu(_)) && s.pending_menu_action.is_none() && s.online_join.is_none() && s.online_prep.is_none();
        if (idle && since.elapsed() > Duration::from_secs(5)) || since.elapsed() > START_DEADLINE {
            let text = lobby_notice(s).unwrap_or_else(|| "The visit did not land.".into());
            return self.fatal("visit", &text, 3);
        }
        Phase::Visiting { since, queued, joined }
    }
}

/// Let go of every key and button the driver may hold.
fn release(s: &mut crate::GameState) {
    s.input.right_held = false;
    for action in [crate::keybindings::Action::Sneak, crate::keybindings::Action::Jump] {
        if let crate::keybindings::Binding::Key(key) = s.input.bindings().binding_for(action) {
            s.input.key_released(key);
        }
    }
}

/// Where the click aims: just above the floor of the run-up's start cell, on its rail.
fn target_of(start: Cell) -> Vec3 {
    Vec3::new(start.0 as f32 + 0.5, start.1 as f32 + 0.05, start.2 as f32 + 0.5)
}

/// Turn seat 0's camera to the cart's cell, as a player turns the mouse. Standing right over it: face the arch
/// and look down.
fn aim(s: &mut crate::GameState, b: &Board) {
    let d = target_of(b.start) - s.players[0].player.eye_pos();
    let cam = &mut s.players[0].camera;
    if Vec3::new(d.x, 0.0, d.z).length() < 0.3 {
        cam.yaw = (-(b.toward.0 as f32)).atan2(-(b.toward.1 as f32));
        cam.pitch = -80f32.to_radians();
    } else {
        let d = d.normalize();
        cam.yaw = (-d.x).atan2(-d.z);
        cam.pitch = d.y.asin().clamp(-89f32.to_radians(), 89f32.to_radians());
    }
}

/// A cell beside the run-up's start where a body can stand (air for feet and head, solid below): the next cell
/// out along the line, then either side of the start.
fn stand_cell(world: &crate::world::World, b: &Board) -> Option<Cell> {
    let (s, (tx, tz)) = (b.start, b.toward);
    let out = (-tx, -tz);
    let across = (tz, tx);
    let candidates = [
        (s.0 + out.0, s.1, s.2 + out.1),
        (s.0 + across.0, s.1, s.2 + across.1),
        (s.0 - across.0, s.1, s.2 - across.1),
        (s.0 + out.0 + across.0, s.1, s.2 + out.1 + across.1),
        (s.0 + out.0 - across.0, s.1, s.2 + out.1 - across.1),
    ];
    let solid = |c: Cell| crate::plan_wash::blocks().is_solid(world.get_block(c.0, c.1, c.2));
    let air = |c: Cell| world.get_block(c.0, c.1, c.2) == crate::block::AIR;
    candidates.into_iter().find(|&c| air(c) && air((c.0, c.1 + 1, c.2)) && solid((c.0, c.1 - 1, c.2)))
}

/// The own world's lamp for the arch (`GameState::host_lamp`, the departure check): green, red or dark with
/// the engine's line, or off.
fn lamp_of(s: &crate::GameState, keystone: Cell) -> (&'static str, Option<&'static str>) {
    match s.host_lamp(keystone) {
        Ok(_) => ("green", None),
        Err(crate::gate_travel::Refused::Red(why)) => ("red", Some(why)),
        Err(crate::gate_travel::Refused::Dark(why)) => ("dark", Some(why)),
        Err(crate::gate_travel::Refused::Off) => ("off", None),
    }
}

fn lobby_notice(s: &crate::GameState) -> Option<String> {
    match &s.mode {
        GameMode::Menu(m) => m.notice.clone(),
        _ => None,
    }
}

fn mode_name(m: &GameMode) -> &'static str {
    match m {
        GameMode::Menu(_) => "lobby",
        GameMode::Playing => "playing",
        GameMode::Loading(_) => "loading",
        GameMode::Splash(_) => "splash",
        _ => "other",
    }
}

/// What a refused line means (the setter's refusal has no player-facing line of its own).
fn refusal_text(r: gates::LineRefusal) -> &'static str {
    match r {
        gates::LineRefusal::NoGateHere => "This world keeps no lines (a joined world, or a --no-lend host).",
        gates::LineRefusal::NotAnArch => "The cell holds no Gate Arch.",
        gates::LineRefusal::NotTheHost => "Only the host's own seat sets a line.",
        gates::LineRefusal::NotAContact => "The line may name only one of this machine's current Kin or Kith contacts (approved by the household, not blocked).",
    }
}

/// Lay out an arch whose keystone is 3 above `buffer` (a fixture, the same layout `test_integration::gate_join`
/// builds): a stone platform, 17 cells of track ending under the keystone, a post each side, the Gate Arch and
/// the Signal Lamp beside the run-up's first cell. The line is set afterwards by the setter, never here.
pub(crate) fn build_arch(w: &mut crate::world::World, (x, y, z): Cell) -> Cell {
    use crate::block::{AIR, GATE_ARCH, SIGNAL_LAMP, STONE};
    for dz in -18..=2 {
        for dx in -2..=2 {
            w.set_block(x + dx, y - 1, z + dz, STONE);
            for dy in 0..=5 {
                w.set_block(x + dx, y + dy, z + dz, AIR);
            }
        }
    }
    for dz in -16..=0 {
        w.set_block(x, y, z + dz, crate::rail::TRACK);
    }
    for dy in 0..=3 {
        w.set_block(x - 1, y + dy, z, STONE);
        w.set_block(x + 1, y + dy, z, STONE);
    }
    w.set_block(x, y + 3, z, GATE_ARCH);
    w.set_block(x + 1, y, z - 16, SIGNAL_LAMP);
    (x, y + 3, z)
}
