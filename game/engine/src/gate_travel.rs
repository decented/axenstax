//! Tier 3 S12a (J3b-1: D1, D2, D8, D9, D10) — riding a line out of the host's own world, and home again.
//!
//! **Out** (a `gates::GateTrigger::Own`, at the frame boundary, `GameState::act_on_gate_trigger`): the host's
//! seat rode its world's working arch. [`departure`] is the one check, asked when the lamp is drawn (D10: local
//! eligibility to ATTEMPT, never reachability) and again at departure: the layout (D11), a world that has not
//! moved (D9), nobody to leave behind (D10: remote connections and extra screen seats, two separate checks), the
//! signed-in persona, [`join_rules::crossing_verdict`] (D1) and the runtime key read from the CURRENT contact
//! row (D2). The world is then left with a save that must land (D9: `leave_world` returning true after a real
//! save); only then is the [`Transit`] kept and the contact join started with `via_gate` (D1, D6).
//!
//! **Home** (a `gates::GateTrigger::Far`: the far host's server told this joined client it rode the arch whose
//! line names it): [`Transit::way_home`] says whether the visit is the crossing this Transit made (same persona
//! and sign-in, the verified host the one the line named, the home save still there); the home world is then
//! reopened LOCALLY (D8, O-3 reversed: no listener, no invite). No match: [`IN_YOUR_LIST`], nothing happens.
//!
//! **On** (Tier 3 S12d, a `GateTrigger::Far` at an arch that does not name this joined client): the far host's
//! line runs on to someone else. [`joiner_departure`] reads the arch's tag (packet 83) against this player's own
//! book: a Kin/Kith contact with a runtime key that the tag was made for, and [`join_rules::crossing_verdict`].
//! The joined world is left by the ordinary leave, and the contact join goes to that contact `via_gate`, saying
//! which host's world it came from (`JoinRequestPacket::arriving_from`). Its Transit has no home world (none
//! was left) and names the host it came from; no home line is written. Coming back is the same rule the other
//! way: a ride on the far arch whose line names the host it came from.
//!
//! A Transit is consumed by the way home and cleared by a persona switch or any sign-in change
//! ([`Transit::survives`]), by any join that is not this crossing, and by a cancel.
#![cfg(not(target_arch = "wasm32"))]

use crate::contacts::{Contact, SignetBlocks};
use crate::gates::Persona;
use crate::join_rules::{self, Here};

/// D2 — the line's contact row holds no runtime key yet.
pub const NO_KEY_YET: &str = "Visit them once by invite first, then the line opens.";
/// D10 — remote players are connected to the departing host's world.
pub const HOSTING_OTHERS: &str = "You're hosting. Others are here.";
/// D10 — more than one seat plays at this screen.
pub const SCREEN_GUESTS: &str = "Your guests on this screen would be left behind.";
/// D9 — the world was handed over (a retired handover source).
pub const WORLD_MOVED: &str = "This world has moved.";
/// D11 — the arch is not laid out to carry its line.
pub const NEEDS_RUN_UP: &str = "The line needs 16 straight track up to the arch, ending under it.";
/// D4 — a lined arch that is not the world's working arch.
pub const ONE_LINE: &str = "One line runs from here. A Station lets a place hold more.";
/// D9 — a crossing that did not reach the far world (shown in the world list, with Go back: J3b-2).
pub const LINE_CLOSED: &str = "The line closed. Your world is saved.";
/// D8 — a ride through a far arch that is not this player's way home.
pub const IN_YOUR_LIST: &str = "Your world is in your world list.";
/// S12d — a joiner's crossing that did not reach the far world (no world of its own was left: no Go back).
pub const LINE_CLOSED_JOINED: &str = "The line closed.";
/// S12d — a joiner at a line that runs to nobody in its own book (Kin or Kith), or one told no tag.
pub const NOBODY_DOWN_THE_LINE: &str = "You don't know anyone down this line.";

