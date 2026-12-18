//! D2c-2 × R14. Only the paid planks can cross the shared pack boundary.
//! The host and visitor each have a different marked Plan in a separate store.
use super::{carrier::ClientModel, *};
use crate::{
    action_identity::ActionFate,
    chest::ChestData,
    horse_ai::HorseData,
    hosted_server::{c3d_tests::KEY, tests},
    joiner_stage::{CUT, Cut},
    pack_wire::{PackView, PackViewPush},
    plan::{PlanData, marker},
    plan_mark::{self, Mark, MarkSecret},
    plan_store, save,
    window_events::{EffectiveWindow, effective_window},
};

mod lent;
mod store;

const STOCK: u8 = 11;
const CARRIED: u8 = 8;
const VIEWER: [u8; 32] = [67; 32];

struct Drawing(PlanData, Mark);

impl Drawing {
    fn new(seed: u8, name: &str) -> Self {
        let secret = MarkSecret::from_bytes([seed; 32]);
        let mut body = PlanData::debug_3x3_stone();
        body.name = name.to_owned();
        body.set_mark(secret.key().unwrap());
        let mark = plan_mark::sign_mark(&secret, &crate::plan_wash::design_hash(&body)).unwrap();
        Self(body, mark)
    }
    fn stack(&self, private: bool) -> ItemStack {
        let plan = if private {
            self.0.clone()
        } else {
            PlanData::marker_placeholder(marker(&self.0), self.0.develop_state.is_developed())
        };
        ItemStack {
            item: Item::Plan(Box::new(plan)),
            count: 1,
        }
    }
    fn check(&self, plan: &PlanData) {
        assert_eq!(plan, &self.0);
        assert_eq!(plan.mark, Some(self.1.key));
        assert!(plan_mark::verify_mark(
            &self.1,
            &crate::plan_wash::design_hash(plan)
        ));
    }
}

fn check_items<'a>(
    stacks: impl Iterator<Item = &'a ItemStack>,
    planks: u8,
    drawing: Option<(&Drawing, bool)>,
) {
    let mut stock = 0u32;
    let mut plans = 0;
    for stack in stacks {
        match &stack.item {
            Item::Block(block::OAK_PLANKS) => stock += u32::from(stack.count),
            Item::Plan(plan) => {
                let (drawing, private) = drawing.expect("no extra Plan");
                assert_eq!(stack, &drawing.stack(private));
                if private {
                    drawing.check(plan);
                }
                plans += 1;
            }
            _ => {}
        }
    }
    assert_eq!(
        (stock, plans),
        (u32::from(planks), usize::from(drawing.is_some()))
    );
}

fn check_bag(w: &EffectiveWindow, planks: u8, drawing: Option<(&Drawing, bool)>) {
    check_items(
        w.inv
            .slots_iter()
            .flatten()
            .chain(w.offhand.iter())
            .chain(w.cursor.iter())
            .chain(w.grid.iter().flatten().flatten()),
        planks,
        drawing,
    );
}

fn check_pack(pack: &ChestData, carried: u8, host: &Drawing, private: bool) {
    check_items(
        pack.slots.iter().flatten(),
        STOCK - carried,
        Some((host, private)),
    );
    assert_eq!(pack.slots[0], Some(host.stack(private)));
}

fn check_floor(rig: &Rig) {
    let mut drops = rig.hs.server.ecs.query::<&crate::entity::ItemEntity>();
    check_items(drops.iter().map(|(_, item)| &item.stack), 0, None);
}

// The client store path in tests depends on the thread's worlds root. Switching
// it only around client code prevents an accidental read from the host's store.
fn on_client<T>(who: [u8; 32], f: impl FnOnce() -> T) -> T {
    let dir = save::worlds_root().join(if who == KEY { "visitor" } else { "other" });
    save::with_worlds_root(&dir, f)
}

fn connect(hs: &mut HostedServer, who: [u8; 32], binding: u8) -> (Joiner, ClientModel) {
    connect_with(hs, who, binding, HostedServer::tick)
}

