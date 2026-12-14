//! Founders away (Spec W §7; `docs/testing/library-custody.md`): on a real dedicated `HostedServer` with a real
//! `RemoteClient`, in both inventory modes, a signed-in newcomer who has come to be one of a place's people places a
//! Foundation Stone, chooses a Work, starts its stages (Mirror) and sets a Keystone, and the Work is raised, with the
//! place's founder never connected. Every refusal is counted on both copies of the window, on the ground and in the
//! world. A lending host serves the same path; a `--no-lend` one refuses it whole.
use super::c3d_client_edit_tests::{joined_in, Joined};
use super::c5_claim_tests::Mirror;
use super::works_wire_tests::{modes, send_op_at};
use super::*;
use crate::action_identity::InventoryMode;
use crate::authorship::AuthorKey;
use crate::block::{AIR, COBBLESTONE, GLASS, STONE as ROCK, WORK_KEYSTONE, WORK_STONE};
use crate::item::{Item, ItemStack};
use crate::item_actions::ItemNote;
use crate::places::state::Cell;
use crate::plan_build_client::PlanBuildsClient;
use crate::remote_client::RequestOutcome;
use crate::test_integration::{works_build as fx, works_garden, works_keystones as ks};
use crate::works::state::{SavedWork, Setter, WorkKey};
use crate::works::{def, pick, sockets};
use crate::works_wire::{WorkBody, WorkItemOp, WorkTarget};
use crate::world::World;

const AT: Cell = fx::STONE;
const STONE: [i32; 3] = [AT.0, AT.1, AT.2];
/// The founder: a persona the server knows from its rows alone.
const FOUNDER: [u8; 32] = [0x0F; 32];
const NEWCOMER: [u8; 32] = [0x46; 32];
/// Others who sign in to help.
const HELPERS: [[u8; 32]; 3] = [[0x51; 32], [0x52; 32], [0x53; 32]];

fn who(k: [u8; 32]) -> AuthorKey {
    AuthorKey::Npub(fx::npub(k))
}

fn stack(b: crate::block::BlockId, n: u8) -> ItemStack {
    ItemStack::new_block(b, n)
}

/// A Town whose founder is away, on a clear site, with no Work and no stone.
fn town() -> World {
    let mut w = World::new();
    w.pace = 2;
    for x in AT.0 - 12..=AT.0 + 12 {
        for z in AT.2 - 12..=AT.2 + 12 {
            w.set_block(x, AT.1 - 1, z, ROCK);
        }
    }
    fx::fill_chunks(&mut w, (AT.0 - 12, AT.1 - 1, AT.2 - 12), (AT.0 + 12, AT.1 + 40, AT.2 + 12));
    fx::town(&mut w, fx::PLACE, &[who(FOUNDER)]);
    w
}

/// The Lighthouse waiting for its four Keystones, chosen by the founder, its socket records this world's own.
fn keystones_step() -> World {
    let mut w = ks::at_keystones();
    let at = w.works.at_stone(AT).expect("the Work");
    assert!(w.works.grow(at, |r| r.deeds.clear()));
    w
}

/// The newcomer does two kinds of deed and the day turns: one of the place's people, by the ordinary rule.
fn earn_standing(w: &mut World, key: [u8; 32]) {
    use crate::places::standing;
    let p = w.places.places.get_mut(&fx::PLACE).expect("the Town");
    standing::note_feasted(p, &who(key), "Newcomer", 3);
    standing::note_gave(p, &who(key), "Newcomer", 3, 3, 64);
    standing::day_mark_deeds(p, 4, 4, 2, &|_| None);
    assert!(standing::is_member(p, Some(&who(key))), "two kinds of deed and a day mark");
}

/// What is there, everywhere it could be: (client, server copy, ground, standing at the cells named).
type Count = (u32, u32, u32, u32);

struct Rig {
    m: Mirror,
    builds: PlanBuildsClient,
    seq: u32,
    mode: InventoryMode,
}

impl Rig {
    /// Joined to a dedicated server running `world`, signed in as `key` (`None`: a guest), holding `items`, standing by
    /// the stone's cell. Nobody else is connected.
    fn new(tag: &str, mode: InventoryMode, key: Option<[u8; 32]>, world: World, items: &[(usize, ItemStack)]) -> Self {
        let mut j = joined_in(&format!("works-away-{tag}-{mode:?}"), items, false, mode);
        j.hs.server.world = world;
        // This rig server's own folder says neither; a fixture's world carries no mode or pace into it.
        j.hs.server.world.pace = 2;
        j.hs.server.set_play_mode(crate::play_mode::PlayMode::Survival);
        for cx in -1..=1 {
            for cz in -1..=1 {
                j.hs.server.loaded_columns.insert((cx, cz));
                j.hs.hold_column_for_test(j.i, (cx, cz));
            }
        }
        j.world = World::new();
        j.hs.server.players[j.i].verified_pubkey = key;
        let mut r = Rig { m: Mirror { j, pending: Default::default() }, builds: PlanBuildsClient::default(), seq: 0, mode };
        r.stand((AT.0, AT.1, AT.2 - 4));
        r
    }

