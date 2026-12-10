//! The event log: what the game did, read off its own state after each frame, as JSON lines.
//!
//! Every event is one JSON object on one line: `"event"` (its name), `"t"` (seconds since the tool started)
//! and its fields. Personas are npubs; cells are `[x, y, z]`. The names and fields are listed in
//! `docs/testing/scripted-rider.md`. Text the engine showed a player (a toast, the lobby notice, a crossing's
//! reason, a refused connection) is passed on word for word.

use std::collections::{BTreeMap, BTreeSet};
use std::time::Instant;

use serde_json::{json, Value};

use crate::gates::{Cell, Lamp, Persona};

/// One event: `{"event": name, "t": secs, ...fields}`.
pub(crate) fn event(started: Instant, name: &str, fields: Value) -> Value {
    let mut map = serde_json::Map::new();
    map.insert("event".into(), json!(name));
    map.insert("t".into(), json!((started.elapsed().as_secs_f64() * 10.0).round() / 10.0));
    if let Value::Object(f) = fields {
        map.extend(f);
    }
    Value::Object(map)
}

/// A persona as an npub (`None`, printed as null, for bytes that are no key).
pub(crate) fn npub(pk: &Persona) -> Option<String> {
    use nostr::ToBech32 as _;
    nostr::PublicKey::from_slice(pk).ok().and_then(|k| k.to_bech32().ok())
}

/// A persona from an npub or 64 hex characters.
pub(crate) fn parse_persona(s: &str) -> Result<Persona, String> {
    let s = s.trim();
    let key = if s.starts_with("npub1") {
        use nostr::FromBech32 as _;
        nostr::PublicKey::from_bech32(s).map_err(|e| format!("bad npub: {e}"))?
    } else {
        nostr::PublicKey::from_hex(s).map_err(|e| format!("not an npub or hex key: {e}"))?
    };
    Ok(key.to_bytes())
}

pub(crate) fn cell(c: Cell) -> Value {
    json!([c.0, c.1, c.2])
}

pub(crate) fn lamp_name(l: Lamp) -> &'static str {
    match l {
        Lamp::Dark => "dark",
        Lamp::Lit => "lit",
        Lamp::LitForYou => "lit_for_you",
    }
}

/// The signed-in persona, if one is published.
pub(crate) fn owner() -> Option<Persona> {
    crate::GameState::owner_persona_bytes()
}

/// Who a tag names, among this machine's contacts and the persona signed in (the same match the lamp makes).
fn dest_of(salt: &[u8; 32], tag: &[u8; 32], candidates: &[Persona]) -> Option<String> {
    crate::gates_wire::match_tag(salt, tag, candidates.iter()).and_then(|p| npub(&p))
}

/// What the observer last saw, so it reports changes only.
#[derive(Default)]
pub(crate) struct Observer {
    toast: Option<String>,
    notice: Option<String>,
    crossing: Option<String>,
    /// The host this client is connected to, once Connected.
    connected_to: Option<Persona>,
    /// When this client first played the connected world.
    playing_since: Option<Instant>,
    failed: Option<String>,
    landed: bool,
    /// The arch this client last landed under (this connection).
    landed_at: Option<Cell>,
    /// In the far world for a while without a landing (this connection).
    unconfirmed: bool,
    told: BTreeMap<Cell, (Lamp, Option<String>)>,
    entered: Option<(Cell, u8, [u8; 32])>,
    own_entered: bool,
    /// Has this client been joined to a far host since it was last home?
    away: bool,
    roster: BTreeSet<Persona>,
    candidates: Vec<Persona>,
}

impl Observer {
    /// Read the game after a frame; push an event for each change. `home` is the rider's own world.
    pub(crate) fn observe(&mut self, s: &crate::GameState, home: Option<&str>, started: Instant, out: &mut Vec<Value>) {
        let ev = |name: &str, fields: Value| event(started, name, fields);
        let toast = s.toast.as_ref().map(|t| t.0.clone());
        if toast != self.toast {
            if let Some(text) = &toast {
                out.push(ev("toast", json!({ "text": text })));
            }
            self.toast = toast;
        }
        let notice = match &s.mode {
            crate::GameMode::Menu(m) => m.notice.clone(),
            _ => None,
        };
        if notice != self.notice {
            if let Some(text) = &notice {
                out.push(ev("notice", json!({ "text": text })));
            }
            self.notice = notice;
        }
        self.observe_crossing(s, &ev, out);
        self.observe_own_ride(s, &ev, out);
        self.observe_connection(s, &ev, out);
        self.observe_home(s, home, &ev, out);
        self.observe_roster(s, &ev, out);
    }