/// What the departing host's own machine knows about the world and the arch, read at the question.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HostSide {
    /// The live world is the player's own, saved here (`WorldKind::Local`, not joined): a world D9 can save.
    pub own_world: bool,
    /// The arch is laid out to carry a line (`gates::layout_valid`).
    pub layout_valid: bool,
    /// The arch is the world's working arch (`gates::working_arch`).
    pub working: bool,
    /// The world is a retired handover source (`GameState::source_handover_retired`).
    pub moved: bool,
    /// Remote connections live in the hosted world (`HostedServer::remote_connections()`, which leaves out
    /// the host's own screen seats; none when not hosting).
    pub remote_connections: usize,
    /// Screen seats playing here (`GameState::players.len()`).
    pub screen_seats: usize,
}

/// Why the host may not ride the line now, and how its lamp shows that.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    /// No Gate in this world (not the player's own saved world): the lamp is dark and says nothing.
    Off,
    /// The lamp is dark, with this line (D4, D11).
    Dark(&'static str),
    /// The lamp is red, with this line (D1, D2, D9, D10).
    Red(&'static str),
}

/// Everything a ride out needs, read before the world is left (leaving tears the world, the server and the
/// online host down).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Departure {
    /// The persona the line names: the contact join's chosen host, compared with the verified host at `Ready`.
    pub destination: Persona,
    /// Its runtime key, from the current contact row (D2).
    pub host_runtime: [u8; 32],
    /// What the player calls them (their own book's pet name, drawn only here), else their npub.
    pub display_name: String,
    /// The persona riding, and the sign-in generation the check was asked under.
    pub persona: Persona,
    pub generation: u64,
}

impl Departure {
    /// The [`Transit`] a successful saving leave of `home_world` keeps.
    pub fn transit(&self, home_world: String) -> Transit {
        Transit {
            persona: self.persona,
            sign_in_generation: self.generation,
            far_host: self.destination,
            home_world: Some(home_world),
            came_from: None,
        }
    }

    /// S12d — the [`Transit`] a joiner riding on out of the world of host `came_from` keeps: no home world.
    pub fn joiner_transit(&self, came_from: Persona) -> Transit {
        Transit {
            persona: self.persona,
            sign_in_generation: self.generation,
            far_host: self.destination,
            home_world: None,
            came_from: Some(came_from),
        }
    }

    /// The contact join this departure starts (D1: the checked contact join, `invite: None`, `via_gate`).
    pub fn intent(&self) -> crate::online_prep::OnlineIntent {
        crate::online_prep::OnlineIntent::Join {
            host_runtime: self.host_runtime,
            chosen_host: self.destination,
            bearer: None,
            invite: None,
            display_name: self.display_name.clone(),
            relays: Vec::new(),
            via_gate: true,
        }
    }
}

/// D1, D2, D9, D10, D11 — whether the host's seat may ride the line to `destination` from this world now. The
/// one check, for the lamp (a) and at departure (b). `here` is this machine now; `book` and `blocks` the
/// signed-in persona's book and Signet blocks (unreadable blocks refuse: fail closed).
pub fn departure(
    side: &HostSide,
    destination: &Persona,
    here: &Here,
    book: &[Contact],
    blocks: &SignetBlocks,
) -> Result<Departure, Refused> {
    if !side.own_world {
        return Err(Refused::Off);
    }
    if !side.layout_valid {
        return Err(Refused::Dark(NEEDS_RUN_UP));
    }
    if !side.working {
        return Err(Refused::Dark(ONE_LINE));
    }
    if side.moved {
        return Err(Refused::Red(WORLD_MOVED));
    }
    if side.remote_connections > 0 {
        return Err(Refused::Red(HOSTING_OTHERS));
    }
    if side.screen_seats > 1 {
        return Err(Refused::Red(SCREEN_GUESTS));
    }
    to_contact(destination, here, book, blocks).map_err(Refused::Red)
}

