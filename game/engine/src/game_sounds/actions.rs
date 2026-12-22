//! Sounds for deliberate, successful item actions. Shared families follow the
//! physical material rather than the recipe or slot through which it arrived.
use super::Cue;
use crate::{
    armour::ArmourMaterial,
    audio::Sound,
    block_use::Effect,
    crafting::{ToolMaterial, ToolType},
    item::{Item, MaterialId},
    protocol::ShotWeapon,
    window::{ClickResult, WindowClick},
};

pub(crate) const ITEM_MOVE: Cue = Cue::new("leaf", Sound::Place, "Items rustle").scaled(0.29, 1.25);
pub(crate) const ITEM_DROP: Cue =
    Cue::new("place", Sound::Place, "Item dropped").scaled(0.39, 0.96);
// A Strict client has only reserved a predicted take. The authority may
// refuse it and return the item, so use the quieter pack rustle here.
pub(crate) const ITEM_DROP_PENDING: Cue =
    Cue::new("leaf", Sound::Footstep, "Drop queued").scaled(0.29, 1.25);
pub(crate) const TOOL_BROKE: Cue = Cue::new("split", Sound::Break, "Tool breaks").scaled(0.9, 1.36);
pub(crate) const TOOL_WORN: Cue =
    Cue::new("lever", Sound::Place, "Tool nearly broken").scaled(0.42, 0.74);
pub(crate) const CAST: Cue = Cue::new("splash", Sound::Footstep, "Line lands").scaled(0.55, 1.13);
pub(crate) const REEL: Cue = Cue::new("hook", Sound::Place, "Line reels in").scaled(0.42, 1.25);
pub(crate) const IGNITE: Cue = Cue::new("leaf", Sound::Place, "Fire catches").scaled(0.76, 1.32);
pub(crate) const STRIKE_FLINT: Cue =
    Cue::new("mine", Sound::Place, "Flint strikes").scaled(0.50, 1.5);
pub(crate) const SHEAR: Cue = Cue::new("lever", Sound::Place, "Shears snip").scaled(0.56, 1.5);
pub(crate) const MILK: Cue =
    Cue::new("splash", Sound::Place, "Milk splashes into bucket").scaled(0.44, 1.24);
pub(crate) const LEAD: Cue = Cue::new("hook", Sound::Place, "Lead clips").scaled(0.44, 1.24);
pub(crate) const FEED: Cue = Cue::new("leaf", Sound::Munch, "Animal feeds").scaled(0.50, 0.92);
pub(crate) const ATTACH: Cue = Cue::new("leaf", Sound::Place, "Paper settles").scaled(0.55, 1.18);
pub(crate) const DETACH: Cue = Cue::new("leaf", Sound::Break, "Paper peels").scaled(0.7, 0.86);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Texture {
    Wood,
    Hard,
    Metal,
    Fibre,
    Plant,
    Food,
    Liquid,
    Powder,
    Elastic,
}

