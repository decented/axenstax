//! Tier 3 S9-3 — where a Great Work may be begun (Spec W §3.3, plan §S9-3 "works/site.rs, exact predicates").
//!
//! For a Foundation Stone at cell `s` with base `b = s.y`, and a definition's footprint (13 x 13 for the
//! Lighthouse, centred on `s`), height (40) and `site.clear_radius` (6):
//! - **a world that stays on** without its owner, on a Keep or a dedicated server, for a definition whose
//!   `site.needs_always_on` is set (the Library);
//! - **high ground**: `b >= SEA_LEVEL + min_height_above_sea` (12 for the Lighthouse: 11 is refused);
//! - **room above**: `b + height <= WORLD_HEIGHT - 1`;
//! - **the place**: the stone's column is in a standing Place at Town, the seat is one of its people, the whole
//!   footprint is inside the Place, no other Work is under way there, and this Work was never chosen in it;
//! - **loaded**: every chunk column under the footprint and the ring holds blocks (a column nobody has generated
//!   or loaded reads as air, which is no evidence);
//! - **clear ground**: every footprint cell in `b ..= b + height - 1` except `s` is replaceable (air, a snow layer,
//!   a living plant that is neither solid nor a fluid; never water), and in every ring column (Chebyshev distance
//!   1 ..= clear_radius outside the footprint: 456 columns for the Lighthouse) the topmost solid block is at
//!   `y <= b + 1`.
//!
//! [`check`] runs them cheapest first and answers with the first that fails. It reads the world and writes
//! nothing; `works::pick` runs it and inserts the row in the same call.

use crate::authorship::AuthorKey;
use crate::block::{self, BlockId, BlockRegistry};
use crate::chunk::CHUNK_SIZE;
use crate::places::state::{Cell, PlaceKey, Stage};
use crate::world::{World, WORLD_HEIGHT};

use super::def::WorkDef;

/// Why a site is refused. Each has the line the stone window shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SiteRefusal {
    /// The Work is begun only in a world that stays on without its owner (`site.needs_always_on`), and this one does not.
    NeedsAlwaysOn,
    /// The stone's layer is below the definition's height above sea level.
    HighGround,
    /// The Work would stand past the top of the world.
    RoomAbove,
    /// The stone stands in no Place.
    NoPlace,
    /// The Place is not a Town yet.
    NotTown,
    /// The seat is not one of the Place's people.
    NotMember,
    /// Part of the footprint is outside the Place.
    AcrossEdge,
    /// Another Work is under way in the Place.
    OneUnderWay,
    /// This Work was already chosen in the Place (each Work is raised once in a Place).
    AlreadyRaised,
    /// The world has no turn (`World::pace` 0), so it holds no places and never will.
    NoPace,
    /// A chunk column under the footprint or the ring is not loaded.
    Unloaded,
    /// A footprint cell is not replaceable, or a ring column stands above `b + 1`.
    ClearGround,
}

impl SiteRefusal {
    /// The line the stone window shows, with no Work's measure ([`Self::line_for`] has it).
    pub const fn line(self) -> &'static str {
        match self {
            SiteRefusal::NeedsAlwaysOn => "A Library stands in a world that stays on when its owner is away. That means a Keep or a dedicated server.",
            SiteRefusal::HighGround => "It needs high ground.",
            SiteRefusal::RoomAbove => "It needs room above.",
            SiteRefusal::NoPace => "No Great Work can begin in this world, because it has no pace. You pick a pace when you make a new Survival world.",
            SiteRefusal::NoPlace => "A Great Work is begun in a place.",
            SiteRefusal::NotTown => "A Great Work is begun when the place is a Town.",
            SiteRefusal::NotMember => "Only people of this place can choose a Great Work. To join them, help here in different ways: build, plant, fill the shelf or share a Feast.",
            SiteRefusal::AcrossEdge => "The whole site must stand inside the place.",
            SiteRefusal::OneUnderWay => "This place is already raising a Great Work.",
            SiteRefusal::AlreadyRaised => "This place has raised this Work already.",
            SiteRefusal::Unloaded => "Walk closer so the whole site is in view.",
            SiteRefusal::ClearGround => "It needs clear ground round it.",
        }
    }
}

