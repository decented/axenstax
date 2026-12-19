//! The six shelf emblems: small hand-drawn pixel pictures, one per shelf, in
//! place of the font's emoji (the hammer, leaf, bolt, blades, flower and flag).
//!
//! Each is 16 x 16 like the game's own textures: a dark outline, a dark lower
//! edge, the main fill and a light upper edge. They are drawn as one untextured
//! mesh of square pixels snapped to the screen's pixel grid, so they stay sharp
//! at any size and take no texture layer and no bytes in the web bundle. Draw
//! them at 16, 24, 32 or 48 points where the size is free to choose.

use crate::trials::TrialType;
use crate::trials_gallery::RowKind;

/// One emblem: 16 rows of 16 characters, `.` clear, every other character a
/// colour from `palette`.
pub(crate) struct Emblem {
    pub(crate) rows: [&'static str; 16],
    pub(crate) palette: &'static [(u8, [u8; 3])],
}

/// The emblem a shelf (or the clock row) wears.
pub(crate) fn for_row(kind: RowKind) -> &'static Emblem {
    match kind {
        RowKind::Shelf(t) => for_type(t),
        RowKind::Clock => &CLOCK,
    }
}

/// The emblem for a kind of trial (a race wears the chequered flag).
pub(crate) fn for_type(t: TrialType) -> &'static Emblem {
    match t {
        TrialType::Make => &MAKE,
        TrialType::Tend => &TEND,
        TrialType::Tech => &TECH,
        TrialType::Brave => &BRAVE,
        TrialType::Bloom => &BLOOM,
        TrialType::Race => &CLOCK,
    }
}

/// Paint `emblem` into the square at `rect`'s centre (the shorter side), each
/// pixel's edges on the screen's pixel grid. `fade` (0..1) multiplies its alpha.
pub(crate) fn paint(painter: &egui::Painter, rect: egui::Rect, emblem: &Emblem, fade: f32) {
    let side = rect.width().min(rect.height());
    if side <= 0.0 {
        return;
    }
    let ppp = painter.pixels_per_point();
    let snap = |v: f32| (v * ppp).round() / ppp;
    let origin = rect.center() - egui::Vec2::splat(side / 2.0);
    let edge = |i: usize, o: f32| snap(o + side * i as f32 / 16.0);
    let alpha = (fade.clamp(0.0, 1.0) * 255.0).round() as u8;
    let mut mesh = egui::Mesh::default();
    for (y, row) in emblem.rows.iter().enumerate() {
        let bytes = row.as_bytes();
        let mut x = 0;
        while x < bytes.len() {
            let c = bytes[x];
            let run = bytes[x..].iter().take_while(|&&b| b == c).count();
            if c != b'.' {
                let rgb = colour(emblem, c);
                let r = egui::Rect::from_min_max(
                    egui::pos2(edge(x, origin.x), edge(y, origin.y)),
                    egui::pos2(edge(x + run, origin.x), edge(y + 1, origin.y)),
                );
                mesh.add_colored_rect(r, egui::Color32::from_rgba_unmultiplied(rgb[0], rgb[1], rgb[2], alpha));
            }
            x += run;
        }
    }
    painter.add(egui::Shape::mesh(mesh));
}

/// Allocate a `size`-point square in `ui` and paint the shelf's emblem in it.
pub(crate) fn show(ui: &mut egui::Ui, kind: RowKind, size: f32) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(egui::Vec2::splat(size), egui::Sense::hover());
    paint(ui.painter(), rect, for_row(kind), 1.0);
    resp
}

/// The largest side up to `max` that keeps the 16 pixels even: a multiple of 16
/// points from 32 up, else 24, 16, or (below that) whatever fits.
pub(crate) fn crisp_side(max: f32) -> f32 {
    if max >= 32.0 {
        (max / 16.0).floor() * 16.0
    } else if max >= 24.0 {
        24.0
    } else if max >= 16.0 {
        16.0
    } else {
        max.max(0.0).floor()
    }
}

fn colour(emblem: &Emblem, c: u8) -> [u8; 3] {
    emblem.palette.iter().find(|(k, _)| *k == c).map_or([255, 0, 255], |(_, rgb)| *rgb)
}

