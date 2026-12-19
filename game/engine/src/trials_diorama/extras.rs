//! A Trials card's illustration layer over its blocks: the game's own item
//! pictures (the inventory artwork: a bone, a fishing rod, a sword) and a few
//! small drawn marks (a lamp's glow, a fishing line and its float, a flag,
//! speed lines). UI only: the island builds a card's blocks, never these.
//! Pure geometry here (where each sits and how far it reaches on screen);
//! `trials_diorama_ui` draws them.

use super::project;

/// Sixteenths of a block to blocks.
pub fn blocks(at: [i16; 3]) -> [f32; 3] {
    at.map(|v| v as f32 / 16.0)
}

/// Where a point of the diorama lands on screen (unit scale).
pub fn screen(at: [i16; 3]) -> [f32; 2] {
    let [x, y, z] = blocks(at);
    project(x, y, z)
}

/// An inventory picture standing in the scene, upright and facing the viewer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ItemArt {
    /// The inventory artwork's key (`inventory_art::item_key`).
    pub key: u32,
    /// Its centre, in sixteenths of a block.
    pub at: [i16; 3],
    /// Its width, in percent of a block's width on screen.
    pub size: u16,
    /// Turned clockwise by this many degrees.
    pub turn: i16,
    /// Mirrored left to right.
    pub flip: bool,
    /// The height (sixteenths) of the surface under it, for a small shadow.
    pub shadow: Option<i16>,
    /// Sixteenths added to its paint-order depth.
    pub order: i16,
}

/// Half the width of an item's picture on screen (unit scale), before turning.
pub fn item_half(i: &ItemArt) -> f32 {
    // A block is 2 units wide on screen.
    i.size as f32 / 100.0
}

/// An item's screen bounds `[min_x, min_y, max_x, max_y]` (unit scale).
pub fn item_bounds(i: &ItemArt) -> [f32; 4] {
    let c = screen(i.at);
    let a = (i.turn as f32).to_radians();
    // The artwork fills about 80% of its square.
    let h = item_half(i) * 0.82 * (a.cos().abs() + a.sin().abs()).min(1.42);
    [c[0] - h, c[1] - h, c[0] + h, c[1] + h]
}

/// The kinds of small drawn mark.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MarkKind {
    /// A soft warm glow round a light (a lamp, a furnace's mouth, lava).
    Glow,
    /// A few bright sparks.
    Sparks,
    /// A line from `at` to `to` that sags by `size` (a fishing line, a rope, a
    /// signal running down a cable).
    Line,
    /// A fishing float, red over cream.
    Bobber,
    /// A pennant on a pole, its foot at `at`.
    Flag,
    /// Three short speed lines trailing from `at`, away from `to`.
    Speed,
    /// Two short strokes under `at`: something moving down into place.
    Motion,
    /// Rings on a water surface round `at`.
    Ripple,
    /// A short stream of water from `at` to `to`.
    Fall,
    /// Two round eyes, looking out of the card.
    Eyes,
    /// An open book lying flat, cream pages and a brown cover.
    Book,
    /// A striped market awning along the top front edge of a block, its left
    /// end at `at`, `size` blocks long.
    Awning,
    /// A chequered start line lying on the ground from `at` to `to`.
    Stripe,
}

impl MarkKind {
    pub fn from_name(name: &str) -> Option<MarkKind> {
        Some(match name {
            "glow" => MarkKind::Glow,
            "sparks" => MarkKind::Sparks,
            "line" => MarkKind::Line,
            "bobber" => MarkKind::Bobber,
            "flag" => MarkKind::Flag,
            "speed" => MarkKind::Speed,
            "motion" => MarkKind::Motion,
            "ripple" => MarkKind::Ripple,
            "fall" => MarkKind::Fall,
            "eyes" => MarkKind::Eyes,
            "book" => MarkKind::Book,
            "awning" => MarkKind::Awning,
            "stripe" => MarkKind::Stripe,
            _ => return None,
        })
    }

    /// The colour a mark takes when its scene names none.
    pub fn default_colour(self) -> [u8; 3] {
        match self {
            MarkKind::Glow | MarkKind::Sparks => [0xf4, 0xc1, 0x6f],
            MarkKind::Line => [0xe6, 0xe0, 0xd1],
            MarkKind::Bobber | MarkKind::Flag => [0xce, 0x59, 0x44],
            MarkKind::Speed | MarkKind::Motion => [0xff, 0xf0, 0xc9],
            MarkKind::Ripple | MarkKind::Fall => [0xa8, 0xd1, 0xd8],
            MarkKind::Eyes => [0x24, 0x2c, 0x2e],
            MarkKind::Book => [0x8a, 0x55, 0x33],
            MarkKind::Awning => [0xd2, 0x7b, 0x3e],
            MarkKind::Stripe => [0x30, 0x3a, 0x39],
        }
    }
}

/// A drawn mark in the scene.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mark {
    pub kind: MarkKind,
    /// Its anchor, in sixteenths of a block.
    pub at: [i16; 3],
    /// Its far end (a line, a stream, a start line, the way a runner goes), in
    /// sixteenths; the anchor when it has none.
    pub to: [i16; 3],
    /// Its size, in percent (what that measures depends on the kind).
    pub size: u16,
    pub colour: [u8; 3],
    /// Sixteenths added to its paint-order depth.
    pub order: i16,
}