    fn observe_crossing(&mut self, s: &crate::GameState, ev: &impl Fn(&str, Value) -> Value, out: &mut Vec<Value>) {
        use crate::gate_travel::Crossing;
        let key = s.crossing.as_ref().map(|c| format!("{c:?}"));
        if key == self.crossing {
            return;
        }
        match &s.crossing {
            Some(Crossing::Underway { to, said }) => {
                out.push(ev("crossing", json!({ "state": "underway", "to": to, "said": said })));
            }
            Some(Crossing::Closed { why }) => out.push(ev(
                "error",
                json!({ "what": "crossing", "text": crate::gate_travel::LINE_CLOSED, "why": why }),
            )),
            None => {}
        }
        self.crossing = key;
    }

    /// The rider's own seat rode its own world's working arch: the trigger the next frame acts on.
    fn observe_own_ride(&mut self, s: &crate::GameState, ev: &impl Fn(&str, Value) -> Value, out: &mut Vec<Value>) {
        let Some(crate::gates::GateTrigger::Own { keystone }) = s.gate_trigger else {
            self.own_entered = false;
            return;
        };
        if self.own_entered {
            return;
        }
        self.own_entered = true;
        let dest = s.world.gates.line_at(keystone).map(|l| npub(&l.destination));
        let (lamp, text) = match s.host_lamp(keystone) {
            Ok(_) => ("green", None),
            Err(crate::gate_travel::Refused::Red(why)) => ("red", Some(why)),
            Err(crate::gate_travel::Refused::Dark(why)) => ("dark", Some(why)),
            Err(crate::gate_travel::Refused::Off) => ("off", None),
        };
        out.push(ev("gate_entered", json!({ "own": true, "keystone": cell(keystone), "lamp": lamp, "text": text, "dest": dest })));
    }

