//! Tier 3 S1 — freedom from hunger for a joiner (T §6.1, §6.5), on a REAL `RemoteClient` joined
//! to a REAL `HostedServer`, in Mirror and in Strict: in a Camp (a place whose Food is Plentiful)
//! food fills more, hunger comes slower and healing comes faster, the server decides it from its
//! own Place table at the body (a guest is fed), the client predicts it from the Places it was
//! told of, and a body that walks out is on the plain rules the same tick, with its timers kept.
use super::c3d_client_edit_tests::{joined, Joined, CELLS};
use crate::action_identity::InventoryMode;
use crate::hosted_server::HostedServer;
use crate::item::{Item, ItemStack, MaterialId};
use crate::item_actions::food_worth;
use crate::places::state::{PlaceKey, Rung, RungState, FULL};
use crate::protocol;
use crate::test_integration::places_joined::{cell_beside, founded_by_the_host, rig};
use crate::test_integration::push_joiner::Joiner;

fn bread() -> Item {
    Item::Material(MaterialId::Bread)
}

/// One joined seat in either mode: the server, how the seat ticks, how it asks to eat, and what
/// its client predicts.
trait Seat {
    fn hs(&mut self) -> &mut HostedServer;
    fn slot(&self) -> usize;
    /// One server tick, with the seat's client taking in what it was sent.
    fn tick(&mut self);
    /// The seat asks to eat the bread in hotbar slot 0.
    fn eat(&mut self);
    /// `places_client::boons_at(..).fed` at the body's column, from the Places the client was told of.
    fn client_fed(&self) -> bool;
    fn mode(&self) -> InventoryMode;
}

struct MirrorSeat {
    _g: crate::save::WorldsRootGuard,
    hs: HostedServer,
    j: Joiner,
    slot: usize,
    seq: u32,
}

impl Seat for MirrorSeat {
    fn hs(&mut self) -> &mut HostedServer {
        &mut self.hs
    }
    fn slot(&self) -> usize {
        self.slot
    }
    fn tick(&mut self) {
        self.j.ack();
        self.hs.tick();
        self.j.take_in();
    }
    fn eat(&mut self) {
        self.seq += 1;
        let item = bread();
        let (held_kind, held_id) = crate::inventory::item_to_ref(&item).to_wire();
        let pkt = protocol::ItemActionPacket {
            seq: self.seq,
            action: protocol::ItemAction::Eat { hotbar_slot: 0, held_kind, held_id, held_full: crate::inventory::item_to_wire_full(&item) },
            events_applied: u32::MAX,
            hand: crate::hands::Hand::Main,
        };
        self.j.rc.send_item_action(&pkt);
        self.tick();
    }
    fn client_fed(&self) -> bool {
        let p = self.hs.server.players[self.slot].player.pos;
        crate::places_client::boons_at(self.j.rc.remote_places(), 2, false, p.x.floor() as i32, p.z.floor() as i32).fed
    }
    fn mode(&self) -> InventoryMode {
        self.j.rc.inventory_mode
    }
}

struct StrictSeat(Joined);

impl Seat for StrictSeat {
    fn hs(&mut self) -> &mut HostedServer {
        &mut self.0.hs
    }
    fn slot(&self) -> usize {
        self.0.i
    }
    fn tick(&mut self) {
        self.0.pump();
    }
    fn eat(&mut self) {
        use crate::joiner_actions::{Asked, Pending};
        let j = &mut self.0;
        let item = j.inv.slot(0).map(|s| s.item.clone());
        let (held_kind, held_id) = item.as_ref().map_or(protocol::ItemRef::Empty.to_wire(), |i| crate::inventory::item_to_ref(i).to_wire());
        let held_full = item.as_ref().map_or(protocol::WireItem::None, crate::inventory::item_to_wire_full);
        let pending = Pending { kind: Asked::Eat, mob: None, hotbar_slot: 0, held: item, hand: crate::hands::Hand::Main };
        let packet = protocol::ItemActionPacket { seq: 0, action: protocol::ItemAction::Eat { hotbar_slot: 0, held_kind, held_id, held_full }, events_applied: 0, hand: crate::hands::Hand::Main };
        crate::strict_requests::route_item(Some(&mut j.rc), &mut j.ui, &j.inv, &j.armour, &None, &mut j.actions, pending, packet)
            .expect("routed")
            .expect("a Strict seat sends the eat typed");
        j.pump();
    }
    fn client_fed(&self) -> bool {
        let p = self.0.hs.server.players[self.0.i].player.pos;
        crate::places_client::boons_at(self.0.rc.remote_places(), 2, false, p.x.floor() as i32, p.z.floor() as i32).fed
    }
    fn mode(&self) -> InventoryMode {
        self.0.rc.inventory_mode
    }
}

/// The place at `key` is alive and its Food Plentiful, whatever the Places step did since.
fn make_camp(hs: &mut HostedServer, key: PlaceKey) {
    let p = hs.server.world.places.places.get_mut(&key).expect("the place");
    p.life_known = true;
    p.life = 900;
    p.rungs[Rung::Food.index()] = RungState { progress: FULL, plentiful: true };
}

fn body(s: &mut impl Seat) -> &mut crate::server::ServerPlayer {
    let slot = s.slot();
    &mut s.hs().server.players[slot]
}

fn move_to(s: &mut impl Seat, pos: glam::Vec3) {
    body(s).player.pos = pos;
}