fn connect_with(
    hs: &mut HostedServer,
    who: [u8; 32],
    binding: u8,
    mut tick: impl FnMut(&mut HostedServer),
) -> (Joiner, ClientModel) {
    let binding = Some([binding; 32]);
    let client = hs.attach_test_remote_with_binding(binding);
    tests::send_signed_join(&client, who, binding);
    tick(hs);
    let initial = tests::initial_packets(&client);
    let host_root = save::worlds_root();
    let actor = on_client(who, || {
        tests::install_initial_personal(hs, &client, &initial, |hs| {
            save::with_worlds_root(&host_root, || tick(hs));
        })
    });
    let accept = initial.accept;
    let i = accept.player_index as usize;
    assert!(hs.server.players[i].verified_pubkey.is_some());
    assert!(initial.sync.owed.is_empty());
    assert_eq!(accept.inventory_mode, InventoryMode::Mirror);
    let model = ClientModel {
        mode: accept.inventory_mode,
        w: EffectiveWindow {
            inv: actor.inventory,
            armour: actor.armour_slots,
            offhand: actor.offhand,
            cursor: actor.crafting_ui.cursor_item,
            grid: actor.crafting_ui.grid,
        },
        debt: Default::default(),
    };
    (
        Joiner {
            i,
            client,
            accept,
            sequence: 0,
            applied: initial.personal.window_event,
        },
        model,
    )
}

fn open(rig: &mut Rig, model: &mut ClientModel, who: [u8; 32]) -> PackView {
    let pos = rig
        .hs
        .server
        .ecs
        .get::<&crate::entity::Position>(rig.entity)
        .unwrap()
        .0;
    face_steed(rig, pos);
    let request = rig.press(model, PackOperation::Open);
    answer(rig, model, who, request, ActionFate::Accepted)
}

fn face_steed(rig: &mut Rig, pos: glam::Vec3) {
    let sp = &mut rig.hs.server.players[rig.joiner.i];
    sp.player.pos = pos + glam::Vec3::Z * 1.5;
    sp.player.velocity = glam::Vec3::ZERO;
    sp.yaw = 0.0;
    sp.pitch = (pos + glam::Vec3::Y * 0.7 - sp.player.eye_pos())
        .normalize()
        .y
        .asin();
}

fn click(view: &PackView, click: ContainerClick) -> PackOperation {
    PackOperation::Click {
        incarnation: view.incarnation,
        revision: view.revision,
        click,
    }
}

fn answer(
    rig: &mut Rig,
    model: &mut ClientModel,
    who: [u8; 32],
    request: ActionPacket,
    expected: ActionFate,
) -> PackView {
    let heard = rig.dispatch(&request);
    let result = on_client(who, || rig.absorb(model, heard)).unwrap();
    let note = if expected == ActionFate::Accepted {
        PackNote::Done
    } else {
        PackNote::Updated
    };
    assert_eq!((result.fate, result.note), (expected, note));
    rig.apply(&result);
    result.view.unwrap()
}

fn pushed(joiner: &Joiner, before: &PackView) -> PackView {
    while let Some(bytes) = joiner.client.try_recv_from_server() {
        if let Some((protocol::PacketType::PackView, payload)) =
            protocol::deserialize_header(&bytes)
        {
            let packet: PackViewPush = protocol::safe_deserialize(payload).unwrap();
            assert_eq!(packet.session, joiner.accept.action_session);
            assert_eq!(packet.incarnation, before.incarnation);
            assert_eq!(packet.target, before.target);
            assert!(packet.window_event > joiner.applied);
            let after = packet.view.expect("still open");
            assert_eq!(after.revision, before.revision + 1);
            return after;
        }
    }
    panic!("no changed pack view");
}

fn fixture(tag: &str, host: &Drawing, visitor: &Drawing) -> (Rig, ClientModel) {
    let mut rig = Rig::new(tag, InventoryMode::Mirror);
    let pack = cargo(host);
    rig.hs
        .server
        .ecs
        .get::<&mut HorseData>(rig.entity)
        .unwrap()
        .pack = Some(pack);
    let model = bag(&mut rig, visitor);
    (rig, model)
}

fn cargo(host: &Drawing) -> ChestData {
    let mut pack = store::local_cargo(host);
    pack.slots[1] = Some(ItemStack::new_block(block::OAK_PLANKS, STOCK - CARRIED));
    pack
}

fn bag(rig: &mut Rig, visitor: &Drawing) -> ClientModel {
    // Seed already-owned goods. From here every change goes through the
    // ordinary signed action and its result, or a real initial inventory sync.
    let sp = &mut rig.hs.server.players[rig.joiner.i];
    sp.inventory
        .set_slot(1, Some(ItemStack::new_block(block::OAK_PLANKS, CARRIED)));
    sp.inventory.set_slot(7, Some(visitor.stack(false)));
    let mut model = ClientModel::of(rig, InventoryMode::Mirror);
    model.w.inv.set_slot(7, Some(visitor.stack(true)));
    on_client(KEY, || plan_store::remember_checked(&visitor.0, 0).unwrap());
    model
}

fn packed_steed(ecs: &hecs::World) -> hecs::Entity {
    let mut steeds = ecs.query::<&HorseData>();
    let mut packed = steeds.iter().filter(|(_, data)| data.pack.is_some());
    let (entity, _) = packed.next().expect("saved pack");
    assert!(packed.next().is_none(), "one saved pack");
    entity
}

