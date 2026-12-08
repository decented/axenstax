//! Tier 3 S5, review of the S5 diff M4 — the Strict half of the joined fuel chest on a REAL `RemoteClient`,
//! on a dedicated server and on a lending host. The client half is the game's own: its bag is its own
//! (`Inventory`, built only from what the server sends), its view of the open chest is a
//! `SharedContainer` built from the server's `ContainerOpened` and kept by its `WindowSlotSet`s
//! (`container_window::apply_slot_set`), each applied in event order as `GameState::apply_window_inbox`
//! applies it, and it opens and clicks through the reserving entry points the game calls
//! (`CraftingUi::open_container_joined`, `apply_container_click_joined`). Nothing is cloned from the
//! server's copy. The tests that predict from the server's copy stay in `c3d_container_tests.rs`.

use super::*;
use crate::action_identity::InventoryMode;
use crate::block::{AIR, STONE};
use crate::container_window::{ContainerClick, ContainerData, ContainerKind, SharedContainer};
use crate::item::{Item, ItemStack, MaterialId};
use crate::remote_client::{ConnectionState, RemoteClient, RequestOutcome};
use crate::sim_lend::OwnedSimParts;
use crate::window::{ClickCtx, Station};
use crate::window_events::InboxItem;

/// The Bloomery: one block east of the joiner's feet (40.5, 80, 40.5), its fuel chest above (in reach),
/// its Lever east, an unpowered Stone Mill four blocks east to feed it, an opened empty chest below.
const B: [i32; 3] = [41, 80, 40];
const FUEL: [i32; 3] = [41, 81, 40];
const OUT: [i32; 3] = [41, 79, 40];

struct Seat {
    _g: crate::save::WorldsRootGuard,
    hs: HostedServer,
    host: Option<OwnedSimParts>,
    rc: RemoteClient,
    i: usize,
    inv: crate::inventory::Inventory,
    armour: [Option<crate::armour::ArmourItem>; 4],
    offhand: Option<ItemStack>,
    ui: crate::craft_ui::CraftingUi,
    inbox: crate::window_events::WindowInbox,
    reg: crate::block::BlockRegistry,
    /// The client's own view of the container it has open.
    mirror: Option<SharedContainer>,
    /// Every `WindowSlotSet` it applied.
    slot_sets: usize,
}

impl Seat {
    /// A Strict server (dedicated, or a lending host when `lent`) and a real `RemoteClient` joined to it
    /// as a guest, standing on a stone floor with `leaves` leaves in bag slot 9 on both copies.
    fn new(tag: &str, lent: bool, leaves: u8) -> Self {
        let name = format!("c3d-bloomery-client-{tag}-{}", if lent { "lent" } else { "dedicated" });
        let g = crate::save::WorldsRootGuard::new(&name);
        let mut hs = super::tests::start_room_test_server(&name, usize::from(lent));
        hs.server.column_streamer = None;
        hs.server.column_refill_per_tick = 0;
        hs.server.difficulty = crate::survival::Difficulty::Peaceful;
        let host = lent.then(|| OwnedSimParts::take_from(&mut hs));
        hs.select_inventory_mode(InventoryMode::Strict).expect("Strict on a dedicated server or a lending host");
        let rc = RemoteClient::from_transport(Box::new(hs.attach_test_remote()), crate::remote_client::build_join_request_guest("Smith", 0), None);
        let mut s = Seat {
            _g: g, hs, host, rc, i: 0, inv: crate::inventory::Inventory::new(), armour: [None; 4], offhand: None,
            ui: crate::craft_ui::CraftingUi::new(), inbox: Default::default(), reg: crate::block::BlockRegistry::new(),
            mirror: None, slot_sets: 0,
        };
        {
            let w = s.world();
            for x in 32..=48 {
                for z in 32..=48 {
                    w.set_block(x, 79, z, STONE);
                    for y in 80..=84 {
                        w.set_block(x, y, z, AIR);
                    }
                }
            }
        }
        for _ in 0..20 {
            s.pump();
            if s.rc.player_index().is_some() {
                break;
            }
        }
        s.pump();
        s.pump();
        s.i = s.rc.player_index().expect("the guest joined") as usize;
        assert_eq!(s.rc.inventory_mode, InventoryMode::Strict);
        let applied = s.rc.applied_window_boundary();
        let sp = &mut s.hs.server.players[s.i];
        crate::window_events::apply_through(sp, applied, 0);
        sp.inventory.set_slot(9, Some(leaf_stack(leaves)));
        let p = &mut sp.player;
        p.pos = glam::Vec3::new(40.5, 80.0, 40.5);
        p.velocity = glam::Vec3::ZERO;
        p.on_ground = true;
        s.inv.set_slot(9, Some(leaf_stack(leaves)));
        s
    }

