//! Tier 3 S8b P1 — the blimp, basics only (plan `s8b-lean-plan.md`, "P1").
//!
//! A blimp is a mob-shaped vehicle: `MobType::Blimp` with a [`BlimpData`], made by using a Blimp Envelope
//! on a block. It has no AI and no `Health`, so nothing damages or kills it, and it is never `Scattered`,
//! so it never despawns. It is `Flying` (no gravity): in P1 it sits where it was placed. Punching one that
//! nobody rides, that stands on something and that no rope holds turns it back into an Envelope item drop;
//! its gas is lost. A new blimp has no gas, so placing and punching can never be a free refill.
//!
//! Riding, gas burn and the refill beside a working Gas Works are P2.

use glam::Vec3;

use crate::entity::{Flying, Hitbox, MobKind, OnGround, Position, Velocity};
use crate::item::{ItemStack, MaterialId};
use crate::mob::MobType;
use crate::world::World;

/// A full tank: one world day of riding (24,000 ridden ticks).
pub const GAS_FULL: u32 = 24_000;
/// At or below this (10%) a blimp cannot climb and sinks gently (P2).
#[allow(dead_code)] // BRIDGE: P2's sink reads it — remove the allow in P2
pub const GAS_LOW: u32 = 2_400;
/// The hull: 2 blocks wide, 3 tall.
pub const HULL_WIDTH: f32 = 2.0;
pub const HULL_HEIGHT: f32 = 3.0;
/// The highest foot cell a blimp may stand in (world top 256 less the hull).
pub const CEILING_FOOT_Y: i32 = 252;

/// A blimp's own state. `hooked` is a live fact (a grapple rope holds it), never saved.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BlimpData {
    pub gas: u32,
    pub hooked: bool,
}

/// Spawn a blimp standing at `foot` (the middle of its foot cell's floor), holding `gas` (capped full).
pub fn spawn(ecs: &mut hecs::World, foot: Vec3, gas: u32) -> hecs::Entity {
    ecs.spawn((
        Position(foot),
        Velocity(Vec3::ZERO),
        MobKind(MobType::Blimp),
        Hitbox { width: HULL_WIDTH, height: HULL_HEIGHT },
        OnGround(false),
        Flying,
        BlimpData { gas: gas.min(GAS_FULL), hooked: false },
    ))
}

/// The cells a blimp standing in foot cell `cell` fills: 3 x 3 columns, 3 high.
fn hull_cells(cell: [i32; 3]) -> impl Iterator<Item = [i32; 3]> {
    (-1..=1).flat_map(move |dx| (0..3).flat_map(move |dy| (-1..=1).map(move |dz| [cell[0] + dx, cell[1] + dy, cell[2] + dz])))
}

/// May an Envelope make a blimp standing in foot cell `cell`: every chunk of the hull is loaded, every
/// hull cell is air, the hull is under the ceiling, and no other blimp's hull overlaps it (a hull is not
/// a block, so the air check alone would let two blimps stand in one place).
pub fn can_place(world: &World, ecs: &hecs::World, cell: [i32; 3]) -> bool {
    if cell[1] < 0 || cell[1] > CEILING_FOOT_Y {
        return false;
    }
    let clear = hull_cells(cell).all(|c| {
        let (cx, cy, cz) = World::block_to_chunk(c[0], c[1], c[2]);
        world.has_chunk(cx, cy, cz) && world.get_block(c[0], c[1], c[2]) == crate::block::AIR
    });
    clear && !blimp_in_hull(ecs, cell)
}

/// Does another blimp's hull overlap the hull standing in foot cell `cell`: two 3 x 3 x 3 hulls overlap
/// when their foot cells are within 2 on every axis.
fn blimp_in_hull(ecs: &hecs::World, cell: [i32; 3]) -> bool {
    ecs.query::<(&Position, &BlimpData)>().iter().any(|(_, (p, _))| {
        let f = p.0.floor();
        (f.x as i32 - cell[0]).abs() <= 2 && (f.y as i32 - cell[1]).abs() <= 2 && (f.z as i32 - cell[2]).abs() <= 2
    })
}

/// Make an empty blimp standing in foot cell `cell` (checked with [`can_place`]).
pub fn place(ecs: &mut hecs::World, cell: [i32; 3]) -> hecs::Entity {
    spawn(ecs, Vec3::new(cell[0] as f32 + 0.5, cell[1] as f32, cell[2] as f32 + 0.5), 0)
}

