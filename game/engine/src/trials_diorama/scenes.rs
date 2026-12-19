//! Each trial's card picture, authored whole: its blocks plus the illustration
//! layer that says what the trial is about (the wolf and its bone, the horse at
//! the fence, the blimp over its tower). The data is
//! `assets/trials/card_scenes.json`, keyed by trial token (races by race id).
//!
//! A scene's `blocks` stay an eight-block, island-sized diorama; when a scene
//! names none, the trial's own `card_art` blocks are used. Its `add` list is UI
//! only: the Trials island builds a card's blocks, never its figures, items or
//! marks.
//!
//! This module also turns a block name into what the painter draws (a cube, a
//! liquid, a sprite, a flat tile, or a shaped block's own boxes), for every
//! diorama in the game (cards, world pictures, the home page's tiles).

use super::extras::{ItemArt, Mark, MarkKind};
use super::figure::{Figure, FigureKind};
use super::{sort_back_to_front, Cube, DioramaBlock, Shape, MAX_COORD, MAX_DIORAMA_BLOCKS};
use crate::block::{self, BlockId};
use crate::block_shape::BlockShape;
use crate::meta::Facing;
use serde::Deserialize;
use std::collections::BTreeMap;

/// The authored scenes, embedded.
const SCENES_JSON: &str = include_str!("../../assets/trials/card_scenes.json");

/// Most extras (figures, items and marks) one scene may add.
pub const MAX_EXTRAS: usize = 10;

/// One trial's authored picture.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SceneDef {
    /// What the picture is of: a mob, item or block name in this scene. The
    /// card's test holds it to a size a child can read (only the tests read it).
    #[cfg_attr(not(test), allow(dead_code))]
    pub subject: String,
    /// The scene's blocks (island-sized). `None`: the trial's own `card_art`.
    #[serde(default)]
    pub blocks: Option<Vec<SceneBlock>>,
    /// The illustration layer over the blocks.
    #[serde(default)]
    pub add: Vec<Extra>,
}

/// A block of a scene: a `card_art` block plus the state a shaped block needs.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SceneBlock {
    pub block: String,
    pub at: [i32; 3],
    /// `north`, `south`, `east`, `west`, `up` or `down` (a shaped block's facing).
    #[serde(default)]
    pub facing: Option<String>,
    /// An open gate, door or trapdoor; a lever thrown.
    #[serde(default)]
    pub open: bool,
}

/// One extra of a scene.
#[derive(Clone, Debug, Deserialize)]
#[serde(untagged)]
pub enum Extra {
    Figure(FigureDef),
    Item(ItemDef),
    Mark(MarkDef),
}

fn hundred() -> f32 {
    1.0
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FigureDef {
    /// A mob name (`/place` vocabulary), or `mannequin`.
    pub mob: String,
    /// Its foot, in blocks.
    pub at: [f32; 3],
    /// Degrees: 0 looks to the card's lower left, 90 to its lower right.
    #[serde(default)]
    pub face: f32,
    #[serde(default = "hundred")]
    pub scale: f32,
    #[serde(default)]
    pub order: f32,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ItemDef {
    /// An item name (`/give` vocabulary).
    pub item: String,
    /// Its centre, in blocks.
    pub at: [f32; 3],
    /// Its width, in blocks.
    #[serde(default = "hundred")]
    pub size: f32,
    /// Degrees, clockwise.
    #[serde(default)]
    pub turn: f32,
    #[serde(default)]
    pub flip: bool,
    /// The height of the surface under it, for a small shadow.
    #[serde(default)]
    pub shadow: Option<f32>,
    #[serde(default)]
    pub order: f32,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MarkDef {
    /// `glow`, `sparks`, `line`, `bobber`, `flag`, `speed`, `motion`, `ripple`,
    /// `fall`, `eyes`, `book`, `awning` or `stripe`.
    pub mark: String,
    pub at: [f32; 3],
    #[serde(default)]
    pub to: Option<[f32; 3]>,
    #[serde(default = "hundred")]
    pub size: f32,
    /// A palette name (`lantern`, `cream`, `copper`, `apple`, `mist`, `moss`,
    /// `forest`, `stone`, `purple`, `charcoal`) or `#rrggbb`.
    #[serde(default)]
    pub colour: Option<String>,
    #[serde(default)]
    pub order: f32,
}

/// Every authored scene, by token (parsed once; a bad file is a test failure).
pub fn all() -> &'static BTreeMap<String, SceneDef> {
    static SCENES: std::sync::LazyLock<BTreeMap<String, SceneDef>> = std::sync::LazyLock::new(|| {
        serde_json::from_str(SCENES_JSON).unwrap_or_else(|e| {
            log::error!("trials card scenes: {e}");
            BTreeMap::new()
        })
    });
    &SCENES
}

/// The scene for a trial, if one is authored.
pub fn scene(token: &str) -> Option<&'static SceneDef> {
    all().get(token)
}

fn registry() -> &'static block::BlockRegistry {
    static REG: std::sync::LazyLock<block::BlockRegistry> = std::sync::LazyLock::new(block::BlockRegistry::new);
    &REG
}

