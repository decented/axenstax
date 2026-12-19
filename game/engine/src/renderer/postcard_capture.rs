//! Trial postcards: draw one player's world view (no HUD, no egui, no
//! crosshair) into a small off-screen picture and read it back without ever
//! blocking. The world is drawn a second time through the same
//! `render_world_viewport` the frame uses, into a 16:9 target through a postcard
//! camera ([`postcard_view_proj`]): the player's view with a slightly wider lens, or
//! aimed at the trial's subject, so the picture is neither stretched, cropped to a
//! sliver on a portrait phone, nor covered by the completion card. Native polls the device each frame; on the web the map
//! callback lands on its own. Any failure is silent: the caller just gets no
//! postcard. The flow around it is `postcard_flow.rs`.

use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::Arc;

use super::{create_crosshair_buffer, create_depth_texture, render_world_viewport, Renderer};

/// Width the world is drawn at for a postcard (twice the stored width, so the
/// reduction averages 2×2 and smooths the 16-px textures).
const CAPTURE_W: u32 = 640;

const PENDING: u8 = 0;
const MAPPED: u8 = 1;
const FAILED: u8 = 2;

/// A capture in flight.
pub struct PostcardCapture {
    buffer: wgpu::Buffer,
    width: u32,
    height: u32,
    bytes_per_row: u32,
    bgra: bool,
    state: Arc<AtomicU8>,
}

/// What a poll found.
pub enum PostcardPoll {
    /// Nothing asked for, or nothing in flight.
    Idle,
    /// Still on the GPU.
    Pending,
    /// The frame, RGBA, `width`×`height`.
    Ready { rgba: Vec<u8>, width: u32, height: u32 },
    /// It could not be read back.
    Failed,
}

/// The capture size for a viewport aspect (width / height), even and bounded.
pub fn capture_size(aspect: f32) -> (u32, u32) {
    let aspect = if aspect.is_finite() && aspect > 0.1 { aspect.min(10.0) } else { 16.0 / 9.0 };
    let h = ((CAPTURE_W as f32 / aspect).round() as u32).clamp(64, 2048);
    (CAPTURE_W, h)
}

/// The postcard's own shape: every capture is drawn 16:9, whatever the screen, so a
/// portrait phone's picture is a landscape photograph and not a quarter of its view.
const POSTCARD_ASPECT: f32 = 16.0 / 9.0;
/// The postcard lens is a little wider than the player's (about 15%), so the
/// photograph has room round its subject.
const WIDEN: f32 = 0.87;

/// The projection's parts read back from a view-projection whose projection has the
/// usual perspective form (x scale, y scale, then depth `A`, `B` and `-1` in w), as
/// glam's right-handed perspectives do: (x scale, y scale, A, B).
fn projection_parts(view_proj: glam::Mat4) -> (f32, f32, f32, f32) {
    let (r0, r1, r2, r3) = (view_proj.row(0), view_proj.row(1), view_proj.row(2), view_proj.row(3));
    // The view's rows are unit vectors, so each row's length is that row's scale.
    let fx = r0.truncate().length();
    let fy = r1.truncate().length();
    let w = r3.truncate().length_squared().max(1e-12);
    let a = -r2.truncate().dot(r3.truncate()) / w;
    let b = r2.w + a * r3.w;
    (fx, fy, a, b)
}

/// The postcard camera: the player's view-projection redrawn 16:9 with a slightly wider
/// lens, keeping its vertical field of view, or (with `aim`, an eye and the point it
/// looks at) the same lens from that eye. Depth is unchanged.
pub fn postcard_view_proj(view_proj: glam::Mat4, aim: Option<(glam::Vec3, glam::Vec3)>) -> glam::Mat4 {
    let (fx, fy, a, b) = projection_parts(view_proj);
    if !(fx.is_finite() && fy.is_finite() && fx > 1e-6 && fy > 1e-6) {
        return view_proj;
    }
    let y = fy * WIDEN;
    let x = y / POSTCARD_ASPECT;
    match aim {
        Some((eye, at)) if (at - eye).length_squared() > 1e-4 => {
            let projection = glam::Mat4::from_cols(
                glam::Vec4::new(x, 0.0, 0.0, 0.0),
                glam::Vec4::new(0.0, y, 0.0, 0.0),
                glam::Vec4::new(0.0, 0.0, a, -1.0),
                glam::Vec4::new(0.0, 0.0, b, 0.0),
            );
            let up = if (at - eye).normalize().y.abs() > 0.98 { glam::Vec3::Z } else { glam::Vec3::Y };
            projection * glam::camera::rh::view::look_at_mat4(eye, at, up)
        }
        _ => glam::Mat4::from_diagonal(glam::Vec4::new(x / fx, y / fy, 1.0, 1.0)) * view_proj,
    }
}

