//! Read the benefit of a finished Work at either block, using only the Place already in view.

use super::station;
use crate::gates::Cell;
use crate::places::state::PlaceKey;
use crate::works::{
    def::{self, AQUEDUCT, LIBRARY, STATION},
    plaque, raise, state,
};
use crate::works_wire::{self, WorkBody, WorkTarget};
use crate::{GameState, block, world::World};

pub(crate) enum Guide {
    Boarding(station::Guide),
    Water { reach: u8, lively: bool },
    Shelf { room: u8, lively: bool },
}

impl Guide {
    pub(crate) fn draw(&self, ui: &mut egui::Ui) {
        match self {
            Self::Boarding(guide) => guide.draw(ui),
            Self::Water { reach, lively } => {
                ui.separator();
                ui.scope(|ui| {
                    ui.set_max_width(ui.available_width().min(420.0));
                    ui.strong("Water for neighbours");
                    ui.label(if *lively {
                        "Other places within reach need less Food to thrive. Anyone can benefit, even on their first visit."
                    } else {
                        "This town is quiet. Help life return here to water the neighbours’ fields again."
                    });
                    ui.label(format!("From this town’s centre, up to {reach} chunks north or south and {reach} east or west."));
                    ui.label("Check the Hearth there. A second Aqueduct won’t lower the need again.");
                });
                ui.separator();
            }
            Self::Shelf { room, lively } => {
                ui.separator();
                ui.scope(|ui| {
                    ui.set_max_width(ui.available_width().min(420.0));
                    ui.strong("Drawings for anyone");
                    ui.label(if *lively {
                        "People leave drawings here by choice. Anyone who comes here can copy them, build them and change them."
                    } else {
                        "This town is quiet. Its drawings stay, and a copy takes 1 Blueprint Paper. Help life return here to add more."
                    });
                    ui.label(format!("The shelf has room for {room} drawings."));
                });
                ui.separator();
            }
        }
    }
}

/// Work backwards from the two read points. The plaque may be in a different chunk.
fn stone_for(world: &World, id: u8, target: WorkTarget) -> Option<Cell> {
    let s = match target {
        WorkTarget::Stone([x, y, z]) => (x, y, z),
        WorkTarget::Plaque([x, y, z]) if world.get_block(x, y, z) == block::WORK_PLAQUE => {
            let (dx, dy, dz) = plaque::plaque_cell_of(id, (0, 0, 0))?;
            (x.checked_sub(dx)?, y.checked_sub(dy)?, z.checked_sub(dz)?)
        }
        _ => return None,
    };
    (world.get_block(s.0, s.1, s.2) == block::WORK_STONE).then_some(s)
}

fn local_raised(world: &World, id: u8, stone: Cell) -> Option<(PlaceKey, bool, u8)> {
    let work = world.works.get(world.works.at_stone(stone)?)?;
    let town = world.places.places.get(&work.place)?;
    if work.id != id || work.under_way() || town.removed() || town.incarnation != work.incarnation {
        return None;
    }
    Some((work.place, town.alive(), work.size))
}

impl GameState {
    pub(crate) fn work_guide(&self, seat: usize, target: WorkTarget) -> Option<Guide> {
        [STATION, LIBRARY, AQUEDUCT].into_iter().find_map(|id| self.raised_guide(seat, target, id))
    }

    fn raised_guide(&self, seat: usize, target: WorkTarget, id: u8) -> Option<Guide> {
        let stone = stone_for(&self.world, id, target)?;
        let (place, lively, size) = if let Some(client) = &self.remote_client {
            // A waiting, refused or superseded window cannot tell us about another Work.
            if seat != 0
                || client.work_target() != Some(target)
                || !matches!(
                    (target, client.work_body()?),
                    (WorkTarget::Stone(_), WorkBody::Stone { .. })
                        | (WorkTarget::Plaque(_), WorkBody::Plaque { finished_day: Some(_), .. })
                )
            {
                return None;
            }
            let (place, incarnation, view) = client
                .remote_places()
                .live_at_column(PlaceKey::column_of(stone.0), PlaceKey::column_of(stone.2))?;
            let work = view.works.get(usize::from(id.checked_sub(1)?))?.as_ref()?;
            if incarnation != view.incarnation || work.stone != [stone.0, stone.1, stone.2] {
                return None;
            }
            let size = match work.state {
                works_wire::STATE_RAISED_FULL => state::SIZE_FULL,
                works_wire::STATE_RAISED_LESSER => raise::SIZE_LESSER,
                _ => return None,
            };
            (place, view.alive, size)
        } else {
            local_raised(&self.world, id, stone)?
        };
        let gift = raise::gift_of(def::work(id)?, size)?;
        match (id, gift.kind) {
            (STATION, def::GiftKind::Junction) => self.boarding_guide(seat, place, lively, gift.extra_arches).map(Guide::Boarding),
            (LIBRARY, def::GiftKind::Shelf) => Some(Guide::Shelf { room: gift.drawings, lively }),
            (AQUEDUCT, def::GiftKind::Irrigation) => Some(Guide::Water { reach: gift.reach_chunks, lively }),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gates;
    const TOWN: PlaceKey = PlaceKey::new(0, 0);

    #[test]
    fn a_station_needs_the_right_work_both_blocks_and_the_same_town() {
        let mut w = World::new();
        let incarnation = w.places.found_hearth(TOWN, None, (1, 80, 1), 0).unwrap();
        let stone = (0, 80, 15);
        let marker = plaque::plaque_cell_of(STATION, stone).unwrap();
        let plaque = WorkTarget::Plaque(marker.into());
        w.set_block(stone.0, stone.1, stone.2, block::WORK_STONE);
        assert_eq!(stone_for(&w, STATION, plaque), None);
        w.set_block(marker.0, marker.1, marker.2, block::WORK_PLAQUE);
        assert_eq!(stone_for(&w, STATION, plaque), Some(stone));
        assert_eq!(stone_for(&w, STATION, WorkTarget::Stone(stone.into())), Some(stone));
        assert_eq!(stone_for(&w, STATION, WorkTarget::Ribbon(marker.into())), None);
        let at = w
            .works
            .pick(state::SavedWork::chosen(STATION, TOWN, incarnation, stone, 0, 0))
            .unwrap();
        assert_eq!(local_raised(&w, STATION, stone), None);
        assert!(w.works.grow(at, |row| {
            row.finished_day = Some(6);
            row.size = raise::SIZE_LESSER;
            row.raisings = vec![(6, row.size)];
        }));
        assert_eq!(local_raised(&w, STATION, stone), Some((TOWN, false, raise::SIZE_LESSER)));
        assert_eq!(gates::station_allowance(&w, TOWN), 0);
        let town = w.places.places.get_mut(&TOWN).unwrap();
        town.life_known = true;
        town.life = 800;
        assert_eq!(local_raised(&w, STATION, stone), Some((TOWN, true, raise::SIZE_LESSER)));
        assert_eq!(gates::station_allowance(&w, TOWN), 2);
        w.places.places.get_mut(&TOWN).unwrap().incarnation += 1;
        assert_eq!(local_raised(&w, STATION, stone), None);
        w.set_block(stone.0, stone.1, stone.2, block::AIR);
        assert_eq!(stone_for(&w, STATION, plaque), None);
    }
}