/// Block names whose picture is a flat tile lying on the floor, not a cube.
const FLAT_BLOCKS: [BlockId; 3] = [crate::rail::TRACK, block::CABLE, block::CABLE_LIT];

/// Blocks `/give` has no name for (a working state it gives as the plain
/// block, or one only the engine places), which a card may still show.
const WORKING: [(&str, BlockId); 5] = [
    ("cable_lit", block::CABLE_LIT),
    ("electric_lamp_lit", block::ELECTRIC_LAMP_LIT),
    ("water_wheel_turning", block::WATER_WHEEL_TURNING),
    ("piston_head", block::PISTON_HEAD),
    ("blighted_crop", block::BLIGHTED_CROP),
];

fn block_id(name: &str) -> Option<BlockId> {
    if let Some((_, id)) = WORKING.iter().find(|(n, _)| *n == name) {
        return Some(*id);
    }
    // A block, or an item that places one (the plot marker).
    match crate::commands::builtins::give::resolve_item(name, 1).ok()?.item {
        crate::item::Item::Block(id) => Some(id),
        crate::item::Item::Material(m) => crate::item::material_as_placeable_block(m),
        _ => None,
    }
}

/// The facing a shaped block takes when its scene names none: levers and
/// buttons stand on the floor, doors, gates and signs face out of the card's
/// left side, stairs climb away from the viewer.
fn default_facing(shape: BlockShape) -> Facing {
    match shape {
        BlockShape::Lever | BlockShape::Button | BlockShape::PressurePlate => Facing::Up,
        BlockShape::Stairs => Facing::North,
        BlockShape::Slab | BlockShape::SnowLayer => Facing::Down,
        _ => Facing::South,
    }
}

fn facing_named(name: &str) -> Option<Facing> {
    Some(match name {
        "north" => Facing::North,
        "south" => Facing::South,
        "east" => Facing::East,
        "west" => Facing::West,
        "up" => Facing::Up,
        "down" => Facing::Down,
        _ => return None,
    })
}

/// How block `id` at `pos` is drawn, with meta `m` for a shaped block.
pub fn block_cube(id: BlockId, pos: [i32; 3], m: u8) -> Cube {
    let reg = registry();
    let (top, side) = (reg.tex_top(id), reg.tex_side(id));
    let shape = crate::block_shape::shape_of(id);
    let draw = if id == block::WATER || id == block::LAVA {
        Shape::Fluid
    } else if shape == BlockShape::Turbine {
        Shape::Turbine
    } else if FLAT_BLOCKS.contains(&id) {
        Shape::Flat
    } else if !matches!(shape, BlockShape::FullCube | BlockShape::Bed) {
        Shape::Boxes { shape, meta: m }
    } else if !reg.is_solid(id) {
        Shape::Sprite
    } else {
        Shape::Cube
    };
    // A door's halves are one id: the upper half draws its top tile everywhere,
    // the lower half its side tile (as the world mesher does).
    if shape == BlockShape::Door {
        let half = if crate::block_shape::door_is_top(m) { top } else { side };
        return Cube { pos, top: half, side: half, shape: draw };
    }
    Cube { pos, top, side, shape: draw }
}

/// A block name at a grid cell, resolved (no state: a shaped block takes its
/// default facing). `None` when the name is not a block.
pub fn resolve_block(name: &str, pos: [i32; 3]) -> Option<Cube> {
    let id = block_id(name)?;
    let shape = crate::block_shape::shape_of(id);
    Some(block_cube(id, pos, crate::meta::with_facing(0, default_facing(shape))))
}