fn restart(rig: Rig, carried: u8, host: &Drawing, visitor: &Drawing) {
    let Rig { _root, hs, .. } = rig;
    let name = hs.server.world_name.clone();
    drop(hs); // no shutdown save or live departure map
    let mut hs = HostedServer::start(
        0,
        name.clone(),
        42,
        0,
        RemoteTransport::WebSocket { port: 0 },
    )
    .unwrap();
    let (other, other_model) = connect(&mut hs, VIEWER, 51);
    let (joiner, mut model) = connect(&mut hs, KEY, 52);
    assert_ne!(joiner.i, other.i);
    let entity = packed_steed(&hs.server.ecs);
    let target = ContainerTarget::Entity(
        hs.server
            .ecs
            .get::<&crate::entity::ProtocolId>(entity)
            .unwrap()
            .0,
    );
    let mut rig = Rig {
        _root,
        hs,
        joiner,
        entity,
        target,
    };
    check_bag(&other_model.w, 0, None);
    check_bag(&effective_window(&rig.hs.server.players[other.i]), 0, None);
    check_bag(&model.w, carried, Some((visitor, true)));
    check_bag(
        &effective_window(&rig.hs.server.players[rig.joiner.i]),
        carried,
        Some((visitor, false)),
    );
    check_pack(&rig.contents(), carried, host, false);
    check_floor(&rig);
    assert!(!plan_store::on_disk(marker(&visitor.0)));
    on_client(KEY, || assert!(!plan_store::on_disk(marker(&host.0))));

    // Take all after the restart empties only the transferable stock.
    if carried < STOCK {
        let view = open(&mut rig, &mut model, KEY);
        let take = rig.press(&model, click(&view, ContainerClick::TakeAll));
        answer(&mut rig, &mut model, KEY, take, ActionFate::Accepted);
    }
    check_bag(&model.w, STOCK, Some((visitor, true)));
    check_bag(
        &effective_window(&rig.hs.server.players[rig.joiner.i]),
        STOCK,
        Some((visitor, false)),
    );
    check_pack(&rig.contents(), STOCK, host, false);
    check_floor(&rig);
    rig.hs.server.try_save().unwrap();
    drop(rig.hs);

    let (world, _) = save::load_world(&name, &mut crate::world::World::new()).unwrap();
    let mut local = hecs::World::new();
    crate::steed_save::restore_pets(&mut local, &world.saved_mobs, true).unwrap();
    let data = local.get::<&HorseData>(packed_steed(&local)).unwrap();
    check_pack(data.pack.as_ref().unwrap(), STOCK, host, true);
}