    /// The world the authority runs: the server's own, or the lending host's.
    fn world(&mut self) -> &mut crate::world::World {
        match self.host.as_mut() {
            Some(h) => &mut h.world,
            None => &mut self.hs.server.world,
        }
    }

    fn world_ref(&self) -> &crate::world::World {
        match self.host.as_ref() {
            Some(h) => &h.world,
            None => &self.hs.server.world,
        }
    }

    /// One tick of the authority (a lending host's lend window), then the client reads and applies what it
    /// was sent, in event order, and retires its receipts.
    fn pump(&mut self) {
        match self.host.as_mut() {
            Some(h) => h.lend_tick(&mut self.hs),
            None => self.hs.tick(),
        }
        self.rc.poll();
        let outcomes = std::mem::take(&mut self.rc.pending_outcomes);
        let grants = std::mem::take(&mut self.rc.pending_grants);
        self.inbox.add(outcomes, grants, Vec::new());
        let (items, _) = self.inbox.take_ordered();
        for item in items {
            let event = item.event();
            match item {
                InboxItem::Outcome(RequestOutcome::Sync(pkt)) => {
                    let mut w = crate::window::WindowMut { inv: &mut self.inv, armour: &mut self.armour, offhand: &mut self.offhand, cursor: &mut self.ui.cursor_item, grid: &mut self.ui.grid, container: None };
                    let station = crate::inventory_sync::apply(&mut w, &pkt, &self.reg, &mut crate::use_edits::SentUses::default(), &mut self.inbox.debt, self.rc.inventory_mode).expect("a readable sync");
                    if let Some(station) = station {
                        self.ui.adopt_station(station);
                    }
                    self.rc.note_initial_personal_window_applied(event, pkt.locks);
                }
                InboxItem::Grant(grant) => {
                    crate::remote_entities::apply_inventory_grant(&mut self.inv, &grant, &self.reg);
                }
                // `GameState::apply_container_opened`: the view is built from the server's answer.
                InboxItem::Outcome(RequestOutcome::ContainerOpened(pkt)) => {
                    assert!(pkt.refused.is_none(), "the open is refused: {:?}", pkt.refused);
                    self.mirror = SharedContainer::from_opened(&pkt, &self.reg);
                }
                // `GameState::apply_window_slot_set`: a push or a correction, on the view and the bag.
                InboxItem::Outcome(RequestOutcome::SlotSet(pkt)) => {
                    let mut view = crate::window::WindowMut {
                        inv: &mut self.inv, armour: &mut self.armour, offhand: &mut self.offhand,
                        cursor: &mut self.ui.cursor_item, grid: &mut self.ui.grid,
                        container: self.mirror.as_mut().filter(|m| m.block_cell().is_some()).map(|m| m.as_mut()),
                    };
                    let applied = crate::container_window::apply_slot_set(&mut view, &pkt, &self.reg, &mut self.inbox.debt);
                    assert!(applied.unfit.iter().all(|&n| n == 0), "nothing went unfit");
                    self.slot_sets += 1;
                }
                _ => {}
            }
            self.rc.note_window_event(event);
        }
        super::tests::client_apply_personal(&mut self.rc);
        self.rc.pending_block_changes.clear();
        for (_, item) in std::mem::take(&mut self.rc.chunk_queue) {
            if let crate::chunk_intake::StreamItem::ActionReceipt(receipt) = item {
                // Every action this test sends is one the server must accept (second review of the S5 diff, 6).
                assert_eq!(receipt.fate, crate::action_identity::ActionFate::Accepted, "the receipt for {:?}", receipt.action);
                self.rc.apply_action_receipt(receipt);
            }
        }
    }

    /// An input, standing still: it tells the server which window events the client applied.
    fn report(&mut self) {
        self.rc.send_input(&protocol::InputPacket { health: 20.0, ..Default::default() });
        self.pump();
    }

    /// The header of the newest reserved action.
    fn newest(&self) -> crate::action_identity::ActionHeader {
        self.rc.action_journal.as_ref().and_then(|j| j.actions().last()).expect("a reserved action").header
    }

    /// Was `action` answered: its receipt applied and its reservation retired, the session kept?
    fn retired(&self, action: crate::action_identity::ActionHeader) -> bool {
        matches!(self.rc.state, ConnectionState::Connected { .. })
            && self.rc.action_journal.as_ref().is_some_and(|j| j.actions().all(|a| a.header != action))
    }

