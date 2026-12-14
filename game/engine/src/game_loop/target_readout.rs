//! One crosshair reading per seat. On touch, reserve the same short space
//! as a Trial hint only if the target actually has information to show.

use crate::{block, power, power_ui, screen::ViewportRect};

mod field;

impl crate::GameState {
    pub(super) fn draw_target_readout(&self, pidx: usize, viewport: &ViewportRect) -> bool {
        let Some([x, y, z]) = self.players[pidx].target_block else {
            return false;
        };
        let cell = (x, y, z);
        let id = self.world.get_block(x, y, z);
        let ctx = &self.renderer.egui.ctx;
        match id {
            block::CAMPFIRE | block::CAMPFIRE_UNLIT => {
                // New fires can have no data until the first interaction.
                let empty = crate::campfire::CampfireData::default();
                let data = self.world.campfire_at(cell);
                let fire = data.unwrap_or(&empty);
                let lit = id == block::CAMPFIRE;
                if crate::touch_input::is_touch_device() {
                    let seat = &self.players[pidx];
                    let stick = seat
                        .inventory
                        .hotbar_slot(seat.hotbar_slot)
                        .is_some_and(|s| {
                            matches!(
                                s.item,
                                crate::item::Item::Material(crate::item::MaterialId::Stick)
                            )
                        });
                    // A visitor may still be waiting for the first block view.
                    let prompt = if data.is_none() && self.joined() {
                        "Campfire · Tap Place to use".into()
                    } else {
                        crate::campfire_ui::touch_reading(fire, lit, stick)
                    };
                    crate::hud_ui::touch_trial::draw(ctx, viewport, prompt);
                } else {
                    crate::campfire_ui::draw_campfire_hover_label(
                        ctx,
                        viewport,
                        pidx,
                        fire,
                        lit,
                        &self.registry,
                    );
                }
            }
            block::GATE_ARCH => {
                // Visitors can see that a line exists, never who is at the other end.
                let Some(line) = self.gate_hover_line(cell) else {
                    return false;
                };
                power_ui::draw_hover_label(ctx, viewport, pidx, line);
            }
            block::BLOOMERY => {
                // The joined seat has no local power sweep or Works records.
                let text = power_ui::bloomery_hover(&self.world, cell, self.joined());
                power_ui::draw_bloomery_hover_label(ctx, viewport, pidx, &text);
            }
            block::GAS_WORKS => {
                let text = power_ui::gas_works_hover(&self.world, cell, self.joined());
                power_ui::draw_hover_label(ctx, viewport, pidx, &text);
            }
            // Read only the crop the player is studying. A hoe makes
            // this optional, and the Trial keeps its own instructions.
            _ if id == block::BLIGHTED_CROP || crate::growth::is_crop(id) => {
                let seat = &self.players[pidx];
                if self.is_creative || self.scenario.is_some() || self.active_trial.is_some()
                    || !seat.inventory.hotbar_slot(seat.hotbar_slot).is_some_and(|stack| {
                        matches!(stack.item, crate::item::Item::Tool(tool) if tool.tool_type == crate::crafting::ToolType::Hoe)
                    })
                {
                    return false;
                }
                let weather =
                    (!self.joined()).then_some(self.tick_counter < self.weather_rain_until);
                let Some(label) = field::reading(&self.world, cell, weather) else {
                    return false;
                };
                crate::hud_ui::aim::draw(ctx, viewport, pidx, label);
            }
            // The mill reading also covers full and idle stores.
            block::STONE_MILL | block::SAWMILL => return false,
            _ if block::is_power_block(id) => {
                let Some(device) = self.world.power_device_at(cell) else {
                    return false;
                };
                // The battery's own output must not make it look as if it is charging.
                let fed = if device.kind == power::PowerDeviceKind::Battery {
                    power::battery_is_fed(&self.world, cell)
                } else {
                    power::is_block_powered(&self.world, cell)
                };
                let windmill = if device.kind == power::PowerDeviceKind::Windmill {
                    power_ui::WindmillView {
                        speed: crate::wind::with_altitude(self.wind, y).speed,
                        exposed: power::windmill_is_exposed(&self.world, cell, &self.registry),
                    }
                } else {
                    power_ui::WindmillView::default()
                };
                power_ui::draw_power_hover_label(
                    ctx,
                    viewport,
                    pidx,
                    device,
                    id,
                    fed,
                    windmill,
                    &self.registry,
                );
            }
            _ => return false,
        }
        true
    }
}
