//! Presentation only. Observe committed actions, never mutate gameplay to make a sound.
//! One local mix serves every viewport. A world source plays once at its nearest
//! listener, while private actions stay with the seat that performed them.
pub(crate) mod actions;
mod creatures;
pub(crate) mod events;
pub(crate) use creatures::CreatureSounds;
mod movement;
mod peers;
pub(crate) use peers::PeerSounds;

use crate::GameState;
use crate::audio::Sound;
use crate::block::{self, BlockId};
use glam::Vec3;
pub(crate) use movement::{Motion, SeatSounds};
use web_time::Instant;

#[derive(Clone, Copy)]
pub(crate) struct Cue {
    name: &'static str,
    fallback: Sound,
    words: &'static str,
    gain: f32,
    rate: f32,
}

impl Cue {
    pub(crate) const fn new(name: &'static str, fallback: Sound, words: &'static str) -> Self {
        Self {
            name,
            fallback,
            words,
            gain: 0.8,
            rate: 1.0,
        }
    }

    pub(crate) const fn scaled(mut self, gain: f32, rate: f32) -> Self {
        self.gain = gain;
        self.rate = rate;
        self
    }

    pub(crate) const SWING: Self = Self::new("swing", Sound::Footstep, "Swish").scaled(0.55, 1.0);
    pub(crate) const HIT: Self = Self::new("hit", Sound::Break, "Blow lands");
    pub(crate) const SHIELD: Self =
        Self::new("mine", Sound::Place, "Shield clacks").scaled(0.9, 1.18);
    pub(crate) const HOOK: Self = Self::new("hook", Sound::Place, "Hook catches");
    pub(crate) const BOW: Self = Self::new("bow", Sound::Place, "Shot fired");
    pub(crate) const LEVER: Self = Self::new("lever", Sound::Place, "Switch clicks");
    pub(crate) const COLLECT: Self =
        Self::new("collect", Sound::GemPickup, "Item picked up").scaled(0.55, 1.0);
    pub(crate) const SPLASH: Self = Self::new("splash", Sound::Footstep, "Splash");
    pub(crate) const OPEN: Self = Self::new("open", Sound::Place, "Latch opens");
    pub(crate) const CLOSE: Self = Self::new("close", Sound::Place, "Latch shuts");
    pub(crate) const DIG: Self = Self::new("dig", Sound::Break, "Soil shifts");
    pub(crate) const LEAF: Self = Self::new("leaf", Sound::Footstep, "Leaves rustle");
    pub(crate) const WIN: Self = Self::new("win", Sound::GemPickup, "Finish chime");
    pub(crate) const STEP: Self =
        Self::new("checkpoint", Sound::GemPickup, "Step chime").scaled(0.65, 1.0);
    pub(crate) const BLAST: Self =
        Self::new("blast", Sound::Explosion, "Explosion").scaled(1.0, 1.0);
    pub(crate) const HURT: Self = Self::new("hurt", Sound::Break, "You take damage");
    pub(crate) const FALL: Self = Self::new("fail", Sound::Break, "You fall");

