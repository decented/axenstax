//! Embedded inventory artwork. A context owns one set of GPU pages across resource-pack reloads.
use std::sync::Arc;

use crate::item::Item;
use egui::{Color32, Painter, Rect, TextureId};

mod extra;
mod index {
    include!("../assets/icons/index.rs");
}

pub(crate) const HUD: u32 = 0x50000;

pub(crate) fn item_key(item: &Item) -> u32 {
    match item {
        Item::Block(id) => u32::from(*id),
        Item::Book(b) if b.is_signed() => extra::SIGNED,
        Item::Book(_) => 0x10000 + crate::item::MaterialId::Book as u32,
        Item::Material(id) => 0x10000 + *id as u32,
        Item::Tool(t) => 0x20000 + ((t.tool_type as u32) << 8) + t.material as u32,
        Item::Armour(a) => 0x30000 + ((a.slot as u32) << 8) + a.material as u32,
        Item::Plan(plan) => 0x40000 + u32::from(plan_stage(plan.develop_state)),
    }
}

pub(crate) fn plan_stage(state: crate::plan::DevelopState) -> u8 {
    match state {
        crate::plan::DevelopState::Developed => 4,
        crate::plan::DevelopState::Latent { exposure_ticks } => (u32::from(exposure_ticks) * 4
            / u32::from(crate::plan::DEVELOP_THRESHOLD_TICKS))
        .min(3) as u8,
    }
}

pub(crate) fn tile(key: u32) -> Option<u32> {
    index::KEYS.binary_search(&key).ok().map(|i| i as u32).or_else(|| extra::tile(key))
}

pub(crate) const SURFACE_START: u32 = index::KEYS.len() as u32;

/// Icons redrawn since the last full bake (`generate.py --patch`) live in small
/// lossless sheets, one cell per [`index::PATCH_KEYS`] entry in order, laid over
/// their cells as a page loads. A page is one lossy image, so re-encoding it to
/// change one icon would move every other icon on it a little; a patch leaves
/// the pages, and so every other icon, exactly as they were.
fn decode_patch(bytes: &'static [u8]) -> Option<image::RgbaImage> {
    (!bytes.is_empty()).then(|| image::load_from_memory(bytes).expect("embedded icon patch").into_rgba8())
}

/// Lay the patched cells that fall on `page` over it: `page` holds tiles
/// `first..first + count` in `across` columns of `size`-texel cells, and
/// `sheet` the patch cells in the same columns.
fn lay_patch(page: &mut image::RgbaImage, sheet: &image::RgbaImage, size: u32, across: u32, first: u32, count: u32) {
    for (j, key) in index::PATCH_KEYS.iter().enumerate() {
        let Some(i) = tile(*key).filter(|i| (first..first.saturating_add(count)).contains(i)) else { continue };
        let j = j as u32;
        let from = image::imageops::crop_imm(sheet, j % across * size, j / across * size, size, size).to_image();
        let at = i - first;
        image::imageops::replace(page, &from, i64::from(at % across * size), i64::from(at / across * size));
    }
}

/// Inventory page `n`, decoded, with its patched cells laid over it.
fn page_pixels(n: usize) -> image::RgbaImage {
    static PATCH: std::sync::OnceLock<Option<image::RgbaImage>> = std::sync::OnceLock::new();
    let mut pixels = image::load_from_memory(index::PAGES[n]).expect("embedded inventory page").into_rgba8();
    if let Some(sheet) = PATCH.get_or_init(|| decode_patch(index::PATCH_PAGE)) {
        let per_page = index::ACROSS * index::ACROSS;
        lay_patch(&mut pixels, sheet, index::CELL, index::ACROSS, n as u32 * per_page, per_page);
    }
    pixels
}

/// The held-item page (`held_art`, 32-texel cells in `columns` columns, one per
/// key in order), with its patched cells laid over it.
pub(crate) fn patch_held(page: &mut image::RgbaImage, columns: u32) {
    if let Some(sheet) = decode_patch(index::HELD_PATCH_PAGE) {
        lay_patch(page, &sheet, 32, columns, 0, u32::MAX);
    }
}

struct Page {
    texture: TextureId,
    size: egui::Vec2,
}

type Pages = Arc<Vec<Page>>;

fn id() -> egui::Id {
    egui::Id::new("inventory-art-pages")
}