    fn world(&mut self) -> &mut World {
        &mut self.m.j.hs.server.world
    }

    fn row(&self) -> SavedWork {
        let w = &self.m.j.hs.server.world;
        w.works.get(w.works.at_stone(AT).expect("the Work")).expect("its row").clone()
    }

    fn step(&self) -> (u8, u8) {
        let r = self.row();
        (r.stage, r.step)
    }

    /// Stand in `cell`, on a block.
    fn stand(&mut self, cell: Cell) {
        if self.m.j.hs.server.world.get_block(cell.0, cell.1 - 1, cell.2) == AIR {
            self.world().set_block(cell.0, cell.1 - 1, cell.2, ROCK);
        }
        let i = self.m.j.i;
        let p = &mut self.m.j.hs.server.players[i].player;
        p.pos = glam::Vec3::new(cell.0 as f32 + 0.5, cell.1 as f32, cell.2 as f32 + 0.5);
        p.velocity = glam::Vec3::ZERO;
        p.on_ground = true;
    }

    fn pump(&mut self, n: usize) {
        for _ in 0..n {
            self.m.j.pump();
        }
    }

    /// Served, and everything the client was sent applied and acknowledged.
    fn settle(&mut self) {
        self.pump(4);
        for _ in 0..3 {
            self.m.j.rc.send_input(&protocol::InputPacket { health: 20.0, ..Default::default() });
            self.m.j.pump();
        }
        let _ = self.m.j.server_digest();
        assert!(!self.m.j.hs.disconnected[self.m.j.i], "never torn down");
    }

    /// The Foundation Stone or Keystone of `slot` placed at `cell` as the game loop places it, and settled.
    fn place(&mut self, cell: [i32; 3], slot: usize) {
        assert!(!self.m.place(cell, slot), "a paid placement");
        self.m.send(slot);
        self.settle();
    }

    fn count(&self, b: crate::block::BlockId, cells: &[[i32; 3]]) -> Count {
        let (client, server) = self.m.units(&Item::Block(b));
        let hs = &self.m.j.hs.server;
        let ground = hs.ecs.query::<&crate::entity::ItemEntity>().iter().filter(|(_, e)| e.stack.item == Item::Block(b)).map(|(_, e)| u32::from(e.stack.count)).sum();
        (client, server, ground, cells.iter().filter(|c| hs.world.get_block(c[0], c[1], c[2]) == b).count() as u32)
    }

    /// The notes the last refused placements came back with.
    fn notes(&mut self) -> Vec<u8> {
        let mut out = Vec::new();
        let mut keep = Vec::new();
        for r in std::mem::take(&mut self.m.j.rc.pending_refused_uses) {
            if r.kind == super::works_edit::PLACEMENT_NOTICE { out.push(r.note) } else { keep.push(r) }
        }
        self.m.j.rc.pending_refused_uses = keep;
        out
    }

    /// Open the stone's window and read it.
    fn open(&mut self) -> WorkBody {
        // A seat's sites are read once in 20 ticks at most.
        self.pump(21);
        self.m.j.rc.open_work(WorkTarget::Stone(STONE));
        self.pump(3);
        self.body()
    }

    fn body(&self) -> WorkBody {
        self.m.j.rc.work_body().cloned().expect("the window's body")
    }

    /// Ask `op` as the seat's mode sends it; the answer, applied to the client's build record in its turn.
    fn ask_under(&mut self, opening: u32, op: WorkItemOp) -> (bool, u8) {
        self.seq += 1;
        send_op_at(&mut self.m.j, self.mode, self.seq, STONE, opening, op);
        for _ in 0..4 {
            self.m.j.hs.tick();
            self.m.j.rc.poll();
            let waiting = std::mem::take(&mut self.m.j.rc.pending_outcomes);
            let mut answer = None;
            for o in waiting {
                match o {
                    RequestOutcome::Item(out) if answer.is_none() => answer = Some(out),
                    other => self.m.j.rc.pending_outcomes.push(other),
                }
            }
            if let Some(out) = answer {
                let inv = &mut self.m.j.inv;
                let _ = self.builds.on_outcome(&out, inv, 0, 0);
                self.m.j.rc.note_window_event(out.window_event);
                return (out.accepted, out.note);
            }
        }
        panic!("{:?}: no answer to {op:?}", self.mode);
    }

    fn ask(&mut self, op: WorkItemOp) -> (bool, u8) {
        let opening = self.m.j.rc.work_opening_offer().expect("an open window").0;
        self.ask_under(opening, op)
    }

    /// Press "Build the <stage>" on the open window: the client's record predicts the lock, then the request goes.
    fn press_build(&mut self) -> (bool, u8) {
        let rows = crate::works_join_game::stone_build(&self.body()).expect("a stage to build").1;
        let offer = self.m.j.rc.work_opening_offer().expect("open").1;
        assert!(self.builds.sent(self.seq + 1, STONE, rows, &mut self.m.j.inv, 1, 1, 0));
        self.ask(WorkItemOp::BuildStage { offer })
    }