impl Renderer {
    /// Start a postcard of player `player_index`'s view. `aspect` is that
    /// player's viewport width / height (the camera's projection is built for
    /// it). Returns false if one is already in flight, the player has no GPU
    /// state, or the surface format can't be read back.
    pub fn start_postcard_capture(&mut self, player_index: usize, aim: Option<(glam::Vec3, glam::Vec3)>) -> bool {
        if self.postcard_capture.is_some() {
            return false;
        }
        let bgra = match self.format {
            wgpu::TextureFormat::Bgra8Unorm | wgpu::TextureFormat::Bgra8UnormSrgb => true,
            wgpu::TextureFormat::Rgba8Unorm | wgpu::TextureFormat::Rgba8UnormSrgb => false,
            _ => return false,
        };
        // The held item and arm are not part of the photograph: hide them for this pass.
        let Some(held) = self.player_gpu.get_mut(player_index).map(|g| {
            (std::mem::take(&mut g.viewmodel_vertex_count), std::mem::take(&mut g.viewmodel_skin_vertex_count))
        }) else {
            return false;
        };
        let Some(gpu) = self.player_gpu.get(player_index) else { return false };
        let (width, height) = capture_size(POSTCARD_ASPECT);
        // Draw through the postcard camera, then put the player's own back for the frame.
        let view_proj = postcard_view_proj(gpu.last_view_proj, aim);
        self.queue.write_buffer(&gpu.camera_buffer, 0, bytemuck::cast_slice(&view_proj.to_cols_array()));
        let color = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("postcard_color"),
            size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: self.format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let color_view = color.create_view(&wgpu::TextureViewDescriptor::default());
        let depth_view = create_depth_texture(&self.device, width, height);
        let crosshair = create_crosshair_buffer(&self.device, width, height);
        let frustum = crate::camera::Frustum::from_view_proj(view_proj);
        let vp = crate::screen::ViewportRect { x: 0, y: 0, width, height };
        let mut encoder = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("postcard_encoder"),
        });
        let _ = render_world_viewport(
            &self.device,
            &mut encoder,
            &color_view,
            &depth_view,
            gpu,
            &vp,
            self.sky_color,
            true,
            &self.sky_pipeline,
            &self.render_pipeline,
            &self.water_pipeline,
            &self.transparent_pipeline,
            &self.transparent_depth_pipeline,
            &self.entity_pipeline,
            &self.avatar_pipeline,
            &self.wire_pipeline,
            &self.crack_pipeline,
            &self.crosshair_pipeline,
            &self.texture_bind_group,
            &self.skin_bind_group,
            &self.chunk_meshes,
            &self.water_meshes,
            &self.transparent_meshes,
            &self.cutout_meshes,
            &self.plant_pipeline,
            &self.plant_geo_vbuf,
            &self.plant_geo_ibuf,
            self.plant_geo_index_count,
            &self.plant_meshes,
            &self.particle_pipeline,
            &self.particle_geo_vbuf,
            &self.particle_geo_ibuf,
            self.particle_geo_index_count,
            &self.particle_instance_buffer,
            self.particle_count,
            &self.decal_pipeline,
            &self.decal_meshes,
            &self.micro_pipeline,
            &self.micro_geo,
            &self.micro_meshes,
            &self.micro_billboard_meshes,
            self.micro_lod_dist,
            self.chunk_draw_columns,
            &self.painting_pipeline,
            &self.paintings,
            &self.painting_textures,
            &self.painting_alpha_pipeline,
            &self.billboards,
            &frustum,
            &crosshair,
            false,
        );
        let bytes_per_row = (width * 4).div_ceil(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT)
            * wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
        let buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("postcard_staging"),
            size: (bytes_per_row * height) as u64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: &color,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(bytes_per_row),
                    rows_per_image: Some(height),
                },
            },
            wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
        );
        self.queue.submit(std::iter::once(encoder.finish()));
        let own = gpu.last_view_proj.to_cols_array();
        self.queue.write_buffer(&gpu.camera_buffer, 0, bytemuck::cast_slice(&own));
        if let Some(g) = self.player_gpu.get_mut(player_index) {
            (g.viewmodel_vertex_count, g.viewmodel_skin_vertex_count) = held;
        }
        let state = Arc::new(AtomicU8::new(PENDING));
        let flag = state.clone();
        buffer.slice(..).map_async(wgpu::MapMode::Read, move |result| {
            flag.store(if result.is_ok() { MAPPED } else { FAILED }, Ordering::Release);
        });
        self.postcard_capture = Some(PostcardCapture { buffer, width, height, bytes_per_row, bgra, state });
        true
    }

    /// Check the capture in flight. Never blocks.
    pub fn poll_postcard_capture(&mut self) -> PostcardPoll {
        let Some(cap) = self.postcard_capture.as_ref() else { return PostcardPoll::Idle };
        #[cfg(not(target_arch = "wasm32"))]
        let _ = self.device.poll(wgpu::PollType::Poll);
        match cap.state.load(Ordering::Acquire) {
            PENDING => PostcardPoll::Pending,
            MAPPED => {
                let cap = self.postcard_capture.take().expect("checked above");
                let rgba = {
                    let data = cap.buffer.slice(..).get_mapped_range();
                    unpad_rows(&data, cap.width, cap.height, cap.bytes_per_row, cap.bgra)
                };
                cap.buffer.unmap();
                PostcardPoll::Ready { rgba, width: cap.width, height: cap.height }
            }
            _ => {
                self.postcard_capture = None;
                PostcardPoll::Failed
            }
        }
    }

    /// Drop any capture in flight (a world change, a retry).
    pub fn cancel_postcard_capture(&mut self) {
        self.postcard_capture = None;
    }
}

