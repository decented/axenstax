//! A Library's shelf from a joined seat (Spec W §3.7a; `docs/testing/library-custody.md`), end to end: a real dedicated
//! `HostedServer` that saves its own world, a real `RemoteClient`, and the same calls the window makes for a copy
//! (`PlanTakes`) and for a drawing left (`works_shelf_client`). Sign-ins are each test's own publication.
use super::*;
use crate::action_identity::InventoryMode;
use crate::block::{self, BlockId};
use crate::item::{Item, ItemStack};
use crate::item_actions::ItemNote;
use crate::joiner_actions::JoinerActions;
use crate::persona_store::Owner;
use crate::places::state::Cell;
use crate::plan::{PlanData, PlanLicense};
use crate::plan_mark::ShelfProof;
use crate::plan_take_client::{Gate, GrantFate, PlanTakes};
use crate::plan_wash::design_hash;
use crate::player_slot::PlayerSlot;
use crate::remote_client::RequestOutcome;
use crate::signet::native_signer::{Binding, Checked, Provenance, Publication};
use crate::test_integration::plan_tables::{capture, persona, root};
use crate::test_integration::push_joiner::Joiner;
use crate::test_integration::works_build as fx;
use crate::works::library_shelf::{self as shelf, proof, view, ShelfRefusal};
use crate::works::{def, pick, raise};
use crate::works_shelf_client::{self as maker, Leaving};
use crate::works_wire::{Shelf, WorkBody, WorkItemOp, WorkTarget};
use crate::world::World;
use std::path::PathBuf;

mod limits;

const AT: Cell = fx::STONE;

/// A lively Town with a raised Library of `size`, and the cell of its plaque.
fn with_library(size: u8) -> (World, Cell) {
    let mut w = World::new();
    w.pace = 2;
    fx::site_at(&mut w, AT, fx::PLACE);
    w.works.set_always_on();
    let request = pick::Request { id: def::LIBRARY, stone: AT, owner: None, tick: 400, day: 3 };
    let row = pick::pick(&mut w, &crate::block::BlockRegistry::new(), &fx::actor(1, None), &request).expect("chosen in a world that stays on");
    let stages = u8::try_from(def::work(def::LIBRARY).unwrap().stages.len()).unwrap();
    assert!(w.works.grow(row, |r| {
        (r.stage, r.step, r.size, r.finished_day) = (stages - 1, 0, size, Some(9));
        r.raisings = vec![(9, size)];
        r.stage_anchor = None;
        r.stage_starter = None;
    }));
    fx::alive(&mut w);
    let plaque = crate::works::plaque::plaque_cell(w.works.get(row).unwrap()).expect("raised");
    w.set_block(plaque.0, plaque.1, plaque.2, block::WORK_PLAQUE);
    assert!(crate::works::library::at_plaque(&w, plaque).is_some_and(|l| l.alive && l.standing));
    (w, plaque)
}

fn paper() -> Item {
    Item::Block(block::BLUEPRINT_PAPER)
}

/// A persona of the test's own joins `hs` by a signed join, as a player does.
fn sign_in(hs: &mut HostedServer) -> (Joiner, [u8; 32]) {
    let keys = nostr::Keys::generate();
    (Joiner::join_signed(hs, 2, keys.secret_key().to_secret_bytes()), keys.public_key().to_bytes())
}

/// The server, and the first seat's connection to it.
struct Link {
    _g: crate::save::WorldsRootGuard,
    hs: HostedServer,
    rc: crate::remote_client::RemoteClient,
    i: usize,
}

/// A joined seat 0 as the game holds it: its window, its takes, and a drawing on its way to the shelf.
struct Seat {
    j: Link,
    publication: &'static Publication,
    /// Its signed-in persona and that persona's own files.
    key: Option<[u8; 32]>,
    dir: PathBuf,
    plaque: [i32; 3],
    slot: PlayerSlot,
    takes: PlanTakes,
    ledger: JoinerActions,
    leaving: Option<Leaving>,
    said: Option<&'static str>,
    seq: u32,
}