impl Mark {
    pub fn scale(&self) -> f32 {
        self.size as f32 / 100.0
    }
}

/// The middle of a sagging line from `a` to `b` (unit-scale screen points).
pub fn sag_point(a: [f32; 2], b: [f32; 2], sag: f32) -> [f32; 2] {
    [(a[0] + b[0]) * 0.5, (a[1] + b[1]) * 0.5 + sag]
}

/// The book's four page corners (unit-scale screen points, a flat book lying
/// on the ground round `c`, half-size `s`): left page then right page.
pub fn book_pages(c: [f32; 2], s: f32) -> [[[f32; 2]; 4]; 2] {
    let p = |dx: f32, dy: f32| [c[0] + dx * s, c[1] + dy * s];
    [
        [p(-1.0, -0.05), p(0.0, -0.42), p(0.0, 0.08), p(-1.0, 0.45)],
        [p(0.0, -0.42), p(1.0, -0.05), p(1.0, 0.45), p(0.0, 0.08)],
    ]
}

/// A mark's screen bounds (unit scale), or `None` for one too soft to count
/// (a glow may spill over the edge of the picture).
pub fn mark_bounds(m: &Mark) -> Option<[f32; 4]> {
    let a = screen(m.at);
    let b = screen(m.to);
    let s = m.scale();
    let around = |c: [f32; 2], rx: f32, ry: f32| [c[0] - rx, c[1] - ry, c[0] + rx, c[1] + ry];
    let span = |pts: &[[f32; 2]], pad: f32| {
        let mut r = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
        for p in pts {
            r = [r[0].min(p[0]), r[1].min(p[1]), r[2].max(p[0]), r[3].max(p[1])];
        }
        [r[0] - pad, r[1] - pad, r[2] + pad, r[3] + pad]
    };
    Some(match m.kind {
        MarkKind::Glow => return None,
        MarkKind::Sparks => around(a, 0.5 * s, 0.5 * s),
        MarkKind::Line => span(&[a, b, sag_point(a, b, s)], 0.05),
        MarkKind::Bobber => around(a, 0.16 * s, 0.16 * s),
        MarkKind::Flag => [a[0] - 0.05, a[1] - 1.3 * s, a[0] + 0.7 * s, a[1]],
        MarkKind::Speed => around(a, 1.0 * s, 0.4 * s),
        MarkKind::Motion => [a[0] - 0.35 * s, a[1], a[0] + 0.35 * s, a[1] + 0.6 * s],
        MarkKind::Ripple => around(a, 0.9 * s, 0.45 * s),
        MarkKind::Fall => span(&[a, b], 0.15 * s),
        MarkKind::Eyes => around(a, 0.42 * s, 0.18 * s),
        MarkKind::Book => {
            let [l, r] = book_pages(a, s);
            span(&[l[0], l[1], l[3], r[1], r[2]], 0.08 * s)
        }
        MarkKind::Awning => {
            let [x, y, z] = blocks(m.at);
            let pts = [project(x, y, z), project(x + s, y, z), project(x, y - 0.35, z + 0.45), project(x + s, y - 0.35, z + 0.45)];
            span(&pts, 0.05)
        }
        MarkKind::Stripe => span(&[a, b], 0.3),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mark(kind: MarkKind) -> Mark {
        Mark { kind, at: [16, 16, 16], to: [32, 8, 16], size: 100, colour: kind.default_colour(), order: 0 }
    }

    #[test]
    fn every_mark_kind_round_trips_its_name() {
        for name in [
            "glow", "sparks", "line", "bobber", "flag", "speed", "motion", "ripple", "fall", "eyes", "book",
            "awning", "stripe",
        ] {
            let k = MarkKind::from_name(name).unwrap_or_else(|| panic!("{name}"));
            if k != MarkKind::Glow {
                assert!(mark_bounds(&mark(k)).is_some(), "{name}");
            }
        }
        assert_eq!(MarkKind::from_name("glitter"), None);
    }

    #[test]
    fn a_glow_never_widens_the_scene() {
        assert_eq!(mark_bounds(&mark(MarkKind::Glow)), None);
    }

    #[test]
    fn a_line_reaches_both_ends_and_its_sag() {
        let m = mark(MarkKind::Line);
        let b = mark_bounds(&m).unwrap();
        let (a, z) = (screen(m.at), screen(m.to));
        for p in [a, z, sag_point(a, z, 1.0)] {
            assert!(p[0] >= b[0] && p[0] <= b[2] && p[1] >= b[1] && p[1] <= b[3], "{p:?} {b:?}");
        }
    }

    #[test]
    fn an_item_grows_with_its_size_and_a_turn() {
        let i = ItemArt { key: 0, at: [0, 0, 0], size: 100, turn: 0, flip: false, shadow: None, order: 0 };
        let w = |i: &ItemArt| {
            let b = item_bounds(i);
            b[2] - b[0]
        };
        assert!(w(&ItemArt { size: 200, ..i }) > 1.9 * w(&i));
        assert!(w(&ItemArt { turn: 45, ..i }) > w(&i));
    }
}
