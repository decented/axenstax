//! The scripted rider: test tooling that runs the Gate between worlds on real machines over a real network,
//! with no person at the keyboard (operator note: `docs/testing/scripted-rider.md`).
//!
//! **Not part of the player build.** The module is compiled only with the `scripted-rider` cargo feature (off
//! by default; the `axenstax-rider` binary requires it) and for the engine's own unit tests. `cargo build
//! --release`, the packagers and trunk never compile it, and `check.sh` greps the engine binary for
//! [`MARKER`]. Native only.
//!
//! **The real game, headless.** Each role is one `GameState` (`new_headless_routed`: the full client, its
//! world, ticks, networking and UI logic, every surface paint skipped) pumped by `update_and_render` at about
//! 60 frames a second, exactly as the window's event loop pumps it. The world is opened and hosted through the
//! lobby's own actions (`MenuAction::LoadWorld`, `MenuAction::HostWorldOnline`, `MenuAction::JoinByInvite`), the
//! line is set through the arch window's one setter (`gates_host::set_line_here`, as the host's seat), a cart
//! is boarded by the real right-click arms (aimed camera, empty hand), and every crossing is the game's own
//! (`gate_travel_game`: the departure check, the saving leave, the contact join with `via_gate`, packet 84, the
//! ride on and the way home). The machine's own signed-in persona and its restored session sign every join;
//! nothing here signs in, adds a contact, admits anyone or skips a check. The only stand-ins are for
//! positioning in the rider's OWN world (see `drive.rs`): a fixture arch (`--build-arch`), a parked cart at
//! the run-up's start, and the body set beside it, as a player would walk there.
//!
//! **Interface.** Events go to stdout as JSON lines (`events.rs`), and nothing else does: the process's own
//! stdout is moved to stderr first, so a stray print can never corrupt the log. Commands come from stdin or a
//! file (`--commands`), one per line, plain (`set_line npub1...`) or JSON (`{"cmd":"ride"}`).
#![cfg_attr(not(feature = "scripted-rider"), allow(dead_code))]

mod drive;
mod events;
#[cfg(test)]
mod tests;

pub(crate) use drive::Driver;
#[cfg(test)]
pub(crate) use events::npub as events_npub;

use std::io::Write as _;
use std::sync::mpsc;
use std::time::{Duration, Instant};

/// The tool's marker, in its `started` event. `check.sh` fails when an engine binary built without the feature
/// contains it.
pub const MARKER: &str = "axenstax-scripted-rider-v1";

/// What this process plays.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Role {
    /// Host a world online by contact (machines B and C).
    Host,
    /// Ride from this machine's own world (machine A).
    Ride,
    /// Join a host once by its invite link, then leave (teaches this machine the host's runtime key).
    Visit,
}

impl Role {
    pub(crate) fn name(self) -> &'static str {
        match self {
            Role::Host => "host",
            Role::Ride => "ride",
            Role::Visit => "visit",
        }
    }
}

/// The command line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Opts {
    pub role: Role,
    /// The world's folder name (host and ride).
    pub world: Option<String>,
    /// Make the world when there is none (a fresh world, the lobby's defaults).
    pub create: bool,
    /// The rider's own world is a test fixture: an arch is laid out when it has none, a parked cart is put at
    /// the run-up's start, and the body is set down beside it. Without it nothing in the world is changed.
    pub fixture: bool,
    /// The arch to use, by its keystone.
    pub arch: Option<(i32, i32, i32)>,
    /// Set the arch's line to this persona at start (through the arch window's setter).
    pub line: Option<[u8; 32]>,
    /// Print the online host's invite link as an `invite` event.
    pub print_invite: bool,
    /// The invite link a `visit` joins by.
    pub invite: Option<String>,
    /// Read commands from this file (appended lines) instead of stdin.
    pub commands: Option<std::path::PathBuf>,
    /// How long to wait for the signed-in persona at start.
    pub signin_timeout: Duration,
}

pub(crate) const USAGE: &str = "usage:
  axenstax-rider host  --world NAME [--create] [--fixture] [--arch X,Y,Z] [--line NPUB] [--print-invite] [--commands FILE]
  axenstax-rider ride  --world NAME [--create] [--fixture] [--arch X,Y,Z] [--line NPUB] [--commands FILE]
  axenstax-rider visit --invite LINK
  common: [--signin-timeout SECS] (default 180)