/// The whole of §6.1 for one seat standing in a Camp at `key`, then walking out of it.
fn a_camp_feeds_a_seat(s: &mut impl Seat, key: PlaceKey) {
    let mode = s.mode();
    let inside = body(s).player.pos;
    let outside = inside + glam::Vec3::new(160.0, 0.0, 0.0); // ten columns away
    let v = bread().food_value().expect("bread is food");
    let (more, plain) = (food_worth(v, true), v);
    assert!(more > plain, "{mode:?}: the camp's bread is worth more");
    let to_hunger = |h: f32| h as u8;
    // The camp is made first so the place's next beat tells the client what it is.
    make_camp(s.hs(), key);
    for _ in 0..45 {
        s.tick();
    }
    make_camp(s.hs(), key);
    let slot = s.slot();
    s.hs().server.world.places.places.get_mut(&key).expect("the place").members.clear();
    assert!(s.hs().server.body_fed(slot), "{mode:?}: the authority reads the body as fed (a guest: it holds no row in the place)");
    assert!(s.client_fed(), "{mode:?}: the client predicts it from the Places it was told of");
    assert!(s.hs().server.world.places.places[&key].members.is_empty(), "{mode:?}: nobody is a member");

    // Feeding: the same bread, in and out of the camp.
    let (h0, hp0) = (2u8, 5.0f32);
    for (label, pos, gain) in [("in the camp", inside, more), ("outside", outside, plain)] {
        move_to(s, pos);
        s.tick();
        assert_eq!(s.hs().server.body_fed(slot), pos == inside, "{mode:?} {label}");
        assert_eq!(s.client_fed(), pos == inside, "{mode:?} {label}: the prediction follows the body");
        let b = body(s);
        b.combat.hunger = h0;
        b.combat.health = hp0;
        b.eat_cooldown = 0;
        s.eat();
        s.tick();
        let b = body(s);
        assert_eq!(b.combat.hunger, h0 + to_hunger(gain), "{mode:?} {label}: hunger");
        assert_eq!(b.combat.health, hp0 + gain, "{mode:?} {label}: health");
    }

    // Hunger comes slower, and a timer that crosses the edge keeps its count: 590 ticks in, 30
    // ticks in the camp lose nothing; the first tick outside loses a point at once.
    move_to(s, inside);
    make_camp(s.hs(), key);
    let b = body(s);
    (b.combat.hunger, b.combat.health, b.combat.hunger_drain_ticks, b.combat.regen_ticks) = (20, 20.0, 590, 0);
    for _ in 0..30 {
        s.tick();
    }
    assert!(s.hs().server.body_fed(slot), "{mode:?}: still in the camp");
    assert_eq!(body(s).combat.hunger, 20, "{mode:?}: 620 ticks on the timer and no drain while fed");
    move_to(s, outside);
    s.tick();
    assert_eq!(body(s).combat.hunger, 19, "{mode:?}: out of the camp the timer is over 600: a point at once");

    // Healing is faster at the same cost of one hunger point (40 ticks in, 80 out).
    move_to(s, inside);
    make_camp(s.hs(), key);
    let b = body(s);
    (b.combat.hunger, b.combat.health, b.combat.hunger_drain_ticks, b.combat.regen_ticks) = (20, 10.0, 0, 0);
    for _ in 0..40 {
        s.tick();
    }
    assert_eq!((body(s).combat.health, body(s).combat.hunger), (11.0, 19), "{mode:?}: one pulse in 40 fed ticks, one hunger point");
    move_to(s, outside);
    let b = body(s);
    (b.combat.hunger, b.combat.health, b.combat.regen_ticks) = (20, 10.0, 0);
    for _ in 0..79 {
        s.tick();
    }
    assert_eq!(body(s).combat.health, 10.0, "{mode:?}: no pulse yet outside, 79 ticks on");
    s.tick();
    assert_eq!((body(s).combat.health, body(s).combat.hunger), (11.0, 19), "{mode:?}: the 80th plain tick heals");
}

#[test]
fn food_fills_more_and_hunger_comes_slower_in_a_camp_for_a_mirror_and_a_strict_joiner() {
    // Mirror: a dedicated Survival server at pace Steady; the joiner is a guest.
    let (_g, mut hs, mut j, slot) = rig("fed", false);
    let cell = cell_beside(&hs, slot, 2, 0, 0);
    let key = founded_by_the_host(&mut hs, cell);
    hs.server.players[slot].inventory.set_slot(0, Some(ItemStack::new_material(MaterialId::Bread, 32)));
    j.changes_seen.clear();
    let mut mirror = MirrorSeat { _g, hs, j, slot, seq: 0 };
    assert_eq!(mirror.mode(), InventoryMode::Mirror);
    a_camp_feeds_a_seat(&mut mirror, key);

    // Strict: the same rules through a typed Eat (`serve_strict_eat`).
    let mut strict = joined("fed", &[(0, ItemStack::new_material(MaterialId::Bread, 32))], true);
    strict.hs.server.set_play_mode(crate::play_mode::PlayMode::Survival);
    strict.hs.server.world.pace = 2;
    let cell = CELLS[0];
    strict.hs.server.world.set_block(cell[0], cell[1], cell[2], crate::block::HEARTH);
    let key = PlaceKey::new(cell[0].div_euclid(16), cell[2].div_euclid(16));
    strict.hs.server.world.places.found_hearth(key, None, (cell[0], cell[1], cell[2]), 0).expect("a place");
    let mut strict = StrictSeat(strict);
    assert_eq!(strict.mode(), InventoryMode::Strict);
    a_camp_feeds_a_seat(&mut strict, key);
}
