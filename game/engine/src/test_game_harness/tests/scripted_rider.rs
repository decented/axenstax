//! The scripted rider (`crate::scripted_rider`, feature `scripted-rider`) driving the real GameState, against
//! in-process far hosts: the run the three machines make, with the network edges stood in for as
//! `gate_crossing.rs` stands them in (a finished preparation, the fake relay hub, the rider's local key for the
//! bunker, and a channel transport bound to the far server for the rendezvous and the QUIC race).
//!
//! What the driver does here is what it does on a machine: it boards each cart with the real right-click (the
//! far server seats it by `InteractKind::Mount`, from the cart the arrival left parked at the run-up's start),
//! and reports the game's own events. The host's driver hosts through the lobby's own Host online, sets lines
//! through the arch window's setter, and reports who joined.
//!
//! Process-wide state (the signed-in owner, the household files): run one at a time (`--test-threads=1`).
use super::gate_crossing::{
    at_home, clear_household, far_host, finish, finished_prep, onward_host, rider_keys, sign_in_and_attest, step, BoundClient, Home, CROSSING_DEADLINE, ONWARD,
};
use super::*;
use crate::comms::Tier;
use crate::hosted_server::HostedServer;
use crate::scripted_rider::{events_npub, Command, Driver, Opts};
use crate::sim_lend::OwnedSimParts;
use crate::test_integration::gate_join::{contact, persona_of, push, set_line, OTHER, RIDER};
use nostr::Keys;
use serde_json::Value;
use std::time::{Duration, Instant};

/// The driver and every event it has printed; `seen` is how far a wait has read.
struct Run {
    d: Driver,
    events: Vec<Value>,
    seen: usize,
}

impl Run {
    fn new(args: &[&str]) -> Run {
        let args: Vec<String> = args.iter().map(|a| a.to_string()).collect();
        Run { d: Driver::new(Opts::parse(&args).expect("good options")), events: Vec::new(), seen: 0 }
    }

    fn after(&mut self, state: &mut crate::GameState) {
        self.d.after_frame(state);
        self.events.extend(self.d.drain());
    }

    fn command(&mut self, cmd: Command, state: &mut crate::GameState) {
        self.d.command(cmd, state);
        self.events.extend(self.d.drain());
    }

    /// The first event named `name` printed since the last wait matched one, that `pred` takes.
    fn take(&mut self, name: &str, pred: &impl Fn(&Value) -> bool) -> Option<Value> {
        let i = self.events[self.seen..].iter().position(|e| e["event"] == name && pred(e))?;
        self.seen += i + 1;
        Some(self.events[self.seen - 1].clone())
    }

    fn errors(&self) -> Vec<&Value> {
        self.events.iter().filter(|e| e["event"] == "error").collect()
    }
}

/// One step of the rider's machine (and the far host it is joined to), then the driver.
fn pump(h: &mut Home, far: Option<(&mut HostedServer, &mut OwnedSimParts)>, run: &mut Run) {
    step(h, far);
    run.after(&mut h.hg.state);
}

/// Steps until the driver prints `name` (with `pred`), or [`CROSSING_DEADLINE`].
fn until_event(h: &mut Home, mut far: Option<(&mut HostedServer, &mut OwnedSimParts)>, run: &mut Run, name: &str, pred: impl Fn(&Value) -> bool) -> Value {
    let deadline = Instant::now() + CROSSING_DEADLINE;
    loop {
        if let Some(e) = run.take(name, &pred) {
            return e;
        }
        assert!(Instant::now() < deadline, "no {name} event; the log: {:#?}", run.events);
        pump(h, far.as_mut().map(|(hs, host)| (&mut **hs, &mut **host)), run);
        std::thread::sleep(Duration::from_millis(2));
    }
}