    /// Server ticks until the Work is at `(stage, step)`, its Town kept a lively one.
    fn run_to(&mut self, to: (u8, u8), limit: usize) {
        for _ in 0..limit {
            if self.step() == to {
                return;
            }
            fx::alive(self.world());
            self.pump(1);
        }
        assert_eq!(self.step(), to, "{:?}: within {limit} ticks", self.mode);
    }
}

fn refusal(body: &WorkBody, id: u8) -> Option<String> {
    let rows = crate::works_join_game::stone_choices(body);
    rows.iter().find(|c| c.id == id).expect("every Work is listed").refusal.as_ref().map(|l| l.to_string())
}

const fn no(note: ItemNote) -> (bool, u8) {
    (false, note as u8)
}

/// The whole Work, by a newcomer and others who sign in, on a dedicated server its founder never joins.
#[test]
fn a_newcomer_with_standing_begins_and_raises_a_lighthouse_with_the_founder_away() {
    for mode in modes() {
        let mut items = vec![(0, stack(WORK_STONE, 1)), (1, stack(WORK_KEYSTONE, 8)), (2, stack(GLASS, 64))];
        items.extend((9..20).map(|s| (s, stack(COBBLESTONE, 64))));
        let mut r = Rig::new("raise", mode, Some(NEWCOMER), town(), &items);

        // The Cornerstone is an ordinary block for anyone signed in; choosing is for the place's people.
        r.place(STONE, 0);
        assert_eq!(r.count(WORK_STONE, &[STONE]), (0, 0, 0, 1), "{mode:?}: placed once, paid on both copies");
        let body = r.open();
        let only_people = crate::works::site::SiteRefusal::NotMember.line();
        assert_eq!(refusal(&body, def::LIGHTHOUSE).as_deref(), Some(only_people), "{mode:?}: a guest is told");
        assert_eq!(r.ask(WorkItemOp::Pick(def::LIGHTHOUSE)), no(ItemNote::LookAgain), "{mode:?}: and refused");
        assert_eq!(r.m.j.hs.server.world.works.len(), 0, "{mode:?}: nothing chosen");

        earn_standing(r.world(), NEWCOMER);
        let body = r.open();
        assert_eq!(refusal(&body, def::LIGHTHOUSE), None, "{mode:?}: one of the place's people");
        assert_eq!(r.ask(WorkItemOp::Pick(def::LIGHTHOUSE)), (true, 0), "{mode:?}: chosen");
        let row = r.row();
        assert_eq!(row.deeds, [(pick::DEED_CHOSE, 0, fx::person(NEWCOMER))], "{mode:?}: its chooser is the newcomer, by key");
        assert_eq!(row.home_as, None, "{mode:?}: no home credit is bound on a joiner's word");
        r.pump(2);
        let WorkBody::Stone { name, build, lines, .. } = r.body() else { panic!("the stone's window") };
        assert_eq!(name.as_str().unwrap(), "The Lighthouse", "{mode:?}: the open window goes on");

        // The footing: a Mirror seat starts the build, a Strict one lays it.
        let before = (r.count(COBBLESTONE, &[]), r.count(GLASS, &[]));
        if mode == InventoryMode::Mirror {
            assert!(build.is_some(), "a stage to build");
            assert_eq!(r.press_build(), (true, 0));
            r.settle();
            let after = (r.count(COBBLESTONE, &[]), r.count(GLASS, &[]));
            let locked = (fx::locked(r.world(), fx::ANCHOR, COBBLESTONE), fx::locked(r.world(), fx::ANCHOR, GLASS));
            assert_eq!(after.0.0, after.0.1, "both copies paid the same");
            assert_eq!(after.1.0, after.1.1);
            assert!(before.0.0 > after.0.0 && locked.0 <= before.0.0 - after.0.0, "the blocks are in the lock or laid");
            assert_eq!(r.row().stage_starter, Some(fx::person(NEWCOMER)), "its starter by key");
            r.stand((AT.0, AT.1, AT.2 - 10));
            r.run_to((1, 0), 2_000);
        } else {
            assert!(build.is_none());
            assert!(lines.as_slice().iter().any(|l| l.as_str().unwrap() == super::works_stone::LAY_BY_HAND), "{mode:?}");
            fx::lay_all(r.world(), &[]);
            r.run_to((1, 0), 400);
            assert_eq!((r.count(COBBLESTONE, &[]), r.count(GLASS, &[])), before, "{mode:?}: the window untouched");
        }
        fx::lay_all(r.world(), &[]);
        r.run_to((1, 1), 400);

        // Four Keystones, each a different person's, signed in here one after another.
        for (n, key) in [NEWCOMER].into_iter().chain(HELPERS).enumerate() {
            let i = r.m.j.i;
            r.m.j.hs.server.players[i].verified_pubkey = Some(key);
            let s = ks::S[n];
            r.stand((s.0 + (s.0 - AT.0) / 2, s.1, s.2 + (s.2 - AT.2) / 2));
            let held = r.count(WORK_KEYSTONE, &[]);
            r.place([s.0, s.1, s.2], 1);
            let after = r.count(WORK_KEYSTONE, &[[s.0, s.1, s.2]]);
            assert_eq!(after, (held.0 - 1, held.1 - 1, 0, 1), "{mode:?}: Keystone {n} paid for and standing: {:?}", r.notes());
        }
        r.run_to((2, 0), 40);
        let by: Vec<WorkKey> = r.row().deeds.iter().filter(|d| d.0 == sockets::DEED_SET_KEYSTONE).map(|d| d.2.clone()).collect();
        assert_eq!(by, [NEWCOMER, HELPERS[0], HELPERS[1], HELPERS[2]].map(fx::person), "{mode:?}: four names");

        // The garden grows, the lamp room is laid, and four people hold the stone.
        works_garden::crops(r.world(), 24, None, 0);
        r.run_to((3, 0), 400);
        fx::lay_all(r.world(), &[]);
        r.run_to((3, 1), 400);
        r.stand((AT.0, AT.1, AT.2 - 8));
        raise_together(&mut r);
        let row = r.row();
        assert!(!row.under_way(), "{mode:?}: raised");
        assert!(row.deeds.iter().all(|d| d.2 != WorkKey::Home && d.2 != fx::person(FOUNDER)), "{mode:?}: all by those who came");
        let founder = Some(FOUNDER);
        assert!(r.m.j.hs.server.players.iter().all(|p| p.verified_pubkey != founder), "{mode:?}: the founder never connected");
    }
}