    /// The client's own chest view: units of `item`.
    fn view_units(&self, item: &Item) -> u32 {
        match &self.mirror.as_ref().expect("a chest is open").contents {
            ContainerData::Chest(c) => c.slots.iter().flatten().filter(|s| &s.item == item).map(|s| u32::from(s.count)).sum(),
            ContainerData::Furnace(_) => panic!("a chest"),
        }
    }

    /// The client's own view of the chest, slot for slot, and the authority's chest at `cell`.
    fn views(&self, cell: [i32; 3]) -> (Vec<Option<ItemStack>>, Vec<Option<ItemStack>>) {
        let mine = match &self.mirror.as_ref().expect("a chest is open").contents {
            ContainerData::Chest(c) => c.slots.clone(),
            ContainerData::Furnace(_) => panic!("a chest"),
        };
        let real = self.world_ref().chest_at((cell[0], cell[1], cell[2])).map(|c| c.slots.clone()).unwrap_or_default();
        (mine, real)
    }

    /// The client's bag, place by place, and the server's copy at the client's applied boundary.
    fn bags(&mut self) -> (Vec<Option<ItemStack>>, Vec<Option<ItemStack>>) {
        let applied = self.rc.applied_window_boundary();
        let mine: Vec<Option<ItemStack>> = self.inv.slots_iter().map(|s| s.cloned()).collect();
        let sp = &mut self.hs.server.players[self.i];
        crate::window_events::apply_through(sp, applied, 0);
        (mine, sp.inventory.slots_iter().map(|s| s.cloned()).collect())
    }

    fn assert_agree(&mut self, cell: [i32; 3], what: &str) {
        assert!(matches!(self.rc.state, ConnectionState::Connected { .. }), "{what}: the session stays");
        let (mine, theirs) = self.bags();
        assert_eq!(mine, theirs, "{what}: the client's own bag and the server's copy");
        let (mine, real) = self.views(cell);
        assert_eq!(mine, real, "{what}: the client's own view of the chest and the authority's chest");
    }
}

fn leaf_stack(n: u8) -> ItemStack {
    ItemStack::new_block(crate::block::OAK_LEAVES, n)
}

/// The Bloomery, its Lever (`on`), its feed and its two chests, in the authority's world.
fn bloomery(w: &mut crate::world::World, on: bool) {
    use crate::power::{PowerDeviceData, PowerDeviceKind};
    for (c, id) in [(B, crate::block::BLOOMERY), ([B[0] + 4, B[1], B[2]], crate::block::STONE_MILL)] {
        let at = (c[0], c[1], c[2]);
        w.set_block(at.0, at.1, at.2, id);
        w.insert_power_device(at, PowerDeviceData::new(crate::power::device_kind_for_block(id).unwrap(), crate::meta::Facing::North));
        crate::places::works::follow_block(w, at, AIR, id);
    }
    let lever = (B[0] + 1, B[1], B[2]);
    w.set_block(lever.0, lever.1, lever.2, crate::block::LEVER);
    let mut dev = PowerDeviceData::new(PowerDeviceKind::Lever, crate::meta::Facing::North);
    dev.on = on;
    w.insert_power_device(lever, dev);
    for c in [FUEL, OUT] {
        w.set_block(c[0], c[1], c[2], crate::block::CHEST);
        w.insert_chest((c[0], c[1], c[2]), crate::chest::ChestData::new());
    }
}

