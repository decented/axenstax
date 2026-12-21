//! Build stepped volumes from the HUD silhouette. Each shell has its own
//! side walls, with exposed front and back strips only where the depth changes.
//! Cache in tile units so both hands, bites and cooking agree at any scale.
use std::{cell::RefCell, collections::VecDeque};

use super::{COLUMNS, FLAG, TILE, artwork};
use crate::{inventory_art, item::MaterialId, item_model, mesh::Vertex};
use glam::Vec3;
use image::RgbaImage;

type Mask = [u32; 32];

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Profile {
    Sheet,
    Slender,
    Solid,
    Round,
}

impl Profile {
    /// Half-depth in thirty-seconds of the icon width, rim to centre.
    fn shells(self) -> &'static [f32] {
        match self {
            Self::Sheet => &[0.5, 1.],
            Self::Slender => &[1., 2.],
            Self::Solid => &[2., 4.],
            Self::Round => &[2., 5., 6.],
        }
    }
}

/// Size and cross-section by item. Keep prepared foods in the same family
/// as the ingredient and keep the long goods out of the knuckles.
pub(super) fn proportions(id: MaterialId) -> (f32, Profile) {
    use MaterialId::*;
    use Profile::*;
    match id {
        Stick | Arrow | NostrichArrow | Sparkler | PapyrusReed => (0.65, Slender),
        Bone | NostrichFeather | Wheat | Feather | HempFibre | Cotton | BeeStinger | SharkTooth
        | Flare | CrabClaw | ReachClaw => (0.46, Slender),
        OakSapling | BirchSapling | SpruceSapling | JungleSapling | AcaciaSapling
        | DarkOakSapling | RubberSapling => (0.55, Slender),
        Leather | Rubber | RabbitHide | Cloth | Canvas | PurpleBanner | PapyrusSheet | Book => {
            (0.43, Sheet)
        }
        Bucket | WaterBucket | LavaBucket | MilkBucket | WoodCart | IronCart | DiamondCart
        | GreenLog | SeasonedLog | KilnDriedLog | BlimpEnvelope | Bellows => (0.56, Round),
        BountyBoardItem
        | TipJarItem
        | RepairBenchItem
        | PlotMarkerItem
        | MarketBellItem
        | AuctionBlockItem
        | BazaarBlockItem
        | BrigandChieftainTrophy => (0.50, Solid),
        RawBeef
        | RawPorkchop
        | RawMutton
        | RawNostrichMeat
        | CookedBeef
        | CookedPorkchop
        | CookedMutton
        | SaltCuredBeef
        | SaltCuredPorkchop
        | SaltCuredMutton
        | SaltCuredNostrichMeat
        | SeasonedCookedBeef
        | SeasonedCookedPorkchop
        | SeasonedCookedMutton
        | RawFish
        | CookedFish => (0.43, Solid),
        RawRabbit
        | CookedRabbit
        | RawChicken
        | CookedChicken
        | SaltCuredRabbit
        | SaltCuredChicken
        | SeasonedCookedRabbit
        | SeasonedCookedChicken
        | Bread
        | SeasonedBread
        | SweetBread
        | PumpkinFood
        | Corn
        | BakedCorn
        | SeasonedBakedCorn
        | Carrot
        | BakedCarrot
        | SeasonedBakedCarrot => (0.46, Round),
        Stew | BeetrootSoup | Bowl | NostrichCustard | Pancakes | RoyalPavlova | PumpkinPie
        | BerryPie | Cake => (0.48, Round),
        Butter | Cheese | NostrichOmelette | Cookie | Honeycomb => (0.37, Solid),
        Berries | GlowBerry | Egg | NostrichEgg | RubberBall | CatTreat | Potato | BakedPotato
        | LoadedBakedPotato | SeasonedBakedPotato | Beetroot | SugarBeet | Dough | Cream
        | InkSac | GlowInk | Honey | HoneyBottle | Wool => (0.37, Round),
        Satori | Amethyst | Diamond | Copper | Tin | Flint | RawIron | Coal | Magnesium
        | Sulphur | RecallWhistle | MagnesiumFirestarter => (0.32, Solid),
        IronIngot | CopperIngot | BronzeIngot | TinIngot | Rope | Lead | CopperCable | String => {
            (0.43, Solid)
        }
        Bonemeal | Flour | Sugar | Salt | Saltpetre | Compost | BlackPowder | Fertiliser
        | CottonSeeds | HempSeeds | CornflowerSeeds | FieldPoppySeeds | ButtercupSeeds
        | WheatSeeds | CornSeeds | SugarBeetSeeds | BeetrootSeeds | BlueDye | RedDye
        | YellowDye | BlackDye | WhiteDye | OrangeDye | GreenDye | PurpleDye | PinkDye
        | LimeDye | LightBlueDye | GreyDye | LightGreyDye | BrownDye | CyanDye | MagentaDye => {
            (0.35, Solid)
        }
    }
}