/// A Work's refusals that its own numbers make plain, in [`SiteRefusal::line_for`].
struct Measured {
    high: String,
    above: String,
    clear: String,
}

/// Each bundled Work's measured lines, built once from its definition.
static MEASURED: std::sync::LazyLock<Vec<(u8, Measured)>> = std::sync::LazyLock::new(|| {
    super::def::bundled()
        .iter()
        .map(|def| {
            let (high, tall, ring, ground) = (def.site.min_height_above_sea, def.height, def.site.clear_radius, ground_words(def));
            let lines = Measured {
                high: format!("It needs higher ground. The Cornerstone must be at least {high} blocks above the sea."),
                above: format!("It needs room above. It stands {tall} blocks tall and would pass the top of the world here."),
                // A ring column may hold solid blocks up to one above the stone's layer: two blocks on level ground.
                clear: format!("It needs clear ground: {ground} with nothing on them, and {ring} more all round with nothing over 2 blocks high."),
            };
            (def.id, lines)
        })
        .collect()
});

/// The footprint in words, with its directions when they matter: "13 by 13 blocks".
fn ground_words(def: &WorkDef) -> String {
    let [x, z] = def.footprint;
    if x == z { format!("{x} by {z} blocks") } else { format!("{x} blocks east to west by {z} north to south") }
}

/// What a site needs, for the Cornerstone window's list, from the definition's own numbers.
pub fn needs_line(def: &WorkDef) -> String {
    format!(
        "Choose level, dry ground at least {} blocks above the sea. Allow {}, {} high, and leave {} clear all round.",
        def.site.min_height_above_sea,
        ground_words(def),
        def.height,
        def.site.clear_radius
    )
}

impl SiteRefusal {
    /// [`Self::line`] for Work `id`, with that Work's own measure where it has one.
    pub fn line_for(self, id: u8) -> &'static str {
        let measured = MEASURED.iter().find(|(work, _)| *work == id).map(|(_, m)| m);
        match (self, measured) {
            (SiteRefusal::HighGround, Some(m)) => &m.high,
            (SiteRefusal::RoomAbove, Some(m)) => &m.above,
            (SiteRefusal::ClearGround, Some(m)) => &m.clear,
            _ => self.line(),
        }
    }
}

/// A site that passed: the Place it belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Site {
    pub place: PlaceKey,
    pub incarnation: u32,
}

/// Half the footprint's side, `(x, z)`: 6 for 13.
fn half(def: &WorkDef) -> (i32, i32) {
    (i32::from(def.footprint[0]) / 2, i32::from(def.footprint[1]) / 2)
}

/// The block columns of the footprint and the ring together, `(min, max)` in x and z.
fn site_columns(def: &WorkDef, stone: Cell) -> ((i32, i32), (i32, i32)) {
    let (hx, hz) = half(def);
    let r = i32::from(def.site.clear_radius);
    ((stone.0 - hx - r, stone.2 - hz - r), (stone.0 + hx + r, stone.2 + hz + r))
}

/// Is `(x, z)` inside the footprint?
fn in_footprint(def: &WorkDef, stone: Cell, x: i32, z: i32) -> bool {
    let (hx, hz) = half(def);
    (x - stone.0).abs() <= hx && (z - stone.2).abs() <= hz
}

/// May a footprint cell hold this block when a Work is begun: air, a snow layer, or a living plant that is neither
/// solid nor a fluid (a tuft of grass, a flower, a young crop)? Never water.
pub fn replaceable(registry: &BlockRegistry, id: BlockId) -> bool {
    id == block::AIR
        || id == block::SNOW_LAYER
        || (crate::bloom::kinds::is_living(id) && !registry.is_solid(id) && !block::is_fluid(id))
}

/// A Work that needs a world that stays on, in one that does (W15). Only beginning it asks this: a Library already
/// begun or raised stays, and goes on, wherever its world is opened.
pub fn check_always_on(world: &World, def: &WorkDef) -> Result<(), SiteRefusal> {
    if def.site.needs_always_on && !world.works.always_on() {
        return Err(SiteRefusal::NeedsAlwaysOn);
    }
    Ok(())
}