/// Make: a copper hammer with an oak handle.
pub(crate) const MAKE: Emblem = Emblem {
    rows: [
        ".......oo.......",
        "......oB2o......",
        ".....oBbb2o.....",
        "....oBbbbb2o....",
        "....o2bbbbb2o...",
        ".....o2bbbbb2o..",
        "......o2bbbbb2o.",
        "......o12bbbbb2o",
        ".....oAa12bbbb2o",
        "....oAa1oo2bb2o.",
        "...oAa1o..o22o..",
        "..oAa1o....oo...",
        ".oAa1o..........",
        "o1a1o...........",
        ".o1o............",
        "..o.............",
    ],
    palette: &[
        (b'o', [43, 23, 9]),
        (b'A', [217, 164, 106]),
        (b'a', [168, 116, 63]),
        (b'1', [107, 68, 35]),
        (b'B', [255, 211, 160]),
        (b'b', [210, 123, 62]),
        (b'2', [142, 74, 34]),
    ],
};

/// Tend: two mint leaves on a stem, in a small clump of soil.
pub(crate) const TEND: Emblem = Emblem {
    rows: [
        "................",
        ".............oo.",
        ".oo.........oAAo",
        "oAAoo.....ooA11o",
        "o11AAoo..oAA1a1o",
        ".oA1aAAooAa1aa1o",
        ".o1a1a1o1a1aa1o.",
        "..o111a1o1a11o..",
        "...oo11C111oo...",
        ".....ooCCoo.....",
        "...oooo33oooo...",
        "..oBBBBBBBBBBo..",
        ".oBbbbbbbbbbbBo.",
        "o2bbbbbbbbbbbb2o",
        ".o222222222222o.",
        "..oooooooooooo..",
    ],
    palette: &[
        (b'o', [16, 38, 26]),
        (b'A', [198, 245, 200]),
        (b'a', [111, 207, 138]),
        (b'1', [47, 125, 74]),
        (b'C', [111, 207, 138]),
        (b'3', [47, 125, 74]),
        (b'B', [168, 118, 80]),
        (b'b', [122, 78, 46]),
        (b'2', [74, 44, 24]),
    ],
};

/// Tech: a gold lightning bolt with a cream upper edge.
pub(crate) const TECH: Emblem = Emblem {
    rows: [
        "........oA1o....",
        "........oA1o....",
        ".......oA1o.....",
        "......oAa1o.....",
        ".....oAa1o......",
        ".....oAa1oooo...",
        "....oAaaaAAA1o..",
        "...oAaaaaaa1o...",
        "..o1111aaa1o....",
        "...ooooAa1o.....",
        "......oAa1o.....",
        "......oA1o......",
        ".....oA1o.......",
        ".....o1o........",
        "......o.........",
        "................",
    ],
    palette: &[
        (b'o', [58, 38, 6]),
        (b'A', [255, 240, 201]),
        (b'a', [244, 193, 62]),
        (b'1', [176, 116, 24]),
    ],
};

/// Brave: two crossed silver blades with violet guards.
pub(crate) const BRAVE: Emblem = Emblem {
    rows: [
        "................",
        "...o........o...",
        "..o1o......o1o..",
        ".o1a1o....oAa1o.",
        "..o1a1o..oAa1o..",
        "...o1a1ooAa1o...",
        "....o1aAAa1o....",
        ".....oAaa1o.....",
        ".....oAaa1o.....",
        "..oooAa11a1ooo..",
        ".oB2o11oo11oB2o.",
        ".o222oo..ooB22o.",
        ".oC3B2o..oB2C3o.",
        "oCc322o..o223c3o",
        "o33ooo....ooo33o",
        ".oo..........oo.",
    ],
    palette: &[
        (b'o', [24, 18, 38]),
        (b'A', [255, 255, 255]),
        (b'a', [191, 200, 210]),
        (b'1', [111, 122, 136]),
        (b'B', [220, 194, 255]),
        (b'b', [155, 107, 224]),
        (b'2', [92, 55, 150]),
        (b'C', [168, 118, 80]),
        (b'c', [122, 78, 46]),
        (b'3', [74, 44, 24]),
    ],
};

/// Bloom: five pink petals round a golden centre.
pub(crate) const BLOOM: Emblem = Emblem {
    rows: [
        ".......oo.......",
        "......oAAo......",
        ".....oAaaAo.....",
        "...ooAaaaaAoo...",
        "..oDD1aaaa1CCo..",
        ".oDddD1111CccCo.",
        "oDdddd4BB3ccccCo",
        "o4ddd4BbbBCccc3o",
        ".o4dd4Bbb233c3o.",
        "..o4442bb2AA3o..",
        "..oCCCC22AaaAo..",
        "..oCcccCAaaa1o..",
        "..oCccc3Aaaa1o..",
        "..o3cc3311aa1o..",
        "...o33oooo11o...",
        "....oo....oo....",
    ],
    palette: &[
        (b'o', [58, 20, 38]),
        (b'A', [255, 214, 230]),
        (b'a', [242, 141, 181]),
        (b'1', [181, 82, 127]),
        (b'C', [255, 214, 230]),
        (b'c', [242, 141, 181]),
        (b'3', [181, 82, 127]),
        (b'D', [255, 214, 230]),
        (b'd', [242, 141, 181]),
        (b'4', [181, 82, 127]),
        (b'B', [255, 240, 168]),
        (b'b', [244, 193, 62]),
        (b'2', [176, 116, 24]),
    ],
};