fn pixel(tile: u32, x: u32, y: u32) -> (u32, u32) {
    (tile % COLUMNS * TILE + x, tile / COLUMNS * TILE + y)
}

fn mask(tile: u32, bites: usize) -> Mask {
    let mut mask = [0; 32];
    let mut texels = Vec::new();
    let sheet = artwork();
    for y in 0..TILE {
        for x in 0..TILE {
            let (u, v) = pixel(tile, x, y);
            if sheet.get_pixel(u, v)[3] >= 128 {
                mask[y as usize] |= 1 << x;
                if bites > 0 {
                    texels.push((x as i32, y as i32));
                }
            }
        }
    }
    let total = texels.len();
    for (i, &aim) in [9, 23, 16].iter().take(bites).enumerate() {
        let Some(&(cx, cy)) = texels.iter().min_by_key(|(x, y)| (x - aim).pow(2) + y * y) else {
            break;
        };
        texels.sort_unstable_by_key(|&(x, y)| ((x - cx).pow(2) + (y - cy).pow(2), y, x));
        let count = (total * [28, 27, 25][i] / 100).max(1).min(texels.len());
        for (x, y) in texels.drain(..count) {
            mask[y as usize] &= !(1 << x);
        }
    }
    mask
}

fn inset(mask: &Mask) -> Mask {
    let mut inner = [0; 32];
    for y in 1..31 {
        let row = mask[y];
        inner[y] = mask[y - 1] & mask[y + 1] & row & (row << 1) & (row >> 1);
    }
    inner
}

fn opaque(mask: &Mask, x: i32, y: i32) -> bool {
    (0..32).contains(&x) && (0..32).contains(&y) && mask[y as usize] & (1 << x) != 0
}

fn build(tile: u32, bites: usize, profile: Profile) -> Vec<Vertex> {
    let mut outer = mask(tile, bites);
    let mut quads = Vec::new();
    let mut previous = 0.;
    let depths = profile.shells();
    for (i, &half) in depths.iter().enumerate() {
        let depth = half / TILE as f32;
        let inner = if i + 1 == depths.len() {
            [0; 32]
        } else {
            inset(&inset(&outer))
        };
        let sides =
            item_model::outline_quads(32, |x, y| opaque(&outer, x, y), 1., 2. * depth, true);
        // The silhouette's walls span the full depth. Interior ledges rise
        // from the previous step on each face, never through a neighbour.
        for mut wall in sides.into_iter().skip(2) {
            if i == 0 {
                quads.push(wall);
            } else {
                let mut back = wall;
                for p in &mut wall.corners {
                    p.z = p.z.max(previous);
                }
                for p in &mut back.corners {
                    p.z = p.z.min(-previous);
                }
                quads.extend([wall, back]);
            }
        }
        // Merge adjacent strips into rectangles of equal depth.
        let mut exposed: Mask = std::array::from_fn(|y| outer[y] & !inner[y]);
        for y in 0..32 {
            while exposed[y] != 0 {
                let x = exposed[y].trailing_zeros();
                let w = (exposed[y] >> x).trailing_ones();
                let bits = (u32::MAX >> (32 - w)) << x;
                let mut bottom = y;
                while bottom < 32 && exposed[bottom] & bits == bits {
                    exposed[bottom] &= !bits;
                    bottom += 1;
                }
                let (l, r, t, b) = (
                    x as f32 / 32.,
                    (x + w) as f32 / 32.,
                    y as f32 / 32.,
                    bottom as f32 / 32.,
                );
                for sign in [-1., 1.] {
                    let (a, c) = if sign > 0. { (l, r) } else { (r, l) };
                    let uvs = [[a, b], [c, b], [c, t], [a, t]];
                    quads.push(item_model::SpriteQuad {
                        normal: Vec3::Z * sign,
                        corners: uvs.map(|[u, v]| Vec3::new(u - 0.5, 0.5 - v, depth * sign)),
                        uvs,
                    });
                }
            }
        }
        previous = depth;
        outer = inner;
    }
    item_model::triangles_of(FLAG | tile, &quads)
}

type Cached = ((u32, usize, Profile), Vec<Vertex>);
thread_local! {
    static MODELS: RefCell<VecDeque<Cached>> = const { RefCell::new(VecDeque::new()) };
}

