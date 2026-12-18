//! Two independent scratch installations. Actual joined admission, park,
//! frozen record capture, transfer, retirement, restart and promotion.
//! All transports use memory. There is no listener, UI or discovery.
use super::*;
use crate::{
    authorship::AuthorKey,
    handover::{
        ledger::{self, Ledger},
        live::{
            authority, copy, personal_adapter as personal, promote,
            recipient::Reservation,
            resumer::{Backoff, Resumer},
        },
        relay_fixture::OFFLINE,
    },
    item::{Item, ItemStack},
    joiner_save::JoinerSave,
    plan::{self, PlanData},
    plan_mark, plan_store,
    plan_tables::{Drew, Prepared},
    plan_wash,
    player_slot::PlayerSlot,
    progression::{GameplayBinding, WorldPlayer},
    save,
    test_integration::handover_component::{Application, signed_request},
    world::World,
    world_open::{AutosavePolicy, OpenedWorld, open_world},
};
use std::{
    fs,
    path::PathBuf,
    time::{Duration, Instant},
};

const SITE: (i32, i32, i32) = (402, 104, 402);
const CHEST: (i32, i32, i32) = (406, 104, 402);

fn key(id: u8) -> [u8; 32] {
    keys(id).public_key().to_bytes()
}

struct Profile {
    id: u8,
    root: Dir,
    plans: Dir,
}

fn private_dir(path: PathBuf) -> Dir {
    let mut dir = fs::DirBuilder::new();
    dir.recursive(false);
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        dir.mode(0o700);
    }
    dir.create(&path).unwrap(); // never take over an existing path
    Dir(path)
}

impl Profile {
    fn new(id: u8) -> Self {
        let mut stamp = [0; 16];
        getrandom::fill(&mut stamp).unwrap();
        let root = private_dir(std::env::temp_dir().join(format!("succession-{}", hex::encode(stamp))));
        for name in ["worlds", "imports", "scratch"] {
            fs::create_dir(root.0.join(name)).unwrap();
        }
        let plans = private_dir(save::with_worlds_root(&root.0.join("worlds"), plan_store::root_for_test));
        Self { id, root, plans }
    }

    fn run<T>(&self, run: impl FnOnce() -> T) -> T {
        let _persona = save::signed_in_as(Some(&hex::encode(key(self.id))));
        let _install = ledger::fixture_install_path(&self.root.0.join("ledger"));
        save::with_worlds_root(&self.root.0.join("worlds"), run)
    }

    fn imports(&self) -> PathBuf {
        self.root.0.join("imports")
    }
}

fn stone(n: u8) -> ItemStack {
    ItemStack::new_block(block::STONE, n)
}

fn drawing(body: &PlanData) -> ItemStack {
    ItemStack { item: Item::Plan(Box::new(body.clone())), count: 1 }
}

fn build(hs: &HostedServer, host: &mut OwnedSimParts, local: &mut PlayerSlot) -> PlanData {
    let w = &mut host.world;
    for x in SITE.0..SITE.0 + 3 {
        for z in SITE.2..SITE.2 + 3 {
            w.set_block(x, SITE.1, z, block::DIRT);
        }
    }
    local.inventory.set_slot(0, Some(stone(13)));
    plan::start_build(
        w,
        &hs.server.registry,
        "survival",
        PlanData::debug_3x3_stone(),
        0,
        SITE,
        &mut local.inventory,
        &[],
    )
    .unwrap();
    w.authors.set_starter(SITE, Some(&AuthorKey::Local(0)));
    assert_eq!(plan::tick_build(w, SITE).len(), 2);
    w.set_block(CHEST.0, CHEST.1, CHEST.2, block::CHEST);
    let mut chest = crate::chest::ChestData::new();
    chest.slots[0] = Some(stone(8));
    w.insert_chest(CHEST, chest);
    // The host left the site. Further lent ticks legitimately pause the
    // unfinished job, including during admission and the consent window.
    assert!(w.evict_column(25, 25));

    // This private Master is distinct from the public building instructions.
    let secret = plan_mark::MarkSecret::from_bytes([23; 32]);
    let mut body = PlanData::small_hut();
    body.name = "The private drawing".into();
    body.set_mark(secret.key().unwrap());
    let design_hash = plan_wash::design_hash(&body);
    let mark = plan_mark::sign_mark(&secret, &design_hash).unwrap();
    let drew = Drew::Key(AuthorKey::Npub(npub(&keys(SOURCE_PERSONA))));
    assert!(w.plan_tables.fits_capture(&design_hash, &drew, &[]));
    local.inventory.set_slot(7, Some(drawing(&body)));
    w.plan_tables.record(Prepared { design_hash, drew, mark, ancestors: Vec::new() });
    body
}

