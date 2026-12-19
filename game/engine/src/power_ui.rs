//! Spec 48 — Electricity crosshair hover label.
//!
//! Mirrors `campfire_ui`'s hover label: when the player's crosshair targets any
//! power/logic block within strike distance, this overlay shows the device's
//! current state — fuel/charge/turning/on-off — without opening a UI. This was
//! the deferred "generator fuel-gauge panel" polish item from the Spec 48 row
//! in `docs/foundations/README.md`, generalised to every device kind rather
//! than the Steam Generator alone. Pure render — no state mutation; reads
//! `PowerDeviceData` through the world.

pub(crate) mod mill;

use crate::block::{BlockId, BlockRegistry};
use crate::power::{GateOp, PowerDeviceData, PowerDeviceKind, BATTERY_CAPACITY};
use crate::screen::ViewportRect;

/// Ticks-to-seconds, rounded UP so a device with fuel/charge remaining never
/// reads "0 s left" the tick before it actually runs out.
fn ceil_secs(ticks: u32) -> u32 {
    ticks.div_ceil(20)
}

/// AND/OR/NOT/XOR, matching the player-guide's short-hand.
fn gate_op_name(op: GateOp) -> &'static str {
    match op {
        GateOp::And => "AND",
        GateOp::Or => "OR",
        GateOp::Not => "NOT",
        GateOp::Xor => "XOR",
    }
}

/// What the Windmill's hover label needs beyond the device itself: the wind at
/// the mill's own height, and whether it is standing out in the open. Both are
/// world queries this pure-render module can't make, so the caller hands them
/// over the way it already hands over `fed`. Every other device kind ignores it.
#[derive(Clone, Copy, Debug)]
pub struct WindmillView {
    /// Wind speed at the mill (already lifted by `wind::with_altitude`).
    pub speed: f32,
    /// `power::windmill_is_exposed` — clear sky above, elbow room beside.
    pub exposed: bool,
}

/// A derived `Default` would have made `exposed` FALSE, and "blocked (needs
/// open sky)" is the one Windmill line that accuses the builder of a mistake.
/// Every non-Windmill call site passes the default purely to fill the argument,
/// so the default must be the benign reading, not the failure state: a caller
/// that forgets to compute exposure gets "still / turning" rather than sending
/// a player off to dig out a mill that was never walled in.
impl Default for WindmillView {
    fn default() -> Self {
        Self { speed: 0.0, exposed: true }
    }
}