/// May blimp `e` go back to an Envelope: it is a blimp, nobody rides it, no rope holds it, and the cell
/// under its foot is not air (ground, or a water or lava surface).
pub fn can_recover(ecs: &hecs::World, world: &World, e: hecs::Entity) -> bool {
    let Ok(data) = ecs.get::<&BlimpData>(e) else { return false };
    if data.hooked || ecs.get::<&crate::entity::Ridden>(e).is_ok() {
        return false;
    }
    let Ok(pos) = ecs.get::<&Position>(e) else { return false };
    let below = (pos.0 - Vec3::new(0.0, 0.05, 0.0)).floor();
    world.get_block(below.x as i32, below.y as i32, below.z as i32) != crate::block::AIR
}

/// Punch blimp `e`: if it [`can_recover`], it is gone and one Envelope drops where it stood (its gas is
/// lost). `true` when it came back.
pub fn recover(ecs: &mut hecs::World, world: &World, e: hecs::Entity) -> bool {
    if !can_recover(ecs, world, e) {
        return false;
    }
    let Ok(at) = ecs.get::<&Position>(e).map(|p| p.0) else { return false };
    let _ = ecs.despawn(e);
    crate::entity::spawn_item(ecs, at, ItemStack::new_material(MaterialId::BlimpEnvelope, 1), e.id());
    true
}