/// A Library is offered at the joined stone window only where the world stays on without its owner (W15), in both
/// inventory modes; everyone else is told what it needs, a guest too. (The fixture's world is put in after the server
/// starts, so it says nothing of staying on until the test does.)
#[test]
fn a_joined_stone_offers_a_library_only_where_the_world_stays_on() {
    let needs_always_on = crate::works::site::SiteRefusal::NeedsAlwaysOn.line();
    for mode in modes() {
        let mut world = town();
        world.set_block(AT.0, AT.1, AT.2, WORK_STONE);
        earn_standing(&mut world, NEWCOMER);
        let mut r = Rig::new("library", mode, Some(NEWCOMER), world, &[]);
        let body = r.open();
        assert_eq!(refusal(&body, def::LIBRARY).as_deref(), Some(needs_always_on), "{mode:?}");
        assert_eq!(refusal(&body, def::LIGHTHOUSE), None, "{mode:?}");
        assert_eq!(r.ask(WorkItemOp::Pick(def::LIBRARY)), no(ItemNote::LookAgain), "{mode:?}: and a modified client is refused");
        assert!(r.world().works.is_empty());
        r.world().works.set_always_on();
        assert_eq!(refusal(&r.open(), def::LIBRARY), None, "{mode:?}: it stays on");
        assert_eq!(r.ask(WorkItemOp::Pick(def::LIBRARY)), (true, 0), "{mode:?}");
        assert_eq!(r.row().id, def::LIBRARY);

        let mut world = town();
        world.set_block(AT.0, AT.1, AT.2, WORK_STONE);
        let mut guest = Rig::new("library-guest", mode, None, world, &[]);
        assert_eq!(refusal(&guest.open(), def::LIBRARY).as_deref(), Some(needs_always_on), "{mode:?}: signing in would not help");
        assert_ne!(refusal(&guest.open(), def::LIGHTHOUSE).as_deref(), Some(needs_always_on));
    }
}

/// The joiner and three more signed-in joiners hold the stone until it is raised.
fn raise_together(r: &mut Rig) {
    let feet = r.m.j.hs.server.players[r.m.j.i].player.pos;
    let mut extras = Vec::new();
    for (n, key) in HELPERS.into_iter().enumerate() {
        let j = &mut r.m.j;
        let mut rc = crate::remote_client::RemoteClient::from_transport(
            Box::new(j.hs.attach_test_remote()),
            crate::remote_client::build_join_request_guest(&format!("Helper{n}"), 0),
            None,
        );
        for _ in 0..20 {
            j.hs.tick();
            rc.poll();
            j.rc.poll();
            if rc.player_index().is_some() {
                break;
            }
        }
        let slot = rc.player_index().expect("the helper joined") as usize;
        let sp = &mut j.hs.server.players[slot];
        sp.player.pos = feet;
        sp.verified_pubkey = Some(key);
        extras.push((slot, rc));
    }
    let i = r.m.j.i;
    r.m.j.hs.server.players[i].verified_pubkey = Some(NEWCOMER);
    assert_eq!(r.ask_under(0, WorkItemOp::RaiseHold), (true, 0), "{:?}: the newcomer holds", r.mode);
    let hs = &mut r.m.j.hs;
    let tick = hs.server.tick_counter;
    for (slot, _) in &extras {
        let sp = &mut hs.server.players[*slot];
        sp.player.pos = feet;
        let (generation, key) = (sp.attach_gen, crate::works::keys::joiner(sp.verified_pubkey));
        crate::works::raise::hold_joined(&mut hs.server.world, *slot, generation, AT, feet, key, tick).expect("a helper holds");
    }
    for _ in 0..80 {
        hs.tick();
    }
}

