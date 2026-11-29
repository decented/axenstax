//! Tier 3 S12a (D5, R-J3b2-3) — the Signal Lamp drawn per viewer: `Dark`, `Lit` or `LitForYou`, as a
//! coloured glass over the lamp block, drawn for each screen seat by the renderer (`Renderer::set_gate_lamps`).
//!
//! * A joined client draws what the authority told it (packet 83, per viewer: `LitForYou` only for the
//!   rider the line names while that rider is one of the host's current Kin/Kith contacts), at the lamp
//!   blocks of each told arch in the chunks it holds ([`joined`]).
//! * A world this machine owns (a plain local world, or a lending host's) draws its own lines ([`own_world`]):
//!   the working arch's lamp is `Lit` and every other line's `Dark`. A screen seat is never the far end its
//!   own world's line names, so it never sees `LitForYou` there; a `--no-lend` host's world has no working arch
//!   (the Gate is off), so its lamps are dark.
//!
//! Presentation only: the world, its block ids and its light are untouched (the lamp lights no block, J1).
//! Nothing here reads a persona, a runtime key or a pet name.

use crate::gates::{self, Cell, Lamp, LineContacts};
use crate::gates_wire::RemoteGates;
use crate::world::World;

/// The lamps of the world this machine owns, by lamp block: every line's arch with a valid layout, `Dark`
/// ones left out.
pub fn own_world(world: &World) -> Vec<(Cell, Lamp)> {
    let working = gates::working_arch(world).map(|(cell, _)| cell);
    let nobody = LineContacts::default();
    let mut out = Vec::new();
    for (keystone, line) in world.gates.lines() {
        push_lit(world, keystone, gates::lamp_for(working, keystone, &line, None, &nobody), &mut out);
    }
    out
}

/// The lamps a joined client draws: what the authority told it, at the lamp blocks of the arches in `world`
/// (the chunks it holds), `Dark` ones left out.
pub fn joined(world: &World, told: &RemoteGates) -> Vec<(Cell, Lamp)> {
    let mut out = Vec::new();
    for (keystone, lamp) in told.lit() {
        push_lit(world, keystone, lamp, &mut out);
    }
    out
}

fn push_lit(world: &World, keystone: Cell, lamp: Lamp, out: &mut Vec<(Cell, Lamp)>) {
    if lamp != Lamp::Dark {
        out.extend(gates::lamp_cells(world, keystone).into_iter().map(|cell| (cell, lamp)));
    }
}

/// The glass a lamp is drawn with (RGBA, blended over the block): warm amber for `Lit` (a line runs here),
/// green for `LitForYou` (the line here is yours); `Dark` draws nothing.
pub const fn colour(lamp: Lamp) -> Option<[f32; 4]> {
    match lamp {
        Lamp::Dark => None,
        Lamp::Lit => Some([1.0, 0.72, 0.20, 0.60]),
        Lamp::LitForYou => Some([0.25, 1.0, 0.35, 0.60]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The three looks are told apart: no glass when dark, amber (red and green over blue) when lit, green
    /// (green over red) when lit for you.
    #[test]
    fn the_lamp_has_three_looks() {
        assert_eq!(colour(Lamp::Dark), None);
        let lit = colour(Lamp::Lit).unwrap();
        let mine = colour(Lamp::LitForYou).unwrap();
        assert!(lit[0] > lit[2] && lit[1] > lit[2], "Lit is amber: {lit:?}");
        assert!(mine[1] > mine[0] && mine[1] > mine[2], "LitForYou is green: {mine:?}");
        assert!(lit[3] > 0.0 && mine[3] > 0.0);
    }
}