/// Pure: compute the crosshair hover label's text for a power device. `block`
/// is the targeted block id (the render-facing source of truth for the
/// lit/turning twin — mirrors `campfire_hover_text`'s `lit_block` bool);
/// `fed` is whether the device is currently being driven by an adjacent
/// source/cable (used only by Battery, to show "charging"); `windmill` is the
/// wind/exposure read-out (used only by Windmill).
///
/// One or two short, UK-English lines, no money/earning words — a kid
/// looking at a device sees what it's doing without opening anything.
fn power_hover_for(
    device: &PowerDeviceData,
    block: BlockId,
    fed: bool,
    windmill: WindmillView,
    touch: bool,
) -> String {
    match device.kind {
        PowerDeviceKind::SteamGenerator => {
            let burning = block == crate::block::STEAM_GENERATOR_LIT;
            if burning {
                let fuel = device.fuel.as_ref();
                let secs = ceil_secs(fuel.map(|f| f.fuel_ticks_remaining).unwrap_or(0));
                let mut line = format!("Steam Generator — burning, about {secs} s left");
                if let Some(queued) = fuel.and_then(|f| f.fuel.as_ref()).map(|s| s.count)
                    && queued > 0
                {
                    line.push_str(&format!(" (+ {queued} more)"));
                }
                line
            } else if touch {
                "Steam · Tap Place with fuel".into()
            } else {
                "Steam Generator — cold. Right-click with fuel.".to_string()
            }
        }
        PowerDeviceKind::Battery => {
            let pct = (device.charge.saturating_mul(100) / BATTERY_CAPACITY.max(1)).min(100);
            match (device.charge, fed) {
                (0, true) => "Battery — empty, charging".to_string(),
                (0, false) => "Battery — empty".to_string(),
                (_, true) => format!("Battery — {pct} % charge, charging"),
                (_, false) => format!("Battery — {pct} % charge"),
            }
        }
        PowerDeviceKind::HandCrank => {
            if device.charge > 0 {
                format!("Hand Crank — turning, {} s left", ceil_secs(device.charge))
            } else if touch {
                "Hand Crank · Tap Place".into()
            } else {
                "Hand Crank — still. Right-click to crank.".to_string()
            }
        }
        PowerDeviceKind::WaterWheel => {
            let turning = block == crate::block::WATER_WHEEL_TURNING;
            if turning {
                "Water Wheel — turning".to_string()
            } else {
                "Water Wheel — still. It needs a stream, not a pond.".to_string()
            }
        }
        PowerDeviceKind::Windmill => {
            // "blocked" comes first: a walled-in turbine is the one failure a
            // builder can actually fix, and telling them the wind is fresh
            // while they stand in a cellar is no help at all.
            if !windmill.exposed {
                "Wind Turbine — blocked (needs open sky)".to_string()
            } else {
                let word = crate::wind::word(windmill.speed);
                let state =
                    if block == crate::block::WINDMILL_TURNING { "turning" } else { "still" };
                format!("Wind Turbine — {state} (wind: {word})")
            }
        }
        PowerDeviceKind::Lever => {
            if device.on { "Lever — on".to_string() } else { "Lever — off".to_string() }
        }
        PowerDeviceKind::Button => {
            if device.on { "Button — pressed".to_string() } else { "Button — released".to_string() }
        }
        PowerDeviceKind::PressurePlate => {
            if device.on {
                "Pressure Plate — pressed".to_string()
            } else {
                "Pressure Plate — released".to_string()
            }
        }
        PowerDeviceKind::PlungerDetonator => {
            if device.on {
                "Plunger Detonator — pressed".to_string()
            } else {
                "Plunger Detonator — released".to_string()
            }
        }
        PowerDeviceKind::LogicGate => {
            let state = if device.on { "on" } else { "off" };
            format!("Logic Gate ({}) — output {state}", gate_op_name(device.gate_op))
        }
        PowerDeviceKind::ElectricLamp => {
            let lit = block == crate::block::ELECTRIC_LAMP_LIT;
            if lit { "Electric Lamp — lit".to_string() } else { "Electric Lamp — unlit".to_string() }
        }
        PowerDeviceKind::BeamSensor => {
            if device.on { "Beam Sensor — tripped".to_string() } else { "Beam Sensor — armed".to_string() }
        }
        PowerDeviceKind::MotionSensor => {
            if device.on {
                "Motion Sensor — tripped".to_string()
            } else {
                "Motion Sensor — armed".to_string()
            }
        }
        PowerDeviceKind::Mirror => "Mirror".to_string(),
        PowerDeviceKind::BlastingKeg => {
            if device.charge > 0 {
                format!("Blasting Keg — fuse lit! {} s", ceil_secs(device.charge))
            } else {
                "Blasting Keg — idle".to_string()
            }
        }
        // Fallback names. The mill labels need the target cell and authority, too.
        PowerDeviceKind::Sawmill => "Sawmill".to_string(),
        PowerDeviceKind::Bloomery => bloomery_hover_text(Some(fed)),
        PowerDeviceKind::StoneMill => "Stone Mill".to_string(),
        PowerDeviceKind::GasWorks => gas_works_hover_text(Some(fed)),
    }
}

/// Tier 3 S8a — the Gas Works's fixed line: where its fuel goes and what it is for. No chest tier and
/// no charge state is named (a joined seat holds no Works record to read one from).
pub const GAS_WORKS_LINE: &str = "Fuel goes in the chest above. It keeps the place's air.";

/// The Gas Works's hover text, as the Bloomery's: its name, with `powered` read for a local seat (`Some`)
/// and left out for a joined seat (`None`), then [`GAS_WORKS_LINE`].
pub fn gas_works_hover_text(powered: Option<bool>) -> String {
    let name = match powered {
        Some(true) => "Gas Works — powered",
        Some(false) => "Gas Works — unpowered",
        None => "Gas Works",
    };
    format!("{name}\n{GAS_WORKS_LINE}")
}