/// The Strict half on a real client, dedicated and lent: the seat opens the fuel chest and deposits twenty
/// leaves through the reserving entry points; Accepted, and its own bag and its own view of the chest equal
/// the server's copy and the authority's chest. Then the Bloomery draws, one leaf a step: after every step
/// the client's own view and bag still equal the authority's (it was pushed each draw), down to an empty
/// chest and one ingot below, with the session kept.
#[test]
fn a_strict_seats_own_bag_and_chest_view_follow_its_fuel_deposit_and_every_draw_dedicated_and_lent() {
    let leaf = Item::Block(crate::block::OAK_LEAVES);
    for lent in [false, true] {
        let why = if lent { "lent" } else { "dedicated" };
        let mut s = Seat::new("fill", lent, 20);
        bloomery(s.world(), false);
        s.ui.open_container_joined(&mut s.rc, FUEL, &s.inv, &s.armour, &s.offhand).expect("reserved and sent");
        let open = s.newest();
        for _ in 0..3 {
            s.pump();
        }
        assert!(s.retired(open), "{why}: the open was answered and its reservation retired");
        assert_eq!(s.hs.server.players[s.i].open_container, Some(FUEL), "{why}: the server opened the fuel chest for it");
        assert!(matches!(s.mirror.as_ref().map(|m| m.kind), Some(ContainerKind::Chest { .. })), "{why}: its own view of the chest");
        let eye = s.hs.server.players[s.i].player.eye_pos();
        let ctx = ClickCtx::new(false, Station::Player, eye, |_| AIR).with_shared(true);
        let mirror = s.mirror.as_mut().expect("open").as_mut();
        let applied = s.ui
            .apply_container_click_joined(&mut s.rc, &mut s.inv, &mut s.armour, &mut s.offhand, mirror, FUEL, &ContainerClick::Deposit { slot: 9, all: true }, &ctx, &s.reg)
            .expect("reserved and sent");
        assert!(applied.result.ok(), "{why}: predicted");
        let deposit = s.newest();
        for _ in 0..3 {
            s.pump();
        }
        assert!(s.retired(deposit), "{why}: the deposit was answered and its reservation retired");
        assert_eq!((s.inv.slot(9), s.view_units(&leaf)), (None, 20), "{why}: in its own bag and view");
        s.assert_agree(FUEL, &format!("{why}: after the deposit"));
        assert_eq!(s.hs.server.players[s.i].possession.container_believed, 0, "{why}: nothing believed");

        s.world().power_device_at_mut((B[0] + 1, B[1], B[2])).expect("the Lever").on = true;
        let sets = s.slot_sets;
        let mut seen = vec![20];
        for n in 0..440 {
            if n % 20 == 0 {
                s.report();
            } else {
                s.pump();
            }
            let now = s.view_units(&leaf);
            if seen.last() != Some(&now) {
                seen.push(now);
                s.assert_agree(FUEL, &format!("{why}: after the draw leaving {now}"));
            }
        }
        assert_eq!(seen, (0..=20).rev().collect::<Vec<u32>>(), "{why}: its own view counted every draw");
        assert!(s.slot_sets >= sets + 20, "{why}: one push a draw ({} pushes)", s.slot_sets - sets);
        let iron = Item::Material(MaterialId::IronIngot);
        let below = s.world_ref().chest_at((OUT[0], OUT[1], OUT[2])).map_or(0, |c| c.slots.iter().flatten().filter(|st| st.item == iron).map(|st| u32::from(st.count)).sum::<u32>());
        assert_eq!(below, 1, "{why}: one ingot below");
        s.assert_agree(FUEL, &format!("{why}: after the burn"));
    }
}

// ── Tier 3 S8a, diff review 3 — the Gas Works's same-beat order on a REAL Strict client ─────────────────

/// A Gas Works at `B` (the Bloomery's cell in the rigs above), its Lever east (`on`), its fuel chest above holding
/// `coal` coal and nothing burning.
fn gas_works(w: &mut crate::world::World, on: bool, coal: u8) {
    use crate::power::{PowerDeviceData, PowerDeviceKind};
    let at = (B[0], B[1], B[2]);
    w.set_block(at.0, at.1, at.2, crate::block::GAS_WORKS);
    w.insert_power_device(at, PowerDeviceData::new(PowerDeviceKind::GasWorks, crate::meta::Facing::North));
    crate::places::works::follow_block(w, at, AIR, crate::block::GAS_WORKS);
    let lever = (B[0] + 1, B[1], B[2]);
    w.set_block(lever.0, lever.1, lever.2, crate::block::LEVER);
    let mut dev = PowerDeviceData::new(PowerDeviceKind::Lever, crate::meta::Facing::North);
    dev.on = on;
    w.insert_power_device(lever, dev);
    w.set_block(FUEL[0], FUEL[1], FUEL[2], crate::block::CHEST);
    let mut chest = crate::chest::ChestData::new();
    chest.slots[0] = Some(ItemStack::new_material(MaterialId::Coal, coal));
    w.insert_chest((FUEL[0], FUEL[1], FUEL[2]), chest);
}

/// The burn ticks the Gas Works's drawn units still hold: its burn time left plus its timer (no charge yet).
fn gas_works_bank(w: &crate::world::World) -> u32 {
    let at = (B[0], B[1], B[2]);
    let burn = w.power_device_at(at).and_then(|d| d.fuel.as_ref()).map_or(0, |f| f.fuel_ticks_remaining);
    burn + w.places.machines[&at].timer
}