/// Every material variant receives an explicit tactile family. Adding a material
/// requires choosing a family here; passive inventory contents make no sound.
fn material_texture(material: MaterialId) -> Texture {
    use MaterialId::*;
    use Texture::*;
    match material {
        Stick | GreenLog | SeasonedLog | KilnDriedLog | Bowl | BountyBoardItem
        | AuctionBlockItem | BazaarBlockItem | PlotMarkerItem | WoodCart => Wood,
        Bone
        | Coal
        | Diamond
        | Satori
        | Flint
        | Amethyst
        | BeeStinger
        | SharkTooth
        | CrabClaw
        | ReachClaw
        | BrigandChieftainTrophy => Hard,
        RawIron | IronIngot | Copper | Tin | CopperIngot | TinIngot | BronzeIngot | Bucket
        | CopperCable | TipJarItem | RepairBenchItem | MarketBellItem | Magnesium | IronCart
        | DiamondCart | MagnesiumFirestarter | RecallWhistle => Metal,
        Leather | Feather | Wool | String | RabbitHide | NostrichFeather | PurpleBanner
        | PapyrusSheet | Cotton | HempFibre | Rope | Lead | Cloth | Canvas | Bellows
        | BlimpEnvelope | Book => Fibre,
        WheatSeeds | Wheat | CornSeeds | Corn | PapyrusReed | SugarBeetSeeds | BeetrootSeeds
        | OakSapling | BirchSapling | SpruceSapling | JungleSapling | AcaciaSapling
        | DarkOakSapling | RubberSapling | CottonSeeds | HempSeeds | CornflowerSeeds
        | FieldPoppySeeds | ButtercupSeeds => Plant,
        RawBeef
        | RawPorkchop
        | RawChicken
        | RawMutton
        | CookedBeef
        | CookedPorkchop
        | CookedChicken
        | CookedMutton
        | Bread
        | Carrot
        | Potato
        | BakedCorn
        | BakedPotato
        | BakedCarrot
        | Egg
        | Dough
        | Butter
        | Cheese
        | SweetBread
        | Cake
        | PumpkinPie
        | BerryPie
        | Cookie
        | Pancakes
        | LoadedBakedPotato
        | PumpkinFood
        | SugarBeet
        | Beetroot
        | Berries
        | Honeycomb
        | GlowBerry
        | RawRabbit
        | CookedRabbit
        | NostrichEgg
        | RawNostrichMeat
        | RoyalPavlova
        | NostrichOmelette
        | NostrichCustard
        | SaltCuredBeef
        | SaltCuredPorkchop
        | SaltCuredMutton
        | SaltCuredChicken
        | SaltCuredRabbit
        | SaltCuredNostrichMeat
        | SeasonedBread
        | SeasonedBakedPotato
        | SeasonedBakedCarrot
        | SeasonedBakedCorn
        | SeasonedCookedBeef
        | SeasonedCookedPorkchop
        | SeasonedCookedMutton
        | SeasonedCookedChicken
        | SeasonedCookedRabbit
        | RawFish
        | CookedFish
        | CatTreat => Food,
        MilkBucket | Cream | Stew | BeetrootSoup | Honey | InkSac | HoneyBottle | GlowInk
        | WaterBucket | LavaBucket => Liquid,
        Bonemeal | Sulphur | Sugar | Flour | Salt | BlueDye | RedDye | YellowDye | Fertiliser
        | BlackDye | WhiteDye | OrangeDye | GreenDye | PurpleDye | PinkDye | LimeDye
        | LightBlueDye | GreyDye | LightGreyDye | BrownDye | CyanDye | MagentaDye | Saltpetre
        | BlackPowder | Compost => Powder,
        Rubber | RubberBall => Elastic,
        Arrow | NostrichArrow | Sparkler | Flare => Wood,
    }
}

fn tool_texture(material: ToolMaterial) -> Texture {
    match material {
        ToolMaterial::Wood => Texture::Wood,
        ToolMaterial::Stone | ToolMaterial::Diamond | ToolMaterial::Satori => Texture::Hard,
        ToolMaterial::Iron => Texture::Metal,
    }
}

fn item_texture(item: &Item) -> Texture {
    use super::Surface;
    match item {
        Item::Block(id) if super::metal(*id) => Texture::Metal,
        Item::Block(id) if super::paper_or_cloth(*id) => Texture::Fibre,
        Item::Block(id) => match super::surface(*id) {
            Surface::Grass => Texture::Plant,
            Surface::Gravel => Texture::Powder,
            Surface::Snow => Texture::Fibre,
            Surface::Water => Texture::Liquid,
            Surface::Wood => Texture::Wood,
            Surface::Stone => Texture::Hard,
        },
        Item::Tool(tool) => tool_texture(tool.material),
        Item::Material(material) => material_texture(*material),
        Item::Plan(_) | Item::Book(_) => Texture::Fibre,
        Item::Armour(piece) => match piece.material {
            ArmourMaterial::Leather => Texture::Fibre,
            ArmourMaterial::Rubber => Texture::Elastic,
            ArmourMaterial::Iron | ArmourMaterial::Chainmail => Texture::Metal,
            ArmourMaterial::Diamond | ArmourMaterial::Satori => Texture::Hard,
        },
    }
}