fn save_host(hs: &HostedServer, host: &OwnedSimParts, local: &PlayerSlot) -> Result<(), String> {
    let seats = std::slice::from_ref(local);
    let quest = crate::quest_npcs::capture(host.world.quest_scope, &host.ecs)?;
    let clock = hs.server.saved_clock();
    capture::remember_local0_plans(local)?;
    hs.server.save_with_joiners(
        || save::check_world_save_size(&host.world, seats, 42, &[], &[], quest.as_ref(), Some(&clock)),
        |hook| {
            save::save_world_superseding_autosave_with(
                &hs.server.world_name,
                &host.world,
                seats,
                42,
                &[],
                &[],
                quest.as_ref(),
                Some(&clock),
                hook,
            )
        },
    )
}

fn live() -> Live {
    Live { signed_in: Some(key(SOURCE_PERSONA)), local_seats: 1 }
}

fn begin(src: &Profile, hs: &mut HostedServer, seat: Seat) -> Result<SourceSession, Refusal> {
    let root = root_at(OFFLINE);
    let lineage = root_lineage(&root);
    let cfg = SourceConfig {
        runtime: keys(SOURCE_RUNTIME),
        authority: Authority::root(&root, lineage).unwrap(),
        root,
        lineage,
        world: [6; 16],
        generation: 1,
        scratch: src.root.0.join("scratch"),
        validity: 600,
        world_dir: Some(save::world_dir(&hs.server.world_name)),
        bearer: bearer(),
        attestation: source_attestation(),
    };
    let action = HostAction { seat, source_key: key(SOURCE_PERSONA), world_name: hs.server.world_name.clone() };
    SourceSession::begin(hs, action, cfg, live(), now())
}

struct Visitor {
    rc: RemoteClient,
    app: Application,
    seat: Seat,
}

impl Visitor {
    fn join(dst: &Profile, hs: &mut HostedServer, host: &mut OwnedSimParts) -> Self {
        let client = hs.attach_test_remote_with_binding(Some(BINDING));
        let request = signed_request(&client, [dst.id; 32], Some(BINDING));
        let mut rc = RemoteClient::from_transport(Box::new(client), request, None);
        let mut app = Application::new();
        for _ in 0..64 {
            host.lend_tick(hs);
            dst.run(|| app.receive(&mut rc, &hs.server.registry));
            let slot = rc.player_index().unwrap() as usize;
            let sp = &hs.server.players[slot];
            if app.ready(&rc) && sp.personal_delivery.initialised && sp.window_events.is_quiescent() {
                let (generation, key) = hs.handover_seat(slot).unwrap();
                return Self { rc, app, seat: Seat { slot, generation, key } };
            }
        }
        panic!("the visitor did not settle")
    }

    fn freeze(
        &mut self,
        src: &Profile,
        dst: &Profile,
        hs: &mut HostedServer,
        host: &mut OwnedSimParts,
    ) -> (SourceSession, RecipientSession) {
        let mut send = begin(src, hs, self.seat).unwrap();
        host.lend_tick(hs);
        let mut recv = dst.run(|| {
            self.app.receive(&mut self.rc, &hs.server.registry);
            let frames = self.rc.take_handover_frames();
            let proposal = frames.iter().find(|f| matches!(Frame::decode(f), Ok(Frame::Propose { .. }))).unwrap();
            let mut recv =
                RecipientSession::propose(proposal, joined_host(), identity(), dst.imports(), now()).unwrap();
            self.app.consent_with(&mut self.rc, &mut recv, Reservation::Offline, now());
            recv
        });
        for _ in 0..2048 {
            host.lend_tick(hs);
            send.pump(hs, live(), now()).unwrap();
            if send.stage() == SourceStage::Frozen {
                assert!(hs.handover_frozen() && self.rc.is_parked());
                return (send, recv);
            }
            dst.run(|| self.app.progress(&mut self.rc, &mut recv, &hs.server.registry, now()));
        }
        panic!("the signed handover did not freeze")
    }
}