/// A Keystone refused is in both copies of the window again, with nothing on the ground or in the socket, and the Work
/// as it was: the same person's second, a socket already set, and a guest with no key. The next person's then stands.
#[test]
fn a_refused_keystone_costs_nothing_and_the_next_person_sets_it() {
    for mode in modes() {
        let (a, b) = (ks::S[0], ks::S[1]);
        let (a, b) = ([a.0, a.1, a.2], [b.0, b.1, b.2]);
        let mut r = Rig::new("twice", mode, Some(NEWCOMER), keystones_step(), &[(1, stack(WORK_KEYSTONE, 4))]);
        // Between two neighbouring sockets: both within reach.
        r.stand((AT.0 + 4, a[1], AT.2 - 4));
        r.place(a, 1);
        assert_eq!(r.count(WORK_KEYSTONE, &[a, b]), (3, 3, 0, 1), "{mode:?}: the first stands: {:?}", r.notes());
        let before = r.row();
        assert_eq!(before.sockets, [(0, Setter::Person(fx::person(NEWCOMER)))], "{mode:?}: set by key");
        assert!(before.socket_seats.is_empty(), "{mode:?}: no seat of this machine set it");

        for (what, key, note) in [("the same person twice", Some(NEWCOMER), ItemNote::SomeoneElseSets), ("a guest with no key", None, ItemNote::SignInToHelp)] {
            let i = r.m.j.i;
            r.m.j.hs.server.players[i].verified_pubkey = key;
            r.place(b, 1);
            assert_eq!(r.count(WORK_KEYSTONE, &[a, b]), (3, 3, 0, 1), "{mode:?}: {what} loses nothing");
            assert_eq!(r.notes(), [note as u8], "{mode:?}: {what} is told why");
            assert_eq!(r.row(), before, "{mode:?}: {what} writes nothing");
            assert_eq!(r.m.j.world.get_block(b[0], b[1], b[2]), AIR, "{mode:?}: {what}: the picture comes back");
        }
        let i = r.m.j.i;
        r.m.j.hs.server.players[i].verified_pubkey = Some(HELPERS[0]);
        r.place(b, 1);
        assert_eq!(r.count(WORK_KEYSTONE, &[a, b]), (2, 2, 0, 2), "{mode:?}: someone else sets it: {:?}", r.notes());
        assert_eq!(r.row().sockets.len(), 2);
        // A villager's hand is left as it was: none was ready, none is owed.
        assert_eq!((r.row().hands_ready, r.row().hands_used_keystones), (0, 0), "{mode:?}");
    }
}

/// Half-way through its Keystones a dedicated server saves and opens again: the two set are still two people's, they may
/// not set another, and two more finish the step.
#[test]
fn a_keystones_step_half_done_is_saved_and_finished_after_a_reopen() {
    for mode in modes() {
        let cells = ks::S.map(|s| [s.0, s.1, s.2]);
        let mut r = Rig::new("reopen", mode, Some(NEWCOMER), keystones_step(), &[(1, stack(WORK_KEYSTONE, 4))]);
        r.stand((AT.0 + 4, cells[0][1], AT.2 - 4));
        r.place(cells[0], 1);
        let i = r.m.j.i;
        r.m.j.hs.server.players[i].verified_pubkey = Some(HELPERS[0]);
        r.place(cells[1], 1);
        let half = r.row().sockets;
        assert_eq!(half.len(), 2, "{mode:?}: half set");
        // Everyone has gone home when it saves; this rig's seat joined as a guest, whose bag no save keeps.
        r.m.j.hs.server.players[i].verified_pubkey = None;
        r.m.j.hs.release_slot_for_test(i);
        r.m.j.hs.server.try_save().expect("saved");
        let (name, seed) = (r.m.j.hs.server.world_name.clone(), r.m.j.hs.server.biome_gen.seed);
        // The server goes down before the world is opened again; its folder stays.
        let Joined { _g: folder, hs, .. } = r.m.j;
        drop(hs);
        let mut back = HostedServer::start(0, name, seed, 0, RemoteTransport::WebSocket { port: 0 }).expect("opens again");
        let world = std::mem::replace(&mut back.server.world, World::new());
        drop(back);
        drop(folder);

        let mut r = Rig::new("reopened", mode, Some(NEWCOMER), world, &[(1, stack(WORK_KEYSTONE, 4))]);
        fx::fill_chunks(r.world(), (AT.0 - 12, AT.1 - 1, AT.2 - 12), (AT.0 + 12, AT.1 + 40, AT.2 + 12));
        assert_eq!((r.row().sockets, r.step()), (half, (1, 1)), "{mode:?}: where it stood");
        r.stand((AT.0 - 4, cells[2][1], AT.2 + 4));
        r.place(cells[2], 1);
        assert_eq!(r.count(WORK_KEYSTONE, &cells), (4, 4, 0, 2), "{mode:?}: one who has set one sets no other after a reopen");
        assert_eq!(r.notes(), [ItemNote::SomeoneElseSets as u8]);
        for (cell, key) in [(cells[2], HELPERS[1]), (cells[3], HELPERS[2])] {
            let i = r.m.j.i;
            r.m.j.hs.server.players[i].verified_pubkey = Some(key);
            r.place(cell, 1);
        }
        assert_eq!(r.count(WORK_KEYSTONE, &cells), (2, 2, 0, 4), "{mode:?}: all four stand");
        r.run_to((2, 0), 40);
    }
}

