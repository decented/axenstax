//! Only the joins between exercises move the player. Movement, placements,
//! mining and riding during a leg all go through the ordinary frame inputs.

use super::super::{HOME, RIM, cart, cell, feet, read};
use crate::GameState;
use crate::block;
use crate::item::ItemStack;
use crate::rail::Cell;
use glam::Vec3;
use serde_json::{Value, json};
use winit::{event::MouseButton, keyboard::KeyCode};

// Keep the player on the flat path even at the turn. The bothy's open
// passage is two blocks high in the west wall, beside the hearth.
const WEST: Cell = (-9, 1, 0);
const EAST: Cell = (1, 1, 0);
const WALK: [Cell; 4] = [EAST, (1, 1, 4), EAST, WEST];
const BENCH: Cell = (-4, 1, 0);
// A two-by-two screen on the open side of the shelter. Build from the
// bottom and dismantle in reverse, at the normal bare-hand mining speed.
const WALL: [Cell; 4] = [(-2, 1, 0), (-2, 1, 1), (-2, 2, 0), (-2, 2, 1)];

fn point(at: Cell, placing: bool) -> Vec3 {
    feet(at) + Vec3::Y * if placing { -0.05 } else { 0.5 }
}

fn stand(s: &mut GameState, at: Cell) {
    s.input.release_all_inputs();
    s.input.cursor_captured = true;
    let p = &mut s.players[0];
    p.player.pos = feet(at);
    p.player.velocity = Vec3::ZERO;
    p.player.reset_fall();
    p.camera.position = p.player.eye_pos();
}

/// One controller per world. Count outcomes, never just input requests.
pub(super) struct Drive {
    cart: hecs::Entity,
    waypoints: usize,
    metres: f32,
    dry: bool,
    wet: bool,
    put: usize,
    removed: usize,
    next_action: u64,
    ridden: f32,
    arrivals: usize,
    destination: Cell,
}

impl Drive {
    pub(super) fn new(s: &mut GameState) -> Self {
        let cart = cart::cart_at_cell(&s.ecs, cell(HOME)).expect("the starter cart");
        stand(s, WEST);
        Self {
            cart,
            waypoints: 0,
            metres: 0.,
            dry: false,
            wet: false,
            put: 0,
            removed: 0,
            next_action: 0,
            ridden: 0.,
            arrivals: 0,
            destination: cell(RIM),
        }
    }

    fn walk(&mut self, s: &mut GameState) {
        let p = &mut s.players[0];
        let delta = feet(WALK[self.waypoints % WALK.len()]) - p.player.pos;
        if delta.x.hypot(delta.z) < 0.42 {
            s.input.key_released(KeyCode::KeyW);
            if p.player.velocity.length() < 0.05 {
                self.waypoints += 1;
            }
        } else {
            p.camera.yaw = (-delta.x).atan2(-delta.z);
            p.camera.pitch = -0.11;
            if !s.input.forward() {
                s.input.key_pressed(KeyCode::KeyW);
            }
        }
    }

    fn wall(&self) -> (Cell, bool) {
        let n = (self.put + self.removed) % (WALL.len() * 2);
        if n < WALL.len() {
            (WALL[n], true)
        } else {
            (WALL[WALL.len() * 2 - 1 - n], false)
        }
    }

    fn build(&mut self, s: &mut GameState) {
        let (at, placing) = self.wall();
        let p = &mut s.players[0];
        let d = (point(at, placing) - p.player.eye_pos()).normalize();
        p.camera.yaw = (-d.x).atan2(-d.z);
        p.camera.pitch = d.y.asin();
        if s.tick_counter < self.next_action {
            return;
        }
        if placing {
            p.hotbar_slot = (0..2)
                .find(|&i| p.inventory.hotbar_slot(i).is_some())
                .expect("boards left");
            if p.place_cooldown == 0 && !s.input.right_held {
                s.input.mouse_button_pressed(MouseButton::Right);
                self.next_action = s.tick_counter + 3;
            }
        } else if !s.input.left_held {
            s.input.mouse_button_pressed(MouseButton::Left);
        }
    }

    fn ride(&mut self, s: &mut GameState) {
        let data = s.ecs.get::<&cart::CartData>(self.cart).expect("starter cart");
        let p = &mut s.players[0];
        if data.speed > 0.0 {
            assert_eq!(p.riding, Some(self.cart), "cart left without its rider");
            p.camera.yaw = data.facing;
            p.camera.pitch = -0.12;
        } else {
            if data.cell == self.destination {
                self.arrivals += 1;
                self.destination = if data.cell == cell(HOME) { cell(RIM) } else { cell(HOME) };
            }
            assert!(
                data.cell == cell(HOME) || data.cell == cell(RIM),
                "stopped early at {:?}",
                data.cell
            );
            // Empty-hand Use, looking down at the parked cart at our feet.
            p.camera.yaw = if data.cell == cell(HOME) {
                0.0
            } else {
                std::f32::consts::FRAC_PI_2
            };
            p.camera.pitch = -1.45;
            if p.riding.is_none() && p.place_cooldown == 0 && !s.input.right_held && s.tick_counter >= self.next_action
            {
                s.input.mouse_button_pressed(MouseButton::Right);
                self.next_action = s.tick_counter + 3;
            }
        }
    }