/// A Strict seat (dedicated or lent) with the Gas Works's fuel chest open, its view applied, the Lever thrown.
fn gas_works_seat(tag: &str, lent: bool) -> Seat {
    let mut s = Seat::new(tag, lent, 1);
    gas_works(s.world(), false, 1);
    s.ui.open_container_joined(&mut s.rc, FUEL, &s.inv, &s.armour, &s.offhand).expect("reserved and sent");
    let open = s.newest();
    for _ in 0..3 {
        s.pump();
    }
    assert!(s.retired(open), "the open was answered");
    s.world().power_device_at_mut((B[0] + 1, B[1], B[2])).expect("the Lever").on = true;
    s
}

/// Same-beat order on a real Strict client, dedicated and lent: its own view of the fuel chest holds the last
/// coal (nothing burning) and it takes it through the reserving entry point so the take lands in the tick whose
/// machine step draws it. Dedicated (inbound before the machine): Accepted, the coal is in its own bag and the
/// server's copy, its own view and the chest are empty and equal, nothing burns, the session stays. Lent (the
/// early machine phase before the inbound pass): the draw wins, the coal is in the burn bank, the take commits
/// nothing (`NormalisedAcceptedNoop`) and the Strict session is closed; the server's copy of the bag holds no
/// coal. One coal either way.
#[test]
fn a_strict_seats_take_of_the_last_coal_on_the_draw_beat_follows_each_executions_order() {
    use crate::action_identity::ActionFate;
    let coal = Item::Material(MaterialId::Coal);
    for lent in [false, true] {
        let why = if lent { "lent" } else { "dedicated" };
        // The pumps from the Lever's throw to the draw, on a fresh seat of the same kind (fresh seats run alike).
        let n = {
            let mut p = gas_works_seat("last-coal-probe", lent);
            (1..=8).find(|_| {
                p.pump();
                p.world_ref().chest_at((FUEL[0], FUEL[1], FUEL[2])).is_some_and(|c| c.slots[0].is_none())
            })
            .unwrap_or_else(|| panic!("{why}: no draw within two machine steps"))
        };
        let mut s = gas_works_seat("last-coal", lent);
        for _ in 1..n {
            s.pump();
        }
        assert_eq!((s.view_units(&coal), gas_works_bank(s.world_ref())), (1, 0), "{why}: its own view holds the last coal, nothing burns");
        s.assert_agree(FUEL, &format!("{why}: before the take"));
        let eye = s.hs.server.players[s.i].player.eye_pos();
        let ctx = ClickCtx::new(false, Station::Player, eye, |_| AIR).with_shared(true);
        let mirror = s.mirror.as_mut().expect("open").as_mut();
        let applied = s.ui
            .apply_container_click_joined(&mut s.rc, &mut s.inv, &mut s.armour, &mut s.offhand, mirror, FUEL, &ContainerClick::Withdraw { slot: 0, all: true }, &ctx, &s.reg)
            .expect("reserved and sent");
        assert!(applied.result.ok(), "{why}: predicted");
        let take = s.newest();
        let chest_coal = |s: &Seat| s.world_ref().chest_at((FUEL[0], FUEL[1], FUEL[2])).map_or(0, |c| c.slots.iter().flatten().filter(|st| st.item == coal).map(|st| u32::from(st.count)).sum::<u32>());
        let server_coal = |s: &Seat| s.hs.server.players[s.i].inventory.slots_iter().flatten().filter(|st| st.item == coal).map(|st| u32::from(st.count)).sum::<u32>();
        if lent {
            // The take is refused with the session; pump without the all-Accepted receipt check.
            match s.host.as_mut() {
                Some(h) => h.lend_tick(&mut s.hs),
                None => unreachable!(),
            }
            s.rc.poll();
            let fate = s.hs.server.players[s.i].action_results.as_mut().and_then(|r| r.repeat(take)).map(|r| r.fate);
            assert_eq!(fate, Some(ActionFate::NormalisedAcceptedNoop), "{why}: the draw was first; the take commits nothing");
            assert!(s.hs.slot_is_free(s.i), "{why}: the Strict session is closed");
            assert_eq!((chest_coal(&s), server_coal(&s), gas_works_bank(s.world_ref())), (0, 0, 4_800), "{why}: the coal is in the burn bank");
        } else {
            for _ in 0..3 {
                s.pump();
            }
            assert!(s.retired(take), "{why}: the take was answered Accepted and retired");
            assert_eq!((chest_coal(&s), server_coal(&s), gas_works_bank(s.world_ref())), (0, 1, 0), "{why}: the take was first; nothing burns");
            assert_eq!((s.view_units(&coal), s.inv.slots_iter().flatten().filter(|st| st.item == coal).count()), (0, 1), "{why}: its own view and bag");
            s.assert_agree(FUEL, &format!("{why}: after the take"));
        }
    }
}