/// The stone window's refusals, each with nothing chosen: no Town yet, ground in the way, a Work never offered, an old
/// window, and a site that changed behind an open window (whose row then says why).
#[test]
fn a_joined_choice_is_judged_where_and_when_it_is_made() {
    use crate::places::state::{Rung, RungState};
    use crate::works::site::SiteRefusal;
    for mode in modes() {
        let mut w = town();
        w.set_block(AT.0, AT.1, AT.2, WORK_STONE);
        earn_standing(&mut w, NEWCOMER);
        let rungs = w.places.places[&fx::PLACE].rungs.clone();
        let mut r = Rig::new("choice", mode, Some(NEWCOMER), w, &[]);
        let nothing = |r: &Rig, what: &str| assert_eq!(r.m.j.hs.server.world.works.len(), 0, "{:?}: {what}: nothing chosen", r.mode);

        r.world().places.places.get_mut(&fx::PLACE).unwrap().rungs[Rung::Stone.index()] = RungState::default();
        let body = r.open();
        assert_eq!(refusal(&body, def::LIGHTHOUSE).as_deref(), Some(SiteRefusal::NotTown.line()), "{mode:?}");
        assert_eq!(r.ask(WorkItemOp::Pick(def::LIGHTHOUSE)), no(ItemNote::LookAgain), "{mode:?}");
        nothing(&r, "no Town");
        r.world().places.places.get_mut(&fx::PLACE).unwrap().rungs = rungs.clone();

        r.world().set_block(AT.0 + 3, AT.1, AT.2, ROCK);
        let body = r.open();
        assert_eq!(refusal(&body, def::LIGHTHOUSE).as_deref(), Some(SiteRefusal::ClearGround.line_for(def::LIGHTHOUSE)), "{mode:?}");
        assert_eq!(r.ask(WorkItemOp::Pick(def::LIGHTHOUSE)), no(ItemNote::LookAgain), "{mode:?}");
        nothing(&r, "ground in the way");
        r.world().set_block(AT.0 + 3, AT.1, AT.2, AIR);

        r.world().places.places.get_mut(&fx::PLACE).unwrap().rungs = rungs;
        let body = r.open();
        assert_eq!(refusal(&body, def::LIGHTHOUSE), None, "{mode:?}");
        assert_eq!(r.ask(WorkItemOp::Pick(99)), no(ItemNote::LookAgain), "{mode:?}");
        let old = r.m.j.rc.work_opening_offer().expect("open").0;
        assert_eq!(r.ask_under(old + 1, WorkItemOp::Pick(def::LIGHTHOUSE)), no(ItemNote::LookAgain), "{mode:?}");
        nothing(&r, "an old window");

        r.world().set_block(AT.0 + 3, AT.1, AT.2, ROCK);
        assert_eq!(r.ask(WorkItemOp::Pick(def::LIGHTHOUSE)), no(ItemNote::LookAgain), "{mode:?}");
        r.pump(1);
        assert_eq!(refusal(&r.body(), def::LIGHTHOUSE).as_deref(), Some(SiteRefusal::ClearGround.line_for(def::LIGHTHOUSE)), "{mode:?}: the row says why");
        nothing(&r, "a changed site");
    }
}