commands (stdin or --commands FILE, one per line): ride | set_line NPUB | clear_line | go_back | status | quit";

impl Opts {
    pub(crate) fn parse(args: &[String]) -> Result<Opts, String> {
        let mut it = args.iter();
        let role = match it.next().map(String::as_str) {
            Some("host") => Role::Host,
            Some("ride") => Role::Ride,
            Some("visit") => Role::Visit,
            Some(other) => return Err(format!("unknown role {other:?}")),
            None => return Err("no role given".into()),
        };
        let mut o = Opts {
            role,
            world: None,
            create: false,
            fixture: false,
            arch: None,
            line: None,
            print_invite: false,
            invite: None,
            commands: None,
            signin_timeout: Duration::from_secs(180),
        };
        while let Some(flag) = it.next() {
            let mut value = || it.next().cloned().ok_or_else(|| format!("{flag} needs a value"));
            match flag.as_str() {
                "--world" => o.world = Some(value()?),
                "--create" => o.create = true,
                "--fixture" => o.fixture = true,
                "--arch" => o.arch = Some(parse_cell(&value()?)?),
                "--line" => o.line = Some(events::parse_persona(&value()?)?),
                "--print-invite" => o.print_invite = true,
                "--invite" => o.invite = Some(value()?),
                "--commands" => o.commands = Some(value()?.into()),
                "--signin-timeout" => {
                    let secs: u64 = value()?.parse().map_err(|_| "--signin-timeout takes whole seconds".to_string())?;
                    o.signin_timeout = Duration::from_secs(secs);
                }
                other => return Err(format!("unknown flag {other:?}")),
            }
        }
        match o.role {
            Role::Host | Role::Ride if o.world.is_none() => Err(format!("{} needs --world NAME", o.role.name())),
            Role::Host | Role::Ride if !o.world.as_deref().is_some_and(plain_folder_name) => {
                Err("--world takes a world's folder name: 1 to 32 letters, digits, '-' or '_', not starting with '_' or '-'".into())
            }
            Role::Visit if o.invite.is_none() => Err("visit needs --invite LINK".into()),
            _ => Ok(o),
        }
    }
}

/// A world folder name as the lobby makes them (`save::sanitize_folder_name`): never a path.
fn plain_folder_name(name: &str) -> bool {
    (1..=32).contains(&name.len())
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        && !name.starts_with(['-', '_'])
}

fn parse_cell(s: &str) -> Result<(i32, i32, i32), String> {
    let parts: Vec<i32> = s.split(',').map(|p| p.trim().parse::<i32>()).collect::<Result<_, _>>().map_err(|_| format!("bad cell {s:?}"))?;
    match parts[..] {
        [x, y, z] => Ok((x, y, z)),
        _ => Err(format!("bad cell {s:?} (want X,Y,Z)")),
    }
}

/// One command.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Command {
    /// Board the cart at the arch's run-up and ride it through (rider).
    Ride,
    /// Set the arch's line to this persona (host, or the rider at home).
    SetLine([u8; 32]),
    /// Clear the arch's line.
    ClearLine,
    /// After a crossing that closed: the Travelling screen's Go back (rider).
    GoBack,
    /// Print a `status` event.
    Status,
    /// Save, leave and exit.
    Quit,
}

/// One line of input as a command: `verb [arg]`, or `{"cmd": verb, "to": arg}`.
pub(crate) fn parse_command(line: &str) -> Result<Command, String> {
    let line = line.trim();
    let (verb, arg) = if line.starts_with('{') {
        let v: serde_json::Value = serde_json::from_str(line).map_err(|e| format!("bad JSON: {e}"))?;
        let verb = v.get("cmd").and_then(|c| c.as_str()).ok_or("a JSON command needs \"cmd\"")?.to_string();
        let arg = v.get("to").and_then(|c| c.as_str()).map(str::to_string);
        (verb, arg)
    } else {
        let mut words = line.split_whitespace();
        (words.next().unwrap_or_default().to_string(), words.next().map(str::to_string))
    };
    match (verb.as_str(), arg) {
        ("ride", None) => Ok(Command::Ride),
        ("set_line", Some(to)) => Ok(Command::SetLine(events::parse_persona(&to)?)),
        ("set_line", None) => Err("set_line needs a persona (npub or hex)".into()),
        ("clear_line", None) => Ok(Command::ClearLine),
        ("go_back", None) => Ok(Command::GoBack),
        ("status", None) => Ok(Command::Status),
        ("quit", None) => Ok(Command::Quit),
        (verb, _) => Err(format!("unknown command {verb:?}")),
    }
}