/// Is `item` a Blimp Envelope.
pub fn is_envelope(item: &crate::item::Item) -> bool {
    matches!(item, crate::item::Item::Material(MaterialId::BlimpEnvelope))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::crafting::{CraftSlot, BLIMP_ENVELOPE_PATTERN};
    use crate::item::Item;

    const FLOOR: i32 = 64;

    /// A stone floor under (x, z) in -3..=3 (it conjures the chunks), and an ECS.
    fn ground() -> (World, hecs::World) {
        let mut w = World::new();
        for x in -3..=3 {
            for z in -3..=3 {
                w.set_block(x, FLOOR, z, crate::block::STONE);
            }
        }
        (w, hecs::World::new())
    }

    fn envelopes_dropped(ecs: &hecs::World) -> u32 {
        ecs.query::<&crate::entity::ItemEntity>()
            .iter()
            .filter(|(_, i)| is_envelope(&i.stack.item))
            .map(|(_, i)| u32::from(i.stack.count))
            .sum()
    }

    #[test]
    fn the_envelope_recipe_makes_one_envelope() {
        let got = crate::crafting::match_recipe(&BLIMP_ENVELOPE_PATTERN).expect("the Envelope pattern crafts");
        assert_eq!(got.item, Item::Material(MaterialId::BlimpEnvelope));
        assert_eq!(got.count, 1);
        assert_eq!(got.item.max_stack(), 1, "one Envelope a slot");
        // Near miss: the iron ingot gone from the middle crafts no Envelope.
        let mut near = BLIMP_ENVELOPE_PATTERN;
        near[1][1] = CraftSlot::Empty;
        assert!(
            crate::crafting::match_recipe(&near).is_none_or(|s| !is_envelope(&s.item)),
            "no Envelope without the iron"
        );
        assert_eq!(MaterialId::try_from(169u16), Ok(MaterialId::BlimpEnvelope), "wire 169");
        assert_eq!(Item::Material(MaterialId::BlimpEnvelope).name(&crate::block::BlockRegistry::new()), "Blimp Envelope");
    }

    #[test]
    fn an_envelope_places_an_empty_blimp_and_punching_it_grounded_gives_the_envelope_back() {
        let (w, mut ecs) = ground();
        let cell = [0, FLOOR + 1, 0];
        assert!(can_place(&w, &ecs, cell), "air above a stone floor holds a hull");
        let b = place(&mut ecs, cell);
        assert_eq!(ecs.get::<&BlimpData>(b).map(|d| d.gas).ok(), Some(0), "a new blimp has no gas");
        assert!(ecs.get::<&crate::combat::Health>(b).is_err(), "no Health");
        assert!(recover(&mut ecs, &w, b), "unridden, grounded, unhooked: it comes back");
        assert!(!ecs.contains(b), "the blimp is gone");
        assert_eq!(envelopes_dropped(&ecs), 1, "one Envelope drops");
        // Place-then-punch is never a refill: the next one placed is empty again.
        let b2 = place(&mut ecs, cell);
        assert_eq!(ecs.get::<&BlimpData>(b2).map(|d| d.gas).ok(), Some(0));
        // One hull, one blimp: a second hull overlapping it is refused, one clear of it is not.
        assert!(!can_place(&w, &ecs, cell), "the same cell");
        assert!(!can_place(&w, &ecs, [cell[0] + 2, cell[1], cell[2] - 2]), "an overlapping corner");
        assert!(can_place(&w, &ecs, [cell[0] + 3, cell[1], cell[2]]), "the next hull along");
    }

    #[test]
    fn a_blimp_needs_a_clear_loaded_hull_under_the_ceiling() {
        let (mut w, ecs) = ground();
        assert!(!can_place(&w, &ecs, [0, FLOOR, 0]), "inside the floor");
        w.set_block(1, FLOOR + 3, 1, crate::block::STONE);
        assert!(!can_place(&w, &ecs, [0, FLOOR + 1, 0]), "a block in the hull's top corner");
        assert!(!can_place(&w, &ecs, [500, FLOOR + 1, 500]), "an unloaded column");
        assert!(!can_place(&w, &ecs, [0, CEILING_FOOT_Y + 1, 0]), "over the ceiling");
    }

    #[test]
    fn a_ridden_airborne_or_hooked_blimp_cannot_be_recovered() {
        let (w, mut ecs) = ground();
        let ridden = place(&mut ecs, [0, FLOOR + 1, 0]);
        ecs.insert_one(ridden, crate::entity::Ridden).unwrap();
        assert!(!recover(&mut ecs, &w, ridden) && ecs.contains(ridden), "ridden");
        let airborne = spawn(&mut ecs, Vec3::new(0.5, (FLOOR + 6) as f32, 0.5), GAS_FULL);
        assert!(!recover(&mut ecs, &w, airborne) && ecs.contains(airborne), "in the air");
        let hooked = place(&mut ecs, [2, FLOOR + 1, 2]);
        ecs.get::<&mut BlimpData>(hooked).unwrap().hooked = true;
        assert!(!recover(&mut ecs, &w, hooked) && ecs.contains(hooked), "a rope holds it");
        assert_eq!(envelopes_dropped(&ecs), 0);
    }

    #[test]
    fn a_blimp_round_trips_through_save_with_its_gas() {
        let (_, mut ecs) = ground();
        spawn(&mut ecs, Vec3::new(3.5, 80.0, -2.5), 1234);
        let rows = crate::save::pet_rows(&ecs, None).unwrap();
        assert_eq!(rows.len(), 1, "the blimp is a pet-list row");
        assert_eq!(rows[0].data, crate::save::SavedTamedPetData::Blimp { gas: 1234 });
        let bytes = bincode::serialize(&rows).unwrap();
        let back: Vec<crate::save::SavedTamedPet> = bincode::deserialize(&bytes).unwrap();
        let mut fresh = hecs::World::new();
        crate::steed_save::restore_pets(&mut fresh, &back, true).unwrap();
        let got: Vec<_> = fresh.query::<(&Position, &BlimpData, &MobKind)>().iter().map(|(_, (p, d, k))| (p.0, d.gas, k.0)).collect();
        assert_eq!(got, vec![(Vec3::new(3.5, 80.0, -2.5), 1234, MobType::Blimp)]);
        assert!(fresh.query::<&crate::combat::Health>().iter().next().is_none(), "restored with no Health");
        // Footer 87 is this build's; footer 86's world still opens.
        assert_eq!(crate::save_format::SAVE_FORMAT_VERSION, 87);
        assert!(crate::save_format::check_version(Some(86)).is_ok());
        assert_eq!(crate::save_format::allowed_field_counts(86), &[69]);
    }

    #[test]
    fn the_envelope_never_takes_a_sats_price() {
        let env = ItemStack::new_material(MaterialId::BlimpEnvelope, 1);
        assert!(crate::economy::never_for_sats(&env.item));
        assert!(!crate::economy::is_chance_drop(&env.item), "not a chance drop: its own reason");
        assert!(!crate::economy::never_for_sats(&Item::Material(MaterialId::IronIngot)));
        assert!(crate::bazaar::sell_quote(&env).is_none(), "the Bazaar pays no sats for it");
        assert!(!crate::vendor::slot_accepts_for_mode(crate::vendor::VendorMode::Sell, &env), "no sats listing");
        assert!(crate::vendor::slot_accepts_for_mode(crate::vendor::VendorMode::Barter, &env), "Barter is allowed");
    }

    #[test]
    fn nothing_damages_a_blimp() {
        let (w, mut ecs) = ground();
        let b = place(&mut ecs, [0, FLOOR + 1, 0]);
        let registry = crate::block::BlockRegistry::new();
        crate::explosion::apply_mob_blast_damage(&mut ecs, &w, &registry, (1, FLOOR + 1, 0));
        assert!(ecs.contains(b) && ecs.get::<&crate::combat::Health>(b).is_err(), "a blast passes it by");
        let p = ecs.get::<&Position>(b).unwrap().0;
        crate::entity::tick_entities(&mut ecs, &w, &registry);
        assert_eq!(ecs.get::<&Position>(b).unwrap().0, p, "it sits where it was placed");
    }
}
