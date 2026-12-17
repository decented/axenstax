//! Millrace Crossing, an optional start for a new local Survival world.
//!
//! Create carries a one-shot request through the normal world loader. All that survives the first
//! save is ordinary edited terrain, block entities and a cart. In particular the seed, the name and
//! the presence or absence of a building are never instructions to repair or reissue anything.

use crate::biome::{BiomeGenerator, Generator};
use crate::block::{self, BlockId};
use crate::campfire::{self, CampfireData};
use crate::chest::ChestData;
use crate::crafting::{Tool, ToolMaterial, ToolType};
use crate::item::{ItemStack, MaterialId};
use crate::meta::{self, Facing};
use crate::places::works;
use crate::power::{self, PowerDeviceData};
use crate::rail::{Cell, TRACK};
use crate::save::WorldMeta;
use crate::spawn_pref::SpawnPref;
use crate::world::World;

mod layout;
mod shore;

#[cfg(test)]
#[cfg(not(target_arch = "wasm32"))]
mod tests;

pub(crate) const NAME: &str = "Millrace Crossing";
/// Every sign the Crossing writes, word for word. These are the game's own words, so a "the game's"
/// mark from outside this build (a host's pushed chunk, a received or imported world) is believed
/// only on a sign whose words are one of these (`writing::is_game_sign_text`).
pub(crate) const SIGN_TEXTS: [&str; 6] = [
    "Millrace Crossing\nBoards and bread by the fire. The left bank goes round.\nTo settle, craft a Hearth and Use it.",
    "Freight\nCarts take the load in the\nbox beside the last rail.",
    "Landing left, mill right.\nRail on one pale board runs\nthrough. Both park the cart.",
    "Mill spring\nOne cobble holds it back.\nOnly a current turns the wheel.",
    "Quarry steps\nCobble gathers in the box\non top of the mill.\n8 round a campfire make a Hearth.",
    "Sailmaker's beds\nPull grey hemp. Sow a mix.\nHemp for canvas. Poppy for red.",
];
/// A create-dialog choice only. It never becomes a world type on disk or on the wire.
pub(crate) const OPTION: &str = "millrace";

/// Pinned site on ordinary v4 terrain. The mill cuts into the existing seam here.
const SEED: u32 = 5;
const ORIGIN: Cell = (200, 67, -200);
// Two one-block terraces above the timber deck, over the same natural column.
const START: Cell = (1, 3, -2);

/// Local addresses are (east, up, north) relative to the home platform. The first camera looks
/// north from START, two blocks back from the waiting cart. All edits fit the usual spawn pregen.
fn cell((x, y, n): Cell) -> Cell {
    (ORIGIN.0 + x - START.0, ORIGIN.1 + y, ORIGIN.2 - n + START.2)
}

const STORE: Cell = (-3, 1, 2);
const BOTHY_SIGN: Cell = (-2, 1, 3);
const FIRE: Cell = (-5, 1, 1);
const HOME: Cell = (2, 1, 0);
const JETTY: Cell = (-9, 0, 13);
const RIM: Cell = (11, 2, 13);
const SOURCE: Cell = (5, 2, 18);
const STOPPER: Cell = (6, 2, 18);
const WHEEL: Cell = (8, 2, 17);
const LIGHT: Cell = (8, 3, 17);
const MILL: Cell = (10, -2, 17);
const OUTPUT: Cell = (10, -1, 17);

/// Called once, on confirming Create. Switching from Blank Canvas must not carry its frozen time
/// or disabled wildlife into the valley. Keep the player's own pace and command setting.
pub(crate) fn configure_new(meta: &mut WorldMeta, pref: SpawnPref) -> SpawnPref {
    if meta.world_type != OPTION {
        return pref;
    }
    meta.world_type = "normal".into();
    if meta.game_mode != "survival" {
        return pref;
    }
    meta.seed = SEED;
    meta.worldgen_version = Generator::V4.version();
    meta.ground = "grass".into();
    meta.water_depth = 3;
    meta.time_lock = "cycle".into();
    meta.mobs_enabled = true;
    meta.keep_inventory = false;
    meta.satoshi_enabled = false;
    SpawnPref::Millrace
}

/// Consume at the start of a load, including a load that fails, resumes or joins.
pub(crate) fn take_request(pref: &mut SpawnPref) -> bool {
    if *pref != SpawnPref::Millrace {
        return false;
    }
    *pref = SpawnPref::Default;
    true
}