fn settle(
    send: &mut SourceSession,
    hs: &mut HostedServer,
    host: &OwnedSimParts,
    local: &mut PlayerSlot,
) -> Result<(), Refusal> {
    let tick = hs.server.tick_counter;
    send.settle_current_cut(local, hs, live(), tick, host.world.quest_scope, now())
}

fn offer(send: &mut SourceSession, hs: &mut HostedServer, host: &OwnedSimParts, local: &PlayerSlot, fixed: u64) {
    assert!(send.wants_capture());
    crate::handover_game::capture_lent_for_test(send, hs, live(), fixed, host, local).unwrap();
    send.join_pack_worker();
    send.settle_pack(hs, live(), fixed).unwrap();
    assert_eq!(send.stage(), SourceStage::Streaming);
}

fn retire(src: &Profile, dst: &Profile) -> (String, String, PlanData) {
    let (mut hs, mut host) = start_prepared_lent("succession");
    let name = hs.server.world_name.clone();
    let original = save::world_dir(&name);
    let mut local = PlayerSlot::new(0, glam::Vec3::new(4.5, 70.0, 9.5), 1.0);
    local.personal_binding = Some(GameplayBinding::WorldLocal {
        scope: host.world.quest_scope.unwrap(),
        player: WorldPlayer::Npub(key(SOURCE_PERSONA)),
    });
    let body = build(&hs, &mut host, &mut local);
    let marker = plan::marker(&body);
    // As in the host loop, prove the actual selected native holder on
    // disk before admitting any verified participant into the lent world.
    save_host(&hs, &host, &local).unwrap();
    hs.local_gameplay_preparation =
        Some(crate::gameplay_preparation::confirm_lent_scope(&original, host.world.quest_scope.unwrap(), true));
    let (client, slot, generation, who) = signed_join_lent(&mut hs, &mut host, [RECIPIENT_PERSONA; 32]);
    let before = files(&original);
    // Set up the result of the withdrawal in the authoritative chest and bag.
    host.world.chest_at_mut(CHEST).unwrap().slots[0] = Some(stone(3));
    hs.server.players[slot].inventory.set_slot(3, Some(stone(5)));
    client.send_to_server(&protocol::serialize_packet(protocol::PacketType::Disconnect, &()));
    host.lend_tick(&mut hs);
    assert!(hs.server.departures.waiting(who));
    let stale = Seat { slot, generation, key: who };
    let Err(reason) = begin(src, &mut hs, stale) else { panic!("handover lost the pending departure") };
    assert!(reason.0.contains("players who left"));
    assert!(!hs.handover_frozen());
    assert!(files(&original) == before);
    save_host(&hs, &host, &local).unwrap();
    assert!(!hs.server.departures.pending());
    let mut visitor = Visitor::join(dst, &mut hs, &mut host);
    assert_ne!(visitor.seat, stale);
    assert_eq!(visitor.app.slot.inventory.slot(3), Some(&stone(5)));

    // Even a fully warm cache cannot vouch for the file on disk.
    let path = src.plans.0.join(hex::encode(marker));
    assert_eq!(plan_store::resolve(marker).as_ref(), Some(&body));
    fs::remove_file(&path).unwrap();
    assert!(plan_store::resolve(marker).is_none());
    fs::create_dir(&path).unwrap();
    let before = files(&original);
    let (mut send, mut recv) = visitor.freeze(src, dst, &mut hs, &mut host);
    settle(&mut send, &mut hs, &host, &mut local).unwrap();
    assert!(send.wants_capture());
    let why =
        crate::handover_game::capture_lent_for_test(&mut send, &mut hs, live(), now(), &host, &local).unwrap_err();
    assert!(why.0.contains("Plans"));
    assert!(!send.past_retirement() && !send.bearer_disclosed() && !hs.handover_frozen());
    assert_eq!(local.inventory.slot(7), Some(&drawing(&body)));
    assert!(files(&original) == before);
    authority::open_guard(&original).unwrap();
    dst.run(|| {
        assert!(recv.pump(now()).is_err());
        let (link, queued) = recv.return_link().unwrap();
        visitor.rc.restore_transport(link, queued);
    });
    drop((send, recv));
    // Ordinary play processes the cancellation and resume notices before
    // the same two players retry on the same connection.
    host.lend_tick(&mut hs);
    dst.run(|| visitor.app.receive(&mut visitor.rc, &hs.server.registry));
    assert!(!visitor.rc.is_parked());
    fs::remove_dir(&path).unwrap();

    let (mut send, mut recv) = visitor.freeze(src, dst, &mut hs, &mut host);
    settle(&mut send, &mut hs, &host, &mut local).unwrap();
    assert_eq!(host.world.construction_anchors[&SITE].placed_index, 2);
    let fixed = now();
    offer(&mut send, &mut hs, &host, &local, fixed);
    // The actual frozen capture restores and marks the body on disk.
    // Check that an unrelated refused take can no longer remove it.
    assert!(plan_store::sweep_unheld(marker));
    assert_eq!(plan_store::resolve(marker).as_ref(), Some(&body));
    for _ in 0..10_000 {
        host.lend_tick(&mut hs);
        dst.run(|| {
            recv.join_import_worker();
            recv.pump(fixed).unwrap();
        });
        send.join_publish_worker();
        // Stop just before the source processes the final acknowledgement.
        if recv.stage() == RecipientStage::Prepared {
            break;
        }
        send.pump(&mut hs, live(), fixed).unwrap();
    }
    assert_eq!(send.stage(), SourceStage::Prepared);
    assert_eq!(recv.stage(), RecipientStage::Prepared);
    let store = authority::store(&original).unwrap();
    assert!(!store.exists(MarkerKind::Retired, send.transfer()).unwrap());
    assert!(send.retained_folder().is_none());
    let incoming = recv.checkpoint().unwrap().working_world();
    assert_eq!(authority::open_guard(&incoming).unwrap_err().0, copy::NOT_ACTIVATED);
    host.lend_tick(&mut hs);
    send.pump(&mut hs, live(), fixed).unwrap();
    assert_eq!(send.stage(), SourceStage::Retired);
    assert_eq!(authority::open_guard(&original).unwrap_err().0, copy::RETIRED);
    assert!(!recv.gameplay_admitted());
    (name, send.retained_folder().unwrap().to_owned(), body)
}