impl Seat {
    /// Signed in to a server that saves its own world and runs a Library of `size`, with `papers` paper, its window shut.
    fn new(tag: &str, mode: InventoryMode, size: u8, papers: u8) -> Self {
        let name = format!("library-shelf-{tag}");
        let g = crate::save::WorldsRootGuard::new(&name);
        let mut hs = super::tests::start_room_test_server(&name, 0);
        hs.select_inventory_mode(mode).expect("a dedicated server selects the mode");
        hs.server.column_streamer = None;
        hs.server.column_refill_per_tick = 0;
        hs.server.difficulty = crate::survival::Difficulty::Peaceful;
        let (joiner, pk) = sign_in(&mut hs);
        let (mut world, plaque) = with_library(size);
        // The world this join was saved in, as a later joiner is checked against it.
        world.quest_scope = hs.server.world.quest_scope;
        hs.server.world = world;
        hs.server.set_play_mode(crate::play_mode::PlayMode::Survival);
        let mut j = Link { _g: g, hs, rc: joiner.rc, i: joiner.slot };
        for cx in -1..=1 {
            for cz in -1..=1 {
                j.hs.server.loaded_columns.insert((cx, cz));
                j.hs.hold_column_for_test(j.i, (cx, cz));
            }
        }
        assert_eq!(j.hs.server.players[j.i].verified_pubkey, Some(pk));
        let items: Vec<(usize, ItemStack)> = (papers > 0).then(|| (3, ItemStack { item: paper(), count: papers })).into_iter().collect();
        let sp = &mut j.hs.server.players[j.i];
        for (at, stack) in &items {
            sp.inventory.set_slot(*at, Some(stack.clone()));
        }
        let p = &mut sp.player;
        p.pos = glam::Vec3::new(plaque.0 as f32 + 0.5, AT.1 as f32, plaque.2 as f32 - 1.5);
        (p.velocity, p.on_ground) = (glam::Vec3::ZERO, true);
        let key = Some(pk);
        let publication: &'static Publication = Box::leak(Box::new(Publication::new()));
        publication.publish(Binding { owner: hex::encode(pk), session: None, provenance: Provenance::Challenged });
        let mut slot = PlayerSlot::new(0, glam::Vec3::ZERO, 1.0);
        slot.inventory = crate::inventory::Inventory::new();
        for (at, stack) in &items {
            slot.inventory.set_slot(*at, Some(stack.clone()));
        }
        Seat {
            j,
            publication,
            key,
            dir: root(&format!("joined-shelf-{tag}")),
            plaque: [plaque.0, plaque.1, plaque.2],
            slot,
            takes: PlanTakes::default(),
            ledger: JoinerActions::default(),
            leaving: None,
            said: None,
            seq: 0,
        }
    }

    fn maker(tag: &str) -> Self {
        Self::new(tag, InventoryMode::Mirror, raise::SIZE_LESSER, 0)
    }

    fn world(&mut self) -> &mut World {
        &mut self.j.hs.server.world
    }

    /// The person at this seat goes, and somebody else signs in and stands where they stood.
    fn next_visitor(&mut self, tag: &str) {
        let at = self.j.hs.server.players[self.j.i].player.pos;
        let (joiner, pk) = sign_in(&mut self.j.hs);
        (self.j.rc, self.j.i) = (joiner.rc, joiner.slot);
        for cx in -1..=1 {
            for cz in -1..=1 {
                self.j.hs.hold_column_for_test(self.j.i, (cx, cz));
            }
        }
        let p = &mut self.j.hs.server.players[self.j.i].player;
        (p.pos, p.velocity, p.on_ground) = (at, glam::Vec3::ZERO, true);
        self.publication.publish(Binding { owner: hex::encode(pk), session: None, provenance: Provenance::Challenged });
        (self.key, self.dir) = (Some(pk), root(&format!("joined-shelf-{tag}")));
        (self.takes, self.ledger) = (PlanTakes::default(), JoinerActions::default());
        (self.leaving, self.said) = (None, None);
    }

    /// One frame of the game's: the server's tick, the client's reads, its read, its upload and the shelf's own frame.
    fn step(&mut self, n: usize) {
        let generation = self.publication.generation();
        for _ in 0..n {
            self.j.rc.send_input(&protocol::InputPacket { health: 20.0, ..Default::default() });
            self.j.hs.tick();
            self.j.rc.poll();
            self.j.rc.plan_read_frame_at(self.slot.copy_window(), generation);
            self.j.rc.plan_upload_frame_at(generation);
            let open = self.slot.copy_window().is_some();
            if let Some(said) = maker::leaving_frame(&mut self.leaving, &mut self.j.rc, open, &self.dir) {
                self.said = Some(said);
            }
        }
        assert!(!self.j.hs.disconnected[self.j.i], "never torn down");
    }

    /// Open the shelf's window (again) and read it.
    fn open(&mut self) -> Shelf {
        let target = WorkTarget::Shelf(self.plaque);
        self.step(21);
        self.slot.open_joined_work = Some(target);
        self.slot.plaque_opening += 1;
        self.j.rc.open_work(target);
        self.step(3);
        self.shelf()
    }

    fn shelf(&self) -> Shelf {
        match self.j.rc.work_body() {
            Some(WorkBody::Shelf(s)) => s.clone(),
            other => panic!("a shelf, not {other:?}"),
        }
    }

    /// What the world's shelf holds now, by design.
    fn designs(&self) -> Vec<[u8; 32]> {
        let w = &self.j.hs.server.world;
        let library = crate::works::library::at_plaque(w, (self.plaque[0], self.plaque[1], self.plaque[2])).expect("a Library");
        shelf::list(w, &library, None).unwrap().into_iter().map(|l| l.design).collect()
    }

    /// The same question asked of the world as its own save holds it.
    fn saved_designs(&self) -> Vec<[u8; 32]> {
        let mut after = World::new();
        crate::save::load_world(&self.j.hs.server.world_name, &mut after).expect("saved");
        let library = crate::works::library::at_plaque(&self.j.hs.server.world, (self.plaque[0], self.plaque[1], self.plaque[2])).unwrap();
        shelf::list(&after, &library, None).unwrap().into_iter().map(|l| l.design).collect()
    }

