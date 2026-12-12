//! At a finished Station, interpret the town and signals the visitor can already see.
//! No journey, identity or contact lookup. The cart and departure checks still decide the ride.

use crate::gate_lamp::{self, Look};
use crate::gates::{self, Cell};
use crate::places::state::PlaceKey;
use crate::{GameState, block, world::World};

pub(crate) struct Guide {
    extra: u8,
    lively: bool,
    signal: Option<String>,
    touch: bool,
}

impl Guide {
    pub(crate) fn draw(&self, ui: &mut egui::Ui) {
        ui.separator();
        ui.scope(|ui| {
            ui.set_max_width(ui.available_width().min(420.0));
            ui.strong("Boarding");
            if self.lively {
                ui.label(format!("This town can run up to {} extra lines to other worlds.", self.extra));
            } else {
                ui.label(format!(
                    "This town is quiet. Its {} extra lines to other worlds are resting.",
                    self.extra
                ));
            }
            if cfg!(target_arch = "wasm32") {
                ui.label("Travel between worlds needs the native game.");
            } else {
                if let Some(signal) = &self.signal {
                    ui.strong(signal);
                } else {
                    ui.label("Look for a green Signal Lamp beside the track.");
                }
                ui.label(if self.touch {
                    "At the lamp, face the arch. Select an empty slot, aim at a parked cart and tap Place (the block). Jump to get out."
                } else {
                    "At the lamp, face the arch. Use a parked cart with an empty hand. Jump to get out."
                });
            }
        });
        ui.separator();
    }
}

impl GameState {
    pub(super) fn boarding_guide(&self, seat: usize, place: PlaceKey, lively: bool, extra: u8) -> Option<Guide> {
        let player = self.players.get(seat)?;
        let signal = if cfg!(target_arch = "wasm32") || self.players.len() > 1 || self.play_mode.is_spectator() {
            None
        } else {
            nearby_signal(
                &self.world,
                place,
                self.renderer.gate_lamps(seat),
                player.player.pos,
                player.camera.yaw,
                self.effective_render_distance(),
            )
        };
        Some(Guide {
            extra,
            lively,
            signal,
            touch: crate::touch_input::is_touch_device(),
        })
    }
}

fn inside(place: PlaceKey, (x, _, z): Cell) -> bool {
    place.contains_column(PlaceKey::column_of(x), PlaceKey::column_of(z))
}

/// Only point at a simple, unambiguous end of track. A lamp can be shared, and one
/// painted colour cannot say which side or direction to board on in that case.
fn boarding_end(world: &World, place: PlaceKey, lamp: Cell) -> bool {
    const LIMIT: i32 = 64;
    let (x, y, z) = lamp;
    // Leave room for neighbour arithmetic, including the frame and track links.
    if [x, y, z].iter().any(|n| n.saturating_abs() > i32::MAX - LIMIT - 6) || world.get_block(x, y, z) != block::SIGNAL_LAMP {
        return false;
    }
    let mut tracks = [(x + 1, y, z), (x - 1, y, z), (x, y, z + 1), (x, y, z - 1)]
        .into_iter()
        .filter(|&(tx, ty, tz)| world.get_block(tx, ty, tz) == crate::rail::TRACK);
    let Some(start) = tracks.next() else { return false };
    let mut links = gates::track_links(world, start);
    let Some(next) = links.next() else { return false };
    let (dx, dz) = (next.0 - start.0, next.2 - start.2);
    if !inside(place, start)
        || tracks.next().is_some()
        || links.next().is_some()
        || next.1 != y
        || dx * (x - start.0) + dz * (z - start.2) != 0
    {
        return false;
    }
    // Walk at most 64 cells from that end. At a terminus the sole link points
    // back towards this lamp, so the shared D11 validator is bounded too.
    for n in 1..=LIMIT {
        let c = (start.0 + n * dx, y, start.2 + n * dz);
        if world.get_block(c.0, y, c.2) != crate::rail::TRACK || !inside(place, c) {
            return false;
        }
        if world.get_block(c.0 + dx, y, c.2 + dz) != crate::rail::TRACK {
            let key = (c.0, y + gates::KEYSTONE_ABOVE_BUFFER, c.2);
            return n >= gates::RUN_UP_CELLS as i32 && gates::layout_of(world, key).is_some_and(|l| l.run_up_index(start) == Some(l.cells));
        }
    }
    false
}

fn nearby_signal(world: &World, place: PlaceKey, lamps: &[(Cell, Look)], feet: glam::Vec3, yaw: f32, distance: i32) -> Option<String> {
    // Inspect just the nearest candidate in a bounded sample of this seat's
    // existing display. Missing chunks, ambiguous ends and stale paint fall back to words.
    let (lamp, delta) = lamps
        .iter()
        .take(64)
        .filter_map(|&(cell, look)| {
            if look != Look::Green || !inside(place, cell) || !gate_lamp::in_sight(&[feet], cell, distance) {
                return None;
            }
            let delta = glam::Vec3::new(cell.0 as f32 + 0.5, cell.1 as f32, cell.2 as f32 + 0.5) - feet;
            (delta.length_squared() <= 48.0 * 48.0 && delta.y.abs() <= 2.0).then_some((cell, delta))
        })
        .min_by(|a, b| a.1.length_squared().total_cmp(&b.1.length_squared()))?;
    if !boarding_end(world, place, lamp) {
        return None;
    }
    let blocks = delta.x.hypot(delta.z).round() as i32;
    if blocks < 2 {
        return Some("Green Signal Lamp beside you".into());
    }
    let direction = match crate::hud_ui::yaw_to_compass((-delta.x).atan2(-delta.z) - yaw) {
        "N" => "ahead",
        "NW" => "ahead on your left",
        "W" => "to your left",
        "SW" => "behind on your left",
        "S" => "behind you",
        "SE" => "behind on your right",
        "E" => "to your right",
        _ => "ahead on your right",
    };
    Some(format!("Green Signal Lamp · {blocks} blocks {direction}"))
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;
