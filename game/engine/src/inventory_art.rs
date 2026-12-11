//! Embedded inventory artwork. A context owns one set of GPU pages across resource-pack reloads.
use std::sync::Arc;

use crate::item::Item;
use egui::{Color32, Painter, Rect, TextureId};

mod index {
    include!("../assets/icons/index.rs");
}

pub(crate) const HUD: u32 = 0x50000;

pub(crate) fn item_key(item: &Item) -> u32 {
    match item {
        Item::Block(id) => u32::from(*id),
        // BRIDGE: a book is drawn with the Leather picture (its cover) — replace when a book motif is
        // drawn into the atlas (game/textures/icons-src: catalogue row 100aa, `generate.py`).
        Item::Material(crate::item::MaterialId::Book) | Item::Book(_) => 0x10000 + crate::item::MaterialId::Leather as u32,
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
    index::KEYS.binary_search(&key).ok().map(|i| i as u32)
}

pub(crate) const SURFACE_START: u32 = index::KEYS.len() as u32;

struct Page {
    texture: TextureId,
    size: egui::Vec2,
}

type Pages = Arc<Vec<Page>>;

fn id() -> egui::Id {
    egui::Id::new("inventory-art-pages")
}

pub(crate) fn paint(painter: &Painter, rect: Rect, key: u32) -> bool {
    let Some(tile) = tile(key) else { return false };
    let Some(pages) = painter.ctx().data(|d| d.get_temp::<Pages>(id())) else {
        return false;
    };
    let per_page = index::ACROSS * index::ACROSS;
    let page = &pages[(tile / per_page) as usize];
    let col = tile % index::ACROSS;
    let row = (tile % per_page) / index::ACROSS;
    let uv = |inset| {
        egui::pos2(
            (col * index::CELL + inset) as f32 / page.size.x,
            (row * index::CELL + inset) as f32 / page.size.y,
        )
    };
    painter.image(
        page.texture,
        rect,
        Rect::from_min_max(uv(4), uv(index::CELL - 4)),
        Color32::WHITE,
    );
    true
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
    let pages = index::PAGES
        .iter()
        .map(|bytes| {
            let mut pixels = image::load_from_memory(bytes)
                .expect("embedded inventory page")
                .into_rgba8();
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
}