    /// A building of this persona's own, captured in a world of theirs at home: the host has heard of neither it nor its
    /// mark. Told apart by `top`.
    fn draw(&self, top: BlockId) -> (PlanData, World) {
        let mut home = World::new();
        let plan = capture(&mut home, 0, top, &self.dir, Owner::Persona(self.key.expect("signed in")));
        assert!(plan.is_master && plan.mark.is_some());
        (plan, home)
    }

    /// Press "Leave it here" on `plan`, whose mark `home` knows.
    fn press(&mut self, plan: &PlanData, home: &World) {
        let (key, generation) = (self.key.expect("signed in"), self.publication.generation());
        let sent = maker::send_drawing(&mut self.j.rc, self.plaque, plan, &home.plan_tables, &self.dir, key, generation);
        self.leaving = Some(sent.expect("sent"));
        self.said = None;
    }

    /// Press it, and hear what the window says in the end.
    fn leave(&mut self, plan: &PlanData, home: &World) -> &'static str {
        self.press(plan, home);
        for _ in 0..60 {
            self.step(1);
            if let Some(said) = self.said.take() {
                return said;
            }
        }
        panic!("no answer to a drawing left");
    }

    /// Send the body alone and take the challenge that comes back, answering nothing.
    fn challenged(&mut self, plan: &PlanData, home: &World) -> (u32, ShelfProof) {
        self.press(plan, home);
        let seq = self.leaving.take().expect("on its way").seq;
        for _ in 0..40 {
            self.step(1);
            if let Some(p) = self.j.rc.plan_upload_mut().take_challenge(seq) {
                return (seq, p);
            }
        }
        panic!("no challenge");
    }

    /// Send `sig` for upload `seq` and take the answer's words.
    fn prove(&mut self, seq: u32, sig: [u8; 64]) -> &'static str {
        self.j.rc.prove_drawing(seq, sig);
        // Past another shelf's save, if there was one just now.
        self.step(super::plan_upload::SHELF_SAVE_TICKS as usize + 3);
        match self.j.rc.plan_upload_mut().take_answer(seq).expect("an answer") {
            crate::plan_upload_client::UploadAnswer::Refused { why, detail, .. } => maker::refusal_words(why, detail),
            crate::plan_upload_client::UploadAnswer::Taken { .. } => maker::LEFT,
            other => panic!("{other:?}"),
        }
    }

    fn outcome(&mut self, seq: u32) -> protocol::ItemActionOutcomePacket {
        for _ in 0..5 {
            let mut found = None;
            self.j.rc.pending_outcomes.retain(|o| match o {
                RequestOutcome::Item(out) if out.seq == seq => {
                    found = Some(out.clone());
                    false
                }
                _ => true,
            });
            if let Some(out) = found {
                return out;
            }
            self.step(1);
        }
        panic!("request {seq} was answered");
    }

    /// Press "Take a copy" on the drawing of `design`, as the window does, and take it. The copy, and its paper.
    fn copy(&mut self, design: [u8; 32]) -> Result<(PlanData, u32), String> {
        let (generation, opening) = (self.publication.generation(), self.slot.plaque_opening);
        assert!(self.j.rc.open_plan_read_in(self.plaque, Some(design), generation, opening));
        for _ in 0..100 {
            self.step(1);
            if self.j.rc.plan_read().verified().is_some() {
                break;
            }
            if let Some(why) = self.j.rc.plan_read().stopped_at(self.plaque) {
                return Err(why.words().to_string());
            }
        }
        let now = self.j.rc.next_input_seq();
        let checked = Checked::on(self.publication, generation);
        match self.takes.try_take(self.j.rc.plan_read_mut(), &self.slot, &self.ledger, true, checked, now, 600) {
            Gate::Send => {}
            other => return Err(format!("{other:?}")),
        }
        let (rc, ledger) = (&mut self.j.rc, &mut self.ledger);
        let seq = self
            .takes
            .dispatch(now, |pending, action| {
                let hand = pending.hand;
                let seq = ledger.record(pending, now);
                rc.send_request(crate::remote_client::Request::Item(protocol::ItemActionPacket { seq, action, events_applied: u32::MAX, hand }));
                Some(seq)
            })
            .expect("sent");
        let out = self.outcome(seq);
        let _ = self.ledger.take(seq);
        let home = self.dir.clone();
        let paper = match self.takes.on_outcome(&out, &mut self.slot, &home) {
            crate::plan_take_client::Answered::Accepted { paper, .. } => u32::from(paper),
            other => return Err(format!("{other:?} note {}", out.note)),
        };
        for _ in 0..5 {
            for grant in std::mem::take(&mut self.j.rc.pending_grants) {
                if let GrantFate::Plan(body) = self.takes.on_grant(&grant) {
                    // The client has taken in both events, so the server's copy of its bag moves on past them.
                    crate::window_events::apply_through(&mut self.j.hs.server.players[self.j.i], grant.window_event, 0);
                    return Ok((body, paper));
                }
            }
            self.step(1);
        }
        panic!("no grant");
    }

    /// Press "Yes, take it down" on the drawing of `design` in the open window.
    fn take_down(&mut self, design: [u8; 32]) -> (bool, u8) {
        let row = self.shelf().rows.as_slice().iter().position(|r| r.design == design).expect("on the shelf");
        let (opening, offer) = self.j.rc.work_opening_offer().expect("open");
        self.seq += 1;
        let seq = 10_000 + self.seq;
        let action = protocol::ItemAction::Work { stone: self.plaque, opening, op: WorkItemOp::TakeDown { offer, slot: row as u8 } };
        self.j.rc.send_item_action(&protocol::ItemActionPacket { seq, action, events_applied: u32::MAX, hand: crate::hands::Hand::Main });
        let out = self.outcome(seq);
        (out.accepted, out.note)
    }

    /// What the server's copy of this joiner holds of `item`.
    fn held(&self, item: &Item) -> u32 {
        let bag = &self.j.hs.server.players[self.j.i].inventory;
        bag.slots_iter().flatten().filter(|s| s.item == *item).map(|s| u32::from(s.count)).sum()
    }

    /// How many of `plan` the server's copy of this joiner's bag holds: a stand-in by its marker, as no body crosses.
    fn plans_held(&self, plan: &PlanData) -> usize {
        let bag = &self.j.hs.server.players[self.j.i].inventory;
        let same = |i: &Item| matches!(i, Item::Plan(p) if crate::plan::marker(p) == crate::plan::marker(plan));
        bag.slots_iter().flatten().filter(|s| same(&s.item)).count()
    }
}