/// A stage the host will not start takes nothing: short of blocks, a price read before it changed, an offer already
/// used, and a Strict seat. Then the same seat starts it once, and a second press finds it under way.
#[test]
fn a_joined_stage_start_is_paid_once_or_not_at_all() {
    let picked = || {
        let mut w = town();
        w.set_block(AT.0, AT.1, AT.2, WORK_STONE);
        earn_standing(&mut w, NEWCOMER);
        let who = pick::Actor::joiner(Some(NEWCOMER)).expect("a key");
        pick::pick(&mut w, &crate::block::BlockRegistry::new(), &who, &pick::Request { id: def::LIGHTHOUSE, stone: AT, owner: None, tick: 0, day: 1 }).expect("chosen");
        w
    };
    let full: Vec<(usize, ItemStack)> = (9..20).map(|s| (s, stack(COBBLESTONE, 64))).chain([(2, stack(GLASS, 64))]).collect();

    let mut r = Rig::new("short", InventoryMode::Mirror, Some(NEWCOMER), picked(), &[(9, stack(COBBLESTONE, 64))]);
    r.open();
    assert_eq!(r.press_build(), no(ItemNote::NeedsMaterials));
    r.settle();
    assert_eq!(r.count(COBBLESTONE, &[]), (64, 64, 0, 0), "short: the blocks are back in both copies");
    assert!(r.m.j.hs.server.world.construction_anchors.is_empty() && r.row().stage_anchor.is_none());

    let mut r = Rig::new("price", InventoryMode::Mirror, Some(NEWCOMER), picked(), &full);
    r.open();
    let cell = crate::works::build::build_cells(fx::lighthouse(), &r.row()).expect("a Build step").2[0];
    r.world().set_block(cell.0.0, cell.0.1, cell.0.2, cell.1);
    assert_eq!(r.press_build(), no(ItemNote::LookAgain), "a price read before someone laid a block");
    r.settle();
    assert_eq!((r.count(COBBLESTONE, &[]), r.count(GLASS, &[])), ((704, 704, 0, 0), (64, 64, 0, 0)));

    let mut r = Rig::new("once", InventoryMode::Mirror, Some(NEWCOMER), picked(), &full);
    r.open();
    let (opening, offer) = r.m.j.rc.work_opening_offer().expect("open");
    let rows = crate::works_join_game::stone_build(&r.body()).expect("an offer").1;
    let cost: u32 = rows.iter().filter(|x| x.0 == COBBLESTONE).map(|x| x.1).sum();
    assert_eq!(r.press_build(), (true, 0));
    assert_eq!(r.ask_under(opening, WorkItemOp::BuildStage { offer }), no(ItemNote::LookAgain), "the same offer again");
    r.settle();
    let left = 704 - cost;
    let c = r.count(COBBLESTONE, &[]);
    assert_eq!((c.0, c.1, c.2), (left, left, 0), "paid once, on both copies");
    assert_eq!(r.m.j.hs.server.world.construction_anchors.len(), 1, "one build");
    r.pump(22);
    assert!(crate::works_join_game::stone_build(&r.body()).is_none(), "no second start is offered while it runs");

    // A Strict seat is shown no button, and a request it sends anyway is refused.
    let mut r = Rig::new("strict", InventoryMode::Strict, Some(NEWCOMER), picked(), &full);
    assert!(crate::works_join_game::stone_build(&r.open()).is_none());
    let offer = r.m.j.rc.work_opening_offer().expect("open").1;
    assert_eq!(r.ask(WorkItemOp::BuildStage { offer }), no(ItemNote::NotHere));
    r.settle();
    assert_eq!(r.count(COBBLESTONE, &[]), (704, 704, 0, 0));
    assert!(r.m.j.hs.server.world.construction_anchors.is_empty());
}

/// Two people reach for one socket: the second's Keystone comes back, though its own view still showed the socket open.
#[test]
fn a_keystone_into_a_socket_just_set_by_another_comes_back() {
    for mode in modes() {
        let mut r = Rig::new("race", mode, Some(NEWCOMER), keystones_step(), &[(1, stack(WORK_KEYSTONE, 2))]);
        let s = ks::S[0];
        r.stand((s.0, s.1, s.2 - 2));
        let j = sockets::judge_joined(r.world(), s, Some(&fx::person(HELPERS[0]))).expect("a socket").expect("theirs to set");
        r.world().place_player_block(s.0, s.1, s.2, WORK_KEYSTONE);
        assert!(sockets::commit_setter(r.world(), &j));
        let before = r.row();
        r.place([s.0, s.1, s.2], 1);
        assert_eq!(r.count(WORK_KEYSTONE, &[[s.0, s.1, s.2]]), (2, 2, 0, 1), "{mode:?}: theirs stands, ours is back");
        assert_eq!(r.row(), before, "{mode:?}");
    }
}

/// `--no-lend`: no Work is raised, so neither block is placed, nothing is chosen, and nothing is lost.
#[test]
fn a_sleeping_process_refuses_the_joined_path_whole() {
    let _asleep = NoLendForTest::on();
    for mode in modes() {
        let mut w = town();
        earn_standing(&mut w, NEWCOMER);
        let mut r = Rig::new("asleep", mode, Some(NEWCOMER), w, &[(0, stack(WORK_STONE, 2)), (1, stack(WORK_KEYSTONE, 2))]);
        for (slot, b) in [(0, WORK_STONE), (1, WORK_KEYSTONE)] {
            r.place(STONE, slot);
            assert_eq!(r.count(b, &[STONE]), (2, 2, 0, 0), "{mode:?} {b}");
            assert_eq!(r.notes(), [ItemNote::NotYet as u8], "{mode:?} {b}");
        }
        r.world().set_block(AT.0, AT.1, AT.2, WORK_STONE);
        let body = r.open();
        assert!(body.texts().iter().any(|l| l == pick::ASLEEP_LINE), "{mode:?}: {:?}", body.texts());
        assert_eq!(r.ask(WorkItemOp::Pick(def::LIGHTHOUSE)), no(ItemNote::NotYet), "{mode:?}");
        assert_eq!(r.m.j.hs.server.world.works.len(), 0);
    }
}