/// The call the ride makes, answered by the far server `hs` (named `far`) over a channel bound with `binding`,
/// as `gate_crossing::arrive_at` answers it.
fn answer(h: &mut Home, run: &mut Run, hs: &mut HostedServer, binding: u8, far: (&str, [u8; 32])) {
    let deadline = Instant::now() + CROSSING_DEADLINE;
    while h.hg.state.online_join.is_none() {
        assert!(Instant::now() < deadline, "the ride never called; the log: {:#?}", run.events);
        pump(h, None, run);
        std::thread::sleep(Duration::from_millis(2));
    }
    h.hg.state.test_join_keys = Some(rider_keys());
    let transport = BoundClient { inner: hs.attach_test_remote_with_binding(Some([binding; 32])), binding: [binding; 32] };
    let (join, _) = h.hg.state.online_join.as_mut().unwrap();
    assert!(join.via_gate(), "the call is a Gate crossing");
    join.answered_for_test(far.0, persona_of(far.1), Box::new(transport));
}

/// The network edges of the next crossing, stood in for (a finished preparation, the fake relay).
fn stand_in(h: &mut Home, hub: &crate::rendezvous::relay_client::FakeRelayHub) {
    h.hg.state.test_prep = Some(Ok(finished_prep()));
    h.hg.state.test_relay = Some(Box::new(hub.client()));
}

fn is(who: [u8; 32]) -> impl Fn(&Value) -> bool {
    move |e: &Value| e["host"] == Value::from(events_npub(&persona_of(who)))
}

