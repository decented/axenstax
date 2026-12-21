use super::*;
use crate::{
    break_drops::{PopKeys, break_yield},
    world::World,
};

#[test]
fn short_l_at_either_end_leaves_swords_and_hoes_alone() {
    use CraftSlot::{Block, Empty, Material};
    let stick = Material(MaterialId::Stick);
    for (head, mat) in [
        (Block(block::OAK_PLANKS), ToolMaterial::Wood),
        (Block(block::BIRCH_PLANKS), ToolMaterial::Wood),
        (Material(MaterialId::IronIngot), ToolMaterial::Iron),
    ] {
        let check = |grid, ty| {
            assert_eq!(
                match_recipe(&grid),
                Some(ItemStack::new_tool(Tool::new(ty, mat)))
            )
        };
        for side in 0..=1 {
            for r in 0..=1 {
                for c in 0..=1 {
                    let mut g = [[Empty; 3]; 3];
                    g[r][c] = head;
                    g[r][c + 1] = head;
                    g[r + 1][c + side] = stick;
                    check(g, ToolType::Scythe);
                    if r == 0 {
                        g[2][c + side] = stick;
                        check(g, ToolType::Hoe);
                    }
                }
            }
        }
        check(
            [
                [head, Empty, Empty],
                [head, Empty, Empty],
                [stick, Empty, Empty],
            ],
            ToolType::Sword,
        );
    }
    for (a, b) in [
        (block::OAK_PLANKS, block::BIRCH_PLANKS),
        (block::COBBLESTONE, block::COBBLESTONE),
    ] {
        let grid = [
            [Block(a), Block(b), Empty],
            [stick, Empty, Empty],
            [Empty; 3],
        ];
        assert!(
            !matches!(match_recipe(&grid).map(|s|s.item),Some(Item::Tool(t)) if t.tool_type==ToolType::Scythe)
        );
    }
}

#[test]
fn scythe_changes_only_ripe_timing_and_keeps_yields() {
    let registry = crate::block::BlockRegistry::new();
    let world = World::new();
    let keys = PopKeys {
        secret: &[0; 32],
        world_seed: 5,
        epoch: 0,
    };
    let mut ripe = 0;
    for id in 0..registry.len() as BlockId {
        let hand = break_time_ticks(id, None);
        let mature = crate::growth::is_crop(id) && crate::growth::next_stage(id).is_none();
        ripe += usize::from(mature);
        for (mat, ticks) in [(ToolMaterial::Wood, 12), (ToolMaterial::Iron, 6)] {
            let tool = Tool::new(ToolType::Scythe, mat);
            if !mature {
                assert_eq!(break_time_ticks(id, Some(&tool)), hand, "{id}");
                continue;
            }
            assert_eq!(hand, 20, "{id}");
            assert_eq!(break_time_ticks(id, Some(&tool)), ticks);
            let harvest = |t| break_yield(&world, &registry, id, (2, 50, 1), t, 132, &keys, false);
            assert_eq!(harvest(Some(&tool)), harvest(None));
        }
    }
    assert_eq!(ripe, 11);
}

#[test]
fn scythe_tool_round_trips_after_the_old_save_and_network_tags() {
    assert_eq!(
        bincode::serialize(&ToolType::Scythe).unwrap(),
        15u32.to_le_bytes()
    );
    for material in [ToolMaterial::Wood, ToolMaterial::Iron] {
        let mut t = Tool::new(ToolType::Scythe, material);
        t.use_tool();
        let item = Item::Tool(t);
        let bytes = bincode::serialize(&item).unwrap();
        assert_eq!(bincode::deserialize::<Item>(&bytes).unwrap(), item);
        let wire = crate::inventory::item_to_wire_full(&item);
        assert_eq!(crate::inventory::item_from_wire_full(&wire), Some(item));
    }
}