/// A lending host: the joiner's stone, choice and Keystone land in the host's own world, as its persona and never as the
/// home credit, though the host's own seats are at home there.
#[test]
fn a_lending_hosts_world_takes_a_joiners_stone_choice_and_keystone() {
    use crate::test_integration::push_joiner::Joiner;
    let _g = crate::save::WorldsRootGuard::new("works-away-lent");
    let (mut hs, mut host) = crate::test_integration::gate_join::start_lent("works-away-lent");
    hs.server.set_play_mode(crate::play_mode::PlayMode::Survival);
    let mut j = Joiner::join_signed_with(&mut hs, 2, [0x41; 32], |hs| host.lend_tick(hs));
    let slot = j.slot;
    let key = hs.server.players[slot].verified_pubkey.expect("signed in");
    let scope = host.world.quest_scope;
    let stand = |hs: &mut HostedServer, c: Cell| {
        let p = &mut hs.server.players[slot].player;
        (p.pos, p.velocity, p.on_ground) = (glam::Vec3::new(c.0 as f32 + 0.5, c.1 as f32, c.2 as f32 + 0.5), glam::Vec3::ZERO, true);
    };
    let carry = |hs: &mut HostedServer, world: &mut World, w: World| {
        *world = w;
        world.quest_scope = scope;
        for cx in -2..=2 {
            for cz in -2..=2 {
                hs.server.loaded_columns.insert((cx, cz));
            }
        }
        let inv = &mut hs.server.players[slot].inventory;
        inv.set_slot(0, Some(stack(WORK_STONE, 1)));
        inv.set_slot(1, Some(stack(WORK_KEYSTONE, 2)));
    };
    let edit = |j: &mut Joiner, at: [i32; 3], slot: u8, b: crate::block::BlockId| {
        let hand: protocol::EditHand = (slot | protocol::EDIT_HAND_PLACEMENT, protocol::item_kind::BLOCK, b, crate::hands::Hand::Main);
        let change = protocol::BlockChange { x: at[0], y: at[1], z: at[2], new_block: b, meta: 0 };
        j.rc.send_input(&protocol::InputPacket { health: 20.0, block_changes: vec![change], edit_hands: vec![hand], ..Default::default() });
    };
    let held = |hs: &HostedServer, b| crate::plan::inventory_block_count(&hs.server.players[slot].inventory, b);

    let mut w = town();
    earn_standing(&mut w, key);
    carry(&mut hs, &mut host.world, w);
    host.world.set_block(AT.0, AT.1 - 1, AT.2 - 4, ROCK);
    stand(&mut hs, (AT.0, AT.1, AT.2 - 4));
    edit(&mut j, STONE, 0, WORK_STONE);
    for _ in 0..3 {
        host.lend_tick(&mut hs);
        j.rc.poll();
    }
    assert_eq!(host.world.get_block(AT.0, AT.1, AT.2), WORK_STONE, "the stone stands in the host's world");
    assert_eq!(held(&hs, WORK_STONE), 0);
    j.rc.open_work(WorkTarget::Stone(STONE));
    for _ in 0..3 {
        host.lend_tick(&mut hs);
        j.rc.poll();
    }
    assert_eq!(refusal(j.rc.work_body().expect("the window"), def::LIGHTHOUSE), None);
    let opening = j.rc.work_opening_offer().expect("open").0;
    let action = protocol::ItemAction::Work { stone: STONE, opening, op: WorkItemOp::Pick(def::LIGHTHOUSE) };
    j.rc.send_item_action(&protocol::ItemActionPacket { seq: 1, action, events_applied: u32::MAX, hand: crate::hands::Hand::Main });
    for _ in 0..3 {
        host.lend_tick(&mut hs);
        j.rc.poll();
    }
    let at = host.world.works.at_stone(AT).expect("chosen");
    let row = host.world.works.get(at).unwrap();
    assert_eq!((row.deeds.as_slice(), &row.home_as), ([(pick::DEED_CHOSE, 0, fx::person(key))].as_slice(), &None));

    // A Keystone, beside one the home credit set: a different person, so it stands.
    carry(&mut hs, &mut host.world, keystones_step());
    let home = sockets::judge_local(&mut host.world, 0, ks::S[0], || None).expect("a socket").expect("the host's to set");
    host.world.place_player_block(ks::S[0].0, ks::S[0].1, ks::S[0].2, WORK_KEYSTONE);
    assert!(sockets::commit_setter(&mut host.world, &home));
    let s = ks::S[1];
    host.world.set_block(s.0 + 2, s.1 - 1, s.2, ROCK);
    stand(&mut hs, (s.0 + 2, s.1, s.2));
    edit(&mut j, [s.0, s.1, s.2], 1, WORK_KEYSTONE);
    for _ in 0..3 {
        host.lend_tick(&mut hs);
        j.rc.poll();
    }
    let at = host.world.works.at_stone(AT).expect("the Work");
    assert_eq!(
        host.world.works.get(at).unwrap().sockets,
        [(0, Setter::Person(WorkKey::Home)), (1, Setter::Person(fx::person(key)))],
        "the host's and the joiner's, two people"
    );
    assert_eq!(held(&hs, WORK_KEYSTONE), 1, "one spent");
    drop(j);
}