/// Strip the row padding a buffer copy needs, swapping BGRA to RGBA if asked.
pub fn unpad_rows(data: &[u8], width: u32, height: u32, bytes_per_row: u32, bgra: bool) -> Vec<u8> {
    let row = (width * 4) as usize;
    let mut out = Vec::with_capacity(row * height as usize);
    for y in 0..height as usize {
        let start = y * bytes_per_row as usize;
        let Some(src) = data.get(start..start + row) else { break };
        if bgra {
            for p in src.as_chunks::<4>().0 {
                out.extend_from_slice(&[p[2], p[1], p[0], 255]);
            }
        } else {
            for p in src.as_chunks::<4>().0 {
                out.extend_from_slice(&[p[0], p[1], p[2], 255]);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn capture_size_follows_the_viewport_aspect() {
        assert_eq!(capture_size(16.0 / 9.0), (640, 360));
        assert_eq!(capture_size(1.6), (640, 400));
        assert_eq!(capture_size(f32::NAN), (640, 360));
        assert_eq!(capture_size(100.0).1, 64);
    }

    fn close(a: glam::Mat4, b: glam::Mat4) -> bool {
        a.to_cols_array().iter().zip(b.to_cols_array()).all(|(x, y)| (x - y).abs() < 1e-4)
    }

    #[test]
    fn a_portrait_view_becomes_a_wider_landscape_postcard_with_the_same_depth() {
        let fovy = 70f32.to_radians();
        let view = glam::camera::rh::view::look_at_mat4(glam::Vec3::new(3.0, 70.0, -2.0), glam::Vec3::new(10.0, 66.0, 9.0), glam::Vec3::Y);
        let portrait = glam::camera::rh::proj::directx::perspective(fovy, 390.0 / 844.0, 0.1, 500.0) * view;
        let card = postcard_view_proj(portrait, None);
        // The same camera through a 16:9 lens a little wider than the player's.
        let wider = 2.0 * ((fovy * 0.5).tan() / WIDEN).atan();
        let want = glam::camera::rh::proj::directx::perspective(wider, 16.0 / 9.0, 0.1, 500.0) * view;
        assert!(close(card, want), "{card:?}\n{want:?}");
        // What the player centred stays centred.
        let ahead = glam::Vec3::new(10.0, 66.0, 9.0);
        let p = card.project_point3(ahead);
        assert!(p.x.abs() < 1e-4 && p.y.abs() < 1e-4);
    }

    #[test]
    fn an_aimed_postcard_looks_at_its_subject_through_the_players_lens() {
        let fovy = 60f32.to_radians();
        let view = glam::camera::rh::view::look_at_mat4(glam::Vec3::ZERO, glam::Vec3::NEG_Z, glam::Vec3::Y);
        let player = glam::camera::rh::proj::directx::perspective(fovy, 1.6, 0.1, 400.0) * view;
        let eye = glam::Vec3::new(4.0, 72.0, 4.0);
        let subject = glam::Vec3::new(12.0, 66.0, -3.0);
        let card = postcard_view_proj(player, Some((eye, subject)));
        let wider = 2.0 * ((fovy * 0.5).tan() / WIDEN).atan();
        let want = glam::camera::rh::proj::directx::perspective(wider, 16.0 / 9.0, 0.1, 400.0) * glam::camera::rh::view::look_at_mat4(eye, subject, glam::Vec3::Y);
        assert!(close(card, want));
        let p = card.project_point3(subject);
        assert!(p.x.abs() < 1e-4 && p.y.abs() < 1e-4 && (0.0..1.0).contains(&p.z), "{p:?}");
    }

    #[test]
    fn rows_lose_their_padding_and_bgra_becomes_rgba() {
        // 2×2, padded rows of 12 bytes.
        let data = [
            1, 2, 3, 4, 5, 6, 7, 8, 0, 0, 0, 0, //
            9, 10, 11, 12, 13, 14, 15, 16, 0, 0, 0, 0,
        ];
        assert_eq!(
            unpad_rows(&data, 2, 2, 12, false),
            vec![1, 2, 3, 255, 5, 6, 7, 255, 9, 10, 11, 255, 13, 14, 15, 255]
        );
        assert_eq!(unpad_rows(&data, 2, 1, 12, true), vec![3, 2, 1, 255, 7, 6, 5, 255]);
    }
}