const fn no(note: ItemNote) -> (bool, u8) {
    (false, note as u8)
}

/// Look, leave, copy, take down, by a maker who has never saved this world a thing: what they drew at home goes on the
/// shelf with their mark, is in the world's own save before they are told so, is free to copy while the place is lively,
/// and comes down when they say. The copies stay with whoever took one.
#[test]
fn a_joined_maker_leaves_a_drawing_and_takes_it_down_and_the_copies_stay() {
    let mut s = Seat::maker("whole");
    let empty = s.open();
    assert!(empty.rows.as_slice().is_empty() && empty.may_leave && empty.free && empty.quiet.is_none() && empty.note.is_none());
    let (plan, home) = s.draw(block::OAK_PLANKS);
    let design = design_hash(&plan);
    assert_eq!(s.leave(&plan, &home), maker::LEFT);
    assert_eq!((s.designs(), s.saved_designs()), (vec![design], vec![design]), "on the shelf, and in the save already");

    let shown = s.open();
    let row = &shown.rows.as_slice()[0];
    assert_eq!((row.design, row.name.as_str().unwrap(), row.yours), (design, crate::plan_wash::name_of(&design).as_str(), true));
    let (copy, paper) = s.copy(design).expect("a copy");
    assert_eq!((copy.license, copy.is_master, copy.mark, paper), (PlanLicense::LibraryCopy, false, plan.mark, 0));
    assert_eq!(copy.cells, plan.cells, "the building itself");
    assert_eq!(s.plans_held(&copy), 1, "the server's copy of the bag holds the same Plan");
    let folio = crate::folio::load(&s.dir, Owner::Persona(s.key.unwrap()));
    assert!(folio.entries().iter().any(|e| e.design_hash == design));

    s.open();
    assert_eq!(s.take_down(design), (true, 0));
    assert!(s.designs().is_empty() && s.saved_designs().is_empty(), "down, and saved so");
    assert!(s.open().rows.as_slice().is_empty());
    assert_eq!(s.plans_held(&copy), 1, "a copy already taken stays");
    assert!(s.copy(design).is_err(), "and no new one is made");
    assert_eq!(s.leave(&plan, &home), maker::LEFT, "the maker may leave it again");
}

/// 2026-12 security review (A4): a drawing left in a Library is a Plan from outside. Under `host` or `members` (a joiner
/// on a dedicated server is neither) it is refused and nothing reaches the shelf; under `anyone` it is left. The final
/// security review, L8: the joiner is told the server's operator has not opened it to Plans from outside.
#[test]
fn a_drawing_left_in_a_library_asks_the_plans_from_outside_policy() {
    use crate::plans_from_outside::PlansFromOutside;
    let mut s = Seat::maker("outside");
    let (plan, home) = s.draw(block::OAK_PLANKS);
    let refused = maker::refusal_words(crate::plan_upload_wire::UploadRefusal::RefusedMark, crate::plan_upload_wire::OUTSIDE_CLOSED);
    assert_eq!(refused, crate::plan_upload_wire::OUTSIDE_CLOSED_WORDS);
    for policy in [PlansFromOutside::Host, PlansFromOutside::Members] {
        s.j.hs.server.plans_from_outside = policy;
        s.open();
        assert_eq!(s.leave(&plan, &home), refused, "{policy:?}");
        assert!(s.designs().is_empty() && s.saved_designs().is_empty(), "{policy:?}: nothing on the shelf");
    }
    s.j.hs.server.plans_from_outside = PlansFromOutside::Anyone;
    s.open();
    assert_eq!(s.leave(&plan, &home), maker::LEFT);
    assert_eq!(s.designs(), vec![design_hash(&plan)]);
}

