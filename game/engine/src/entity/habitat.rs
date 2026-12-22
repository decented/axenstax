//! Natural spawns inspect live terrain, including edits since generation.
//! Commands, authored encounters and the return of a saved animal have their
//! own placement rules.
use crate::{
    block,
    mob::{self, MobType},
    world::World,
};
use glam::Vec3;

pub(crate) fn wild_spawn_position(world: &World, kind: MobType, x: i32, z: i32) -> Option<Vec3> {
    let mut y = super::real_surface_y(world, x, z);
    let top = world.get_block(x, y, z);
    let swimmer = matches!(
        kind,
        MobType::Fish | MobType::GlowSquid | MobType::Squid | MobType::Shark
    );
    // Tidal sand is also a crab habitat in ocean and river tables. Retain
    // shallow beds without placing a crab on the surface of open water.
    let wading = kind == MobType::Crab && top == block::WATER;
    if wading {
        let waterline = y;
        while y > 0 && waterline - y < 3 && world.get_block(x, y, z) == block::WATER {
            y -= 1;
        }
    }
    if !mob::spawn_surface_ok(kind, world.get_block(x, y, z), y) {
        return None;
    }
    if swimmer {
        // Start in the bottom water cell of the exposed column. The noise
        // floor can be in air or rock on authored, saved and flat maps.
        // Spec 05 §9.4 requires at least two water cells even for small fish.
        if y == 0 || world.get_block(x, y - 1, z) != block::WATER {
            return None;
        }
        while y > 0 && world.get_block(x, y - 1, z) == block::WATER {
            y -= 1;
        }
    } else {
        y += 1;
    }

    // A wide animal centred on one block may overlap all eight neighbours.
    // Match the collision box, excluding cells merely touched at a face.
    let def = mob::mob_def(kind);
    let radius = ((def.width - 1.) * 0.5).ceil() as i32;
    let required = if swimmer || wading {
        block::WATER
    } else {
        block::AIR
    };
    for dx in -radius..=radius {
        for dz in -radius..=radius {
            // An unloaded neighbour reads as air. A wide animal can
            // otherwise appear inside a tree when that column arrives.
            if radius > 0 && !world.is_column_present_at(x + dx, z + dz) {
                return None;
            }
            for dy in 0..def.height.ceil() as i32 {
                if world.get_block(x + dx, y + dy, z + dz) != required {
                    return None;
                }
            }
        }
    }
    Some(Vec3::new(x as f32 + 0.5, y as f32, z as f32 + 0.5))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::biome::{Biome, SEA_LEVEL};

    #[test]
    fn every_wild_species_has_suitable_and_unsuitable_habitats() {
        use MobType::*;
        let mut seen = std::collections::HashSet::new();
        let y = SEA_LEVEL;
        for biome in Biome::ALL {
            for (kind, _) in mob::biome_passive_spawn_weights(biome) {
                let water = matches!(kind, Fish | Squid | GlowSquid | Shark);
                assert!(!water || matches!(biome, Biome::Ocean | Biome::River | Biome::DeepOcean));
                assert!(kind != Shark || biome != Biome::River);
                if !seen.insert(kind) {
                    continue;
                }
                let mut world = World::new();
                let here = |w: &World| wild_spawn_position(w, kind, 5, 5);
                assert!(here(&world).is_none());
                for base in [
                    block::OAK_LOG,
                    block::BIRCH_LEAVES,
                    block::OAK_PLANKS,
                    block::LAVA,
                    block::TALL_GRASS,
                ] {
                    world.set_block(5, y, 5, base);
                    assert_eq!(
                        here(&world).is_some(),
                        matches!(kind, Bee | Parrot) && base == block::BIRCH_LEAVES,
                        "{kind:?} on {base}"
                    );
                }
                let floor = if kind == Crab {
                    block::SAND
                } else {
                    block::GRASS
                };
                world.set_block(5, y, 5, floor);
                assert_eq!(here(&world).is_some(), !water, "{kind:?} on dry land");
                for x in 4..=6 {
                    for z in 4..=6 {
                        for h in 1..=3 {
                            world.set_block(x, y + h, z, block::WATER);
                        }
                    }
                }
                let wet = here(&world);
                assert_eq!(wet.is_some(), water || kind == Crab, "{kind:?} in water");
                if water {
                    assert_eq!(wet.unwrap().y, (y + 1) as f32);
                }
                eprintln!("habitat {kind:?} verified");
            }
        }
        assert_eq!(seen.len(), 24);
    }

    #[test]
    fn a_crab_needs_a_shallow_sandy_shore() {
        let mut w = World::new();
        let y = SEA_LEVEL - 3;
        for h in 1..=3 {
            w.set_block(1, y + h, 1, block::WATER);
        }
        let here = |w: &World| wild_spawn_position(w, MobType::Crab, 1, 1);
        w.set_block(1, y, 1, block::GRAVEL);
        assert!(here(&w).is_none());
        w.set_block(1, y, 1, block::SAND);
        assert_eq!(here(&w).unwrap().y, (y + 1) as f32);
        w.set_block(1, y + 4, 1, block::WATER);
        assert!(here(&w).is_none());
    }

    #[test]
    fn a_wide_body_waits_for_the_far_side_of_a_seam() {
        let mut w = World::new();
        w.set_block(15, SEA_LEVEL, 5, block::GRASS);
        assert!(wild_spawn_position(&w, MobType::Horse, 15, 5).is_none());
        w.set_block(16, SEA_LEVEL, 5, block::GRASS);
        assert!(wild_spawn_position(&w, MobType::Horse, 15, 5).is_some());
        w.set_block(16, SEA_LEVEL + 1, 5, block::OAK_LOG);
        assert!(wild_spawn_position(&w, MobType::Horse, 15, 5).is_none());
    }

    #[test]
    fn a_wide_body_needs_the_neighbouring_cells_too() {
        let mut w = World::new();
        let y = SEA_LEVEL;
        w.set_block(7, y, 7, block::GRASS);
        w.set_block(8, y + 2, 7, block::OAK_LOG);
        assert!(wild_spawn_position(&w, MobType::Horse, 7, 7).is_none());
        assert!(wild_spawn_position(&w, MobType::Rabbit, 7, 7).is_some());
        w.set_block(7, y + 1, 7, block::WATER);
        assert!(wild_spawn_position(&w, MobType::Fish, 7, 7).is_none());
        w.set_block(7, y + 2, 7, block::WATER);
        assert!(wild_spawn_position(&w, MobType::Shark, 7, 7).is_none());
        assert!(wild_spawn_position(&w, MobType::Fish, 7, 7).is_some());
    }

    #[test]
    fn family_members_check_their_own_surface_and_height() {
        use crate::{
            biome::{BiomeGenerator, Generator},
            chunk::CHUNK_SIZE,
            entity::{
                Position, mob_spawn_hash, pick_mob_from_biome_weights, scatter_mobs_in_column,
            },
        };
        let genr = BiomeGenerator::new(42, Generator::V2);
        let cs = CHUNK_SIZE as i32;
        for wanted in [MobType::Hyena, MobType::Nostrich] {
            let (cx, cz, x, z) = (-180..=180)
                .flat_map(|cx| (-180..=180).map(move |cz| (cx, cz)))
                .find_map(|(cx, cz)| {
                    let h = mob_spawn_hash(cx, cz);
                    if !h.is_multiple_of(4) {
                        return None;
                    }
                    let x = cx * cs + ((h >> 4) % cs as u32) as i32;
                    let z = cz * cs + ((h >> 12) % cs as u32) as i32;
                    let dx = if wanted == MobType::Hyena { 1 } else { -1 };
                    if (x + dx).div_euclid(cs) != cx
                        || genr.biome_at(x, z) != Biome::Savanna
                        || genr.biome_at(x + dx, z) != Biome::Savanna
                    {
                        return None;
                    }
                    (pick_mob_from_biome_weights(
                        &mob::biome_passive_spawn_weights(Biome::Savanna),
                        h >> 20,
                    ) == wanted)
                        .then_some((cx, cz, x, z))
                })
                .expect("savanna family");
            let mut w = World::new();
            let y = SEA_LEVEL + 4;
            w.set_block(x, y, z, block::GRASS);
            let neighbour = if wanted == MobType::Hyena {
                x + 1
            } else {
                x - 1
            };
            for (base, count) in [(block::OAK_LEAVES, 1), (block::WATER, 1), (block::DIRT, 2)] {
                w.set_block(neighbour, y + 1, z, base);
                let mut ecs = hecs::World::new();
                scatter_mobs_in_column(&mut ecs, cx, cz, &w, &genr);
                assert_eq!(ecs.len(), count, "{wanted:?} on {base}");
                for (_, p) in ecs.query::<&Position>().iter() {
                    assert_eq!(
                        p.0.y,
                        (y + 1 + i32::from(p.0.x.floor() as i32 == neighbour)) as f32
                    );
                }
            }
        }
    }
}