/// One tactile result per completed craft, kept short for batch recipes.
fn crafted(item: &Item) -> Cue {
    use Texture::*;
    let (name, fallback, gain, rate) = match item_texture(item) {
        Wood => ("craft", Sound::Place, 0.68, 0.89),
        Hard => ("split", Sound::Place, 0.56, 1.2),
        Metal => ("mine", Sound::Place, 0.58, 1.5),
        Fibre => ("leaf", Sound::Place, 0.55, 1.0),
        Plant => ("leaf", Sound::Place, 0.57, 1.29),
        Food => ("craft", Sound::Place, 0.44, 1.18),
        Liquid => ("splash", Sound::Place, 0.5, 1.27),
        Powder => ("dig", Sound::Place, 0.52, 1.37),
        Elastic => ("hit", Sound::Place, 0.40, 1.3),
    };
    Cue::new(name, fallback, "Item crafted").scaled(gain, rate)
}

/// Window operations share a quiet foley cue. Refusal/no-op remains quiet;
/// the existing visual error copy explains unusual results.
pub(crate) fn window_cue(click: &WindowClick, result: &ClickResult) -> Option<Cue> {
    match result {
        ClickResult::Crafted(stack) => Some(crafted(&stack.item)),
        ClickResult::Binned(_) => {
            Some(Cue::new("close", Sound::Place, "Item discarded").scaled(0.37, 1.25))
        }
        ClickResult::Done => Some(match click {
            WindowClick::Armour { .. } => {
                Cue::new("lever", Sound::Place, "Armour moved").scaled(0.42, 1.2)
            }
            WindowClick::ToggleLock { .. } => {
                Cue::new("lever", Sound::Place, "Slot lock clicks").scaled(0.36, 1.44)
            }
            WindowClick::Sort | WindowClick::Autofill { .. } => ITEM_MOVE.scaled(0.42, 0.90),
            WindowClick::Close => return None,
            _ => ITEM_MOVE,
        }),
        ClickResult::Refused | ClickResult::NeedsTable | ClickResult::PlanStays => None,
    }
}

pub(crate) fn container_cue(result: &ClickResult) -> Option<Cue> {
    result.ok().then_some(ITEM_MOVE)
}

/// Shared local and confirmed joined-use feedback. Every outcome has a
/// specific caption, including a struck but still unlit fire.
pub(crate) fn use_effect(effect: Effect) -> Cue {
    use Effect::*;
    match effect {
        None => Cue::new("lever", Sound::Place, "Click").scaled(0.2, 1.2),
        Loaded => Cue::new("dig", Sound::Place, "Compost tumbles").scaled(0.54, 1.0),
        Collected => Cue::new("dig", Sound::GemPickup, "Compost gathered").scaled(0.56, 1.30),
        Hung => Cue::new("place", Sound::Place, "Log hung on rack").scaled(0.76, 0.9),
        Seasoned => Cue::new("place", Sound::Place, "Dry log taken").scaled(0.65, 1.25),
        Fuelled => Cue::new("break", Sound::Place, "Fuel added").scaled(0.49, 1.25),
        OnTheFire => Cue::new("leaf", Sound::Place, "Food laid on fire").scaled(0.43, 1.25),
        TookCooked => Cue::new("collect", Sound::GemPickup, "Cooked food taken").scaled(0.48, 0.91),
        Framed => Cue::new("place", Sound::Place, "Item mounted").scaled(0.49, 1.25),
        Rotated => Cue::new("lever", Sound::Place, "Frame clicks").scaled(0.53, 1.3),
        Scooped => Cue::new("splash", Sound::Place, "Honey scooped").scaled(0.51, 0.82),
        Sheared => SHEAR,
        Lit | FrictionLit => IGNITE,
        FrictionMissed => Cue::new("leaf", Sound::Place, "Stick scrapes").scaled(0.43, 0.95),
        Unfuelled => STRIKE_FLINT,
    }
}