/// Lines from stdin, or appended to `path`, on a thread. Ends of input are not commands: a closed stdin (a
/// background run) leaves the tool running.
fn spawn_commands(path: Option<std::path::PathBuf>) -> mpsc::Receiver<String> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        use std::io::BufRead as _;
        match path {
            None => {
                for line in std::io::stdin().lock().lines() {
                    let Ok(line) = line else { break };
                    if tx.send(line).is_err() {
                        break;
                    }
                }
            }
            Some(path) => {
                // Tail the file: what is already there when the tool starts is skipped (an old run's commands).
                let mut read = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
                let mut partial = String::new();
                loop {
                    std::thread::sleep(Duration::from_millis(200));
                    let Ok(bytes) = std::fs::read(&path) else { continue };
                    if (bytes.len() as u64) < read {
                        read = 0; // truncated: start again
                    }
                    partial.push_str(&String::from_utf8_lossy(&bytes[read as usize..]));
                    read = bytes.len() as u64;
                    while let Some(n) = partial.find('\n') {
                        let line: String = partial.drain(..=n).collect();
                        if tx.send(line).is_err() {
                            return;
                        }
                    }
                }
            }
        }
    });
    rx
}

/// Where events go: the process's real stdout, which nothing else may write to any more (unix: fd 1 is moved
/// to stderr, so a stray print cannot corrupt the log).
fn event_sink() -> Box<dyn std::io::Write> {
    let _ = std::io::stdout().flush();
    #[cfg(unix)]
    {
        use std::os::fd::FromRawFd as _;
        // SAFETY: plain descriptor calls on this process's own fds 1 and 2. `dup(1)` returns a fresh fd we own
        // (checked), handed to one `File`; `dup2(2, 1)` points fd 1 at stderr for everything else.
        unsafe {
            let fd = libc::dup(1);
            if fd >= 0 && libc::dup2(2, 1) >= 0 {
                return Box::new(std::fs::File::from_raw_fd(fd));
            }
        }
    }
    Box::new(std::io::stdout())
}

/// The `axenstax-rider` binary.
pub fn main() -> i32 {
    let mut out = event_sink();
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("warn")).target(env_logger::Target::Stderr).init();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let opts = match Opts::parse(&args) {
        Ok(o) => o,
        Err(why) => {
            eprintln!("axenstax-rider: {why}\n{USAGE}");
            return 2;
        }
    };
    // The game's own boot, as `run()` does it for an interactive start: the data root, the world services,
    // then the player's identity (the cached sign-in, the persona's stores, the contacts sync).
    crate::data_dir::init();
    crate::native_world_services();
    crate::native_identity_services();
    let commands = spawn_commands(opts.commands.clone());
    let mut state = pollster::block_on(crate::GameState::new_headless_routed(1280, 720, crate::local_routing::LocalRouting::Standalone));
    state.standing_deeds = crate::launch_standing_deeds(&[], std::env::var("AXENSTAX_STANDING_DEEDS").ok().as_deref()).unwrap_or(2);
    let mut driver = Driver::new(opts);
    const FRAME: Duration = Duration::from_millis(16);
    loop {
        let started = Instant::now();
        state.update_and_render();
        while let Ok(line) = commands.try_recv() {
            if line.trim().is_empty() {
                continue;
            }
            match parse_command(&line) {
                Ok(cmd) => driver.command(cmd, &mut state),
                Err(why) => driver.say_error("command", &why),
            }
        }
        driver.after_frame(&mut state);
        for event in driver.drain() {
            let _ = writeln!(out, "{event}");
        }
        let _ = out.flush();
        if let Some(code) = driver.exit_code() {
            // The game's own close: this game's `Once` grants end with it, as the window's exit does.
            crate::admin::end_once_grants();
            return code;
        }
        if let Some(rest) = FRAME.checked_sub(started.elapsed()) {
            std::thread::sleep(rest);
        }
    }
}