/// Exercise both initial scatter and a second arrival after a column unload.
/// Use the shipped generators without substituting a noise height for a block.
#[cfg(test)]
#[test]
#[ignore = "generates a sample of wildlife columns across three terrain versions"]
fn generated_habitats_on_first_and_return_visits() {
    use crate::{
        biome::{BiomeGenerator, Generator},
        chunk::CHUNK_SIZE,
        entity::{
            MobKind, Position, despawn_mobs_in_column, mob_spawn_hash, pick_mob_from_biome_weights,
            scatter_mobs_in_column,
        },
    };
    use MobType::*;
    let mut observed = std::collections::HashSet::new();
    let cs = CHUNK_SIZE as i32;
    for version in [Generator::V4, Generator::V3, Generator::V2] {
        let bg = BiomeGenerator::new(42, version);
        let mut trials = std::collections::HashMap::new();
        let mut seen = std::collections::HashSet::new();
        for i in 1i32..50_000 {
            let cx = i * 37 % 997 - 498;
            let cz = i * 71 % 991 - 495;
            let h = mob_spawn_hash(cx, cz);
            if !h.is_multiple_of(4) {
                continue;
            }
            let x = cx * cs + ((h >> 4) % cs as u32) as i32;
            let z = cz * cs + ((h >> 12) % cs as u32) as i32;
            let weights = mob::biome_passive_spawn_weights(bg.biome_at(x, z));
            let kind = pick_mob_from_biome_weights(&weights, h >> 20);
            let attempts = trials.entry(kind).or_insert(0);
            if seen.contains(&kind) || *attempts >= 64 {
                continue;
            }
            *attempts += 1;
            let mut w = World::new();
            w.generate_column(cx, cz, &bg);
            let mut ecs = hecs::World::new();
            let mut previous = None;
            for _ in 0..2 {
                scatter_mobs_in_column(&mut ecs, cx, cz, &w, &bg);
                let mut positions = vec![];
                for (_, (k, p)) in ecs.query::<(&MobKind, &Position)>().iter() {
                    assert_eq!(k.0, kind);
                    let [x, y, z] = p.0.floor().as_ivec3().to_array();
                    let under = w.get_block(x, y - 1, z);
                    let feet = w.get_block(x, y, z);
                    match kind {
                        Fish | Shark | GlowSquid | Squid => {
                            assert_eq!(feet, block::WATER);
                            assert_eq!(w.get_block(x, y + 1, z), block::WATER);
                        }
                        Crab => {
                            assert_eq!(under, block::SAND);
                            assert!((y - 1).abs_diff(crate::biome::SEA_LEVEL) <= 3);
                            assert!(matches!(feet, block::WATER | block::AIR));
                        }
                        _ => {
                            assert_eq!(feet, block::AIR);
                            assert!(!block::is_any_log_block(under));
                            if !matches!(kind, Bee | Parrot) {
                                assert!(!block::is_any_leaves(under));
                            }
                            if kind == Sheep {
                                assert_eq!(under, block::GRASS);
                            }
                        }
                    }
                    positions.push((x, y, z));
                    if seen.insert(kind) {
                        eprintln!(
                            "{version:?} {kind:?} {:?} ({x},{y},{z}) support {under} feet {feet}",
                            bg.biome_at(x, z)
                        );
                    }
                    observed.insert(kind);
                }
                positions.sort_unstable();
                assert_eq!(despawn_mobs_in_column(&mut ecs, cx, cz), positions.len());
                if let Some(first) = previous.replace(positions.clone()) {
                    assert_eq!(positions, first);
                }
            }
        }
        eprintln!(
            "{version:?} observed {} species in {} sampled columns",
            seen.len(),
            trials.values().sum::<i32>()
        );
    }
    assert_eq!(
        observed.len(),
        24,
        "the generated sweep must exercise the full wildlife roster"
    );
}
