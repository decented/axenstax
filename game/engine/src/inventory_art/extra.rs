//! The two scythes and the two book covers use the actual hand models as
//! their inventory art. A single orthographic snapshot at atlas upload
//! keeps the existing lossy pages byte-identical.
use super::index::{ACROSS, CELL, PAGES};
use crate::{crafting::ToolType, item::MaterialId};
use glam::{Mat3, Vec2, Vec3};
use image::{Rgba, RgbaImage};

const BOOK: u32 = 0x10000 + MaterialId::Book as u32;
pub(super) const SIGNED: u32 = 0x60000;
const SCYTHE: u32 = 0x20000 + ((ToolType::Scythe as u32) << 8);
const KEYS: [u32; 4] = [BOOK, SIGNED, SCYTHE, SCYTHE + 2];

pub(super) fn tile(key: u32) -> Option<u32> {
    KEYS.iter()
        .position(|k| *k == key)
        .map(|i| PAGES.len() as u32 * ACROSS * ACROSS + i as u32)
}

pub(super) fn page() -> RgbaImage {
    let mut page = RgbaImage::new(CELL * KEYS.len() as u32, CELL);
    for (n, key) in KEYS.into_iter().enumerate() {
        let (mesh, turn) = if matches!(key, BOOK | SIGNED) {
            (
                crate::held_art::book_cover(key == SIGNED),
                Mat3::from_rotation_z(-0.21)
                    * Mat3::from_rotation_x(0.32)
                    * Mat3::from_rotation_y(-0.48),
            )
        } else {
            (
                crate::held_art::scythe_icon((key - SCYTHE) as u16),
                Mat3::from_rotation_z(-0.43) * Mat3::from_rotation_y(-0.23),
            )
        };
        let points: Vec<_> = mesh.iter().map(|v| turn * Vec3::from(v.position)).collect();
        let (lo, hi) = points.iter().fold(
            (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY)),
            |(l, h), &v| (l.min(v), h.max(v)),
        );
        let scale = (CELL as f32 - 14.) / (hi - lo).truncate().max_element();
        let screen = |p: Vec3| {
            (p - (lo + hi) * 0.5) * Vec3::new(scale, -scale, scale) + Vec3::splat(CELL as f32 * 0.5)
        };
        let mut depth = vec![f32::NEG_INFINITY; (CELL * CELL) as usize];
        for (tri, vertices) in points
            .as_chunks::<3>()
            .0
            .iter()
            .zip(mesh.as_chunks::<3>().0)
        {
            let normal = turn * Vec3::from(vertices[0].normal);
            if normal.z <= 0. {
                continue;
            }
            let [a, b, c] = [screen(tri[0]), screen(tri[1]), screen(tri[2])];
            let [ab, ac] = [(b - a).truncate(), (c - a).truncate()];
            let area = ab.perp_dot(ac);
            if area.abs() < 0.001 {
                continue;
            }
            let min = a.min(b).min(c).floor();
            let max = a.max(b).max(c).ceil();
            let base = crate::held_art::surface_colour(vertices[0].tex_layer);
            let light = 0.76 + 0.40 * normal.dot(Vec3::new(-0.4, 0.55, 0.73));
            for y in min.y as u32..max.y as u32 {
                for x in min.x as u32..max.x as u32 {
                    let p = Vec2::new(x as f32 + 0.5, y as f32 + 0.5) - a.truncate();
                    let u = p.perp_dot(ac) / area;
                    let v = ab.perp_dot(p) / area;
                    if u < -0.0001 || v < -0.0001 || u + v > 1.0001 {
                        continue;
                    }
                    let z = a.z + (b.z - a.z) * u + (c.z - a.z) * v;
                    let seen = &mut depth[(y * CELL + x) as usize];
                    if z <= *seen {
                        continue;
                    }
                    *seen = z;
                    let [r, g, b] = base.map(|value| (value as f32 * light) as u8);
                    page.put_pixel(n as u32 * CELL + x, y, Rgba([r, g, b, 255]));
                }
            }
        }
    }
    // A dark keyline keeps the metal readable on a lit hotbar slot.
    let art = page.clone();
    for (x, y, pixel) in page.enumerate_pixels_mut() {
        if pixel[3] == 0
            && x > 0
            && y > 0
            && y < CELL - 1
            && x < CELL * KEYS.len() as u32 - 1
            && [(x - 1, y), (x + 1, y), (x, y - 1), (x, y + 1)]
                .iter()
                .any(|&(u, v)| art.get_pixel(u, v)[3] != 0)
        {
            *pixel = Rgba([48, 37, 32, 255]);
        }
    }
    page
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn covers_and_scythes_are_four_distinct_icons_with_a_clear_margin() {
        let page = page();
        let mut icons = std::collections::HashSet::new();
        for (i, key) in KEYS.into_iter().enumerate() {
            let tile = super::super::tile(key).unwrap();
            assert_eq!(tile / (ACROSS * ACROSS), PAGES.len() as u32);
            let art = image::imageops::crop_imm(&page, i as u32 * CELL, 0, CELL, CELL).to_image();
            assert!(art.pixels().filter(|p| p[3] != 0).count() > 500);
            assert!(
                art.enumerate_pixels().all(|(x, y, p)| p[3] == 0
                    || ((4..CELL - 4).contains(&x) && (4..CELL - 4).contains(&y)))
            );
            assert!(icons.insert(art.into_raw()));
        }
    }
}