/// Weapon mass and tool head determine the character of the swish/impact.
/// Hand tools share this repertoire because striking uses the same combat arc.
pub(crate) fn melee(item: Option<&Item>, hit: bool) -> Cue {
    let Some(Item::Tool(tool)) = item else {
        return if hit {
            Cue::HIT.scaled(0.58, 0.85)
        } else {
            Cue::SWING.scaled(0.3, 1.28)
        };
    };
    let (gain, rate) = match tool.tool_type {
        ToolType::Sword => (0.77, 1.23),
        ToolType::Axe | ToolType::Pickaxe => (0.83, 0.80),
        ToolType::Shovel | ToolType::Hoe | ToolType::Scythe => (0.61, 0.95),
        ToolType::Bow | ToolType::Slingshot | ToolType::FishingRod => (0.48, 1.17),
        ToolType::Shield => (0.83, 0.69),
        ToolType::FlintAndSteel
        | ToolType::Shears
        | ToolType::Eraser
        | ToolType::DraftingStamp
        | ToolType::Spyglass
        | ToolType::GrapplingHook => (0.49, 1.35),
    };
    let rate = rate
        * match tool.material {
            ToolMaterial::Wood => 0.88,
            ToolMaterial::Stone => 0.93,
            ToolMaterial::Iron => 1.0,
            ToolMaterial::Diamond => 1.06,
            ToolMaterial::Satori => 1.10,
        };
    if hit {
        Cue::HIT.scaled(gain, rate)
    } else {
        Cue::SWING.scaled(gain * 0.65, rate)
    }
}

pub(crate) fn shot(weapon: ShotWeapon) -> Cue {
    match weapon {
        ShotWeapon::Bow => Cue::BOW,
        ShotWeapon::Slingshot => Cue::new("bow", Sound::Place, "Slingshot snaps").scaled(0.6, 1.45),
    }
}

/// The eating animation owns cadence. Different food textures stay quiet
/// enough for repeated bites. The offline synthetic munch remains available.
pub(crate) fn bite(material: Option<MaterialId>) -> Cue {
    use MaterialId::*;
    match material {
        Some(MilkBucket | Cream | Stew | BeetrootSoup | Honey | HoneyBottle) => {
            Cue::new("splash", Sound::Munch, "You sip").scaled(0.24, 1.32)
        }
        Some(Carrot | Potato | Corn | Beetroot | SugarBeet | Cookie) => {
            Cue::new("dig", Sound::Munch, "You crunch").scaled(0.25, 1.35)
        }
        _ => Cue::new("leaf", Sound::Munch, "You eat").scaled(0.26, 0.94),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{crafting::Tool, item::ItemStack};

    #[test]
    fn physical_craft_results_differ_and_refusals_are_quiet() {
        let iron = ClickResult::Crafted(ItemStack::new_material(MaterialId::IronIngot, 1));
        let paper = ClickResult::Crafted(ItemStack::new_material(MaterialId::PapyrusSheet, 1));
        assert_eq!(
            window_cue(&WindowClick::Result, &iron).unwrap().name,
            "mine"
        );
        assert_eq!(
            window_cue(&WindowClick::Result, &paper).unwrap().name,
            "leaf"
        );
        assert!(window_cue(&WindowClick::Result, &ClickResult::Refused).is_none());
        assert!(window_cue(&WindowClick::Close, &ClickResult::Done).is_none());
    }

    #[test]
    fn a_snapped_sling_and_a_sharp_sword_have_distinct_rates() {
        assert!(shot(ShotWeapon::Slingshot).rate > shot(ShotWeapon::Bow).rate);
        let axe = Item::Tool(Tool::new(ToolType::Axe, ToolMaterial::Iron));
        let sword = Item::Tool(Tool::new(ToolType::Sword, ToolMaterial::Iron));
        assert!(melee(Some(&sword), false).rate > melee(Some(&axe), false).rate);
        assert_eq!(melee(Some(&sword), true).name, "hit");
    }

    #[test]
    fn failed_friction_is_not_a_lit_fire() {
        assert_ne!(
            use_effect(Effect::FrictionMissed).words,
            use_effect(Effect::FrictionLit).words
        );
        assert_eq!(use_effect(Effect::Unfuelled).words, "Flint strikes");
    }
}