/// A signature answers the one challenge it was made for. An old one, another maker's, and one for nothing keep no row,
/// no body and no mark's row; each uses its challenge up.
#[test]
fn a_stale_replayed_or_foreign_signature_leaves_nothing() {
    let mut s = Seat::maker("proof");
    s.open();
    let (plan, home) = s.draw(block::OAK_PLANKS);
    let key = s.key.unwrap();
    let sign = |s: &Seat, p: &ShelfProof| proof::sign(&s.dir, Owner::Persona(key), p).expect("the maker's secret");

    let (first, asked) = s.challenged(&plan, &home);
    assert!(s.world().plan_tables.marks.is_empty(), "a challenge writes nothing");
    let old = sign(&s, &asked);
    assert_eq!(s.prove(first, old), maker::LEFT);
    s.open();
    assert_eq!(s.take_down(design_hash(&plan)), (true, 0));
    let marks = s.world().plan_tables.marks.clone();

    // Replayed against the next challenge for the same drawing.
    let (second, asked) = s.challenged(&plan, &home);
    assert_eq!(s.prove(second, old), ShelfRefusal::Failed.words());
    assert!(s.designs().is_empty());
    assert_eq!(s.world().plan_tables.marks, marks);
    // The right answer, too late: the wrong one used the challenge up.
    let late = sign(&s, &asked);
    s.j.rc.prove_drawing(second, late);
    s.step(30);
    assert!(s.designs().is_empty());

    // Not answered in time.
    let (third, asked) = s.challenged(&plan, &home);
    let sig = sign(&s, &asked);
    s.step(super::plan_upload::PROVE_TICKS as usize + 5);
    assert_eq!(s.prove(third, sig), ShelfRefusal::Stale.words());
    assert!(s.designs().is_empty());
}

/// Who holds a copy, whoever they are, is not its maker: their game will not offer it, and a game that claims the body is
/// a Master and signs with a mark of its own is refused by the host.
#[test]
fn the_holder_of_a_copy_cannot_leave_it() {
    let mut s = Seat::maker("holder");
    s.open();
    let (plan, home) = s.draw(block::OAK_PLANKS);
    let (maker_key, maker_dir) = (s.key.unwrap(), s.dir.clone());
    // Somebody else signs in at the same seat, holding the maker's Plan.
    let other = persona();
    (s.key, s.dir) = (Some(other), root("joined-shelf-other"));
    s.j.hs.server.players[s.j.i].verified_pubkey = Some(other);
    s.open();
    let copy = crate::plan_copy::as_held(crate::plan_wash::washed(&plan), true);
    assert_eq!(maker::maker_row(&copy, &home.plan_tables, &s.dir, other), Err(ShelfRefusal::Copy));
    assert_eq!(maker::maker_row(&plan, &home.plan_tables, &s.dir, other), Err(ShelfRefusal::NotYours));
    let mut slot = PlayerSlot::new(0, glam::Vec3::ZERO, 1.0);
    slot.inventory = crate::inventory::Inventory::new();
    slot.inventory.set_slot(0, Some(ItemStack { item: Item::Plan(Box::new(plan.clone())), count: 1 }));
    slot.inventory.set_slot(1, Some(ItemStack { item: Item::Plan(Box::new(copy)), count: 1 }));
    let mut desk = maker::ShelfDesk::default();
    assert!(desk.own(&slot, &s.dir, Owner::Persona(other)).is_empty(), "nothing of theirs to leave");
    assert_eq!(desk.own(&slot, &maker_dir, Owner::Persona(maker_key)).iter().map(|o| o.slot).collect::<Vec<_>>(), [0], "the maker's Master alone");
    assert!(desk.own(&slot, &maker_dir, Owner::SignedOut).is_empty());

    // A changed game sends the body all the same, and answers with a secret of its own.
    let (blob, form) = maker::upload_for(&plan, &home.plan_tables, &maker_dir, maker_key).unwrap();
    let purpose = crate::plan_upload_wire::UploadPurpose::Leave { plaque: s.plaque };
    let generation = s.publication.generation();
    let seq = s.j.rc.open_plan_upload(purpose, blob, form, generation).unwrap();
    s.step(20);
    let asked = s.j.rc.plan_upload_mut().take_challenge(seq).expect("the host asks whoever claims it");
    assert_eq!(asked.persona, other);
    let (theirs, _) = s.draw(block::STONE);
    let mut forged = asked;
    forged.mark = theirs.mark.unwrap();
    let sig = proof::sign(&s.dir, Owner::Persona(other), &forged).unwrap();
    assert_eq!(s.prove(seq, sig), ShelfRefusal::Failed.words());
    assert!(s.designs().is_empty() && s.world().plan_tables.marks.is_empty());
}

