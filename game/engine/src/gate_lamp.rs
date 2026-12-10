//! Tier 3 S12a (D2, D5, D10, R-J3b2-3, J4) — the Signal Lamp drawn per viewer, as a coloured glass over the
//! lamp block, for each screen seat by the renderer (`Renderer::set_gate_lamps`). The glass is a [`Look`]:
//!
//! * A joined client draws what the authority told it (packet 83, per viewer): `Lit` amber, and `LitForYou`
//!   green (only for the rider the line names while that rider is one of the host's current Kin/Kith
//!   contacts), at the lamp blocks of each told arch in the chunks it holds ([`joined`]).
//! * A world this machine owns (a plain local world, or a lending host's) draws its working arch's lamp as
//!   the departing host's departure check says ([`own_world`], D2, D10, spec B §5.3): green when the host is
//!   eligible to ride out, red when not, and nothing on an invalid layout or no line. The check itself is
//!   native (`gate_travel`); the web taster rides no line, so its arches are dark. Every other line's lamp is
//!   dark (one working arch per world, D4); a `--no-lend` host's world has no working arch (the Gate is off).
//!
//! Presentation only: the world, its block ids and its light are untouched (the lamp lights no block, J1).
//! Nothing here reads a persona, a runtime key, a pet name, a file or a clock.

use crate::gates::{self, Cell, Lamp};
use crate::gates_wire::RemoteGates;
use crate::world::World;

/// The hover line a viewer reads at an arch with a line that is not theirs (D5): never who it runs to.
pub const A_LINE_ELSEWHERE: &str = "A line to another world.";

/// How a lit Signal Lamp is drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Look {
    /// A line runs here, not for this viewer (a joined client told `Lit`).
    Amber,
    /// This viewer may ride: told `LitForYou` (a joined client), or the host's departure check says
    /// eligible (the host's own world).
    Green,
    /// The host's own world: a line runs here but the departure check refuses (D2, D9, D10); S12d, a joined
    /// client: a line it may not ride on (it knows nobody down it). Never on the web taster, which rides no line.
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    Red,
}

impl Look {
    /// The look of a lamp a joined client was told: `Dark` draws nothing.
    pub const fn told(lamp: Lamp) -> Option<Look> {
        match lamp {
            Lamp::Dark => None,
            Lamp::Lit => Some(Look::Amber),
            Lamp::LitForYou => Some(Look::Green),
        }
    }
}

/// The lamps of the world this machine owns, by lamp block: each working arch's lamp drawn `look(keystone)`
/// (what the departure check says of it; `None` dark), every other line's dark. S12b: a Station's place runs
/// more than one.
pub fn own_world(world: &World, look: impl Fn(Cell) -> Option<Look>) -> Vec<(Cell, Look)> {
    let mut out = Vec::new();
    for (keystone, _) in gates::working_arches(world) {
        if let Some(look) = look(keystone) {
            push_lamp(world, keystone, look, &mut out);
        }
    }
    out
}

/// The lamps a joined client draws: what the authority told it, at the lamp blocks of the arches in `world`
/// (the chunks it holds), `Dark` ones left out.
///
/// S12d — a lamp told `Lit` (a line that does not name this viewer) is drawn as `ride_on(keystone)` says when
/// it says anything: green when this joiner may ride the line on to a contact of its own, red when not
/// (`GameState::joiner_lamp_looks`); amber otherwise.
pub fn joined(world: &World, told: &RemoteGates, ride_on: impl Fn(Cell) -> Option<Look>) -> Vec<(Cell, Look)> {
    let mut out = Vec::new();
    for (keystone, lamp) in told.lit() {
        let look = match lamp {
            Lamp::Lit => ride_on(keystone).or(Look::told(lamp)),
            _ => Look::told(lamp),
        };
        if let Some(look) = look {
            push_lamp(world, keystone, look, &mut out);
        }
    }
    out
}

/// S12b (review major 1) — a Signal Lamp block is drawn for one arch only: two run-ups of a junction can lie
/// either side of one lamp, and each arch would otherwise draw its own look on the same block. The first arch to
/// claim a lamp (line order on the host's own machine, keystone order on a joined client) keeps it.
fn push_lamp(world: &World, keystone: Cell, look: Look, out: &mut Vec<(Cell, Look)>) {
    for cell in gates::lamp_cells(world, keystone) {
        if !out.iter().any(|(c, _)| *c == cell) {
            out.push((cell, look));
        }
    }
}