/// The three-world run (`gate_crossing::game_harness_a_joiner_rides_on_across_three_worlds`) with every ride
/// boarded by the driver and every step read from its log: home ready with the lamp green; the ride out of A
/// (the own trigger, the lamp green, the line to B); joined to B and landed in B's arrival cart; B's line
/// retargeted to C, told by tag; the ride through B's arch (packet 84: lit, to C) and on to C; landed in C;
/// back through C's arch to B; B's line naming the rider again (the way home offered); and home to A.
#[test]
#[ignore = "needs a GPU adapter holding the block atlas"]
fn game_harness_the_scripted_rider_rides_a_to_b_to_c_and_home() {
    let mut h = at_home("rider-three");
    let mirror = crate::contacts::current_mirror_path().expect("a contacts mirror");
    crate::contacts::save_mirror(&mirror, &[contact(OTHER, Tier::Kin), contact(ONWARD, Tier::Kin)]).expect("write the mirror");
    let hub = crate::rendezvous::relay_client::FakeRelayHub::new();
    let (mut hs, mut host, b_keystone) = far_host("rider-three-b");
    let b_book = [contact(RIDER, Tier::Kin), contact(ONWARD, Tier::Kin)];
    push(&mut hs, &b_book, crate::test_integration::gate_join::known());
    let (mut cs, mut chost, _c_keystone) = onward_host("rider-three-c");
    let home = h.home.clone();
    let mut run = Run::new(&["ride", "--world", &home, "--fixture"]);
    let npub = |who| Value::from(events_npub(&persona_of(who)));

    // Ready at home: signed in as the rider, the arch found with its line to B, the lamp green.
    let ready = until_event(&mut h, None, &mut run, "home_ready", |_| true);
    assert_eq!((ready["lamp"].as_str(), ready["world"].as_str()), (Some("green"), Some(home.as_str())), "{ready}");
    assert!(run.events.iter().any(|e| e["event"] == "signed_in" && e["npub"] == npub(RIDER)), "{:#?}", run.events);
    assert!(run.events.iter().any(|e| e["event"] == "arch" && e["line_to"] == npub(OTHER)), "{:#?}", run.events);

    // 1. Out of A to B.
    stand_in(&mut h, &hub);
    run.command(Command::Ride, &mut h.hg.state);
    let boarded = until_event(&mut h, None, &mut run, "boarded", |_| true);
    assert_eq!(boarded["joined"], false);
    let out = until_event(&mut h, None, &mut run, "gate_entered", |_| true);
    assert_eq!((out["own"].as_bool(), out["lamp"].as_str(), &out["dest"]), (Some(true), Some("green"), &npub(OTHER)), "{out}");
    answer(&mut h, &mut run, &mut hs, 0x41, ("Far world", OTHER));
    until_event(&mut h, Some((&mut hs, &mut host)), &mut run, "joined", is(OTHER));
    let landed = until_event(&mut h, Some((&mut hs, &mut host)), &mut run, "landed", is(OTHER));
    assert_eq!(landed["in_arrival_cart"], true, "{landed}");
    while !run.d.is_ready() {
        pump(&mut h, Some((&mut hs, &mut host)), &mut run);
    }

    // 2. B's line to C, told by tag; the ride through B's arch, on to C.
    set_line(&mut host.world, b_keystone, ONWARD, &b_book);
    until_event(&mut h, Some((&mut hs, &mut host)), &mut run, "gate_state", |e| e["dest"] == npub(ONWARD) && e["lamp"] == "lit");
    stand_in(&mut h, &hub);
    run.command(Command::Ride, &mut h.hg.state);
    let boarded = until_event(&mut h, Some((&mut hs, &mut host)), &mut run, "boarded", |_| true);
    assert_eq!(boarded["joined"], true, "seated by the far server");
    let told = until_event(&mut h, Some((&mut hs, &mut host)), &mut run, "gate_entered", |_| true);
    assert_eq!((told["own"].as_bool(), told["lamp"].as_str(), &told["dest"]), (Some(false), Some("lit"), &npub(ONWARD)), "{told}");
    answer(&mut h, &mut run, &mut cs, 0x42, ("Onward world", ONWARD));
    until_event(&mut h, Some((&mut cs, &mut chost)), &mut run, "left", is(OTHER));
    until_event(&mut h, Some((&mut cs, &mut chost)), &mut run, "landed", is(ONWARD));
    while !run.d.is_ready() {
        pump(&mut h, Some((&mut cs, &mut chost)), &mut run);
    }

    // 3. Back through C's arch (naming B) to B.
    stand_in(&mut h, &hub);
    run.command(Command::Ride, &mut h.hg.state);
    let told = until_event(&mut h, Some((&mut cs, &mut chost)), &mut run, "gate_entered", |_| true);
    assert_eq!((told["lamp"].as_str(), &told["dest"]), (Some("lit"), &npub(OTHER)), "{told}");
    answer(&mut h, &mut run, &mut hs, 0x43, ("Far world", OTHER));
    until_event(&mut h, Some((&mut hs, &mut host)), &mut run, "landed", is(OTHER));
    while !run.d.is_ready() {
        pump(&mut h, Some((&mut hs, &mut host)), &mut run);
    }

    // 4. B's line names the rider: the way home, offered and taken.
    set_line(&mut host.world, b_keystone, RIDER, &b_book);
    until_event(&mut h, Some((&mut hs, &mut host)), &mut run, "home_line_offered", |_| true);
    run.command(Command::Ride, &mut h.hg.state);
    let told = until_event(&mut h, Some((&mut hs, &mut host)), &mut run, "gate_entered", |_| true);
    assert_eq!(told["lamp"], "lit_for_you", "{told}");
    let back = until_event(&mut h, Some((&mut hs, &mut host)), &mut run, "crossed_home", |_| true);
    assert_eq!(back["world"].as_str(), Some(home.as_str()));
    assert!(run.errors().is_empty(), "no errors: {:#?}", run.errors());
    finish();
}