    pub(crate) fn use_block(effect: crate::block_use::Effect) -> Self {
        actions::use_effect(effect)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Surface {
    Grass,
    Gravel,
    Snow,
    Water,
    Wood,
    Stone,
}

/// Cloth, paper and glass have their own action sounds but share the six
/// movement surfaces. Adornments group by the substrate, regardless of dye.
fn paper_or_cloth(id: BlockId) -> bool {
    use block::*;
    is_wallpaper(id)
        || matches!(
            id,
            BLUEPRINT_PAPER
                | LATENT_PRINT
                | CYANOTYPE_PRINT
                | BRIGAND_HIDEOUT_BANNER
                | BUNTING_WHITE..=SAIL_MAGENTA | CARPET | TENT | RIBBON | BED | PET_BED
        )
}

fn glass(id: BlockId) -> bool {
    matches!(id, block::GLASS | block::GLASS_PANE | block::MIRROR)
}

fn metal(id: BlockId) -> bool {
    use block::*;
    matches!(
        id,
        IRON_BLOCK
            | COPPER_CHEST
            | IRON_CHEST
            | CABLE
            | CABLE_LIT
            | IRON_BARS
            | VILLAGE_BELL
            | MARKET_BELL
            | ELECTRIC_LAMP
            | ELECTRIC_LAMP_LIT
            | HAND_CRANK
            | STEAM_GENERATOR
            | STEAM_GENERATOR_LIT
            | BATTERY
            | BEAM_SENSOR
            | MOTION_SENSOR
            | LOGIC_GATE
            | HOPPER
            | PISTON
            | PISTON_HEAD
            | STICKY_PISTON
            | SIGNAL_LAMP
            | crate::rail::TRACK
    )
}

fn surface(id: BlockId) -> Surface {
    use block::*;
    if let Some((material, _)) = crate::building_variants::info(id) {
        return match material.family {
            crate::building_variants::Family::Wood => Surface::Wood,
            crate::building_variants::Family::Stone => Surface::Stone,
        };
    }
    match id {
        WATER | LAVA => Surface::Water,
        SNOW | SNOW_LAYER => Surface::Snow,
        _ if paper_or_cloth(id) => Surface::Snow,
        SAND | GRAVEL | DIRT | TILLED_SOIL | SALT_PATH | WORN_PATH => Surface::Gravel,
        GRASS
        | TALL_GRASS
        | HAY_BALE
        | SUGARCANE..=BERRY_BUSH_3
        | WHEAT_STAGE_0..=POTATO_STAGE_3
        | CORN_STAGE_0..=CORN_STAGE_3
        | PAPYRUS_STAGE_0..=PAPYRUS_STAGE_3
        | CORNFLOWER..=HEMP_PLANT
        | COTTON_STAGE_0..=HEMP_STAGE_3
        | CORNFLOWER_STAGE_0..=BUTTERCUP_STAGE_2
        | BLIGHTED_CROP => Surface::Grass,
        _ if is_any_leaves(id) || is_sapling_block(id) => Surface::Grass,
        CRAFTING_TABLE | DRAFTING_TABLE | CHEST | OAK_SIGN | LADDER | DRYING_RACK | FEAST_TABLE
        | COMMONS_SHELF | BEE_HIVE | COMPOSTER | CAMPFIRE | CAMPFIRE_UNLIT | RUBBER_LOG_TAPPED
        | ITEM_FRAME | BOUNTY_BOARD | SITE_BOARD | REPAIR_BENCH | AGING_RACK | VENDOR_BLOCK
        | TIP_JAR | TORCH | TROPHY_WALL | LEVER | BUTTON | PRESSURE_PLATE | BLASTING_KEG
        | PLUNGER_DETONATOR | WATER_WHEEL | WATER_WHEEL_TURNING | WINDMILL | WINDMILL_TURNING
        | CONSTRUCTION_ANCHOR => Surface::Wood,
        _ if is_any_log_block(id) || is_any_planks(id) || is_fence_post(id) => Surface::Wood,
        _ => Surface::Stone,
    }
}

#[derive(Clone, Copy)]
pub(crate) enum BlockAction {
    Strike,
    Break,
    Place,
}

/// First live mining tick, then every six. Crossing a beat in a catch-up
/// frame still gives just one strike. The break itself owns the final tick.
pub(crate) fn strike_due(progress: u32, ticks: u32) -> bool {
    progress.div_ceil(6) > progress.saturating_sub(ticks).div_ceil(6)
}

fn block_cue(id: BlockId, action: BlockAction) -> Cue {
    use BlockAction::*;
    use Surface::*;
    if glass(id) {
        return match action {
            Strike => Cue::new("mine", Sound::Place, "Glass taps").scaled(0.46, 1.45),
            Break => Cue::new("split", Sound::Break, "Glass shatters").scaled(0.75, 1.47),
            Place => Cue::new("mine", Sound::Place, "Glass set").scaled(0.48, 1.34),
        };
    }
    if metal(id) {
        return match action {
            Strike => Cue::new("mine", Sound::Place, "Metal rings").scaled(0.67, 1.36),
            Break => Cue::new("rail", Sound::Break, "Metal clatters").scaled(0.84, 1.13),
            Place => Cue::new("rail", Sound::Place, "Metal set").scaled(0.64, 0.88),
        };
    }
    if paper_or_cloth(id) {
        return match action {
            Strike => Cue::new("leaf", Sound::Footstep, "Soft material rustles").scaled(0.39, 1.18),
            Break => Cue::new("leaf", Sound::Break, "Soft material tears").scaled(0.60, 1.32),
            Place => Cue::new("leaf", Sound::Place, "Soft material settles").scaled(0.53, 0.91),
        };
    }
    if matches!(
        id,
        block::DIAMOND_BLOCK
            | block::DIAMOND_CHEST
            | block::SATORI_BLOCK
            | block::SATORI_CHEST
            | block::AMETHYST_BLOCK
    ) {
        return match action {
            Strike => Cue::new("mine", Sound::Place, "Crystal taps").scaled(0.65, 1.3),
            Break => Cue::new("split", Sound::Break, "Crystal cracks").scaled(0.78, 1.36),
            Place => Cue::new("mine", Sound::Place, "Crystal set").scaled(0.65, 1.18),
        };
    }
    if id == block::LAVA {
        return Cue::new("splash", Sound::Footstep, "Lava splashes").scaled(0.70, 0.66);
    }
    match (surface(id), action) {
        (Water, _) => Cue::SPLASH,
        (Wood, Strike) => Cue::new("place", Sound::Place, "Wood knocks").scaled(0.58, 1.14),
        (Wood, Break) => Cue::new("break", Sound::Break, "Wood cracks"),
        (Wood, Place) => Cue::new("place", Sound::Place, "Wood knocks"),
        (Stone, Strike) => Cue::new("mine", Sound::Place, "Tool strikes").scaled(0.63, 1.0),
        (Stone, Break) => Cue::new("split", Sound::Break, "Block cracks"),
        (Stone, Place) => Cue::new("mine", Sound::Place, "Block set").scaled(0.77, 0.77),
        (Grass, _) if id != block::GRASS => Cue::LEAF,
        (Snow, _) => Cue::new("dig", Sound::Footstep, "Soft crunch").scaled(0.62, 1.2),
        (Grass | Gravel, Strike) => Cue::DIG.scaled(0.53, 1.12),
        (Grass | Gravel, Break) => Cue::DIG,
        (Grass | Gravel, Place) => Cue::DIG.scaled(0.72, 0.86),
    }
}

/// Match the two columns of screen::compute_screen_layout. Share headroom
/// between active seats without making the far player a distant sound source.
fn seat_mix(seat: usize, count: usize) -> (f32, f32) {
    if count <= 1 {
        (1.0, 0.0)
    } else {
        (
            1.0 / (count as f32).sqrt(),
            if seat.is_multiple_of(2) { -0.35 } else { 0.35 },
        )
    }
}

pub(crate) fn projectile_contact(block: Option<BlockId>) -> Cue {
    match block {
        Some(id) => {
            let mut cue = block_cue(id, BlockAction::Strike);
            cue.words = "Shot strikes a block";
            cue.gain *= 0.74;
            cue.rate *= 1.12;
            cue
        }
        None => Cue::new("hit", Sound::Break, "Shot lands").scaled(0.55, 1.16),
    }
}

fn spatial(offset: Vec3, right: Vec3, range: f32) -> Option<(f32, f32)> {
    let distance = offset.length();
    if !distance.is_finite() || distance >= range {
        return None;
    }
    let gain = (1.0 - (distance - 2.0).max(0.0) / (range - 2.0)).powi(2);
    let pan = offset.dot(right) / distance.max(1.0);
    Some((gain, pan.clamp(-1.0, 1.0)))
}

impl GameState {
    fn describe_cue(&mut self, seat: usize, cue: Cue) {
        if self.graphics.sound_captions {
            let important = matches!(
                cue.name,
                "hurt" | "fail" | "blast" | "checkpoint" | "win" | "find"
            ) || matches!(cue.words, "Tool breaks" | "Tool nearly broken" | "Armour breaks");
            self.sound_captions
                .event(seat, cue.words, important, Instant::now());
        }
    }

    pub(crate) fn seat_cue(&mut self, seat: usize, cue: Cue) {
        let (gain, pan) = seat_mix(seat, self.players.len());
        self.describe_cue(seat, cue);
        self.audio
            .cue(cue.name, cue.fallback, cue.gain * gain, pan, cue.rate);
    }

    pub(crate) fn trial_cue(&mut self, cue: Cue) {
        for seat in 0..self.players.len() {
            self.describe_cue(seat, cue);
        }
        self.audio
            .cue(cue.name, cue.fallback, cue.gain, 0.0, cue.rate);
    }

    pub(crate) fn nearby_cue(&mut self, source: Vec3, cue: Cue) {
        self.present_nearby_cue(source, cue, true);
    }

    fn present_nearby_cue(
        &mut self,
        source: Vec3,
        cue: Cue,
        caption: bool,
    ) -> crate::audio::CueStatus {
        let range = if cue.name == "blast" { 52.0 } else { 18.0 };
        let mut loudest = 0.0;
        let mut balance = 0.0;
        for i in 0..self.players.len() {
            let slot = &self.players[i];
            let offset = source - slot.player.eye_pos();
            let Some((gain, pan)) = spatial(offset, slot.camera.right(), range) else {
                continue;
            };
            if gain < 0.02 {
                continue;
            }
            if caption {
                self.describe_cue(i, cue);
            }
            if gain > loudest {
                loudest = gain;
                balance = pan * 0.67 + seat_mix(i, self.players.len()).1 * 0.8;
            }
        }
        if loudest > 0.0 {
            return self.audio.cue(
                cue.name,
                cue.fallback,
                cue.gain * loudest,
                balance,
                cue.rate,
            );
        }
        crate::audio::CueStatus::Complete
    }

    pub(crate) fn block_sound(
        &mut self,
        seat: usize,
        at: [i32; 3],
        id: BlockId,
        action: BlockAction,
    ) {
        if matches!(id, block::AIR | block::CAMPFIRE_SMOKE | block::FEAST_MARKER) {
            return;
        }
        let cue = block_cue(id, action);
        let slot = &self.players[seat];
        let source = Vec3::from_array(at.map(|v| v as f32)) + Vec3::splat(0.5);
        let Some((gain, pan)) = spatial(source - slot.player.eye_pos(), slot.camera.right(), 18.0)
        else {
            return;
        };
        let (level, side) = seat_mix(seat, self.players.len());
        self.describe_cue(seat, cue);
        self.audio.cue(
            cue.name,
            cue.fallback,
            cue.gain * gain * level,
            side + pan * 0.6,
            cue.rate,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_species_and_the_job_both_matter() {
        use BlockAction::*;
        for &wood in block::ALL_WOOD_SPECIES {
            assert_eq!(surface(block::leaves_block_for(wood)), Surface::Grass);
            assert_eq!(block_cue(block::log_block_for(wood), Break).name, "break");
            assert_eq!(
                block_cue(block::planks_block_for(wood), Place).name,
                "place"
            );
        }
        assert_eq!(block_cue(block::STONE, Strike).name, "mine");
        assert_eq!(block_cue(block::IRON_ORE, Break).name, "split");
        assert_eq!(block_cue(block::TILLED_SOIL, Break).name, "dig");
        assert_eq!(block_cue(block::WATER, Place).name, "splash");
        assert_eq!(surface(block::SNOW_LAYER), Surface::Snow);
    }

    #[test]
    fn every_building_shape_keeps_its_base_material() {
        use crate::building_variants::{self, Family};
        for material in &building_variants::MATERIALS {
            for &shape in material.family.shapes() {
                let id = building_variants::id_for_base(material.base, shape).unwrap();
                let expected = match material.family {
                    Family::Wood => Surface::Wood,
                    Family::Stone => Surface::Stone,
                };
                assert_eq!(surface(id), expected);
                assert_eq!(
                    block_cue(id, BlockAction::Break).name,
                    if expected == Surface::Wood {
                        "break"
                    } else {
                        "split"
                    }
                );
            }
        }
    }

    #[test]
    fn glass_metals_crystals_and_soft_blocks_have_tactile_action_cues() {
        use BlockAction::*;
        use block::*;
        assert_eq!(block_cue(GLASS_PANE, Break).words, "Glass shatters");
        assert_eq!(block_cue(IRON_BARS, Break).words, "Metal clatters");
        assert_eq!(block_cue(COPPER_CHEST, Place).words, "Metal set");
        assert_eq!(block_cue(DIAMOND_CHEST, Strike).words, "Crystal taps");
        assert_eq!(block_cue(CHEST, Place).words, "Wood knocks");
        for id in BUNTING_WHITE..=SAIL_MAGENTA {
            assert_eq!(block_cue(id, Place).name, "leaf");
        }
        assert_eq!(block_cue(LAVA, Place).words, "Lava splashes");
    }

    #[test]
    fn every_registered_block_can_choose_a_valid_bounded_cue() {
        let registry = block::BlockRegistry::new();
        for id in 0..registry.len() as BlockId {
            for action in [BlockAction::Strike, BlockAction::Break, BlockAction::Place] {
                let cue = block_cue(id, action);
                assert!((0.0..=1.0).contains(&cue.gain));
                assert!((0.5..=1.5).contains(&cue.rate));
                assert!(!cue.words.is_empty());
            }
        }
    }

    #[test]
    fn a_mining_beat_survives_tickless_and_catch_up_frames() {
        assert!(strike_due(1, 1));
        assert!(!strike_due(1, 0));
        assert!(!strike_due(6, 5));
        assert!(strike_due(8, 2));
        assert!(!strike_due(8, 0));
    }

    #[test]
    fn nearby_sources_pan_with_the_listener_and_fall_off() {
        assert_eq!(spatial(Vec3::ZERO, Vec3::X, 18.0), Some((1.0, 0.0)));
        assert_eq!(spatial(Vec3::X * 10.0, -Vec3::X, 18.0), Some((0.25, -1.0)));
        assert!(spatial(Vec3::Y * 18.0, Vec3::X, 18.0).is_none());
        assert_eq!(seat_mix(2, 4), (0.5, -0.35));
        assert_eq!(seat_mix(1, 4), (0.5, 0.35));
    }
}