pub(crate) fn paint(painter: &Painter, rect: Rect, key: u32) -> bool {
    let Some((texture, uv)) = tile_image(painter.ctx(), key) else { return false };
    painter.image(texture, rect, uv, Color32::WHITE);
    true
}

/// The uploaded page holding `key`'s picture and the picture's uv rect on it,
/// for a painter that draws it in its own shape (a Trials card turns it).
/// `None` before the pages are uploaded or for a key with no picture.
pub(crate) fn tile_image(ctx: &egui::Context, key: u32) -> Option<(TextureId, Rect)> {
    let tile = tile(key)?;
    let pages = ctx.data(|d| d.get_temp::<Pages>(id()))?;
    let per_page = index::ACROSS * index::ACROSS;
    let page = pages.get((tile / per_page) as usize)?;
    let col = tile % index::ACROSS;
    let row = (tile % per_page) / index::ACROSS;
    let uv = |inset| {
        egui::pos2(
            (col * index::CELL + inset) as f32 / page.size.x,
            (row * index::CELL + inset) as f32 / page.size.y,
        )
    };
    Some((page.texture, Rect::from_min_max(uv(4), uv(index::CELL - 4))))
}

pub(crate) fn upload(
    ctx: &egui::Context,
    renderer: &mut egui_wgpu::Renderer,
    device: &wgpu::Device,
    queue: &wgpu::Queue,
) {
    if ctx.data(|d| d.get_temp::<Pages>(id()).is_some()) {
        return;
    }
    let pages = (0..index::PAGES.len())
        .map(page_pixels)
        .chain(std::iter::once_with(extra::page))
        .map(|mut pixels| {
            let size = egui::vec2(pixels.width() as f32, pixels.height() as f32);
            // egui blends gamma-encoded premultiplied colours. Filter those colours at every level.
            for p in pixels.pixels_mut() {
                let alpha = u16::from(p[3]);
                for c in &mut p.0[..3] {
                    *c = ((u16::from(*c) * alpha + 127) / 255) as u8;
                }
            }
            let extent = |w, h| wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            };
            let texture = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("inventory art"),
                size: extent(pixels.width(), pixels.height()),
                mip_level_count: 4,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            });
            for mip in 0..4 {
                let (w, h) = pixels.dimensions();
                queue.write_texture(
                    wgpu::TexelCopyTextureInfo {
                        mip_level: mip,
                        ..texture.as_image_copy()
                    },
                    &pixels,
                    wgpu::TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(w * 4),
                        rows_per_image: Some(h),
                    },
                    extent(w, h),
                );
                if mip < 3 {
                    pixels = image::imageops::resize(
                        &pixels,
                        w / 2,
                        h / 2,
                        image::imageops::FilterType::Triangle,
                    );
                }
            }
            let texture = renderer.register_native_texture_with_sampler_options(
                device,
                &texture.create_view(&Default::default()),
                wgpu::SamplerDescriptor {
                    min_filter: wgpu::FilterMode::Linear,
                    mag_filter: wgpu::FilterMode::Linear,
                    mipmap_filter: wgpu::MipmapFilterMode::Linear,
                    ..Default::default()
                },
            );
            Page { texture, size }
        })
        .collect();
    ctx.data_mut(|d| d.insert_temp(id(), Arc::new(pages) as Pages));
}