mod reopen;

#[test]
fn handover_succession_keeps_the_paid_build_and_private_master_across_restarts() {
    let src = Profile::new(SOURCE_PERSONA);
    let dst = Profile::new(RECIPIENT_PERSONA);
    // Both sessions drop after retirement, before the source publishes
    // Committed or the successor starts play.
    let (original, retained, body) = src.run(|| retire(&src, &dst));
    let active = reopen::resume(&src, &dst, &original);
    assert_ne!(original, retained);
    let (private_copy, plan_file) = src.run(|| {
        reopen::check(&retained, &body, true, 2);
        let world = files(&save::world_dir(&retained));
        let file = hex::encode(plan::marker(&body));
        (world, file)
    });

    dst.run(|| {
        let (mut w, mut local, data) = reopen::check(&active, &body, false, 2);
        // Continue the site and return one paid stone to the chest. Now
        // the selected save must beat the initial five-stone sidecar.
        assert_eq!(plan::tick_build(&mut w, SITE).len(), 2);
        local.inventory.set_slot(3, Some(stone(4)));
        w.chest_at_mut(CHEST).unwrap().slots[0] = Some(stone(4));
        save::save_world_superseding_autosave(
            &active,
            &w,
            std::slice::from_ref(&local),
            42,
            &[],
            &[],
            data.quest_world.as_ref(),
            data.authority_clock.as_ref(),
        )
        .unwrap();
        reopen::check(&active, &body, false, 4);
    });

    src.run(|| {
        assert!(files(&save::world_dir(&retained)) == private_copy);
        assert!(open_world(&original, &mut World::new(), AutosavePolicy::Prefer).is_err());
    });
    // A world-only backup cannot supply an external private Master.
    // Restore into an independent, cold installation of the same owner.
    let backup = Profile::new(SOURCE_PERSONA);
    backup.run(|| {
        let root = save::world_dir(&retained);
        for (relative, bytes) in private_copy {
            let file = root.join(relative);
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, bytes).unwrap();
        }
        assert!(plan_store::resolve(plan::marker(&body)).is_none());
        let proof = personal::proof(&root).unwrap().unwrap();
        let saved = personal::load_or_bootstrap(&root, proof.local_owner(), &proof).unwrap().unwrap();
        let mut local = PlayerSlot::new(0, glam::Vec3::ZERO, 1.0);
        personal::install(&saved, &mut local).unwrap();
        assert_eq!(local.inventory.slot(7), Some(&drawing(&PlanData::marker_placeholder(plan::marker(&body), true))));
        for file in [plan_file.clone(), format!("{plan_file}.held")] {
            fs::copy(src.plans.0.join(&file), backup.plans.0.join(file)).unwrap();
        }
        reopen::check(&retained, &body, true, 2);
        assert!(!Ledger::install().path().exists());
    });
}

