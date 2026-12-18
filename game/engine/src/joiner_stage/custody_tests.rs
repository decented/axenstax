//! Three generations of one host's world. A real mark signs a full Plan
//! moving between a local bag and chest. Visitors only take paid planks.
use super::*;
use crate::{
    block, inventory::Inventory, item::Item, plan::PlanData, plan_mark, plan_tables::MarkRow, plan_wash::design_hash,
    save, save_transaction as journal, world_open::OpenedFrom,
};

fn planks(n: u8) -> ItemStack {
    ItemStack::new_block(block::OAK_PLANKS, n)
}

fn signed_plan(world: &mut World) -> PlanData {
    let secret = plan_mark::MarkSecret::from_bytes([23; 32]);
    let mut plan = PlanData::debug_3x3_stone();
    plan.set_mark(secret.key().unwrap());
    let hash = design_hash(&plan);
    let mark = plan_mark::sign_mark(&secret, &hash).unwrap();
    world.plan_tables.marks.insert(mark.key, MarkRow { design_hash: hash, sig: mark.sig, ancestors: Vec::new() });
    plan
}

fn write(s: &GameServer, seats: &[PlayerSlot], auto: bool, hook: &mut save::BeforeCommit<'_>) -> Result<(), String> {
    if auto {
        save::autosave_world_with(NAME, &s.world, seats, 42, &[], &[], None, None, hook)
    } else {
        save::save_world_superseding_autosave_with(NAME, &s.world, seats, 42, &[], &[], None, None, hook)
    }
}

fn host_save(s: &GameServer, seats: &[PlayerSlot], auto: bool) -> Result<(), String> {
    s.save_with_joiners(
        || save::check_world_save_size(&s.world, seats, 42, &[], &[], None, None),
        |hook| write(s, seats, auto, hook),
    )
}