/// A game signs only for the drawing its own player chose, as the persona they chose it as.
#[test]
fn a_client_signs_nothing_but_the_drawing_it_chose() {
    let mut s = Seat::maker("choice");
    s.open();
    let (plan, home) = s.draw(block::OAK_PLANKS);
    s.press(&plan, &home);
    let leaving = s.leaving.unwrap();
    s.leaving = None;
    s.step(20);
    let asked = s.j.rc.plan_upload_mut().take_challenge(leaving.seq).unwrap();
    assert!(maker::answer_for(&leaving, &asked, &s.dir).is_ok());
    let wrong: [fn(&mut ShelfProof); 4] = [
        |p| p.act = crate::plan_mark::ShelfAct::TakeDown,
        |p| p.design_hash[0] ^= 1,
        |p| p.mark.0[0] ^= 1,
        |p| p.persona[0] ^= 1,
    ];
    for change in wrong {
        let mut p = asked;
        change(&mut p);
        assert_eq!(maker::answer_for(&leaving, &p, &s.dir), Err(ShelfRefusal::Failed), "{p:?}");
    }
}

/// A quiet place keeps its drawings: a copy costs 1 Blueprint Paper and nothing new is taken.
#[test]
fn a_quiet_place_still_gives_copies_for_paper_and_takes_nothing_new() {
    let mut s = Seat::new("quiet", InventoryMode::Mirror, raise::SIZE_LESSER, 1);
    s.open();
    let (plan, home) = s.draw(block::OAK_PLANKS);
    let design = design_hash(&plan);
    assert_eq!(s.leave(&plan, &home), maker::LEFT);
    let quiet = |s: &mut Seat| s.world().places.places.get_mut(&fx::PLACE).unwrap().life = 0;
    quiet(&mut s);
    let shown = s.open();
    quiet(&mut s);
    assert!(!shown.free && !shown.may_leave && shown.rows.as_slice().len() == 1);
    assert_eq!(shown.quiet.as_ref().and_then(|l| l.as_str().ok()), Some(view::QUIET));
    let (_, paid) = s.copy(design).expect("a paid copy");
    assert_eq!((paid, s.held(&paper())), (1, 0));
    assert!(s.copy(design).is_err(), "no paper, no copy");
    let (second, home) = s.draw(block::DIRT);
    assert_eq!(s.leave(&second, &home), ShelfRefusal::Quiet.words());
    assert_eq!(s.designs(), [design]);
}

/// A full shelf offers no place and takes nothing, and has one again when a drawing comes down.
#[test]
fn a_full_shelf_takes_no_more_until_one_comes_down() {
    let mut s = Seat::maker("full");
    let key = s.key.unwrap();
    let (dir, plaque) = (s.dir.clone(), (s.plaque[0], s.plaque[1], s.plaque[2]));
    let hs = &mut s.j.hs.server;
    let library = crate::works::library::at_plaque(&hs.world, plaque).unwrap();
    let mut first = None;
    let another = persona();
    for i in 0..shelf::LESSER_DRAWINGS {
        // Half of them are somebody else's: no visitor's own may fill more.
        let who = Owner::Persona(if i % 2 == 0 { key } else { another });
        let top = [block::STONE, block::DIRT, block::OAK_PLANKS, block::GLASS][i % 4];
        // Each its own shape: the row grows longer every fourth time.
        let plan = crate::test_integration::plan_tables::capture_row(&mut hs.world, 100 + 20 * i as i32, 2 + (i / 4) as i32, top, &dir, who);
        let left = proof::leave_as_local_seat(&mut hs.world, &hs.ecs, &library, &dir, who, &plan).expect("room");
        shelf::settle(&mut hs.world, left);
        first.get_or_insert(design_hash(&plan));
    }
    let shown = s.open();
    assert_eq!(shown.rows.as_slice().len(), shelf::LESSER_DRAWINGS);
    assert!(!shown.may_leave);
    assert_eq!(shown.note.as_ref().and_then(|l| l.as_str().ok()), Some(ShelfRefusal::ShelfFull.words()));
    let (plan, home) = s.draw(block::COBBLESTONE);
    assert_eq!(s.leave(&plan, &home), ShelfRefusal::ShelfFull.words());
    assert_eq!(s.take_down(first.unwrap()), (true, 0));
    assert!(s.open().may_leave);
    assert_eq!(s.leave(&plan, &home), maker::LEFT);
}

/// A world that could not be saved keeps nothing it was given and gives up nothing it held, and says so.
#[test]
fn a_save_that_fails_withdraws_the_drawing_and_puts_back_the_one_taken_down() {
    let mut s = Seat::maker("save-fails");
    s.open();
    let (plan, home) = s.draw(block::OAK_PLANKS);
    let design = design_hash(&plan);
    let said = crate::save_format::with_world_dat_cap(1, || s.leave(&plan, &home));
    assert_eq!(said, ShelfRefusal::NotSaved.words());
    assert!(s.designs().is_empty() && s.world().plan_keep.is_empty(), "no row and no body");
    assert!(s.world().plan_tables.marks.is_empty(), "nor the mark's row");
    assert_eq!(s.leave(&plan, &home), maker::LEFT, "and then it is");

    s.open();
    assert_eq!(crate::save_format::with_world_dat_cap(1, || s.take_down(design)), no(ItemNote::DrawingStays));
    assert_eq!((s.designs(), s.saved_designs()), (vec![design], vec![design]));
    s.step(200);
    s.open();
    assert_eq!(s.take_down(design), (true, 0));
}