    pub(super) fn begin(&mut self, s: &mut GameState, leg: usize) {
        match leg {
            0 => {}
            1 => {
                stand(s, BENCH);
                for i in 0..2 {
                    s.players[0]
                        .inventory
                        .set_slot(i, Some(ItemStack::new_block(block::OAK_PLANKS, 64)));
                }
            }
            2 => {
                stand(s, HOME);
                self.next_action = 0;
                s.players[0].hotbar_slot = 8;
                assert!(s.players[0].inventory.hotbar_slot(8).is_none());
                s.write_clock(22_400, 0);
                s.write_weather(crate::weather::command_window(
                    crate::weather::Sky::Clear,
                    300,
                    s.tick_counter,
                ));
            }
            _ => unreachable!(),
        }
    }

    pub(super) fn frame(&mut self, s: &mut GameState, leg: usize) -> std::time::Duration {
        let old = s.players[0].player.pos;
        match leg {
            0 => self.walk(s),
            1 => self.build(s),
            2 => self.ride(s),
            _ => unreachable!(),
        }
        s.harness_frame();
        assert!(
            matches!(s.mode, crate::GameMode::Playing) && !s.players[0].is_dead(),
            "play interrupted"
        );
        let wait = s.renderer.rehearse_frame();
        if s.input.right_held {
            s.input.mouse_button_released(MouseButton::Right);
        }
        let p = &s.players[0].player;
        let delta = p.pos - old;
        let metres = delta.x.hypot(delta.z);
        match leg {
            0 => {
                assert!(s.weather().rain_until > s.tick_counter && !p.in_water);
                self.metres += metres;
                if metres > 0.0 && !(self.dry && self.wet) {
                    let outside = crate::rain::exposed(&s.world, &s.registry, p.eye_pos());
                    self.dry |= !outside;
                    self.wet |= outside;
                }
            }
            1 => {
                let (at, placing) = self.wall();
                let id = read(&s.world, at);
                if placing && id == block::OAK_PLANKS {
                    self.put += 1;
                    self.next_action = s.tick_counter + 8;
                } else if !placing && id == block::AIR {
                    self.removed += 1;
                    s.input.mouse_button_released(MouseButton::Left);
                    self.next_action = s.tick_counter + 3;
                }
            }
            2 => {
                assert_eq!(s.world_time, 22_400);
                if s.players[0].riding == Some(self.cart) {
                    self.ridden += metres;
                }
            }
            _ => unreachable!(),
        }
        wait
    }

    pub(super) fn progress(&self, leg: usize) -> usize {
        match leg {
            0 => self.waypoints,
            1 => self.put + self.removed,
            2 => self.arrivals,
            _ => unreachable!(),
        }
    }

    pub(super) fn evidence(&self, full: bool) -> Value {
        assert!(
            self.dry && self.wet && self.metres > 3.0,
            "missed the wet or sheltered walk"
        );
        assert!(
            self.put >= 2 && self.removed >= 1,
            "wall failed after {} placements, {} removals",
            self.put,
            self.removed
        );
        assert!(self.ridden > 2.0, "failed to ride the cart");
        if full {
            assert!(
                self.waypoints >= 20 && self.removed >= 10 && self.arrivals >= 4,
                "route stalled"
            );
        }
        json!({"walk_blocks":self.metres,"waypoints":self.waypoints,
            "placed":self.put,"mined":self.removed,"ridden_blocks":self.ridden,"arrivals":self.arrivals})
    }
}

#[test]
fn rehearsal_can_reach_the_screen_in_both_directions_on_the_real_site() {
    let mut h = super::super::start();
    let eye = crate::physics::Player::new(feet(BENCH)).eye_pos();
    let w = &mut h.server.world;
    for placing in [true, false] {
        for i in 0..WALL.len() {
            let at = WALL[if placing { i } else { WALL.len() - 1 - i }];
            let (x, y, z) = cell(at);
            let d = (point(at, placing) - eye).normalize();
            let hit = crate::raycast::cast_ray(eye, d, 4.5, w, &h.server.registry).unwrap();
            if placing {
                assert_eq!(w.get_block(x, y, z), block::AIR);
                assert_eq!(hit.block_pos, [x, y - 1, z]);
                assert_eq!(hit.face_normal, [0, 1, 0]);
                w.set_block(x, y, z, block::OAK_PLANKS);
            } else {
                assert_eq!(hit.block_pos, [x, y, z]);
                w.set_block(x, y, z, block::AIR);
            }
        }
    }
}