    fn observe_connection(&mut self, s: &crate::GameState, ev: &impl Fn(&str, Value) -> Value, out: &mut Vec<Value>) {
        use crate::remote_client::ConnectionState;
        let client = s.remote_client.as_ref();
        let failed = client.and_then(|c| match &c.state {
            ConnectionState::Failed(why) => Some(why.clone()),
            _ => None,
        });
        if failed != self.failed {
            if let Some(why) = &failed {
                out.push(ev("error", json!({ "what": "connection", "text": why })));
            }
            self.failed = failed;
        }
        let connected = client.is_some_and(|c| matches!(c.state, ConnectionState::Connected { .. }));
        let host = s.joined_host.as_ref().map(|h| h.persona);
        let now = if connected { host.or(Some([0; 32])) } else { None };
        if now != self.connected_to {
            if let Some(gone) = self.connected_to.filter(|p| *p != [0; 32]) {
                out.push(ev("left", json!({ "host": npub(&gone) })));
            }
            self.told.clear();
            self.entered = None;
            self.landed = false;
            self.landed_at = None;
            self.unconfirmed = false;
            self.playing_since = None;
            if let Some(p) = now {
                self.away = true;
                self.candidates = crate::contacts::load_local_book().iter().map(|c| c.pubkey).chain(owner()).collect();
                out.push(ev("joined", json!({ "host": (p != [0; 32]).then(|| npub(&p)), "world": s.world_name })));
            }
            self.connected_to = now;
        }
        let Some(client) = client.filter(|_| connected) else { return };
        // Packet 83, per arch: its lamp for this client and who its line runs to, as far as this machine knows.
        let gates = client.remote_gates();
        let salt = gates.salt();
        let told: BTreeMap<Cell, (Lamp, Option<String>)> = gates
            .lit()
            .map(|(k, lamp)| (k, (lamp, gates.tag_at(k).and_then(|(salt, tag)| dest_of(&salt, &tag, &self.candidates)))))
            .collect();
        for (k, now) in &told {
            if self.told.get(k) != Some(now) {
                out.push(ev("gate_state", json!({ "keystone": cell(*k), "lamp": lamp_name(now.0), "dest": now.1 })));
                if now.0 == Lamp::LitForYou {
                    out.push(ev("home_line_offered", json!({ "keystone": cell(*k) })));
                }
            }
        }
        for k in self.told.keys().filter(|k| !told.contains_key(k)) {
            out.push(ev("gate_state", json!({ "keystone": cell(*k), "lamp": "dark", "dest": null })));
        }
        self.told = told;
        // Packet 84, as received and not yet acted on (the next frame acts on it).
        match client.gate_entered_for_test() {
            Some(p) => {
                let key = (p.keystone(), p.lamp, p.dest_tag);
                if self.entered != Some(key) {
                    let dest = (p.dest_tag != [0; 32]).then(|| dest_of(&salt, &p.dest_tag, &self.candidates)).flatten();
                    out.push(ev(
                        "gate_entered",
                        json!({
                            "own": false,
                            "keystone": cell(p.keystone()),
                            "lamp": lamp_name(p.lamp()),
                            "dest_tag": hex::encode(p.dest_tag),
                            "dest": dest,
                        }),
                    ));
                    self.entered = Some(key);
                }
            }
            None => self.entered = None,
        }
        // Landed: seated in a cart on the run-up of an arch this client was told of.
        if !self.landed && matches!(s.mode, crate::GameMode::Playing) {
            let playing_since = *self.playing_since.get_or_insert_with(Instant::now);
            let seat = &s.players[0];
            let at = seat.player.pos;
            // Seated, the body rides a little above the track: the run-up cell is the one at the track's level.
            let on = self.told.keys().find_map(|k| {
                let layout = crate::gates::layout_of(&s.world, *k)?;
                let c = (at.x.floor() as i32, layout.buffer.1, at.z.floor() as i32);
                let level = (at.y - layout.buffer.1 as f32).abs() < 1.5;
                (level && (layout.run_up_index(c).is_some() || layout.buffer == c)).then_some((*k, c))
            });
            if let (Some((k, c)), Some(_)) = (on, seat.mirror_mount) {
                self.landed = true;
                self.landed_at = Some(k);
                out.push(ev("landed", json!({ "host": host.map(|p| npub(&p)), "keystone": cell(k), "cell": cell(c), "in_arrival_cart": true })));
            } else if !self.unconfirmed && playing_since.elapsed() > std::time::Duration::from_secs(15) {
                // In the far world, but never seen seated on a told arch's run-up (an arrival stood on the buffer,
                // or a plain join). Reported, and never taken as a landing: the next ride needs one.
                self.unconfirmed = true;
                let c = (at.x.floor() as i32, at.y.floor() as i32, at.z.floor() as i32);
                out.push(ev("arrived_unconfirmed", json!({ "host": host.map(|p| npub(&p)), "cell": cell(c) })));
            }
        }
    }

    /// The way home: this client was away, and is now playing its own world again, locally.
    fn observe_home(&mut self, s: &crate::GameState, home: Option<&str>, ev: &impl Fn(&str, Value) -> Value, out: &mut Vec<Value>) {
        let Some(home) = home else { return };
        let local = matches!(s.mode, crate::GameMode::Playing) && s.remote_client.is_none() && s.hosted_server.is_none();
        if self.away && local && s.world_name == home {
            self.away = false;
            out.push(ev("crossed_home", json!({ "world": home, "in_cart": s.players[0].riding.is_some() })));
        }
    }

    /// A host's joiners, by persona (never a name: a handle is the joiner's own).
    fn observe_roster(&mut self, s: &crate::GameState, ev: &impl Fn(&str, Value) -> Value, out: &mut Vec<Value>) {
        let now: BTreeSet<Persona> =
            s.hosted_server.as_ref().map(|h| h.remote_personas().into_iter().map(|(pk, _)| pk).collect()).unwrap_or_default();
        for pk in now.difference(&self.roster) {
            out.push(ev("joiner_arrived", json!({ "npub": npub(pk) })));
        }
        for pk in self.roster.difference(&now) {
            out.push(ev("joiner_left", json!({ "npub": npub(pk) })));
        }
        self.roster = now;
    }

    /// The keystone this client landed under (this connection): where its next ride boards.
    pub(crate) fn far_arch(&self) -> Option<Cell> {
        self.landed_at
    }

    /// In the far world without a confirmed landing (this connection).
    pub(crate) fn unconfirmed(&self) -> bool {
        self.unconfirmed
    }

    /// Whether this client has landed in its arrival cart (this connection).
    pub(crate) fn landed(&self) -> bool {
        self.landed
    }

    /// Whether this client is connected to a far host now.
    pub(crate) fn connected(&self) -> bool {
        self.connected_to.is_some()
    }
}