/// Join each connecting block (a fence, a wall, a pane) to its neighbours in
/// the diorama, as the world would.
fn connect(cells: &mut [(BlockId, Cube)]) {
    let ids: Vec<([i32; 3], BlockId)> = cells.iter().map(|(id, c)| (c.pos, *id)).collect();
    let at = |p: [i32; 3]| ids.iter().find(|(q, _)| *q == p).map(|(_, id)| *id);
    for (_, cube) in cells.iter_mut() {
        let Shape::Boxes { shape, meta } = cube.shape else { continue };
        if !crate::block_shape::is_connecting(shape) {
            continue;
        }
        let [x, y, z] = cube.pos;
        let mut mask = 0u8;
        for (bit, p) in [
            (crate::block_shape::CONN_N, [x, y, z - 1]),
            (crate::block_shape::CONN_S, [x, y, z + 1]),
            (crate::block_shape::CONN_W, [x - 1, y, z]),
            (crate::block_shape::CONN_E, [x + 1, y, z]),
        ] {
            if at(p).is_some_and(|n| crate::block_shape::connects(shape, n, registry())) {
                mask |= bit;
            }
        }
        let _ = meta;
        cube.shape = Shape::Boxes { shape, meta: mask };
    }
}

/// Resolve diorama blocks (with any state) to cubes: a door gains its upper
/// half, fences and walls join up. Unknown names and off-grid cells are
/// reported in `errors` and skipped.
fn resolve_blocks(blocks: &[SceneBlock], errors: &mut Vec<String>) -> Vec<Cube> {
    let mut cells: Vec<(BlockId, Cube)> = Vec::new();
    for b in blocks.iter().take(MAX_DIORAMA_BLOCKS) {
        if b.at.iter().any(|c| c.abs() > MAX_COORD) {
            errors.push(format!("block {} at {:?} is off the grid", b.block, b.at));
            continue;
        }
        let Some(id) = block_id(&b.block) else {
            errors.push(format!("{:?} is not a block", b.block));
            continue;
        };
        let shape = crate::block_shape::shape_of(id);
        let facing = match b.facing.as_deref() {
            None => default_facing(shape),
            Some(f) => facing_named(f).unwrap_or_else(|| {
                errors.push(format!("{f:?} is not a facing"));
                default_facing(shape)
            }),
        };
        let m = crate::meta::with_state(crate::meta::with_facing(0, facing), u8::from(b.open));
        cells.push((id, block_cube(id, b.at, m)));
        if shape == BlockShape::Door {
            let top = crate::use_edits::door_top_meta(m);
            cells.push((id, block_cube(id, [b.at[0], b.at[1] + 1, b.at[2]], top)));
        }
    }
    if blocks.len() > MAX_DIORAMA_BLOCKS {
        errors.push(format!("{} blocks (at most {MAX_DIORAMA_BLOCKS})", blocks.len()));
    }
    connect(&mut cells);
    cells.into_iter().map(|(_, c)| c).collect()
}

/// Resolve `card_art` diorama blocks (no state) the same way.
pub fn resolve_diorama(blocks: &[DioramaBlock]) -> Vec<Cube> {
    let as_scene: Vec<SceneBlock> = blocks
        .iter()
        .map(|b| SceneBlock { block: b.block.clone(), at: b.at, facing: None, open: false })
        .collect();
    let mut cubes = resolve_blocks(&as_scene, &mut Vec::new());
    sort_back_to_front(&mut cubes);
    cubes
}

/// Blocks to sixteenths.
fn sixteenths(p: [f32; 3]) -> [i16; 3] {
    p.map(|v| (v * 16.0).round().clamp(-200.0, 200.0) as i16)
}

fn percent(v: f32) -> u16 {
    (v * 100.0).round().clamp(1.0, 1000.0) as u16
}

/// A palette name or `#rrggbb`.
pub fn colour_named(name: &str) -> Option<[u8; 3]> {
    Some(match name {
        "lantern" => [0xf4, 0xc1, 0x6f],
        "cream" => [0xff, 0xf0, 0xc9],
        "copper" => [0xd2, 0x7b, 0x3e],
        "apple" => [0xce, 0x59, 0x44],
        "mist" => [0xa8, 0xd1, 0xd8],
        "moss" => [0x70, 0x96, 0x53],
        "forest" => [0x2e, 0x6b, 0x43],
        "stone" => [0xe6, 0xe0, 0xd1],
        "purple" => [0x9b, 0x6b, 0xd6],
        "charcoal" => [0x30, 0x3a, 0x39],
        "ember" => [0xff, 0x8a, 0x3d],
        hex => {
            let h = hex.strip_prefix('#').filter(|h| h.len() == 6)?;
            let v = u32::from_str_radix(h, 16).ok()?;
            [(v >> 16) as u8, (v >> 8) as u8, v as u8]
        }
    })
}