/// The checks a ride to `destination` makes on this machine, host and joiner alike: signed in,
/// [`join_rules::crossing_verdict`], Signet's blocks, the contact row and its runtime key (D1, D2).
fn to_contact(destination: &Persona, here: &Here, book: &[Contact], blocks: &SignetBlocks) -> Result<Departure, &'static str> {
    let persona = here.persona().ok_or(crate::online_prep::NOT_SIGNED_IN)?;
    join_rules::crossing_verdict(destination, here)?;
    join_rules::signet_lets_through(blocks, destination)?;
    let row = crate::contacts::find(book, destination).ok_or(join_rules::HOST_NOT_A_FRIEND)?;
    let host_runtime = row.runtime_pubkey.ok_or(NO_KEY_YET)?;
    let display_name = row.display_name.clone().filter(|n| !n.trim().is_empty()).unwrap_or_else(|| {
        nostr::PublicKey::from_slice(destination)
            .ok()
            .and_then(|pk| nostr::ToBech32::to_bech32(&pk).ok())
            .map_or_else(String::new, |npub| crate::friends_ui::short_npub(&npub))
    });
    Ok(Departure { destination: *destination, host_runtime, display_name, persona, generation: here.generation() })
}

/// S12d — whether a joined client may ride on through the far arch whose line it was told as `tag` under the
/// connection's `salt` (packet 83; `None`: no tag told). The line must run to a Kin or Kith row of this
/// player's own `book` ([`crate::gates_wire::match_tag`] over those rows only: a persona this client does not
/// already hold is never found), and the ride to it pass the host's own checks ([`to_contact`]). The one
/// check, for the joiner's lamp and at the ride.
pub fn joiner_departure(
    told: Option<([u8; 32], [u8; 32])>,
    here: &Here,
    book: &[Contact],
    blocks: &SignetBlocks,
) -> Result<Departure, &'static str> {
    let (salt, tag) = told.ok_or(NOBODY_DOWN_THE_LINE)?;
    let rows = book.iter().filter(|c| crate::online_admission::admits_play(c.tier)).map(|c| &c.pubkey);
    let destination = crate::gates_wire::match_tag(&salt, &tag, rows).ok_or(NOBODY_DOWN_THE_LINE)?;
    to_contact(&destination, here, book, blocks)
}

/// S12d fix round 1 — what a joined client does with a ride the far server told it of (packet 84).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FarRide {
    /// The line names this client (D8): its way home.
    Home,
    /// A line that does not name it: ride on, when the tag matches a contact of its own (`joiner_departure`).
    On(Option<([u8; 32], [u8; 32])>),
    /// No line at the ride: nothing.
    Nothing,
}

/// S12d fix round 1 — the dispatch for a ride, from the lamp and tag packet 84 carried (judged by the authority
/// at the ride), never from the client's last packet 83, which may be a beat old.
pub fn far_ride(lamp: crate::gates::Lamp, told: Option<([u8; 32], [u8; 32])>) -> FarRide {
    match lamp {
        crate::gates::Lamp::LitForYou => FarRide::Home,
        crate::gates::Lamp::Lit => FarRide::On(told),
        crate::gates::Lamp::Dark => FarRide::Nothing,
    }
}

/// How recently (in the host's game ticks, 20 a second: 5 s) this joined client's seat must have been seen
/// riding a cart for a ride the far host tells of (packet 84) to be believed: the authority ends the ride at the
/// park in the tick the cart enters the buffer, so the seat may already be off the cart when the packet is read.
/// The final security review, L5: counted in the ticks of the updates that carried the sighting and the ride,
/// never the time they were read, so a frame hitch or a slow link does not drop an honest ride.
pub const FAR_RIDE_WINDOW_TICKS: u64 = 5 * 20;
/// How close (in blocks, to the centre of the arch's buffer cell) that cart must have been.
pub const FAR_RIDE_REACH: f32 = 4.0;