/// The hover text for the Gas Works at `cell` on this seat: a local seat reads the power at the cell from
/// its world; a joined seat (no power sweep, no Works records) gets the fixed text only.
pub fn gas_works_hover(world: &crate::world::World, cell: (i32, i32, i32), joined: bool) -> String {
    gas_works_hover_text((!joined).then(|| crate::power::is_block_powered(world, cell)))
}

/// Tier 3 S5 (decision 7) — the Bloomery's fixed line: where its fuel goes, where its ingots come
/// out, what feeds it. No chest tier is named (the engine has a tier called Iron Chest).
pub const BLOOMERY_LINE: &str = "Fuel goes in the chest above. Ingots come out below. Needs a Stone Mill within 16 blocks.";

/// The Bloomery's hover text: its name, with `powered` read for a local seat (`Some`) and left out
/// for a joined seat (`None`), then [`BLOOMERY_LINE`]. Whether a Stone Mill feeds it is never said.
pub fn bloomery_hover_text(powered: Option<bool>) -> String {
    let name = match powered {
        Some(true) => "Bloomery — powered",
        Some(false) => "Bloomery — unpowered",
        None => "Bloomery",
    };
    format!("{name}\n{BLOOMERY_LINE}")
}

/// The hover text for the Bloomery at `cell` on this seat (decision 7). A local seat reads the power
/// at the cell from its world, as every power device's label does. A joined seat runs no power sweep
/// and has no Works records, so it cannot say reliably whether the machine is powered or fed, and says
/// neither: the fixed text only.
pub fn bloomery_hover(world: &crate::world::World, cell: (i32, i32, i32), joined: bool) -> String {
    bloomery_hover_text((!joined).then(|| crate::power::is_block_powered(world, cell)))
}

/// Draw the Bloomery's hover label (`text` from [`bloomery_hover`]) for one player. It needs no power
/// device on the client: a joined seat's world may hold none.
pub fn draw_bloomery_hover_label(ctx: &egui::Context, viewport: &ViewportRect, player_index: usize, text: &str) {
    draw_hover_lines(ctx, viewport, player_index, text);
}

/// Draw a block's fixed hover `text` for one player (first line as the heading): the Gate Arch's line for a
/// visitor (Tier 3 S12a D5, `GameState::gate_hover_line`).
pub fn draw_hover_label(ctx: &egui::Context, viewport: &ViewportRect, player_index: usize, text: &str) {
    draw_hover_lines(ctx, viewport, player_index, text);
}

/// Draw the power-device hover label for one player. Caller passes the
/// current `target_block` (from raycast), the device data, and `fed` (is
/// this cell currently driven by an adjacent source/cable — only Battery's
/// text uses it, for the "charging" word; the caller computes it with
/// `power::is_block_powered` since that needs the `World` this pure-render
/// module doesn't otherwise touch). Anchored the same way as
/// `campfire_ui::draw_campfire_hover_label` — viewport-relative, since egui
/// doesn't have the camera plumbing here to project a world-space point.
pub fn draw_power_hover_label(
    ctx: &egui::Context,
    viewport: &ViewportRect,
    player_index: usize,
    device: &PowerDeviceData,
    block: BlockId,
    fed: bool,
    windmill: WindmillView,
    registry: &BlockRegistry,
) {
    let text = power_hover_for(device, block, fed, windmill, crate::touch_input::is_touch_device());
    let _ = registry; // reserved for future item-name display (unused today)
    draw_hover_lines(ctx, viewport, player_index, &text);
}

/// Preserve the seat's own heading. A guest has no power reading.
fn touch_lines(text: &str) -> String {
    match text.split_once('\n') {
        Some((title, BLOOMERY_LINE)) => format!("{title}\nFuel above · Ingots below"),
        Some((title, GAS_WORKS_LINE)) => format!("{title}\nFuel in chest above"),
        _ => text.to_owned(),
    }
}

