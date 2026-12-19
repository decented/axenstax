//! A single, complete frame, with no surface or readback. Only the opt-in
//! native test drives this path. Keep the live culling, effects and HUD.

use super::Renderer;
use std::time::{Duration, Instant};

impl Renderer {
    pub(crate) fn rehearse_frame(&mut self) -> Duration {
        self.advance_animated_textures();
        let view = self
            .color_target
            .as_ref()
            .expect("the rehearsal requires a headless target")
            .create_view(&wgpu::TextureViewDescriptor::default());
        let screens = crate::screen::compute_screen_layout(1, self.width, self.height);
        let encoder = self.encode_world(&view, &screens);
        let screen = egui_wgpu::ScreenDescriptor {
            size_in_pixels: [self.width, self.height],
            pixels_per_point: self.egui.ctx.pixels_per_point(),
        };
        self.egui
            .paint_retained_frame(&self.device, &self.queue, encoder, &view, screen);
        let submitted = Instant::now();
        let _ = self
            .device
            .poll(wgpu::PollType::wait_indefinitely())
            .expect("GPU completion");
        submitted.elapsed()
    }

    /// One complete frame, world and the HUD the last game frame built, written to `path`
    /// (the Trials look inventory's in-trial pictures).
    pub(crate) fn render_retained_view_to_png(&mut self, path: &str) {
        let _ = self.rehearse_frame();
        self.save_color_target_png(path);
    }
}