pub(crate) fn frame(p: &egui::Painter, rect: Rect, selected: bool, offhand: bool) {
    let colour = |r, g, b| Color32::from_rgb(r, g, b);
    let fill = if selected {
        colour(44, 61, 57)
    } else {
        Color32::from_rgba_unmultiplied(20, 37, 40, 235)
    };
    let edge = if selected {
        colour(245, 194, 119)
    } else {
        colour(86, 103, 101)
    };
    p.rect_filled(rect, 5., fill);
    let inner = rect.shrink(1.65);
    p.rect_stroke(
        rect,
        5.,
        egui::Stroke::new(if selected { 2.0_f32 } else { 1.0_f32 }, edge),
        egui::StrokeKind::Inside,
    );
    p.rect_stroke(
        inner,
        4.,
        egui::Stroke::new(1.0_f32, colour(41, 57, 59)),
        egui::StrokeKind::Inside,
    );
    if selected {
        let mid = rect.center().x;
        let y = rect.top();
        p.add(egui::Shape::convex_polygon(
            vec![
                egui::pos2(mid - 5., y + 1.),
                egui::pos2(mid + 5., y + 1.),
                egui::pos2(mid, y + 5.),
            ],
            edge,
            egui::Stroke::NONE,
        ));
    }
    if offhand {
        let a = rect.left_top() + egui::vec2(4., 4.);
        p.line_segment(
            [a, a + egui::vec2(8., 0.)],
            egui::Stroke::new(2.0_f32, colour(180, 135, 85)),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_inventory_entry_and_hud_state_has_art() {
        let registry = crate::block::BlockRegistry::new();
        let missing: Vec<_> = crate::inventory_explorer::enumerate_all_items(&registry)
            .into_iter()
            .filter(|e| tile(item_key(&e.item)).is_none())
            .map(|e| e.label)
            .collect();
        assert!(missing.is_empty(), "Missing inventory artwork: {missing:?}");
        for key in (0x40000..=0x40004).chain(HUD..=HUD + 7) {
            assert!(tile(key).is_some(), "missing {key:x}");
        }
        assert!(index::KEYS.windows(2).all(|pair| pair[0] < pair[1]));
    }

    /// A patch changes its own icons' cells and nothing else: every other cell of
    /// every page is exactly the page as encoded, and both patch sheets hold a
    /// cell for every patched key.
    #[test]
    fn a_patch_changes_only_its_own_icons() {
        assert!(index::PATCH_KEYS.windows(2).all(|pair| pair[0] < pair[1]));
        assert!(index::PATCH_KEYS.iter().all(|k| tile(*k).is_some()), "a patched key is an icon");
        let per_page = index::ACROSS * index::ACROSS;
        let cells = |n: u32, across: u32, size: u32| (n.div_ceil(across) * size, across.min(n.max(1)) * size);
        if let Some(sheet) = decode_patch(index::PATCH_PAGE) {
            let (h, _) = cells(index::PATCH_KEYS.len() as u32, index::ACROSS, index::CELL);
            assert!(sheet.width() == index::ACROSS * index::CELL && sheet.height() >= h);
        }
        if let Some(sheet) = decode_patch(index::HELD_PATCH_PAGE) {
            let (h, _) = cells(index::PATCH_KEYS.len() as u32, 32, 32);
            assert!(sheet.width() == 32 * 32 && sheet.height() >= h);
        }
        let patched: Vec<u32> = index::PATCH_KEYS.iter().filter_map(|k| tile(*k)).collect();
        for n in 0..index::PAGES.len() {
            let base = image::load_from_memory(index::PAGES[n]).unwrap().into_rgba8();
            let laid = page_pixels(n);
            assert_eq!(base.dimensions(), laid.dimensions());
            for (x, y, p) in laid.enumerate_pixels() {
                let i = n as u32 * per_page + y / index::CELL * index::ACROSS + x / index::CELL;
                if !patched.contains(&i) {
                    assert_eq!(p, base.get_pixel(x, y), "page {n} texel ({x}, {y}) moved");
                }
            }
        }
        for key in index::PATCH_KEYS {
            let i = tile(*key).unwrap();
            let n = (i / per_page) as usize;
            let (cx, cy) = (i % index::ACROSS * index::CELL, (i % per_page) / index::ACROSS * index::CELL);
            let base = image::load_from_memory(index::PAGES[n]).unwrap().into_rgba8();
            let laid = page_pixels(n);
            let differs = (0..index::CELL).any(|y| (0..index::CELL).any(|x| laid.get_pixel(cx + x, cy + y) != base.get_pixel(cx + x, cy + y)));
            assert!(differs, "patch {key:#x} shows its new picture");
        }
    }
}

/// Snapshot the same patched pages the HUD uploads once for the whole review.
#[cfg(all(test, not(target_arch = "wasm32")))]
pub(crate) fn review_icons() -> impl Fn(u32) -> image::RgbaImage {
    let pages: Vec<_> = (0..index::PAGES.len()).map(page_pixels).chain(std::iter::once_with(extra::page)).collect();
    move |key| {
        let tile = tile(key).expect("inventory artwork");
        let n = index::ACROSS;
        let cell = index::CELL;
        image::imageops::crop_imm(&pages[(tile / (n * n)) as usize], tile % n * cell, tile / n % n * cell, cell, cell).to_image()
    }
}