fn take_ten_each(s: &mut GameServer) {
    s.world.chest_at_mut(CHEST).unwrap().slots[0].as_mut().unwrap().count -= 20;
    for visitor in &mut s.players {
        assert!(visitor.inventory.add_item(planks(10)).is_none());
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Generation {
    Manual,
    Recovery,
    Latest,
}

fn check_open(plan: &PlanData, policy: AutosavePolicy, expected: Generation, auto: bool) {
    let mut world = World::new();
    let OpenedWorld::Loaded { save: data, from, .. } = open_world(NAME, &mut world, policy).unwrap() else {
        panic!("the saved world must reopen");
    };
    assert_eq!(from, if auto { OpenedFrom::Autosave } else { OpenedFrom::LastSave });
    let key = plan.mark.unwrap();
    let row = &world.plan_tables.marks[&key];
    assert_eq!(row.design_hash, design_hash(plan));
    assert!(plan_mark::verify_mark(&row.mark(key), &row.design_hash));

    // The exact locations of all 60 planks and of the only signed body.
    let (each, stock, placed) = match expected {
        Generation::Manual => (0, 59, true),
        Generation::Recovery => (10, 39, true),
        Generation::Latest => (20, 19, false),
    };
    assert_eq!(world.get_block(1, 81, 1), if placed { block::OAK_PLANKS } else { block::AIR });
    assert_eq!(world.is_placed(1, 81, 1), placed);
    assert!(!world.is_free_cell(1, 81, 1));
    assert_eq!(world.get_block(CHEST.0, CHEST.1, CHEST.2), block::CHEST);
    let drawing = ItemStack { item: Item::Plan(Box::new(plan.clone())), count: 1 };
    let mut chest = vec![planks(stock)];
    if expected == Generation::Recovery {
        chest.push(drawing.clone());
    }
    let contents = &world.chest_at(CHEST).unwrap().slots;
    assert_eq!(contents.iter().flatten().cloned().collect::<Vec<_>>(), chest);

    assert_eq!(data.players.len(), 2);
    for (i, player) in data.players.iter().enumerate() {
        let mut bag = Inventory::new();
        save::restore_inventory(&mut bag, &player.inventory);
        let items = match (i, expected) {
            (1, Generation::Manual) => vec![drawing.clone()],
            (0, Generation::Latest) => vec![planks(1), drawing.clone()],
            _ => Vec::new(),
        };
        assert_eq!(bag.slots_iter().flatten().cloned().collect::<Vec<_>>(), items);
        assert!(save::restore_offhand(data.player_offhands.as_ref(), i).is_none());
    }
    for identity in KEYS {
        let path = crate::handover::live::personal_adapter::path(&world_dir(NAME), identity);
        let visitor = JoinerSave::decode(&fs::read(path).unwrap()).unwrap().window().unwrap();
        let carried = visitor
            .inv
            .slots_iter()
            .flatten()
            .chain(visitor.offhand.iter())
            .chain(visitor.cursor.iter())
            .chain(visitor.grid.iter().flatten().flatten());
        let items = if each == 0 { Vec::new() } else { vec![planks(each)] };
        assert_eq!(carried.cloned().collect::<Vec<_>>(), items);
    }
}

#[test]
fn repeated_host_save_cuts_preserve_the_paid_stock_and_signed_plan_together() {
    use Generation::{Latest, Manual, Recovery};
    use journal::Cut::{Data, Deleted, Meta, Restored};

    for auto in [false, true] {
        for crash in [Some(Deleted), Some(Data), Some(Meta), None] {
            let _guard = WorldsRootGuard::new("stage-custody");
            let mut s = rig();
            let root = world_dir(NAME);
            let mut seats = [0, 1].map(|i| {
                let mut seat = PlayerSlot::new(i, glam::Vec3::new(0.0, 70.0, 0.0), 1.0);
                seat.inventory = Inventory::new(); // no profile or Plan store
                seat
            });
            let plan = signed_plan(&mut s.world);
            seats[1].inventory.set_slot(7, Some(ItemStack { item: Item::Plan(Box::new(plan.clone())), count: 1 }));
            s.world.set_block(CHEST.0, CHEST.1, CHEST.2, block::CHEST);
            s.world.chest_at_mut(CHEST).unwrap().slots[0] = Some(planks(59));
            s.world.set_block(1, 81, 1, block::OAK_PLANKS);
            s.world.set_placed(1, 81, 1, true);
            host_save(&s, &seats, false).unwrap();
            // A coarse filesystem clock must not choose the manual save on a tie.
            fs::OpenOptions::new()
                .write(true)
                .open(root.join("world.dat"))
                .unwrap()
                .set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_700_000_000))
                .unwrap();

            take_ten_each(&mut s);
            s.world.chest_at_mut(CHEST).unwrap().slots[1] = seats[1].inventory.take_slot(7);
            s.world.total_ticks = 100;
            host_save(&s, &seats, true).unwrap();
            let previous_meta = fs::read(root.join("world_meta.json")).unwrap();

            take_ten_each(&mut s);
            seats[0].inventory.set_slot(7, s.world.chest_at_mut(CHEST).unwrap().slots[1].take());
            s.world.set_placed(1, 81, 1, false);
            s.world.set_block(1, 81, 1, block::AIR);
            assert!(seats[0].inventory.add_block(block::OAK_PLANKS));
            s.world.total_ticks = 200;
            if let Some(cut) = crash {
                // A process cut skips the host's post-error settle.
                let rows = s.joiner_rows().unwrap();
                journal::CUT.set(Some(cut));
                let saved = write(&s, &seats, auto, &mut |bytes| stage(&root, &rows, bytes));
                journal::CUT.set(None);
                assert!(saved.unwrap_err().contains("interrupted"));
                assert!(journal::pending(&root).unwrap() && staging().is_dir());
            } else {
                cut_short(Cut::DuringPublish(1), || host_save(&s, &seats, auto));
            }
            drop(s);
            drop(seats);
            if crash.is_some() {
                // Stop recovery after restoring the primary records, before
                // restoring the mined section. The next attempt must repeat it.
                journal::CUT.set(Some(Restored(3)));
                let failed = open_world(NAME, &mut World::new(), AutosavePolicy::Prefer);
                journal::CUT.set(None);
                assert!(failed.unwrap_err().contains("interrupted"));
                assert!(journal::pending(&root).unwrap());
            }
            let committed = crash.is_none();
            check_open(&plan, AutosavePolicy::Prefer, if committed { Latest } else { Recovery }, !committed || auto);
            assert!(!journal::pending(&root).unwrap() && !staging().exists());
            if committed {
                assert_eq!(save::try_load_world_meta(NAME).unwrap().total_ticks, 200);
            } else {
                assert_eq!(fs::read(root.join("world_meta.json")).unwrap(), previous_meta);
            }
            check_open(&plan, AutosavePolicy::Ignore, if committed && !auto { Latest } else { Manual }, false);
        }
    }
}