/// D5 — the hover line at an arch a viewer was told `(lamp, has_line)` of: [`A_LINE_ELSEWHERE`] when it has
/// a line that is not lit for this viewer, else nothing (the rider it names needs no telling; no line, no
/// line).
pub fn hover_line(lamp: Lamp, has_line: bool) -> Option<&'static str> {
    (has_line && lamp != Lamp::LitForYou).then_some(A_LINE_ELSEWHERE)
}

/// m7 — whether a seat standing at one of `seats` could see the lamp at `lamp`: within the render distance
/// (`render_distance` chunks, and the chunk the seat stands in) horizontally. Out of sight, the host's lamp
/// is not worked out at all (no file is read for it).
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
pub fn in_sight(seats: &[glam::Vec3], lamp: Cell, render_distance: i32) -> bool {
    let reach = (render_distance.max(0) + 1) as f32 * crate::chunk::CHUNK_SIZE as f32;
    let at = glam::Vec2::new(lamp.0 as f32 + 0.5, lamp.2 as f32 + 0.5);
    seats.iter().any(|p| glam::Vec2::new(p.x, p.z).distance(at) <= reach)
}

/// The glass a lamp is drawn with (RGBA, blended over the block).
pub const fn colour(look: Look) -> [f32; 4] {
    match look {
        Look::Amber => [1.0, 0.72, 0.20, 0.60],
        Look::Green => [0.25, 1.0, 0.35, 0.60],
        Look::Red => [1.0, 0.18, 0.15, 0.60],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The three looks are told apart: amber (red and green over blue), green (green over red and blue),
    /// red (red over green and blue); a told `Dark` draws nothing.
    #[test]
    fn the_lamp_has_three_looks() {
        assert_eq!(Look::told(Lamp::Dark), None);
        assert_eq!((Look::told(Lamp::Lit), Look::told(Lamp::LitForYou)), (Some(Look::Amber), Some(Look::Green)));
        let [amber, green, red] = [colour(Look::Amber), colour(Look::Green), colour(Look::Red)];
        assert!(amber[0] > amber[2] && amber[1] > amber[2], "Amber: {amber:?}");
        assert!(green[1] > green[0] && green[1] > green[2], "Green: {green:?}");
        assert!(red[0] > red[1] && red[0] > red[2], "Red: {red:?}");
        assert!(amber[3] > 0.0 && green[3] > 0.0 && red[3] > 0.0);
    }

    /// m7 — a lamp is in sight of a seat within the render distance (plus the seat's own chunk) across, at
    /// any height, and out of sight of every seat past it; no seat sees nothing.
    #[test]
    fn a_lamp_is_in_sight_within_the_render_distance() {
        let lamp = (100, 70, 0);
        let near = glam::Vec3::new(100.5 + 3.0 * 16.0, 10.0, 0.5);
        let far = glam::Vec3::new(100.5 + 3.0 * 16.0 + 1.0, 70.0, 0.5);
        assert!(in_sight(&[near], lamp, 2), "48 blocks off at render distance 2 (and its own chunk)");
        assert!(!in_sight(&[far], lamp, 2), "49 blocks off is past it");
        assert!(in_sight(&[far, near], lamp, 2), "one seat in sight is enough");
        assert!(in_sight(&[far], lamp, 3));
        assert!(!in_sight(&[], lamp, 32), "no seat sees nothing");
    }

    /// D5 — a viewer reads "A line to another world." at an arch with a line that is not lit for them (lit,
    /// or dark: not the working arch), and nothing at the line that names them or at an arch with no line.
    #[test]
    fn a_visitor_reads_a_line_to_another_world() {
        assert_eq!(hover_line(Lamp::Lit, true), Some(A_LINE_ELSEWHERE));
        assert_eq!(hover_line(Lamp::Dark, true), Some(A_LINE_ELSEWHERE));
        assert_eq!(hover_line(Lamp::LitForYou, true), None, "the rider it names is not told it runs elsewhere");
        assert_eq!(hover_line(Lamp::Dark, false), None, "no line: no line");
    }
}