/// Anybody may look and copy. Only the one who left a drawing takes it down, and only somebody signed in leaves one.
#[test]
fn others_may_copy_and_not_take_down_and_a_guest_is_told_to_sign_in() {
    let mut s = Seat::maker("others");
    s.open();
    let (plan, home) = s.draw(block::OAK_PLANKS);
    let design = design_hash(&plan);
    assert_eq!(s.leave(&plan, &home), maker::LEFT);

    s.j.hs.server.players[s.j.i].verified_pubkey = Some(persona());
    let shown = s.open();
    assert!(!shown.rows.as_slice()[0].yours && shown.may_leave);
    assert_eq!(s.take_down(design), no(ItemNote::NotYourDrawing));
    assert!(s.copy(design).is_ok());

    s.j.hs.server.players[s.j.i].verified_pubkey = None;
    let shown = s.open();
    assert!(!shown.rows.as_slice()[0].yours && !shown.may_leave);
    assert_eq!(shown.note.as_ref().and_then(|l| l.as_str().ok()), Some(view::SIGN_IN_TO_LEAVE));
    assert!(s.copy(design).is_ok(), "a guest may take a copy");
    assert_eq!(s.take_down(design), no(ItemNote::SignInToHelp));
    let (second, home) = s.draw(block::DIRT);
    assert_eq!(s.leave(&second, &home), view::SIGN_IN_TO_LEAVE);
    assert_eq!(s.designs(), [design]);
}

/// A Strict seat looks, and is told in one line that it takes and leaves nothing here; nothing it sends does either.
#[test]
fn a_strict_seat_looks_and_is_told_one_line() {
    let mut s = Seat::new("strict", InventoryMode::Strict, raise::SIZE_LESSER, 0);
    let shown = s.open();
    assert!(!shown.may_leave);
    assert_eq!(shown.note.as_ref().and_then(|l| l.as_str().ok()), Some(view::LOOK_ONLY));
    let (plan, home) = s.draw(block::OAK_PLANKS);
    s.press(&plan, &home);
    s.step(40);
    assert!(s.designs().is_empty() && s.said != Some(maker::LEFT), "{:?}", s.said);
}

/// The window shut before the maker signed: the drawing stays in the bag and nothing waits on the host.
#[test]
fn closing_the_window_before_the_signature_leaves_nothing() {
    let mut s = Seat::maker("shut");
    s.open();
    let (plan, home) = s.draw(block::OAK_PLANKS);
    s.press(&plan, &home);
    s.slot.open_joined_work = None;
    s.step(20);
    assert_eq!((s.leaving, s.said), (None, None));
    assert!(s.designs().is_empty());
    s.open();
    assert_eq!(s.leave(&plan, &home), maker::LEFT);
}

/// A mark's record left with the joined world it was made in. The folio keeps it; without that the same secret makes the
/// same mark again. Either way the host takes the drawing.
#[test]
fn a_drawing_made_on_a_visit_is_left_after_its_record_has_gone() {
    let mut s = Seat::maker("forgot");
    s.open();
    let (plan, home) = s.draw(block::OAK_PLANKS);
    let key = s.key.unwrap();
    let nothing = World::new();
    let (mark, row) = maker::maker_row(&plan, &nothing.plan_tables, &s.dir, key).expect("signed again");
    assert_eq!((Some(mark), row.ancestors.len()), (plan.mark, 0));
    let kept = crate::folio::entry_for(&plan, plan.mark, &home.plan_tables);
    crate::folio::record(&s.dir, Owner::Persona(key), kept);
    let (_, row) = maker::maker_row(&plan, &nothing.plan_tables, &s.dir, key).expect("from the folio");
    assert_eq!(row, home.plan_tables.marks[&mark]);
    assert_eq!(s.leave(&plan, &nothing), maker::LEFT);
}

/// Another seat beside the first, signed in, with a drawing of its own.
struct Another {
    rc: crate::remote_client::RemoteClient,
    key: [u8; 32],
    dir: PathBuf,
    leaving: Option<Leaving>,
    said: Option<&'static str>,
}

/// One tick for the first seat (whose own frame runs in it) and every other.
fn step_all(s: &mut Seat, others: &mut [Another]) {
    for o in others.iter_mut() {
        o.rc.send_input(&protocol::InputPacket { health: 20.0, ..Default::default() });
    }
    s.step(1);
    for o in others.iter_mut() {
        o.rc.poll();
        o.rc.plan_upload_frame_at(1);
        if let Some(said) = maker::leaving_frame(&mut o.leaving, &mut o.rc, true, &o.dir) {
            o.said = Some(said);
        }
    }
}