/// 2026-12 security review — a joined client's first filter on packet 84. A far host's word that this client
/// rode one of its arches is believed only when this client saw it happen: seat 0 rode a cart (the server's
/// mount, mirrored) within [`FAR_RIDE_WINDOW_TICKS`], at most [`FAR_RIDE_REACH`] from the arch's buffer, and the arch
/// at that keystone was told in packet 83 with the tag the ride carries. All of that is the host's own word,
/// so it is a filter and not the guard: a ride on never leaves without the player's press
/// ([`FarRideAsk`], fix round 2, R1-M3), so a host learns nothing from a guessed tag. A ride not believed is
/// dropped and spends nothing (R1-L3): a near miss (a line edited between packets 83 and 84, a skipped update,
/// a frame hitch) no longer ends Gate travel for the connection. Lives and dies with the connection's client.
#[derive(Debug, Default)]
pub struct FarRideWatch {
    /// Where seat 0's cart was last reported, and the host tick of the update that said so.
    seen_cart: Option<(glam::Vec3, u64)>,
}

impl FarRideWatch {
    /// Seat 0 rides a cart the authority put at `at` in the update of host tick `tick`.
    pub fn saw_cart(&mut self, at: glam::Vec3, tick: u64) {
        self.seen_cart = Some((at, tick));
    }

    /// Whether to act on a packet 84 for `keystone` carrying `tag`, `told` being what packet 83 said of the
    /// arch there ([`crate::gates_wire::RemoteGates::tag_at`]), and `tick` the host tick of the last update read
    /// before it.
    pub fn believe(
        &self,
        keystone: crate::gates::Cell,
        tag: [u8; 32],
        told: Option<([u8; 32], [u8; 32])>,
        tick: u64,
    ) -> bool {
        let (bx, by, bz) = crate::gates::buffer_of(keystone);
        let buffer = glam::Vec3::new(bx as f32 + 0.5, by as f32 + 0.5, bz as f32 + 0.5);
        let rode = self.seen_cart.is_some_and(|(at, seen)| {
            tick.saturating_sub(seen) <= FAR_RIDE_WINDOW_TICKS && at.distance(buffer) <= FAR_RIDE_REACH
        });
        rode && told.is_some_and(|(_, t)| t == tag)
    }
}

/// Fix round 2 (R1-M3) — how long a "Ride on to <name>?" prompt stays up unanswered.
pub const FAR_RIDE_PROMPT_FOR: std::time::Duration = std::time::Duration::from_secs(20);
/// How long the prompt is up before its buttons take a press (a click meant for the world is not an answer).
pub const FAR_RIDE_ARM: std::time::Duration = std::time::Duration::from_millis(750);
/// After a prompt at an arch is left unanswered, or Ride on was pressed (and the ride did not leave), how long
/// before another is shown for that arch.
pub const FAR_RIDE_QUIET: std::time::Duration = std::time::Duration::from_secs(60);
/// After Stay, how long before another is shown for that arch (the final security review, L5: a player who
/// changes their mind rides again soon).
pub const FAR_RIDE_QUIET_AFTER_STAY: std::time::Duration = std::time::Duration::from_secs(10);
/// The toast for a ride told during the quiet time (no prompt is shown).
pub const RIDE_AGAIN_SOON: &str = "Ride again in a moment.";
/// The prompt's title.
pub const FAR_RIDE_TITLE: &str = "The railway";
/// Its buttons.
pub const RIDE_ON: &str = "Ride on";
pub const STAY: &str = "Stay";

/// The prompt's line for `name` (the player's own name for the contact, or a short npub).
pub fn ride_on_line(name: &str) -> String {
    format!("Ride on to {}?", crate::display_text::sanitise_line(name))
}