fn resolve_extra(e: &Extra, errors: &mut Vec<String>) -> Option<Cube> {
    let cell = |p: [f32; 3]| p.map(|v| v.floor() as i32);
    let (pos, shape) = match e {
        Extra::Figure(f) => {
            let kind = if f.mob == "mannequin" {
                FigureKind::Mannequin
            } else {
                match crate::mob::MobType::from_name(&f.mob) {
                    Some(m) => FigureKind::Mob(m),
                    None => {
                        errors.push(format!("{:?} is not a mob", f.mob));
                        return None;
                    }
                }
            };
            let face = f.face.round() as i16;
            let fig =
                Figure { kind, at: sixteenths(f.at), face, scale: percent(f.scale), order: (f.order * 16.0) as i16 };
            (cell(f.at), Shape::Figure(fig))
        }
        Extra::Item(i) => {
            let Ok(stack) = crate::commands::builtins::give::resolve_item(&i.item, 1) else {
                errors.push(format!("{:?} is not an item", i.item));
                return None;
            };
            let key = crate::inventory_art::item_key(&stack.item);
            if crate::inventory_art::tile(key).is_none() {
                errors.push(format!("{:?} has no inventory picture", i.item));
                return None;
            }
            let art = ItemArt {
                key,
                at: sixteenths(i.at),
                size: percent(i.size),
                turn: i.turn.round() as i16,
                flip: i.flip,
                shadow: i.shadow.map(|y| (y * 16.0).round() as i16),
                order: (i.order * 16.0) as i16,
            };
            (cell(i.at), Shape::Item(art))
        }
        Extra::Mark(m) => {
            let Some(kind) = MarkKind::from_name(&m.mark) else {
                errors.push(format!("{:?} is not a mark", m.mark));
                return None;
            };
            let colour = match m.colour.as_deref() {
                None => kind.default_colour(),
                Some(c) => colour_named(c).unwrap_or_else(|| {
                    errors.push(format!("{c:?} is not a colour"));
                    kind.default_colour()
                }),
            };
            let mark = Mark {
                kind,
                at: sixteenths(m.at),
                to: sixteenths(m.to.unwrap_or(m.at)),
                size: percent(m.size),
                colour,
                order: (m.order * 16.0) as i16,
            };
            (cell(m.at), Shape::Mark(mark))
        }
    };
    Some(Cube { pos, top: 0, side: 0, shape })
}

/// A scene's cubes, back to front, and everything in it that did not resolve.
pub fn resolve(def: &SceneDef, card_art: Option<&super::CardArtDef>) -> (Vec<Cube>, Vec<String>) {
    let mut errors = Vec::new();
    let mut cubes = match (&def.blocks, card_art) {
        (Some(b), _) => resolve_blocks(b, &mut errors),
        (None, Some(super::CardArtDef::Diorama(b))) => resolve_diorama(b),
        (None, Some(super::CardArtDef::Name(n))) => resolve_block(n, [0, 0, 0]).into_iter().collect(),
        (None, None) => Vec::new(),
    };
    if def.add.len() > MAX_EXTRAS {
        errors.push(format!("{} extras (at most {MAX_EXTRAS})", def.add.len()));
    }
    cubes.extend(def.add.iter().take(MAX_EXTRAS).filter_map(|e| resolve_extra(e, &mut errors)));
    sort_back_to_front(&mut cubes);
    (cubes, errors)
}

/// The picture for trial `token`, when a scene is authored for it.
pub fn cubes_for(token: &str, card_art: Option<&super::CardArtDef>) -> Option<Vec<Cube>> {
    let (cubes, _) = resolve(scene(token)?, card_art);
    (!cubes.is_empty()).then_some(cubes)
}

/// Whether `c` is what `name` names (a mob, an item or a block of the scene).
#[cfg(test)]
pub fn names(c: &Cube, name: &str) -> bool {
    match c.shape {
        Shape::Figure(f) => match f.kind {
            FigureKind::Mannequin => name == "mannequin",
            FigureKind::Mob(m) => crate::mob::MobType::from_name(name) == Some(m),
        },
        Shape::Item(i) => crate::commands::builtins::give::resolve_item(name, 1)
            .is_ok_and(|s| crate::inventory_art::item_key(&s.item) == i.key),
        Shape::Mark(m) => MarkKind::from_name(name) == Some(m.kind),
        _ => block_id(name).is_some_and(|id| {
            let probe = block_cube(id, c.pos, 0);
            probe.top == c.top || probe.side == c.side
        }),
    }
}

#[cfg(test)]
mod tests;
