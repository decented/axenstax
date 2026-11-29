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
            home_world,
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
    let persona = here.persona().ok_or(Refused::Red(crate::online_prep::NOT_SIGNED_IN))?;
    join_rules::crossing_verdict(destination, here).map_err(Refused::Red)?;
    let blocked = match blocks {
        SignetBlocks::Known(list) => list.contains(destination),
        SignetBlocks::Unreadable => true,
    };
    if blocked {
        return Err(Refused::Red(join_rules::HOST_NOT_A_FRIEND));
    }
    let row = crate::contacts::find(book, destination).ok_or(Refused::Red(join_rules::HOST_NOT_A_FRIEND))?;
    let host_runtime = row.runtime_pubkey.ok_or(Refused::Red(NO_KEY_YET))?;
    let display_name = row.display_name.clone().filter(|n| !n.trim().is_empty()).unwrap_or_else(|| {
        nostr::PublicKey::from_slice(destination)
            .ok()
            .and_then(|pk| nostr::ToBech32::to_bech32(&pk).ok())
            .map_or_else(String::new, |npub| crate::friends_ui::short_npub(&npub))
    });
    Ok(Departure { destination: *destination, host_runtime, display_name, persona, generation: here.generation() })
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
    /// The home world's folder.
    pub home_world: String,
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
        if same_rider && joined_host == Some(self.far_host) && home_exists(&self.home_world) {
            Ok(&self.home_world)
        } else {
            Err(IN_YOUR_LIST)
        }
    }

    /// D8 — whether the Transit is kept: only while the persona that rode out is still signed in under the same
    /// sign-in (a sign-out, a persona switch or a new pairing clears it).
    pub fn survives(&self, signed_in: Option<Persona>, generation: u64) -> bool {
        signed_in == Some(self.persona) && generation == self.sign_in_generation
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