pub(super) fn model(tile: u32, bites: usize, profile: Profile) -> Vec<Vertex> {
    MODELS.with_borrow_mut(|cache| {
        let key = (tile, bites, profile);
        if let Some((_, mesh)) = cache.iter().find(|(k, _)| *k == key) {
            return mesh.clone();
        }
        // Browsing a whole inventory must not pin hundreds of detailed meshes.
        if cache.len() == 32 {
            cache.pop_front();
        }
        let mesh = build(tile, bites, profile);
        cache.push_back((key, mesh.clone()));
        mesh
    })
}

fn material_tile(id: MaterialId) -> Option<u32> {
    inventory_art::tile(0x10000 + id as u32)
}

/// Two in-between cells per recipe. The first warms the edges, the second
/// darkens where the food touches the grate. Endpoints use the actual icons.
pub(super) const COOKING_START: u32 = inventory_art::SURFACE_START + super::SURFACES;
const RAW: [MaterialId; 8] = {
    use MaterialId::*;
    [
        RawBeef,
        RawPorkchop,
        RawChicken,
        RawMutton,
        Carrot,
        Potato,
        Corn,
        RawFish,
    ]
};
pub(super) const AFTER_COOKING: u32 = COOKING_START + 2 * RAW.len() as u32;

pub(super) fn cooking_cells(sheet: &mut RgbaImage) {
    for (i, &raw) in RAW.iter().enumerate() {
        let Some(a) = material_tile(raw) else {
            continue;
        };
        let Some(b) = crate::campfire::cooked_variant(raw).and_then(material_tile) else {
            continue;
        };
        for y in 0..TILE {
            for x in 0..TILE {
                let read = |tile| {
                    let (u, v) = pixel(tile, x, y);
                    *sheet.get_pixel(u, v)
                };
                let (fresh, done) = (read(a), read(b));
                if fresh[3] < 128 {
                    continue;
                }
                for stage in 0..2 {
                    let mut colour = fresh;
                    let stripe = (x + y / 2).is_multiple_of(7);
                    let mix = if stage == 0 { 0.33 } else { 0.72 };
                    let tint = if stage == 0 {
                        [1.07, 0.94, 0.82]
                    } else if stripe {
                        [0.71, 0.58, 0.51]
                    } else {
                        [0.98, 0.92, 0.83]
                    };
                    for c in 0..3 {
                        let cooked = if done[3] >= 128 { done[c] } else { fresh[c] };
                        colour[c] =
                            ((fresh[c] as f32 * (1. - mix) + cooked as f32 * mix) * tint[c]) as u8;
                    }
                    let (u, v) = pixel(COOKING_START + i as u32 * 2 + stage, x, y);
                    sheet.put_pixel(u, v, colour);
                }
            }
        }
    }
}

/// Unit tile in XY. +Y is the top of the icon, +Z its front. Caller orients
/// and scales each slot independently. The maximum half-depth is 6/32.
pub(crate) fn food_mesh(raw: MaterialId, cooked: MaterialId, step: u8) -> Vec<Vertex> {
    let tile = match step {
        0 => material_tile(raw),
        1 | 2 => RAW
            .iter()
            .position(|&id| id == raw)
            .map(|i| COOKING_START + i as u32 * 2 + u32::from(step - 1)),
        _ => material_tile(cooked),
    };
    tile.map(|t| model(t, 0, proportions(raw).1))
        .unwrap_or_default()
}

/// Non-cubic placeables keep their inventory outline in the hand. A roll,
/// a sheet of cloth and a paper lantern need different depths even when
/// their world blocks all use the same placement volume.
fn carried_block(
    id: crate::block::BlockId,
    registry: &crate::block::BlockRegistry,
) -> Option<(f32, Profile, f32)> {
    use crate::block::*;
    use Profile::*;
    Some(match id {
        BLUEPRINT_PAPER | LATENT_PRINT | CYANOTYPE_PRINT => (0.47, Sheet, 0.),
        BANNER_WHITE..=BANNER_MAGENTA | SAIL_WHITE..=SAIL_MAGENTA => (0.71, Sheet, 0.),
        PAPER_LANTERN_WHITE..=PAPER_LANTERN_MAGENTA => (0.53, Round, 0.),
        id if is_wallpaper(id) => (0.50, Solid, 0.),
        DRYING_RACK | AGING_RACK | COMMONS_SHELF | TENT => (0.62, Solid, 0.),
        TROPHY_WALL | BOUNTY_BOARD | SITE_BOARD | PLOT_MARKER => (0.61, Slender, 0.),
        ITEM_FRAME | IRON_BARS | ARCHITECT_PLAQUE | CAMPFIRE_SMOKE => (0.54, Slender, 0.),
        GRAVE => (0.54, Solid, 0.),
        _ if matches!(
            item_model::block_look(id, registry),
            super::ItemLook::Sprite { .. }
        ) =>
        {
            if species_for_sapling(id).is_some() {
                (0.72, Slender, 0.42)
            } else {
                (0.60, Slender, 0.)
            }
        }
        _ => return None,
    })
}

