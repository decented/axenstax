//! A hoe gives a reading of one plant. No census, saved history or
//! prediction of a harvest. A visitor sees the stages sent by the host.

use crate::{
    blight::{self, CropKind},
    block,
    growth::{self, Conditions},
    world::World,
};

fn name(kind: CropKind) -> &'static str {
    match kind {
        CropKind::Wheat => "Wheat",
        CropKind::Carrot => "Carrot",
        CropKind::Potato => "Potato",
        CropKind::Corn => "Corn",
        CropKind::Papyrus => "Papyrus",
        CropKind::Cotton => "Cotton",
        CropKind::Hemp => "Hemp",
        CropKind::Cornflower => "Cornflower",
        CropKind::FieldPoppy => "Field poppy",
        CropKind::Buttercup => "Buttercup",
    }
}

pub(super) fn reading(
    world: &World,
    cell @ (x, y, z): (i32, i32, i32),
    local_rain: Option<bool>,
) -> Option<String> {
    let id = world.get_block(x, y, z);
    if id == block::BLIGHTED_CROP {
        return Some("Blight · Clear and replant a mix".into());
    }
    let kind = blight::crop_kind(world, x, y, z, id)?;
    let state = if growth::next_stage(id).is_none() {
        "Ready to harvest"
    } else if let Some(rain) = local_rain {
        match growth::conditions(world, cell, rain) {
            Conditions::TooDark => "Needs more light",
            Conditions::Watered => "Watered",
            Conditions::Ordinary => "Water nearby helps",
        }
    } else {
        "Young crop"
    };
    Some(format!("{} · {state}", name(kind)))
}

#[cfg(test)]
mod tests {
    use super::*;
    const PLANT: (i32, i32, i32) = (-1, 70, -1);

    fn bed(crop: block::BlockId) -> World {
        let mut world = World::new();
        let (x, y, z) = PLANT;
        world.set_block(x, y - 1, z, block::TILLED_SOIL);
        world.set_block(x, y, z, crop);
        world.set_sky_light_at(x, y, z, 0);
        world
    }

    #[test]
    fn the_hoe_agrees_with_the_next_tick_at_the_edge_of_a_water_channel() {
        let (x, y, z) = PLANT;
        let mut w = bed(block::WHEAT_STAGE_0);
        let fast = growth::CROP_GROWTH_TICKS_PER_STAGE / growth::WATER_GROWTH_DIVISOR;
        w.set_block_light_at(x, y, z, 8);
        assert_eq!(
            reading(&w, PLANT, Some(true)).unwrap(),
            "Wheat · Needs more light"
        );
        assert!(growth::advance_crops(&mut w, fast, true, [PLANT]).is_empty());
        w.set_block_light_at(x, y, z, 9);
        assert_eq!(
            reading(&w, PLANT, Some(false)).unwrap(),
            "Wheat · Water nearby helps"
        );
        assert!(growth::advance_crops(&mut w, fast, false, [PLANT]).is_empty());
        assert_eq!(reading(&w, PLANT, Some(true)).unwrap(), "Wheat · Watered");
        assert_eq!(growth::advance_crops(&mut w, fast, true, [PLANT]).len(), 1);
        // Cross the boundary between loaded columns. A channel below the
        // crop works all the way to the last cell of the irrigation radius.
        w.set_block(x + growth::WATER_SEARCH_RADIUS, y - 1, z, block::WATER);
        w.set_block_light_at(x, y, z, 9);
        assert_eq!(reading(&w, PLANT, Some(false)).unwrap(), "Wheat · Watered");
        assert_eq!(reading(&w, PLANT, None).unwrap(), "Wheat · Young crop");
        assert_eq!(
            growth::advance_crops(&mut w, fast * 3, false, [PLANT]).len(),
            1
        );
        w.set_block_light_at(x, y, z, 9);
        assert_eq!(
            growth::advance_crops(&mut w, fast * 5, false, [PLANT]).len(),
            1
        );
        for rain in [None, Some(false), Some(true)] {
            assert_eq!(
                reading(&w, PLANT, rain).unwrap(),
                "Wheat · Ready to harvest"
            );
        }
    }

    #[test]
    fn wildflowers_are_left_alone_and_the_recovery_prompt_fits_the_seat() {
        let (x, y, z) = PLANT;
        let mut w = bed(block::FIELD_POPPY);
        let mut labels = vec![reading(&w, PLANT, None).unwrap()];
        w.set_block(x, y - 1, z, block::GRASS);
        assert!(reading(&w, PLANT, Some(false)).is_none());
        w.set_block(x, y - 1, z, block::TILLED_SOIL);
        w.set_block(x, y, z, block::FIELD_POPPY_STAGE_0);
        labels.push(reading(&w, PLANT, None).unwrap());
        labels.push(reading(&w, PLANT, Some(true)).unwrap());
        w.set_block_light_at(x, y, z, 15);
        labels.push(reading(&w, PLANT, Some(false)).unwrap());
        labels.push(reading(&w, PLANT, Some(true)).unwrap());
        blight::blight_cell(&mut w, x, y, z, CropKind::FieldPoppy);
        let last = reading(&w, PLANT, None).unwrap();
        assert!(last.contains("replant a mix"));
        labels.push(last);
        crate::hud_ui::aim::assert_legible(&labels);
    }
}