/// High ground and room above, for a stone whose base layer is `b`: reads nothing else.
pub fn check_height(def: &WorkDef, b: i32) -> Result<(), SiteRefusal> {
    if b < crate::biome::SEA_LEVEL + i32::from(def.site.min_height_above_sea) {
        return Err(SiteRefusal::HighGround);
    }
    if b + i32::from(def.height) > WORLD_HEIGHT - 1 {
        return Err(SiteRefusal::RoomAbove);
    }
    Ok(())
}

/// The terrain and loading half of the rule: high ground, room above, loaded, clear ground. Reads no Place.
pub fn check_ground(world: &World, registry: &BlockRegistry, def: &WorkDef, stone: Cell) -> Result<(), SiteRefusal> {
    let b = stone.1;
    check_height(def, b)?;
    let height = i32::from(def.height);
    let (lo, hi) = site_columns(def, stone);
    let cs = CHUNK_SIZE as i32;
    for cx in lo.0.div_euclid(cs)..=hi.0.div_euclid(cs) {
        for cz in lo.1.div_euclid(cs)..=hi.1.div_euclid(cs) {
            if !world.column_holds_blocks(cx, cz) {
                return Err(SiteRefusal::Unloaded);
            }
        }
    }
    for x in lo.0..=hi.0 {
        for z in lo.1..=hi.1 {
            if in_footprint(def, stone, x, z) {
                for y in b..b + height {
                    if (x, y, z) != stone && !replaceable(registry, world.get_block(x, y, z)) {
                        return Err(SiteRefusal::ClearGround);
                    }
                }
            } else if (b + 2..WORLD_HEIGHT).any(|y| registry.is_solid(world.get_block(x, y, z))) {
                return Err(SiteRefusal::ClearGround);
            }
        }
    }
    Ok(())
}

/// The Place half of the rule, for the seat whose standing key is `standing`: a standing Town that names the
/// seat among its people, holds the whole footprint, has no Work under way, and never chose this one.
pub fn check_place(world: &World, def: &WorkDef, stone: Cell, standing: &AuthorKey) -> Result<Site, SiteRefusal> {
    let column = |b: i32| PlaceKey::column_of(b);
    let place = world
        .places
        .place_at_column(column(stone.0), column(stone.2))
        .filter(|p| !p.removed())
        .ok_or(SiteRefusal::NoPlace)?;
    if !crate::places::standing::is_member(place, Some(standing)) {
        return Err(SiteRefusal::NotMember);
    }
    if place.stage() < Stage::Town {
        return Err(SiteRefusal::NotTown);
    }
    let (hx, hz) = half(def);
    let inside = [(-hx, -hz), (hx, -hz), (-hx, hz), (hx, hz)]
        .iter()
        .all(|(dx, dz)| place.key.contains_column(column(stone.0 + dx), column(stone.2 + dz)));
    if !inside {
        return Err(SiteRefusal::AcrossEdge);
    }
    let ours: Vec<&super::state::SavedWork> =
        world.works.iter().filter(|w| w.place == place.key && w.incarnation == place.incarnation).collect();
    if ours.iter().any(|w| w.under_way()) {
        return Err(SiteRefusal::OneUnderWay);
    }
    if ours.iter().any(|w| w.id == def.id) {
        return Err(SiteRefusal::AlreadyRaised);
    }
    Ok(Site { place: place.key, incarnation: place.incarnation })
}

/// The whole rule, cheapest first: a world with a turn, the Keep, height and room, then the Place, then loading and clear ground.
pub fn check(world: &World, registry: &BlockRegistry, def: &WorkDef, stone: Cell, standing: &AuthorKey) -> Result<Site, SiteRefusal> {
    if world.pace == 0 {
        return Err(SiteRefusal::NoPace);
    }
    check_always_on(world, def)?;
    check_height(def, stone.1)?;
    let site = check_place(world, def, stone, standing)?;
    check_ground(world, registry, def, stone)?;
    Ok(site)
}
