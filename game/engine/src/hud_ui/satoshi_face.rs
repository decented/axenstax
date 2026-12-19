//! Satoshi's portrait: his own 16 x 16 face tile (`assets/look/entity/satoshi/head_front.png`,
//! the same pixels his model wears), drawn with nearest sampling on warm parchment inside a
//! dark copper frame. One look for every place he speaks from: the trial briefing, the Steps
//! tip and (through [`paint_portrait`]) any other panel that wants him.

use crate::brand;
use egui::{Color32, Context, Id, Painter, Rect, Stroke, TextureHandle, TextureOptions};

/// The built-in look key of his face.
const FACE_KEY: &str = "entity/satoshi/head_front";
/// Warm parchment behind the face (the proposed warm cream, a little darker so the
/// pale beard still reads against it).
pub(crate) const PARCHMENT: Color32 = Color32::from_rgb(242, 226, 190);
/// The frame: copper, darkened so it sits on the dark panels without glowing.
pub(crate) const FRAME: Color32 = Color32::from_rgb(140, 78, 38);

/// His face as an egui texture, decoded once per context. `None` only if the tile is
/// missing or does not decode (a test proves it does); the caller then paints the
/// parchment and frame alone.
pub(crate) fn texture(ctx: &Context) -> Option<TextureHandle> {
    let id = Id::new("satoshi_face_texture");
    if let Some(tex) = ctx.data(|d| d.get_temp::<TextureHandle>(id)) {
        return Some(tex);
    }
    let png = crate::look_art::TILES.iter().find(|(key, _)| *key == FACE_KEY).map(|(_, png)| *png)?;
    let img = image::load_from_memory(png).ok()?.to_rgba8();
    let size = [img.width() as usize, img.height() as usize];
    let tex = ctx.load_texture(
        "satoshi_face",
        egui::ColorImage::from_rgba_unmultiplied(size, img.as_raw()),
        TextureOptions::NEAREST,
    );
    ctx.data_mut(|d| d.insert_temp(id, tex.clone()));
    Some(tex)
}

/// Paint the framed portrait filling `rect` (square). The face is drawn at a whole
/// multiple of its 16 pixels when the frame allows, so every texel stays square.
pub(crate) fn paint_portrait(ctx: &Context, painter: &Painter, rect: Rect) {
    let radius = (rect.width() * 0.16).clamp(3.0, 8.0);
    painter.rect_filled(rect.translate(egui::vec2(0.0, 2.0)), radius, Color32::from_black_alpha(90));
    painter.rect_filled(rect, radius, FRAME);
    let inner = rect.shrink((rect.width() * 0.08).clamp(2.0, 4.0));
    painter.rect_filled(inner, (radius - 2.0).max(1.0), PARCHMENT);
    let face_room = inner.shrink(1.0).width();
    let side = if face_room >= 16.0 { (face_room / 16.0).floor() * 16.0 } else { face_room };
    let face = Rect::from_center_size(inner.center(), egui::Vec2::splat(side));
    if let Some(tex) = texture(ctx) {
        painter.image(
            tex.id(),
            face,
            Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0)),
            Color32::WHITE,
        );
    }
    painter.rect_stroke(
        rect,
        radius,
        Stroke::new(1.0_f32, brand::with_alpha(brand::LANTERN, 110)),
        egui::StrokeKind::Inside,
    );
}

/// A short, squared speech-bubble tail from the portrait's right edge into a bubble
/// whose left edge is at `bubble_left`, at height `y`.
pub(crate) fn paint_tail(painter: &Painter, bubble_left: f32, y: f32, fill: Color32, stroke: Stroke) {
    let tip = egui::pos2(bubble_left - 7.0, y);
    let top = egui::pos2(bubble_left + 1.0, y - 6.0);
    let bottom = egui::pos2(bubble_left + 1.0, y + 6.0);
    painter.add(egui::Shape::convex_polygon(vec![top, tip, bottom], fill, Stroke::NONE));
    painter.line_segment([top, tip], stroke);
    painter.line_segment([tip, bottom], stroke);
}

#[cfg(test)]
mod tests {
    #[test]
    fn his_face_tile_is_built_in_and_decodes_at_sixteen_pixels() {
        let png = crate::look_art::TILES
            .iter()
            .find(|(key, _)| *key == super::FACE_KEY)
            .map(|(_, png)| *png)
            .expect("Satoshi's face is a built-in tile");
        let img = image::load_from_memory(png).unwrap();
        assert_eq!((img.width(), img.height()), (16, 16));
        let ctx = egui::Context::default();
        assert!(super::texture(&ctx).is_some());
    }
}