/// The label itself: the first line as a heading, the rest below it.
fn draw_hover_lines(ctx: &egui::Context, viewport: &ViewportRect, player_index: usize, text: &str) {
    if crate::touch_input::is_touch_device() {
        crate::hud_ui::touch_trial::draw(ctx, viewport, touch_lines(text));
        return;
    }
    let view = crate::craft_ui::viewport_points(ctx, viewport);
    egui::Area::new(egui::Id::new(("power_hover", player_index)))
        .pivot(egui::Align2::CENTER_TOP)
        .fixed_pos(view.center_top() + egui::vec2(0.0, view.height() / 3.0))
        .constrain_to(view)
        .interactable(false)
        .order(egui::Order::Tooltip)
        .show(ctx, |ui| {
            egui::Frame::popup(&ctx.global_style())
                .fill(egui::Color32::from_rgba_premultiplied(10, 14, 18, 220))
                .show(ui, |ui| {
                    ui.vertical(|ui| {
                        ui.set_min_width(280.0);
                        for (i, line) in text.split('\n').enumerate() {
                            let rich = if i == 0 {
                                egui::RichText::new(line)
                                    .size(16.0)
                                    .color(egui::Color32::from_rgb(120, 200, 255))
                                    .strong()
                            } else {
                                egui::RichText::new(line)
                                    .size(13.0)
                                    .color(egui::Color32::LIGHT_GRAY)
                            };
                            ui.label(rich);
                        }
                    });
                });
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::meta::Facing;

    // These assertions exercise desktop wording irrespective of any
    // concurrent test changing the device's touch flag.
    fn power_hover_text(device: &PowerDeviceData, block: BlockId, fed: bool, windmill: WindmillView) -> String {
        power_hover_for(device, block, fed, windmill, false)
    }
    fn dev(kind: PowerDeviceKind) -> PowerDeviceData {
        PowerDeviceData::new(kind, Facing::North)
    }

    #[test]
    fn touch_labels_name_place_and_keep_the_guests_view() {
        for (kind, block) in [
            (PowerDeviceKind::HandCrank, crate::block::HAND_CRANK),
            (PowerDeviceKind::SteamGenerator, crate::block::STEAM_GENERATOR),
        ] {
            let text = power_hover_for(&dev(kind), block, false, WindmillView::default(), true);
            assert!(text.contains("Tap Place") && !text.contains("click"), "{text}");
        }
        for reading in [bloomery_hover_text, gas_works_hover_text] {
            for state in [None, Some(false), Some(true)] {
                let long = reading(state);
                let short = touch_lines(&long);
                assert_eq!(short.lines().next(), long.lines().next());
                assert!(short.len() < long.len() && short.contains("above"));
            }
        }
    }

    #[test]
    fn steam_generator_burning_shows_seconds_from_fuel_ticks() {
        let mut d = dev(PowerDeviceKind::SteamGenerator);
        let mut fuel = crate::furnace::FurnaceData::default();
        fuel.lit = true;
        fuel.fuel_ticks_remaining = 41; // ceil(41/20) = 3
        d.fuel = Some(fuel);
        let text = power_hover_text(&d, crate::block::STEAM_GENERATOR_LIT, false, WindmillView::default());
        assert_eq!(text, "Steam Generator — burning, about 3 s left");
    }

    #[test]
    fn steam_generator_burning_shows_queued_fuel() {
        let mut d = dev(PowerDeviceKind::SteamGenerator);
        let mut fuel = crate::furnace::FurnaceData::default();
        fuel.lit = true;
        fuel.fuel_ticks_remaining = 20;
        fuel.fuel = Some(crate::item::ItemStack::new_material(crate::item::MaterialId::Coal, 5));
        d.fuel = Some(fuel);
        let text = power_hover_text(&d, crate::block::STEAM_GENERATOR_LIT, false, WindmillView::default());
        assert_eq!(text, "Steam Generator — burning, about 1 s left (+ 5 more)");
    }

    #[test]
    fn steam_generator_cold_prompts_for_fuel() {
        let d = dev(PowerDeviceKind::SteamGenerator);
        let text = power_hover_text(&d, crate::block::STEAM_GENERATOR, false, WindmillView::default());
        assert_eq!(text, "Steam Generator — cold. Right-click with fuel.");
    }

    #[test]
    fn battery_zero_charge_reads_empty() {
        let d = dev(PowerDeviceKind::Battery);
        let text = power_hover_text(&d, crate::block::BATTERY, false, WindmillView::default());
        assert_eq!(text, "Battery — empty");
    }

    #[test]
    fn battery_full_charge_reads_100_percent() {
        let mut d = dev(PowerDeviceKind::Battery);
        d.charge = BATTERY_CAPACITY;
        let text = power_hover_text(&d, crate::block::BATTERY, false, WindmillView::default());
        assert_eq!(text, "Battery — 100 % charge");
    }

    #[test]
    fn battery_being_fed_shows_charging() {
        let mut d = dev(PowerDeviceKind::Battery);
        d.charge = 0;
        let text = power_hover_text(&d, crate::block::BATTERY, true, WindmillView::default());
        assert_eq!(text, "Battery — empty, charging");
    }

    #[test]
    fn hand_crank_turning_shows_seconds_left() {
        let mut d = dev(PowerDeviceKind::HandCrank);
        d.charge = 21; // ceil(21/20) = 2
        let text = power_hover_text(&d, crate::block::HAND_CRANK, false, WindmillView::default());
        assert_eq!(text, "Hand Crank — turning, 2 s left");
    }

    #[test]
    fn hand_crank_still_prompts_to_crank() {
        let d = dev(PowerDeviceKind::HandCrank);
        let text = power_hover_text(&d, crate::block::HAND_CRANK, false, WindmillView::default());
        assert_eq!(text, "Hand Crank — still. Right-click to crank.");
    }

    /// Wind wave §2.2 — the Windmill's three states. `blocked` wins over the
    /// wind word: a walled-in mill is the failure a builder can act on.
    #[test]
    fn windmill_reads_turning_still_or_blocked() {
        let d = dev(PowerDeviceKind::Windmill);
        let open = |speed| WindmillView { speed, exposed: true };

        assert_eq!(
            power_hover_text(&d, crate::block::WINDMILL_TURNING, false, open(0.45)),
            "Wind Turbine — turning (wind: fresh)"
        );
        assert_eq!(
            power_hover_text(&d, crate::block::WINDMILL, false, open(0.25)),
            "Wind Turbine — still (wind: light)"
        );
        assert_eq!(
            power_hover_text(
                &d,
                crate::block::WINDMILL,
                false,
                WindmillView { speed: 0.90, exposed: false },
            ),
            "Wind Turbine — blocked (needs open sky)",
            "no sky beats any amount of wind"
        );
    }

    /// Whole-branch review, minor. `WindmillView`'s default is passed by every
    /// non-Windmill call site as filler, so it must not be the accusing state:
    /// a derived `Default` gave `exposed: false` and would have told a builder
    /// their perfectly open mill was walled in the moment a caller forgot to
    /// compute exposure.
    #[test]
    fn windmill_view_default_is_not_the_blocked_reading() {
        assert!(WindmillView::default().exposed, "the benign reading is the default");
        let d = dev(PowerDeviceKind::Windmill);
        assert_eq!(
            power_hover_text(&d, crate::block::WINDMILL, false, WindmillView::default()),
            "Wind Turbine — still (wind: calm)",
            "the default must never read as 'blocked (needs open sky)'"
        );
    }

    #[test]
    fn water_wheel_turning() {
        let d = dev(PowerDeviceKind::WaterWheel);
        let text = power_hover_text(&d, crate::block::WATER_WHEEL_TURNING, false, WindmillView::default());
        assert_eq!(text, "Water Wheel — turning");
    }

    #[test]
    fn water_wheel_still_needs_a_stream() {
        let d = dev(PowerDeviceKind::WaterWheel);
        let text = power_hover_text(&d, crate::block::WATER_WHEEL, false, WindmillView::default());
        assert_eq!(text, "Water Wheel — still. It needs a stream, not a pond.");
    }

    #[test]
    fn lever_on_off() {
        let mut d = dev(PowerDeviceKind::Lever);
        d.on = true;
        assert_eq!(power_hover_text(&d, crate::block::LEVER, false, WindmillView::default()), "Lever — on");
        d.on = false;
        assert_eq!(power_hover_text(&d, crate::block::LEVER, false, WindmillView::default()), "Lever — off");
    }

    #[test]
    fn button_pressed_released() {
        let mut d = dev(PowerDeviceKind::Button);
        d.on = true;
        assert_eq!(power_hover_text(&d, crate::block::BUTTON, false, WindmillView::default()), "Button — pressed");
    }

    #[test]
    fn pressure_plate_pressed_released() {
        let d = dev(PowerDeviceKind::PressurePlate);
        assert_eq!(
            power_hover_text(&d, crate::block::PRESSURE_PLATE, false, WindmillView::default()),
            "Pressure Plate — released"
        );
    }

    #[test]
    fn plunger_detonator_pressed() {
        let mut d = dev(PowerDeviceKind::PlungerDetonator);
        d.on = true;
        assert_eq!(
            power_hover_text(&d, crate::block::PLUNGER_DETONATOR, false, WindmillView::default()),
            "Plunger Detonator — pressed"
        );
    }

    #[test]
    fn logic_gate_shows_op_and_output() {
        let mut d = dev(PowerDeviceKind::LogicGate);
        d.gate_op = GateOp::Xor;
        d.on = true;
        assert_eq!(
            power_hover_text(&d, crate::block::LOGIC_GATE, false, WindmillView::default()),
            "Logic Gate (XOR) — output on"
        );
    }

    #[test]
    fn electric_lamp_lit_unlit() {
        let d = dev(PowerDeviceKind::ElectricLamp);
        assert_eq!(
            power_hover_text(&d, crate::block::ELECTRIC_LAMP_LIT, false, WindmillView::default()),
            "Electric Lamp — lit"
        );
        assert_eq!(
            power_hover_text(&d, crate::block::ELECTRIC_LAMP, false, WindmillView::default()),
            "Electric Lamp — unlit"
        );
    }

    #[test]
    fn beam_sensor_tripped_armed() {
        let mut d = dev(PowerDeviceKind::BeamSensor);
        d.on = true;
        assert_eq!(power_hover_text(&d, crate::block::BEAM_SENSOR, false, WindmillView::default()), "Beam Sensor — tripped");
        d.on = false;
        assert_eq!(power_hover_text(&d, crate::block::BEAM_SENSOR, false, WindmillView::default()), "Beam Sensor — armed");
    }

    #[test]
    fn motion_sensor_tripped_armed() {
        let mut d = dev(PowerDeviceKind::MotionSensor);
        d.on = true;
        assert_eq!(
            power_hover_text(&d, crate::block::MOTION_SENSOR, false, WindmillView::default()),
            "Motion Sensor — tripped"
        );
    }

    /// Decision 7: the fixed line on every seat; a local seat's name carries the power reading, a
    /// joined seat's says nothing of power.
    #[test]
    fn the_bloomery_label_is_the_fixed_line_with_power_only_for_a_local_seat() {
        let d = dev(PowerDeviceKind::Bloomery);
        for fed in [true, false] {
            let text = power_hover_text(&d, crate::block::BLOOMERY, fed, WindmillView::default());
            assert_eq!(text, bloomery_hover_text(Some(fed)));
            assert!(text.ends_with(BLOOMERY_LINE));
        }
        assert_eq!(bloomery_hover_text(None), format!("Bloomery\n{BLOOMERY_LINE}"));
        assert!(!bloomery_hover_text(None).contains("powered"));
    }

    /// S5 plan: all four of powered or not, a Stone Mill in reach or not, read through the world as
    /// the hover's call site reads it: only the powered part of a local seat's label changes, and a
    /// joined seat's is the fixed text in all four.
    #[test]
    fn a_local_bloomery_hover_shows_power_and_never_the_mill() {
        use crate::block::{BLOOMERY, LEVER, STONE_MILL};
        let at = (4, 70, 4);
        let mut texts = Vec::new();
        for powered in [false, true] {
            for mill in [false, true] {
                let mut w = crate::world::World::new();
                w.set_block(at.0, at.1, at.2, BLOOMERY);
                w.insert_power_device(at, dev(PowerDeviceKind::Bloomery));
                crate::places::works::follow_block(&mut w, at, crate::block::AIR, BLOOMERY);
                let lever = (at.0 + 1, at.1, at.2);
                w.set_block(lever.0, lever.1, lever.2, LEVER);
                let mut l = dev(PowerDeviceKind::Lever);
                l.on = powered;
                w.insert_power_device(lever, l);
                if mill {
                    let m = (at.0 + 4, at.1, at.2);
                    w.set_block(m.0, m.1, m.2, STONE_MILL);
                    w.insert_power_device(m, dev(PowerDeviceKind::StoneMill));
                    crate::places::works::follow_block(&mut w, m, crate::block::AIR, STONE_MILL);
                }
                assert_eq!(crate::power::is_block_powered(&w, at), powered, "powered {powered}, mill {mill}: the set-up");
                let local = bloomery_hover(&w, at, false);
                assert_eq!(local, bloomery_hover_text(Some(powered)), "powered {powered}, mill {mill}");
                assert_eq!(bloomery_hover(&w, at, true), bloomery_hover_text(None), "joined: the fixed text, powered {powered}, mill {mill}");
                texts.push((powered, local));
            }
        }
        assert_eq!(texts[0].1, texts[1].1, "unpowered: the mill changes nothing");
        assert_eq!(texts[2].1, texts[3].1, "powered: the mill changes nothing");
        assert_ne!(texts[0].1, texts[2].1, "the powered part changes");
        assert!(texts.iter().all(|(_, t)| !t.contains("Mill —") && !t.contains("fed")), "it never says whether it is fed");
    }

    /// Tier 3 S8a: the Gas Works's label, through the world as the hover's call site reads it: a local
    /// seat's name carries the power reading, a joined seat's is the fixed text whether powered or not.
    #[test]
    fn a_gas_works_hover_shows_power_only_for_a_local_seat() {
        use crate::block::{GAS_WORKS, LEVER};
        let at = (4, 70, 4);
        for powered in [false, true] {
            let mut w = crate::world::World::new();
            w.set_block(at.0, at.1, at.2, GAS_WORKS);
            w.insert_power_device(at, dev(PowerDeviceKind::GasWorks));
            crate::places::works::follow_block(&mut w, at, crate::block::AIR, GAS_WORKS);
            let lever = (at.0 + 1, at.1, at.2);
            w.set_block(lever.0, lever.1, lever.2, LEVER);
            let mut l = dev(PowerDeviceKind::Lever);
            l.on = powered;
            w.insert_power_device(lever, l);
            assert_eq!(crate::power::is_block_powered(&w, at), powered, "the set-up");
            let local = gas_works_hover(&w, at, false);
            let want = if powered { "Gas Works — powered" } else { "Gas Works — unpowered" };
            assert_eq!(local, format!("{want}\n{GAS_WORKS_LINE}"));
            assert_eq!(power_hover_text(&w.power_device_at(at).unwrap().clone(), GAS_WORKS, powered, WindmillView::default()), local, "the device dispatch says the same");
            assert_eq!(gas_works_hover(&w, at, true), format!("Gas Works\n{GAS_WORKS_LINE}"), "joined, powered {powered}");
        }
    }

    #[test]
    fn mirror_is_just_its_name() {
        let d = dev(PowerDeviceKind::Mirror);
        assert_eq!(power_hover_text(&d, crate::block::MIRROR, false, WindmillView::default()), "Mirror");
    }

    #[test]
    fn blasting_keg_fuse_lit_shows_seconds() {
        let mut d = dev(PowerDeviceKind::BlastingKeg);
        d.charge = crate::power::KEG_FUSE_TICKS; // 80 ticks -> 4s
        assert_eq!(
            power_hover_text(&d, crate::block::BLASTING_KEG, false, WindmillView::default()),
            "Blasting Keg — fuse lit! 4 s"
        );
    }

    #[test]
    fn blasting_keg_idle_when_unlit() {
        let d = dev(PowerDeviceKind::BlastingKeg);
        assert_eq!(power_hover_text(&d, crate::block::BLASTING_KEG, false, WindmillView::default()), "Blasting Keg — idle");
    }
}