/// Against the clock: a cream-and-red chequered flag on a wooden pole.
pub(crate) const CLOCK: Emblem = Emblem {
    rows: [
        ".oo.............",
        "oCCooo......ooo.",
        "oC3AAAooooooBBBo",
        "oC3aaaBBBAAAbbbo",
        "oC3aaabbbaaabbbo",
        "oC3bbbbbbaaaaaao",
        "oC3bbbaaabbbaaao",
        "oC3bbbaaabbbaaao",
        "oC3aaaaaabbbbbbo",
        "oC3aaabbbaaabbbo",
        "oC3111bbbaaa222o",
        "oC3ooo222111ooo.",
        "oC3o..oooooo....",
        "oC3o............",
        "oC3o............",
        ".oo.............",
    ],
    palette: &[
        (b'o', [43, 23, 9]),
        (b'A', [255, 250, 240]),
        (b'a', [255, 240, 201]),
        (b'1', [216, 199, 154]),
        (b'B', [229, 122, 100]),
        (b'b', [206, 89, 68]),
        (b'2', [138, 51, 38]),
        (b'C', [217, 164, 106]),
        (b'c', [168, 116, 63]),
        (b'3', [107, 68, 35]),
    ],
};

/// Every emblem, in shelf order (the clock last).
#[cfg(test)]
pub(crate) const ALL: [&Emblem; 6] = [&MAKE, &TEND, &TECH, &BRAVE, &BLOOM, &CLOCK];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_emblem_is_sixteen_square_and_fully_coloured() {
        for (i, e) in ALL.iter().enumerate() {
            assert_eq!(e.rows.len(), 16);
            for row in e.rows {
                assert_eq!(row.len(), 16, "emblem {i}: {row:?}");
                for c in row.bytes().filter(|&c| c != b'.') {
                    assert!(e.palette.iter().any(|(k, _)| *k == c), "emblem {i}: {:?} has no colour", c as char);
                }
            }
        }
    }

    #[test]
    fn every_emblem_fills_its_square_and_has_a_dark_outline_and_lower_edge() {
        let luma = |c: [u8; 3]| 0.299 * c[0] as f32 + 0.587 * c[1] as f32 + 0.114 * c[2] as f32;
        for (i, e) in ALL.iter().enumerate() {
            let lit: Vec<(usize, usize)> = e
                .rows
                .iter()
                .enumerate()
                .flat_map(|(y, r)| r.bytes().enumerate().filter(|(_, c)| *c != b'.').map(move |(x, _)| (x, y)))
                .collect();
            let w = lit.iter().map(|p| p.0).max().unwrap() - lit.iter().map(|p| p.0).min().unwrap() + 1;
            let h = lit.iter().map(|p| p.1).max().unwrap() - lit.iter().map(|p| p.1).min().unwrap() + 1;
            assert!(w.min(h) >= 12 && w.max(h) >= 15, "emblem {i} is {w} x {h}: it should fill its square");
            // The outline is the darkest colour, and darker than any fill.
            let outline = colour(e, b'o');
            for (k, rgb) in e.palette.iter().filter(|(k, _)| *k != b'o') {
                assert!(luma(outline) < luma(*rgb), "emblem {i}: {:?} is darker than the outline", *k as char);
            }
            // The lowest coloured pixel of each column is the outline.
            for x in 0..16 {
                if let Some(y) = (0..16).rev().find(|&y| e.rows[y].as_bytes()[x] != b'.') {
                    assert_eq!(e.rows[y].as_bytes()[x], b'o', "emblem {i}, column {x}");
                }
            }
        }
    }

    #[test]
    fn every_shelf_and_the_clock_has_its_own_emblem() {
        let mut seen: Vec<*const Emblem> = Vec::new();
        for spec in crate::trials_gallery::row_specs() {
            let e = for_row(spec.kind) as *const Emblem;
            assert!(!seen.contains(&e), "{:?} shares an emblem", spec.kind);
            seen.push(e);
        }
        assert_eq!(seen.len(), ALL.len());
    }
}