#[test]
fn d2c2_paid_deposit_lost_answer_stale_viewer_and_restart() {
    for cut in [
        Some(Cut::BeforeCommit),
        Some(Cut::AfterCommit),
        Some(Cut::DuringPublish(1)),
        None,
    ] {
        let host = Drawing::new(97, "Host's mill");
        let visitor = Drawing::new(98, "Visitor's bothy");
        let (mut rig, mut model) = fixture(&format!("deposit-{cut:?}"), &host, &visitor);
        let (mut other, mut other_model) = connect(&mut rig.hs, VIEWER, 34);
        rig.hs.server.try_save().unwrap();
        let key = rig.hs.server.players[rig.joiner.i].verified_pubkey.unwrap();
        let path = rig.hs.server.joiner_path(key);
        let baseline = std::fs::read(&path).unwrap();

        let before = open(&mut rig, &mut model, KEY);
        for op in [
            ContainerClick::Deposit { slot: 7, all: true },
            ContainerClick::Withdraw { slot: 0, all: true },
        ] {
            let request = rig.press(&model, click(&before, op));
            assert_eq!(
                answer(&mut rig, &mut model, KEY, request, ActionFate::Refused),
                before
            );
            check_bag(&model.w, CARRIED, Some((&visitor, true)));
            check_pack(&rig.contents(), CARRIED, &host, true);
        }

        // Another visitor presses against the three planks while the first
        // deposits eight more. Deliver that old request only after the change.
        std::mem::swap(&mut rig.joiner, &mut other);
        let old = open(&mut rig, &mut other_model, VIEWER);
        check_pack(
            &old.decode_contents(&rig.hs.server.registry).unwrap(),
            CARRIED,
            &host,
            false,
        );
        let stale = rig.press(&other_model, click(&old, ContainerClick::TakeAll));
        std::mem::swap(&mut rig.joiner, &mut other);
        let deposit = rig.press(
            &model,
            click(&before, ContainerClick::Deposit { slot: 1, all: true }),
        );
        rig.joiner
            .client
            .send_to_server(&protocol::serialize_packet(
                protocol::PacketType::Action,
                &deposit,
            ));
        rig.hs.tick();
        let pushed = pushed(&other, &old);
        check_pack(
            &pushed.decode_contents(&rig.hs.server.registry).unwrap(),
            0,
            &host,
            false,
        );
        std::mem::swap(&mut rig.joiner, &mut other);
        assert_eq!(
            answer(
                &mut rig,
                &mut other_model,
                VIEWER,
                stale,
                ActionFate::Refused
            ),
            pushed
        );
        check_bag(&other_model.w, 0, None);
        std::mem::swap(&mut rig.joiner, &mut other);

        // The committed answer was never read or acknowledged. A disconnect
        // must capture the effective window despite the old client’s eight planks.
        let sp = &rig.hs.server.players[rig.joiner.i];
        assert_eq!(sp.pack_flight.unwrap().action, deposit.action);
        check_bag(&model.w, CARRIED, Some((&visitor, true)));
        check_bag(&effective_window(sp), 0, Some((&visitor, false)));
        check_pack(&rig.contents(), 0, &host, true);
        check_floor(&rig);
        rig.joiner
            .client
            .send_to_server(&protocol::serialize_packet(
                protocol::PacketType::Disconnect,
                &(),
            ));
        rig.hs.tick();
        assert!(rig.hs.slot_is_free(rig.joiner.i));
        assert!(rig.hs.server.departures.waiting(key));
        assert_eq!(std::fs::read(path).unwrap(), baseline);
        CUT.set(cut);
        let saved = rig.hs.server.try_save();
        CUT.set(None);
        if cut.is_some() {
            assert!(saved.unwrap_err().contains("cut short"));
        } else {
            saved.unwrap();
            assert!(!rig.hs.server.departures.waiting(key));
        }
        restart(
            rig,
            if cut == Some(Cut::BeforeCommit) {
                CARRIED
            } else {
                0
            },
            &host,
            &visitor,
        );
    }
}

#[test]
fn d2c2_paid_take_dropped_connection_pending_return_and_restart() {
    let host = Drawing::new(97, "Host's mill");
    let visitor = Drawing::new(98, "Visitor's bothy");
    let (mut rig, mut model) = fixture("take-and-drop", &host, &visitor);
    let view = open(&mut rig, &mut model, KEY);
    let deposit = rig.press(
        &model,
        click(&view, ContainerClick::Deposit { slot: 1, all: true }),
    );
    let full = answer(&mut rig, &mut model, KEY, deposit, ActionFate::Accepted);
    check_bag(&model.w, 0, Some((&visitor, true)));
    check_pack(&rig.contents(), 0, &host, true);
    rig.hs.server.try_save().unwrap();
    let take = rig.press(&model, click(&full, ContainerClick::TakeAll));
    rig.joiner
        .client
        .send_to_server(&protocol::serialize_packet(
            protocol::PacketType::Action,
            &take,
        ));
    rig.hs.tick();
    let first = rig.joiner.i;
    let sp = &rig.hs.server.players[first];
    let key = sp.verified_pubkey.unwrap();
    assert_eq!(sp.pack_flight.unwrap().action, take.action);
    check_bag(&effective_window(sp), STOCK, Some((&visitor, false)));
    check_pack(&rig.contents(), STOCK, &host, true);
    check_floor(&rig);
    drop(rig.joiner); // closed channel, no Disconnect or AppliedActionAck
    rig.hs.tick(); // inbound fill observes the closed channel
    rig.hs.tick(); // reap only after a complete fill with it closed
    assert!(rig.hs.slot_is_free(first));
    assert!(rig.hs.server.departures.waiting(key));

    let (other, other_model) = connect(&mut rig.hs, VIEWER, 31);
    assert_eq!(other.i, first);
    check_bag(&other_model.w, 0, None);
    CUT.set(Some(Cut::BeforeCommit));
    let refused = rig.hs.server.try_save();
    CUT.set(None);
    assert!(refused.unwrap_err().contains("cut short"));
    assert!(rig.hs.server.departures.waiting(key));
    let (back, restored) = connect(&mut rig.hs, KEY, 32);
    assert_ne!(back.i, first);
    rig.joiner = back;
    assert!(!rig.hs.server.departures.waiting(key));
    check_bag(&restored.w, STOCK, Some((&visitor, true)));
    check_bag(&effective_window(&rig.hs.server.players[other.i]), 0, None);
    check_pack(&rig.contents(), STOCK, &host, true);
    rig.hs.server.try_save().unwrap();
    restart(rig, STOCK, &host, &visitor);
}