/// The host's driver through the real GameState: the world opened, an arch laid out and its line set to the
/// rider through the setter, the world left to the lobby and hosted by the lobby's own Host online (its network
/// edges stood in for); then a signed Gate join from the rider is seated and reported, a line to a persona
/// the book does not hold is refused with its reason, and Clear clears it.
#[test]
#[ignore = "needs a GPU adapter holding the block atlas"]
fn game_harness_the_scripted_host_hosts_sets_lines_and_reports_its_joiners() {
    const STRANGER: [u8; 32] = [0x6D; 32];
    let worlds = crate::save::WorldsRootGuard::new("rider-host");
    clear_household();
    let name = "rider-host-world";
    let mut hg = HeadlessGame::boot_into_world(name);
    sign_in_and_attest(&Keys::new(nostr::SecretKey::from_slice(&OTHER).unwrap()));
    let mirror = crate::contacts::current_mirror_path().expect("a contacts mirror");
    std::fs::create_dir_all(mirror.parent().unwrap()).unwrap();
    crate::contacts::save_mirror(&mirror, &[contact(RIDER, Tier::Kin)]).expect("write the mirror");
    let hub = crate::rendezvous::relay_client::FakeRelayHub::new();
    hg.state.test_prep = Some(Ok(finished_prep()));
    hg.state.test_relay = Some(Box::new(hub.client()));
    let rider = hex::encode(persona_of(RIDER));
    let mut run = Run::new(&["host", "--world", name, "--fixture", "--line", &rider, "--print-invite"]);
    let deadline = Instant::now() + CROSSING_DEADLINE;
    while !run.d.is_ready() {
        assert!(Instant::now() < deadline, "the host never got ready: {:#?}", run.events);
        hg.state.harness_frame();
        run.after(&mut hg.state);
        std::thread::sleep(Duration::from_millis(2));
    }
    let npub = |who| Value::from(events_npub(&persona_of(who)));
    let started = run.take("hosting_started", &|_| true).unwrap_or_else(|| panic!("{:#?}", run.events));
    assert_eq!((&started["npub"], &started["line_to"]), (&npub(OTHER), &npub(RIDER)), "{started}");
    assert!(run.take("invite", &|e| e["link"].as_str().is_some_and(|l| !l.is_empty())).is_some(), "{:#?}", run.events);
    let k = started["keystone"].as_array().unwrap().iter().map(|v| v.as_i64().unwrap() as i32).collect::<Vec<_>>();
    let keystone = (k[0], k[1], k[2]);
    assert!(hg.state.hosted_server.as_ref().is_some_and(|s| s.lends_host_world()), "a lending online host");
    assert_eq!(hg.state.world.gates.line_at(keystone).map(|l| l.destination), Some(persona_of(RIDER)), "the line kept through the save");

    let client = hg.state.hosted_server.as_mut().unwrap().attach_test_remote_with_binding(Some([0x61; 32]));
    crate::hosted_server::tests::send_signed_join_via(&client, RIDER, Some([0x61; 32]), true);
    hg.hosted_ticks(1);
    let _seated = crate::test_integration::gate_join::outcome(&client).seated();
    for _ in 0..5 {
        hg.state.harness_frame();
        run.after(&mut hg.state);
    }
    assert!(run.take("joiner_arrived", &|e| e["npub"] == npub(RIDER)).is_some(), "{:#?}", run.events);

    run.command(Command::SetLine(persona_of(STRANGER)), &mut hg.state);
    let refused = run.take("error", &|e| e["what"] == "set_line").expect("refused");
    assert_eq!(refused["refusal"], "NotAContact", "{refused}");
    assert_eq!(hg.state.world.gates.line_at(keystone).map(|l| l.destination), Some(persona_of(RIDER)), "unchanged");
    run.command(Command::ClearLine, &mut hg.state);
    assert!(run.take("line_cleared", &|_| true).is_some(), "{:#?}", run.events);
    assert_eq!(hg.state.world.gates.line_at(keystone), None);
    run.command(Command::Quit, &mut hg.state);
    for _ in 0..5 {
        hg.state.harness_frame();
        run.after(&mut hg.state);
    }
    assert_eq!(run.d.exit_code(), Some(0));
    drop(hg);
    finish();
    drop(worlds);
}