/// A ride on the far host told of (packet 84) whose line runs to a contact of this player's own: shown as
/// "Ride on to <name>?", and nothing leaves until the player presses Ride on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FarRidePrompt {
    /// The arch the ride was told at (its keystone): the quiet time after the prompt is for this arch.
    pub keystone: crate::gates::Cell,
    /// The salt and tag the ride carried, checked again at the press.
    pub told: Option<([u8; 32], [u8; 32])>,
    /// The contact the line runs to.
    pub destination: Persona,
    /// The verified host this client was joined to when the ride was told: the prompt goes if that changes.
    pub came_from: Persona,
    /// What the prompt calls the destination.
    pub name: String,
    pub shown: web_time::Instant,
}

/// Fix round 2 (R1-M3, R1-L3) — the joined client's one "Ride on to <name>?" prompt. At most one is up at a
/// time; once it is answered, or left for [`FAR_RIDE_PROMPT_FOR`], no other is shown at that arch for a quiet
/// time ([`FAR_RIDE_QUIET`], [`FAR_RIDE_QUIET_AFTER_STAY`] after Stay), so a host cannot keep a player busy with
/// prompts there. The final security review, L5: the quiet time is the arch's (that host's arch at that cell), not
/// every arch's.
#[derive(Debug, Default)]
pub struct FarRideAsk {
    open: Option<FarRidePrompt>,
    /// The arch the last prompt was for (the host that told it, and its keystone), and until when no other is
    /// shown there.
    quiet: Option<(crate::gates::Persona, crate::gates::Cell, web_time::Instant)>,
}

/// Why no prompt would be shown now ([`FarRideAsk::waits`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FarRideWait {
    /// A prompt is up.
    Open,
    /// The quiet time after the last prompt at this arch has not run out.
    Quiet,
}

impl FarRideAsk {
    /// Whether a prompt for a ride told by `host` at its arch `keystone` would be refused at `now`, and why
    /// (`None`: it would be shown). Asked before anything is read for the ride (the final security review, R3-L4).
    pub fn waits(&self, host: crate::gates::Persona, keystone: crate::gates::Cell, now: web_time::Instant) -> Option<FarRideWait> {
        if self.open.is_some() {
            Some(FarRideWait::Open)
        } else if self.quiet.is_some_and(|(h, arch, until)| h == host && arch == keystone && now < until) {
            Some(FarRideWait::Quiet)
        } else {
            None
        }
    }

    /// Show `prompt`, unless one is up or the quiet time after the last at its arch has not run out. Whether it
    /// is shown.
    pub fn offer(&mut self, prompt: FarRidePrompt) -> bool {
        if self.waits(prompt.came_from, prompt.keystone, prompt.shown).is_some() {
            return false;
        }
        self.open = Some(prompt);
        true
    }

    /// The prompt up now, if any.
    pub fn open(&self) -> Option<&FarRidePrompt> {
        self.open.as_ref()
    }

    /// Once a frame: a prompt left unanswered for [`FAR_RIDE_PROMPT_FOR`] goes (and the quiet time starts), and
    /// so does one for a host this client is no longer joined to (no quiet time: that ride is gone).
    pub fn tick(&mut self, joined: Option<Persona>, now: web_time::Instant) {
        let Some(p) = self.open.as_ref() else { return };
        if joined != Some(p.came_from) {
            self.open = None;
        } else if now.saturating_duration_since(p.shown) >= FAR_RIDE_PROMPT_FOR {
            self.close(now + FAR_RIDE_QUIET);
        }
    }

    /// Stay: the prompt goes and the (short) quiet time starts.
    pub fn stay(&mut self, now: web_time::Instant) {
        self.close(now + FAR_RIDE_QUIET_AFTER_STAY);
    }

    /// Ride on: the prompt, taken (the quiet time starts too, should the ride not leave).
    pub fn take(&mut self, now: web_time::Instant) -> Option<FarRidePrompt> {
        let p = self.open.take();
        if let Some(p) = &p {
            self.quiet = Some((p.came_from, p.keystone, now + FAR_RIDE_QUIET));
        }
        p
    }