pub(super) fn held(
    held: item_model::HeldItem,
    registry: &crate::block::BlockRegistry,
    side: super::HandSide,
    bites: usize,
) -> Option<Vec<Vertex>> {
    use crate::protocol::ItemRef;
    use glam::Mat3;
    let (key, width, profile, straighten) = if held.plan {
        (
            0x40000 + u32::from(held.plan_stage),
            0.43,
            Profile::Sheet,
            0.,
        )
    } else {
        match held.item {
            ItemRef::Material(id) => {
                use MaterialId::*;
                let material = MaterialId::try_from(id).ok()?;
                let (width, profile) = proportions(material);
                let straighten = match material {
                    Stick | Arrow | NostrichArrow | PapyrusReed | Sparkler => 0.69,
                    Bone | Feather | NostrichFeather | Carrot | BakedCarrot
                    | SeasonedBakedCarrot => 0.40,
                    _ => 0.,
                };
                (0x10000 + u32::from(id), width, profile, straighten)
            }
            ItemRef::Block(id) => {
                let (width, profile, straighten) = carried_block(id, registry)?;
                (u32::from(id), width, profile, straighten)
            }
            _ => return None,
        }
    };
    let tile = inventory_art::tile(key)?;
    let mut vertices = model(tile, bites.min(crate::eating::BITES), profile);
    let turn = Mat3::from_rotation_y(side.sign() * 0.26) * Mat3::from_rotation_z(straighten);
    for v in &mut vertices {
        v.position = (turn * Vec3::from(v.position) * width).to_array();
        v.normal = (turn * Vec3::from(v.normal)).to_array();
    }
    Some(vertices)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{inventory_explorer::ALL_MATERIAL_IDS, item::Item, mesh::CUTOUT_FLAG};

    #[test]
    fn each_material_has_its_own_silhouette_and_bites_remove_only_visible_pixels() {
        for &id in ALL_MATERIAL_IDS {
            if id == MaterialId::Book {
                continue;
            } // Modelled covers, tested separately.
            let tile = material_tile(id).unwrap();
            let mut previous = usize::MAX;
            let bites = if Item::Material(id).is_food() {
                crate::eating::BITES
            } else {
                0
            };
            for taken in 0..=bites {
                let vertices = model(tile, taken, proportions(id).1);
                assert!(
                    vertices.len() < 5000,
                    "{id:?} geometry budget: {}",
                    vertices.len()
                );
                let mut area = 0.;
                for tri in vertices.chunks_exact(3) {
                    let (a, b, c) = (
                        Vec3::from(tri[0].position),
                        Vec3::from(tri[1].position),
                        Vec3::from(tri[2].position),
                    );
                    let n = (b - a).cross(c - a);
                    assert!(
                        n.dot(Vec3::from(tri[0].normal)) > 0.,
                        "{id:?} inward or degenerate face"
                    );
                    assert_eq!(tri[0].tex_layer, FLAG | CUTOUT_FLAG | tile);
                    area += n.z.max(0.) * 0.5;
                }
                // Front faces, summed once, must account for precisely the
                // remaining opaque pixels without drawing the hidden joins.
                let expected: usize = mask(tile, taken)
                    .iter()
                    .map(|line| line.count_ones() as usize)
                    .sum();
                assert_eq!(area * 1024., expected as f32, "{id:?} bite {taken}");
                assert!(expected > 0 && expected < previous);
                previous = expected;
            }
        }
    }

    #[test]
    fn campfire_cells_are_coloured_and_share_the_food_outline() {
        for raw in RAW {
            let cooked = crate::campfire::cooked_variant(raw).unwrap();
            let mut images = std::collections::HashSet::new();
            let base = material_tile(raw).unwrap();
            for step in 0..=3 {
                let mesh = food_mesh(raw, cooked, step);
                let tile = mesh[0].tex_layer & 0xffff;
                let (x, y) = pixel(tile, 0, 0);
                let rgba = image::imageops::crop_imm(artwork(), x, y, TILE, TILE).to_image();
                assert_eq!(mask(tile, 0), mask(base, 0), "{raw:?} changed outline");
                assert!(
                    images.insert(rgba.into_raw()),
                    "{raw:?} repeated colour at {step}"
                );
                assert!(mesh.iter().all(|v| v.position[2].abs() <= 6. / 32.));
                assert!(
                    mesh.iter().any(|v| v.position[2].abs() > 2. / 32.),
                    "{raw:?} has no raised centre"
                );
            }
        }
    }
}