fn join_another(s: &mut Seat, tag: usize) -> Another {
    let (joiner, key) = sign_in(&mut s.j.hs);
    let at = s.j.hs.server.players[s.j.i].player.pos;
    let sp = &mut s.j.hs.server.players[joiner.slot];
    (sp.player.pos, sp.player.velocity, sp.player.on_ground) = (at, glam::Vec3::ZERO, true);
    Another { rc: joiner.rc, key, dir: root(&format!("joined-shelf-many-{tag}")), leaving: None, said: None }
}

/// A big world's save takes a while, so its shelves wait longer for the next one.
#[test]
fn a_slow_save_keeps_the_shelves_waiting_longer() {
    use super::plan_upload::{PlanUploads, SHELF_SAVE_TICKS, shelf_wait};
    let ms = std::time::Duration::from_millis;
    assert_eq!(shelf_wait(ms(5)), SHELF_SAVE_TICKS);
    assert_eq!(shelf_wait(ms(50)), SHELF_SAVE_TICKS);
    assert_eq!(shelf_wait(ms(500)), 200);
    let mut uploads = PlanUploads::default();
    uploads.shelf_saved(100, ms(0));
    uploads.shelf_save_took = ms(500);
    assert!(!uploads.shelf_may_save(299));
    assert!(uploads.shelf_may_save(300));
}

/// Every save a shelf asks for writes the world, so the whole server makes one in 20 ticks at most, however many ask.
/// Signed drawings wait their turn and all get there; a press to take one down is told to wait, and costs nothing.
#[test]
fn many_seats_together_save_the_world_once_in_twenty_ticks() {
    let mut s = Seat::maker("many");
    s.open();
    let (mine, home) = s.draw(block::OAK_PLANKS);
    assert_eq!(s.leave(&mine, &home), maker::LEFT);
    s.open();
    let mut others: Vec<Another> = (0..4).map(|n| join_another(&mut s, n)).collect();
    s.step(super::plan_upload::SHELF_SAVE_TICKS as usize);
    s.j.hs.plan_uploads.shelf_saves.clear();

    for (n, o) in others.iter_mut().enumerate() {
        let mut theirs = World::new();
        let top = [block::STONE, block::DIRT, block::COBBLESTONE, block::GLASS][n];
        let plan = capture(&mut theirs, 0, top, &o.dir, Owner::Persona(o.key));
        o.rc.open_work(WorkTarget::Shelf(s.plaque));
        o.leaving = Some(maker::send_drawing(&mut o.rc, s.plaque, &plan, &theirs.plan_tables, &o.dir, o.key, 1).expect("sent"));
    }
    while s.j.hs.plan_uploads.shelf_saves.is_empty() {
        step_all(&mut s, &mut others);
        assert!(others.iter().all(|o| o.said.is_none_or(|w| w == maker::LEFT)));
    }
    // Somebody's has just been saved: the maker's press has to wait, and spends nothing.
    let (i, design) = (s.j.i, design_hash(&mine));
    let tokens = |s: &Seat| format!("{:?}", s.j.hs.plan_uploads.seats[&i].bucket);
    let before = tokens(&s);
    assert_eq!(s.take_down(design), no(ItemNote::InAMoment));
    assert_eq!(tokens(&s), before, "a press too soon is free");
    for _ in 0..100 {
        step_all(&mut s, &mut others);
    }
    assert!(others.iter().all(|o| o.said == Some(maker::LEFT)), "{:?}", others.iter().map(|o| o.said).collect::<Vec<_>>());
    let saves = &s.j.hs.plan_uploads.shelf_saves;
    assert_eq!(saves.len(), 4, "one save a drawing, and none for the press that waited: {saves:?}");
    assert!(saves.windows(2).all(|w| w[1] - w[0] >= super::plan_upload::SHELF_SAVE_TICKS), "{saves:?}");
    assert_eq!(s.designs().len(), 5);
    s.step(21);
    s.open();
    assert_eq!(s.take_down(design), (true, 0));
}

/// A signed drawing waits for its save past the time an unsigned one is forgotten, and can still be called back.
#[test]
fn a_signed_drawing_does_not_run_out_while_it_waits() {
    let mut s = Seat::maker("waits");
    s.open();
    let (plan, home) = s.draw(block::OAK_PLANKS);
    let hold = |s: &mut Seat, n: u64| {
        let now = s.j.hs.server_tick;
        s.j.hs.plan_uploads.hold_shelf_saves(now + n);
    };
    hold(&mut s, super::plan_upload::PROVE_TICKS + 50);
    s.press(&plan, &home);
    s.step(super::plan_upload::PROVE_TICKS as usize + 40);
    assert!(s.leaving.is_some_and(|l| l.signed) && s.said.is_none() && s.designs().is_empty());
    s.step(60);
    assert_eq!((s.said.take(), s.designs().len()), (Some(maker::LEFT), 1));

    let (second, home) = s.draw(block::DIRT);
    hold(&mut s, 100);
    s.press(&second, &home);
    s.step(40);
    assert!(s.leaving.take().is_some_and(|l| l.signed));
    s.j.rc.cancel_plan_upload();
    s.step(120);
    assert_eq!(s.designs().len(), 1, "called back before its save");
}