    fn close(&mut self, until: web_time::Instant) {
        if let Some(p) = self.open.take() {
            self.quiet = Some((p.came_from, p.keystone, until));
        }
    }
}

/// D2, D10, spec B §5.3 (J4) — how the departing host's own Signal Lamp shows the [`departure`] check: green
/// when the host may attempt the ride, red with a refusal (the line runs but the host may not leave now), and
/// dark (nothing drawn) when the arch carries no line here (invalid layout, not the working arch, the Gate off).
pub fn lamp_look(check: &Result<Departure, Refused>) -> Option<crate::gate_lamp::Look> {
    match check {
        Ok(_) => Some(crate::gate_lamp::Look::Green),
        Err(Refused::Red(_)) => Some(crate::gate_lamp::Look::Red),
        Err(Refused::Dark(_) | Refused::Off) => None,
    }
}

/// D8 — kept in memory after a successful saving leave through a line, until the way home consumes it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Transit {
    /// The persona that rode out, and the sign-in generation it rode under.
    pub persona: Persona,
    pub sign_in_generation: u64,
    /// The persona the line named: the host a way home must be joined to.
    pub far_host: Persona,
    /// The home world's folder. S12d: `None` for a joiner riding on (it left no world of its own).
    pub home_world: Option<String>,
    /// S12d — the host whose world a joiner rode on out of (`JoinRequestPacket::arriving_from`); `None` for a
    /// host riding out of its own world.
    pub came_from: Option<Persona>,
}

impl Transit {
    /// D8 — whether a ride through a far arch is this Transit's way home: the same persona signed in under the
    /// same sign-in, joined to the verified host the line named, and the home save still there (a missing one is
    /// never created fresh). `Ok` is the home world's folder to reopen locally; `Err` is [`IN_YOUR_LIST`].
    pub fn way_home(
        &self,
        signed_in: Option<Persona>,
        generation: u64,
        joined_host: Option<Persona>,
        home_exists: impl FnOnce(&str) -> bool,
    ) -> Result<&str, &'static str> {
        let same_rider = signed_in == Some(self.persona) && generation == self.sign_in_generation;
        match self.home_world.as_deref() {
            Some(home) if same_rider && joined_host == Some(self.far_host) && home_exists(home) => Ok(home),
            _ => Err(IN_YOUR_LIST),
        }
    }

    /// D8 — whether the Transit is kept: only while the persona that rode out is still signed in under the same
    /// sign-in (a sign-out, a persona switch or a new pairing clears it).
    pub fn survives(&self, signed_in: Option<Persona>, generation: u64) -> bool {
        signed_in == Some(self.persona) && generation == self.sign_in_generation
    }

    /// S12d fix round 1 — whether the crossing's successful landing ends this Transit: a joiner's (no home world)
    /// has nothing to go back to and writes no home line, so it goes once it has arrived, and the way home is
    /// read from the disk again (a saved home line is never hidden behind it).
    pub fn ends_on_arrival(&self) -> bool {
        self.home_world.is_none()
    }

    /// S12d fix round 1 — whether this Transit in memory is a way home at all (it left a world of its own).
    /// One that is not never stands in for a home line on the disk.
    pub fn leads_home(&self) -> bool {
        self.home_world.is_some()
    }

    /// S12c fix round 1, S12d fix round 1 — whether `kept` (the row the last ride out wrote, in the file at
    /// `path_now`, the crossing persona's file now) is THIS crossing's: the same far host, the same home world
    /// and the same file. A joiner's Transit (no home world) owns no row, so a Close spends nothing.
    pub fn owns_row(&self, kept: &crate::home_lines::Kept, path_now: Option<&std::path::Path>) -> bool {
        kept.far == self.far_host
            && self.home_world.as_deref() == Some(kept.line.world.as_str())
            && path_now == Some(kept.path.as_path())
    }

    /// D8, D9 — whether a join landing now keeps the Transit: only the crossing it made (a `via_gate` join that
    /// CALLED the host the line named, `named`, whoever answered: a crossing refused at `Ready` because somebody
    /// else answered still offers Go back). Any other join is an unrelated visit and clears it.
    pub fn kept_by_landing(&self, via_gate: bool, named: Option<Persona>) -> bool {
        via_gate && named == Some(self.far_host)
    }
}