#[test]
fn handover_succession_cannot_move_a_departed_third_builders_goods_without_consent() {
    let src = Profile::new(SOURCE_PERSONA);
    src.run(|| {
        let (mut hs, mut host) = start_prepared_lent("third-builder");
        let local = PlayerSlot::new(0, glam::Vec3::ZERO, 1.0);
        let (_recipient, slot, generation, key) = signed_join_lent(&mut hs, &mut host, [RECIPIENT_PERSONA; 32]);
        let seat = Seat { slot, generation, key };
        let (other, third, _, who) = signed_join_lent(&mut hs, &mut host, [0x43; 32]);
        hs.server.players[third].inventory.set_slot(2, Some(stone(11)));
        other.send_to_server(&protocol::serialize_packet(protocol::PacketType::Disconnect, &()));
        host.lend_tick(&mut hs);
        assert!(hs.server.departures.waiting(who));
        let Err(reason) = begin(&src, &mut hs, seat) else { panic!("pending departure admitted") };
        assert!(reason.0.contains("players who left"));
        save_host(&hs, &host, &local).unwrap();
        assert!(!hs.server.departures.pending());
        let world = save::world_dir(&hs.server.world_name);
        let before = files(&world);
        let Err(reason) = begin(&src, &mut hs, seat) else { panic!("third record transferred") };
        assert!(reason.0.contains("Other players have saved records"));
        assert!(files(&world) == before && !hs.handover_frozen());
        authority::open_guard(&world).unwrap();
        let record = JoinerSave::decode(&fs::read(personal::path(&world, who)).unwrap()).unwrap();
        assert_eq!(record.window().unwrap().inv.slot(2), Some(&stone(11)));
    });
}

#[test]
fn handover_succession_rechecks_each_private_window_body_but_does_not_claim_references() {
    let profile = Profile::new(SOURCE_PERSONA);
    profile.run(|| {
        let [bag, hand, cursor, grid, other] = ["bag", "hand", "cursor", "grid", "other"].map(|label| {
            let mut body = PlanData::small_hut();
            body.name = label.into();
            body
        });
        let mut local = PlayerSlot::new(0, glam::Vec3::ZERO, 1.0);
        local.inventory.set_slot(35, Some(drawing(&bag)));
        local.inventory.set_slot(34, Some(drawing(&bag)));
        local.offhand = Some(drawing(&hand));
        local.crafting_ui.cursor_item = Some(drawing(&cursor));
        local.crafting_ui.grid[2][2] = Some(drawing(&grid));
        let reference = plan::marker(&other);
        local.inventory.set_slot(1, Some(drawing(&PlanData::marker_placeholder(reference, true))));
        let bundled = PlanData::debug_3x3_stone();
        local.crafting_ui.grid[1][1] = Some(drawing(&bundled));

        plan_store::remember_checked(&other, 0).unwrap();
        plan_store::keep_held(&bag).unwrap();
        plan_store::remember_checked(&hand, 0).unwrap();
        plan_store::remember_checked(&cursor, 0).unwrap();
        let path = |body| profile.plans.0.join(hex::encode(plan::marker(body)));
        let good = fs::read(path(&bag)).unwrap();
        fs::remove_file(path(&hand)).unwrap();
        fs::write(path(&cursor), b"damaged").unwrap();
        assert!(!plan_store::file_present(plan::marker(&grid)));

        // Already held, missing from a warm store, damaged, and never written.
        capture::hold_local0_plans(&local).unwrap();
        assert_eq!(fs::read(path(&bag)).unwrap(), good);
        for body in [&bag, &hand, &cursor, &grid] {
            let marker = plan::marker(body);
            assert!(plan_store::is_held(marker));
            assert!(plan_store::sweep_unheld(marker));
            assert_eq!(plan_store::resolve(marker).as_ref(), Some(body));
        }
        assert!(!plan_store::is_held(reference));
        assert!(plan_store::sweep_unheld(reference));
        assert!(plan_store::resolve(reference).is_none());
        capture::hold_local0_plans(&local).unwrap();
        assert!(!plan_store::file_present(reference));
        assert!(!plan_store::file_present(plan::marker(&bundled)));
    });
}