/// The loader calls this only for a new local Survival world, after the normal spawn pregen.
/// Check the complete footprint before the first edit. No ungenerated columns, buried containers,
/// artificial bedrock under the mill or second application over a player's repairs.
pub(crate) fn install(world: &mut World, ecs: &mut hecs::World, bg: &BiomeGenerator) -> bool {
    if bg.seed != SEED
        || bg.generator() != Generator::V4
        || world.generator != Generator::V4
        || world.world_type != "normal"
        || world.is_workshop
        || world.trial_running
        || world.pace == 0
    {
        return false;
    }
    let origin = crate::spawn_search::world_spawn_column(bg);
    if (origin.x, bg.surface_y(origin.x, origin.z), origin.z) != ORIGIN
        || !works::stone_mill_stands_on_natural_stone(world, cell(MILL))
        || crate::chunk_stream::spawn_pregen_columns(world, bg)
            .into_iter()
            .any(|(x, z)| !world.column_holds_blocks(x, z))
        || world
            .block_entities
            .keys()
            .any(|&(x, y, z)| layout::contains((x - ORIGIN.0 + START.0, y - ORIGIN.1, ORIGIN.2 - z + START.2)))
    {
        return false;
    }

    let mut site = Site(world);
    site.landscape();
    site.bothy();
    site.crossing();
    site.landing();
    site.west_grove();
    site.millrace();
    site.quarry_walk();
    site.torn_sail();
    site.sail_beds();
    site.fit_out();
    crate::cart::spawn_cart(ecs, cell(HOME));
    true
}

struct Site<'a>(&'a mut World);

impl Site<'_> {
    /// Use the normal edit path, outside generation. These changes therefore travel with the
    /// world and its pushed chunks. No author, deed, paid placement or free-material provenance.
    fn put(&mut self, at: Cell, id: BlockId) {
        debug_assert!(layout::contains(at), "outside the surveyed area: {at:?}");
        let (x, y, z) = cell(at);
        if self.0.get_block(x, y, z) != id {
            self.0.set_block(x, y, z, id);
        }
        if self.0.meta_at(x, y, z) != 0 {
            self.0.set_meta((x, y, z), 0);
        }
    }

    fn sign(&mut self, at: Cell, text: &'static str) {
        debug_assert!(SIGN_TEXTS.contains(&text), "a Crossing sign's words belong in SIGN_TEXTS: {text:?}");
        self.put(at, block::OAK_SIGN);
        let mut sign = crate::sign::SignData::new();
        sign.set_text(text);
        sign.writer = Some(crate::writing::Writer::Game);
        self.0.set_meta(cell(at), meta::with_facing(0, Facing::South));
        self.0.insert_sign(cell(at), sign);
    }

    fn chest(&mut self, at: Cell, contents: impl IntoIterator<Item = ItemStack>) {
        self.put(at, block::CHEST);
        let mut chest = ChestData::new();
        for (index, stack) in contents.into_iter().enumerate() {
            chest.slots[index] = Some(stack);
        }
        self.0.insert_chest(cell(at), chest);
    }

    fn circuit(&mut self, at: Cell, id: BlockId) {
        let pos = cell(at);
        let old = self.0.get_block(pos.0, pos.1, pos.2);
        self.put(at, id);
        if let Some(kind) = power::device_kind_for_block(id) {
            self.0
                .insert_power_device(pos, PowerDeviceData::new(kind, Facing::South));
            self.0.set_meta(pos, meta::with_facing(0, Facing::South));
        }
        works::follow_block(self.0, pos, old, id);
        self.0.mark_dirty(pos);
        self.0.notify_neighbours(pos);
    }

    fn fit_out(&mut self) {
        // Finite, shared supplies. The two open sleepers can both be filled from the outset.
        self.chest(
            STORE,
            [
                ItemStack::new_block(block::OAK_PLANKS, 10),
                ItemStack::new_block(TRACK, 6),
                ItemStack::new_tool(Tool::new(ToolType::Pickaxe, ToolMaterial::Stone)),
                ItemStack::new_material(MaterialId::Bread, 2),
                ItemStack::new_tool(Tool::new(ToolType::FishingRod, ToolMaterial::Wood)),
            ],
        );
        self.put(FIRE, block::CAMPFIRE);
        let mut fire = CampfireData::default();
        if let Some(fuel) = campfire::fuel_value(Some(MaterialId::Coal), None) {
            fire.add_fuel(fuel);
        }
        self.0.insert_campfire(cell(FIRE), fire);

        // Rail freight already recognises a chest beside a terminus. Keep the store and the
        // mill's output well clear of these three boxes so sending a cart never empties either.
        for at in [(3, 1, 0), (-10, 0, 13), (12, 2, 13)] {
            self.chest(at, []);
        }
        self.chest(OUTPUT, []);
        self.circuit(WHEEL, block::WATER_WHEEL);
        self.circuit(LIGHT, block::ELECTRIC_LAMP);
        // Cables lie flat. Conceal the vertical run in the stone pier, bringing it out onto
        // the quarry floor for the last two cells so its live copper can be followed on foot.
        for y in -2..=1 {
            self.circuit((8, y, 17), block::CABLE);
        }
        for x in 8..=10 {
            self.circuit((x, -2, 16), block::CABLE);
        }
        self.circuit(MILL, block::STONE_MILL);
    }
}