/// D9 (J3b-2) — what the Travelling screen shows while a Transit stands in the lobby.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Crossing {
    /// The crossing's preparation or join is in flight (to the far host the line names, by its pet name here).
    Underway { to: String, said: Option<String> },
    /// It did not reach the far world (refused, unanswered, or cancelled): [`LINE_CLOSED`], with why when
    /// something said why, and Go back.
    Closed { why: Option<String> },
}

impl Crossing {
    /// The crossing has failed or been stopped: what was last said for it (if anything) is the reason shown.
    pub fn closed(&self) -> Crossing {
        match self {
            Crossing::Underway { said, .. } => Crossing::Closed { why: said.clone() },
            closed @ Crossing::Closed { .. } => closed.clone(),
        }
    }

    /// Note why the crossing is failing (the line a toast or the lobby notice would carry), while under way.
    pub fn say(&mut self, why: &str) {
        if let Crossing::Underway { said, .. } = self
            && why != LINE_CLOSED
        {
            *said = Some(why.to_string());
        }
    }
}

#[cfg(test)]
mod far_ride_ask_tests {
    use super::*;
    use std::time::Duration;

    const ARCH: crate::gates::Cell = (10, 67, -4);
    const HOST: crate::gates::Persona = [4; 32];

    fn prompt(shown: web_time::Instant) -> FarRidePrompt {
        prompt_at(ARCH, shown)
    }

    fn prompt_at(keystone: crate::gates::Cell, shown: web_time::Instant) -> FarRidePrompt {
        FarRidePrompt { keystone, told: Some(([1; 32], [2; 32])), destination: [3; 32], came_from: [4; 32], name: "Bo\nb".into(), shown }
    }

    /// Fix round 2 (R1-M3): one prompt at a time; after a Stay, an unanswered prompt or a press, none at that
    /// arch for the quiet time; a prompt for a host this client has left goes at once. The final security review,
    /// L5: the quiet time after a Stay is short, and another arch is not kept quiet.
    #[test]
    fn one_prompt_at_a_time_and_a_quiet_minute_after() {
        let t0 = web_time::Instant::now();
        let mut ask = FarRideAsk::default();
        assert!(ask.offer(prompt(t0)));
        assert_eq!(ask.waits(HOST, ARCH, t0), Some(FarRideWait::Open));
        assert!(!ask.offer(prompt(t0 + Duration::from_secs(1))), "one is up");
        ask.stay(t0 + Duration::from_secs(2));
        assert!(ask.open().is_none());
        assert_eq!(ask.waits(HOST, ARCH, t0 + Duration::from_secs(5)), Some(FarRideWait::Quiet), "quiet after a Stay");
        assert!(!ask.offer(prompt(t0 + Duration::from_secs(5))), "quiet after a Stay");
        assert_eq!(ask.waits(HOST, (0, 64, 0), t0 + Duration::from_secs(5)), None, "another arch is not kept quiet");
        assert_eq!(ask.waits([9; 32], ARCH, t0 + Duration::from_secs(5)), None, "nor another host's arch at that cell");
        assert!(ask.offer(prompt(t0 + Duration::from_secs(2) + FAR_RIDE_QUIET_AFTER_STAY)), "ten seconds after a Stay");

        // Left unanswered: gone after FAR_RIDE_PROMPT_FOR, then quiet.
        let t1 = t0 + Duration::from_secs(200);
        let mut ask = FarRideAsk::default();
        assert!(ask.offer(prompt(t1)));
        ask.tick(Some([4; 32]), t1 + FAR_RIDE_PROMPT_FOR - Duration::from_secs(1));
        assert!(ask.open().is_some(), "still up");
        ask.tick(Some([4; 32]), t1 + FAR_RIDE_PROMPT_FOR);
        assert!(ask.open().is_none(), "ignored: gone");
        assert!(!ask.offer(prompt(t1 + FAR_RIDE_PROMPT_FOR + Duration::from_secs(10))), "quiet after an ignored prompt");

        // Another host: the prompt goes, with no quiet time (that ride is gone, not answered).
        let mut ask = FarRideAsk::default();
        assert!(ask.offer(prompt(t1)));
        ask.tick(Some([9; 32]), t1);
        assert!(ask.open().is_none());
        assert!(ask.offer(prompt(t1 + Duration::from_secs(1))));

        // Ride on takes it once, and the quiet time starts.
        assert_eq!(ask.take(t1 + Duration::from_secs(2)).map(|p| p.destination), Some([3; 32]));
        assert!(ask.take(t1 + Duration::from_secs(2)).is_none());
        assert!(!ask.offer(prompt(t1 + Duration::from_secs(3))));
        assert!(!ask.offer(prompt(t1 + Duration::from_secs(2) + FAR_RIDE_QUIET_AFTER_STAY)), "a press keeps the long quiet");
        assert!(ask.offer(prompt_at((0, 64, 0), t1 + Duration::from_secs(3))), "but only at its arch");
    }

    /// The final security review, L5: the prompt answers seat 0's controller (A rides on, B stays) once armed.
    #[test]
    fn a_controller_answers_the_prompt() {
        use crate::gate_travel_ui::{far_ride_pad_press as press, FarRidePress};
        assert_eq!(press(None, true), None, "no controller");
        assert_eq!(press(Some((true, false)), false), None, "not armed yet");
        assert_eq!(press(Some((true, false)), true), Some(FarRidePress::RideOn));
        assert_eq!(press(Some((false, true)), true), Some(FarRidePress::Stay));
        assert_eq!(press(Some((true, true)), true), Some(FarRidePress::Stay), "B wins");
        assert_eq!(press(Some((false, false)), true), None);
    }

    #[test]
    fn the_prompt_names_the_contact_on_one_line() {
        assert_eq!(ride_on_line("Bob"), "Ride on to Bob?");
        assert!(!ride_on_line("Bo\nb").contains('\n'));
    }

    /// R1-L3: a ride not believed spends nothing, so the next real one is believed.
    #[test]
    fn a_miss_does_not_spend_the_watch() {
        let keystone = (10, 67, -4);
        let (bx, by, bz) = crate::gates::buffer_of(keystone);
        let at = glam::Vec3::new(bx as f32 + 0.5, by as f32, bz as f32 + 0.5);
        let seen = 1_000;
        let told = Some(([1; 32], [2; 32]));
        let mut watch = FarRideWatch::default();
        assert!(!watch.believe(keystone, [2; 32], told, seen), "never seen on a cart");
        watch.saw_cart(at, seen);
        assert!(!watch.believe(keystone, [7; 32], told, seen), "a tag the arch was not told with");
        assert!(watch.believe(keystone, [2; 32], told, seen), "the real ride after two misses");
        // The final security review, L5: the window is the host's ticks, 5 s of them, however late it is read.
        assert!(watch.believe(keystone, [2; 32], told, seen + FAR_RIDE_WINDOW_TICKS), "five seconds of the host's ticks");
        assert!(!watch.believe(keystone, [2; 32], told, seen + FAR_RIDE_WINDOW_TICKS + 1), "too late");
        assert!(watch.believe(keystone, [2; 32], told, seen - 3), "a ride told before a later sighting");
    }
}
