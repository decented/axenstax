//! egui integration — manages egui context, winit event handling, and wgpu rendering.
//!
//! Provides the bridge between winit input, egui UI building, and wgpu rendering.
//! Block textures from the atlas are uploaded as egui managed textures for inventory display.

use winit::window::Window;

/// Choose at most one cue per UI pass. Egui records real widget interactions
/// for mouse, keyboard, touch and injected controller keys alike. In particular,
/// a slider dragged (or scrolled past) for many frames must not retrigger audio.
fn ui_cue_for_events(events: &[egui::output::OutputEvent], dial_key: bool) -> Option<bool> {
    use egui::{WidgetType, output::OutputEvent};
    let mut changed = false;
    for event in events {
        let info = event.widget_info();
        if !info.enabled {
            continue;
        }
        let discrete_value = matches!(info.typ,
            WidgetType::Checkbox | WidgetType::RadioButton | WidgetType::RadioGroup |
            WidgetType::SelectableLabel | WidgetType::ComboBox
        );
        let choice = discrete_value || matches!(info.typ,
            WidgetType::Button | WidgetType::ColorButton |
            WidgetType::CollapsingHeader | WidgetType::Link
        );
        let dial = matches!(info.typ, WidgetType::Slider | WidgetType::DragValue);
        match event {
            OutputEvent::Clicked(_) | OutputEvent::DoubleClicked(_) | OutputEvent::TripleClicked(_) if choice => return Some(true),
            // Some accessibility actions change a discrete choice directly,
            // without egui reporting a click. Colour dials and text stay quiet.
            OutputEvent::ValueChanged(_) if discrete_value => return Some(true),
            OutputEvent::Clicked(_) if dial => changed = true,
            OutputEvent::FocusGained(_) if choice || dial || info.typ == WidgetType::TextEdit => changed = true,
            OutputEvent::ValueChanged(_) if dial && dial_key => changed = true,
            _ => {}
        }
    }
    changed.then_some(false)
}

/// winit reports Android Back as BrowserBack. Give egui the same press and
/// release that the game's Escape handler sees, including when a text field or
/// an inner lobby page owns the key. Desktop and browser navigation stay native.
#[cfg(any(target_os = "android", test))]
fn android_back_as_escape(events: &mut [egui::Event]) {
    for event in events {
        if let egui::Event::Key { key, .. } = event
            && *key == egui::Key::BrowserBack
        {
            *key = egui::Key::Escape;
        }
    }
}

/// Wraps egui state for the game.
pub struct EguiIntegration {
    pub ctx: egui::Context,
    /// Harness observation of the real completed headless paint pass.
    #[cfg(test)]
    pub(crate) last_shapes: Vec<egui::epaint::ClippedShape>,
    /// Harness: texture changes from discarded headless frames (no surface
    /// to paint), applied by the next headless paint so a screenshot taken
    /// mid-session finds the fonts and images those frames made.
    #[cfg(test)]
    held_textures: egui::TexturesDelta,
    /// Real headless input events, consumed by the ordinary frame entry.
    #[cfg(test)]
    pub(crate) headless_events: Vec<egui::Event>,
    #[cfg(test)]
    pub(crate) headless_screen: Option<egui::Rect>,
    /// None in headless mode (no window for event handling).
    state: Option<egui_winit::State>,
    renderer: egui_wgpu::Renderer,
    /// egui TextureIds for each block texture layer (indexed by layer).
    block_texture_ids: Vec<egui::TextureId>,
}

impl EguiIntegration {
    /// Create a new egui integration.
    pub fn new(
        device: &wgpu::Device,
        surface_format: wgpu::TextureFormat,
        window: &Window,
    ) -> Self {
        let ctx = egui::Context::default();

        configure_style(&ctx);

        let state = egui_winit::State::new(
            ctx.clone(),
            egui::ViewportId::ROOT,
            window,
            None, // native_pixels_per_point: auto-detect
            None, // max_texture_side
            None, // theme
        );

        let renderer = egui_wgpu::Renderer::new(
            device,
            surface_format,
            egui_wgpu::RendererOptions {
                msaa_samples: 1,
                depth_stencil_format: None, // egui renders without depth
                dithering: true,
                predictable_texture_filtering: false,
            },
        );

        Self {
            ctx,
            #[cfg(test)]
            last_shapes: Vec::new(),
            #[cfg(test)]
            held_textures: Default::default(),
            #[cfg(test)]
            headless_events: Vec::new(),
            #[cfg(test)]
            headless_screen: None,
            state: Some(state),
            renderer,
            block_texture_ids: Vec::new(),
        }
    }

    /// Create a headless egui integration (for screenshot mode — no window).
    /// egui won't be used for interactive rendering, but the struct must exist.
    pub fn new_headless(
        device: &wgpu::Device,
        surface_format: wgpu::TextureFormat,
        _textures: &[Vec<u8>],
    ) -> Self {
        let ctx = egui::Context::default();
        configure_style(&ctx);

        let renderer = egui_wgpu::Renderer::new(
            device,
            surface_format,
            egui_wgpu::RendererOptions {
                msaa_samples: 1,
                depth_stencil_format: None,
                dithering: true,
                predictable_texture_filtering: false,
            },
        );

        Self {
            ctx,
            #[cfg(test)]
            last_shapes: Vec::new(),
            #[cfg(test)]
            held_textures: Default::default(),
            state: None,
            #[cfg(test)]
            headless_events: Vec::new(),
            #[cfg(test)]
            headless_screen: None,
            renderer,
            block_texture_ids: Vec::new(),
        }
    }

    /// Upload block textures from the atlas as egui managed textures.
    /// Call once after atlas build and again when resource pack changes.
    ///
    /// `tex_size` is only a **fallback** for a malformed (non-square) buffer —
    /// each icon is otherwise sized from its own pixel data. The atlas
    /// resolution follows the active texture pack (16/32/64/128, Spec 03
    /// §11.3), and trusting a caller-supplied constant here (P6 audit finding)
    /// desynced `queue.write_texture`'s layout from the buffer it was copying,
    /// panicking on the very first non-16×16 pack.
    pub fn upload_block_textures(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        textures: &[Vec<u8>],
        tex_size: u32,
    ) {
        crate::inventory_art::upload(&self.ctx, &mut self.renderer, device, queue);
        // Free old textures
        for id in self.block_texture_ids.drain(..) {
            self.renderer.free_texture(&id);
        }

        for pixels in textures {
            let side = icon_upload_side(pixels.len(), tex_size);
            let texture_id = self.renderer.register_native_texture(
                device,
                &create_egui_texture_view(device, queue, pixels, side),
                wgpu::FilterMode::Nearest, // Preserve pixel art crispness
            );
            self.block_texture_ids.push(texture_id);
        }
        // Publish the ids on the context so menu screens drawn from `&Context`
        // alone (the lobby's Trials gallery) can draw the game's own block icons.
        self.ctx.data_mut(|d| {
            d.insert_temp(
                egui::Id::new(BLOCK_TEXTURES_KEY),
                std::sync::Arc::new(self.block_texture_ids.clone()),
            )
        });
    }

    /// The uploaded block-icon ids, indexed by texture layer.
    #[allow(dead_code)]
    pub fn block_texture_ids(&self) -> &[egui::TextureId] {
        &self.block_texture_ids
    }

    /// Get the egui TextureId for a given block texture layer.
    pub fn block_texture(&self, layer: u32) -> Option<egui::TextureId> {
        self.block_texture_ids.get(layer as usize).copied()
    }

    /// Register an arbitrary wgpu texture view as an egui texture and return its
    /// id. Used by the #17 "Your look" 3D avatar preview, which renders the
    /// avatar into an offscreen target and shows it in the panel. The view is
    /// stable (its contents are re-rendered each frame), so callers register
    /// once and reuse the id.
    pub fn register_native_texture(
        &mut self,
        device: &wgpu::Device,
        view: &wgpu::TextureView,
        filter: wgpu::FilterMode,
    ) -> egui::TextureId {
        self.renderer.register_native_texture(device, view, filter)
    }

    /// Free a texture previously registered via `register_native_texture`.
    /// Used when a wardrobe entry (and its cached 3D thumbnail) is deleted.
    pub fn free_native_texture(&mut self, id: egui::TextureId) {
        self.renderer.free_texture(&id);
    }

    /// Pass a winit WindowEvent to egui. Returns true if egui consumed the event.
    pub fn on_window_event(&mut self, window: &Window, event: &winit::event::WindowEvent) -> bool {
        if let Some(state) = &mut self.state {
            let response = state.on_window_event(window, event);
            response.consumed
        } else {
            false
        }
    }

    /// Begin a new egui frame. Call once per frame before building UI.
    /// `window: None` (the headless GameState harness, 2026-07-11) yields a
    /// default `RawInput` — egui is pure CPU, so every UI arm's LOGIC still
    /// runs headless; only the surface paint is skipped (see
    /// [`Self::end_frame_discard`]).
    pub fn begin_frame(&mut self, window: Option<&Window>) -> egui::RawInput {
        if let (Some(state), Some(window)) = (&mut self.state, window) {
            #[cfg(target_os = "android")]
            {
                let size = window.inner_size();
                let usable = crate::ui_safe_area::usable_surface(size.width, size.height);
                let scale = window.scale_factor() as f32 * self.ctx.zoom_factor();
                let input = state.egui_input_mut();
                android_back_as_escape(&mut input.events);
                input.safe_area_insets = Some(crate::ui_safe_area::egui_insets(
                    egui::vec2(size.width as f32, size.height as f32), usable, scale,
                ));
            }
            state.take_egui_input(window)
        } else {
            #[cfg(test)]
            {
                egui::RawInput {
                    events: std::mem::take(&mut self.headless_events),
                    screen_rect: self.headless_screen,
                    ..Default::default()
                }
            }
            #[cfg(not(test))]
            { egui::RawInput::default() }
        }
    }

    /// Headless harness — balance a `begin_pass` when there is no surface to
    /// paint to: end the egui pass and discard the output. (The painted paths
    /// end the pass inside `Renderer::render` / `render_menu_only`.)
    pub fn end_frame_discard(&mut self) {
        let output = self.ctx.end_pass();
        #[cfg(test)]
        {
            self.last_shapes = output.shapes;
            self.held_textures.append(output.textures_delta);
        }
        #[cfg(not(test))]
        let _ = output;
    }

    /// End the egui pass: paint and submit the whole frame, including earlier world passes.
    /// Call after all UI building is done (after begin_pass + UI code).
    pub fn end_frame(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: wgpu::CommandEncoder,
        view: &wgpu::TextureView,
        screen_descriptor: egui_wgpu::ScreenDescriptor,
        window: &Window,
    ) {
        let dial_key = self.ctx.input(|i| i.events.iter().any(|event| matches!(
            event, egui::Event::Key {
                key: egui::Key::ArrowLeft | egui::Key::ArrowRight | egui::Key::ArrowUp | egui::Key::ArrowDown,
                pressed: true, repeat: false, ..
            }
        )));
        let mut output = self.ctx.end_pass();
        if let Some(confirm) = ui_cue_for_events(&output.platform_output.events, dial_key) {
            crate::audio::ui_cue(confirm);
        }
        if let Some(state) = &mut self.state {
            state.handle_platform_output(window, std::mem::take(&mut output.platform_output));
        }
        self.paint_and_submit(device, queue, encoder, view, screen_descriptor, output);
    }

    /// The rehearsal submits the HUD built by the live frame. Reuse its
    /// shapes and the texture deltas held by end_frame_discard, including
    /// those from loading. Never run an extra egui pass on a timed frame.
    #[cfg(all(test, not(target_arch = "wasm32")))]
    pub(crate) fn paint_retained_frame(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: wgpu::CommandEncoder,
        view: &wgpu::TextureView,
        screen: egui_wgpu::ScreenDescriptor,
    ) {
        assert!(!self.last_shapes.is_empty(), "no HUD on a rehearsal frame");
        let output = egui::FullOutput {
            shapes: std::mem::take(&mut self.last_shapes),
            pixels_per_point: screen.pixels_per_point,
            ..Default::default()
        };
        self.paint_and_submit(device, queue, encoder, view, screen, output);
    }

    /// Headless one-shot egui paint (no window / winit state). Builds a frame at
    /// the given logical size, runs `run_ui` to populate it, and paints the result
    /// into `view`. Used by the `--shot-lobby` screenshot mode to capture menu
    /// screens offscreen. `view` is expected to be pre-cleared by the caller.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn run_and_paint_headless(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: wgpu::CommandEncoder,
        view: &wgpu::TextureView,
        screen_descriptor: egui_wgpu::ScreenDescriptor,
        run_ui: impl FnOnce(&egui::Context, &Self),
    ) {
        let ppp = screen_descriptor.pixels_per_point;
        let size_pts = egui::vec2(
            screen_descriptor.size_in_pixels[0] as f32 / ppp,
            screen_descriptor.size_in_pixels[1] as f32 / ppp,
        );
        let raw_input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::pos2(0.0, 0.0), size_pts)),
            ..Default::default()
        };
        self.ctx.begin_pass(raw_input);
        run_ui(&self.ctx, self);
        let output = self.ctx.end_pass();
        self.paint_and_submit(device, queue, encoder, view, screen_descriptor, output);
    }

    /// An image can be drawn and lose its last handle in the same UI pass
    /// (e.g. tapping Try again on a postcard). Recording the draw still leaves
    /// the texture in use. Keep ownership of the encoder through submission so
    /// every painted path releases the texture only after its last draw.
    fn paint_and_submit(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        mut encoder: wgpu::CommandEncoder,
        view: &wgpu::TextureView,
        screen: egui_wgpu::ScreenDescriptor,
        output: egui::FullOutput,
    ) {
        let jobs = self.ctx.tessellate(output.shapes, output.pixels_per_point);
        #[cfg(test)]
        let textures = {
            let mut held = std::mem::take(&mut self.held_textures);
            held.append(output.textures_delta);
            held
        };
        #[cfg(not(test))]
        let textures = output.textures_delta;
        for (id, delta) in &textures.set {
            self.renderer.update_texture(device, queue, *id, delta);
        }
        let callbacks = self.renderer.update_buffers(device, queue, &mut encoder, &jobs, &screen);
        {
            let pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("egui_pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    depth_slice: None,
                    view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Load,
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                ..Default::default()
            });
            self.renderer.render(&mut pass.forget_lifetime(), &jobs, &screen);
        }
        queue.submit(callbacks.into_iter().chain([encoder.finish()]));
        for id in &textures.free {
            self.renderer.free_texture(id);
        }
    }

    /// Check if egui wants exclusive keyboard input (e.g., text field focused).
    /// Task 16 — consulted each tick in `GameState::tick`'s per-player input
    /// gate (folded into `gameplay_input_suppressed`) so typing in a text
    /// field (world-name box, item search, sign edit, …) can't drive WASD.
    pub fn wants_keyboard_input(&self) -> bool {
        self.ctx.egui_wants_keyboard_input()
    }

    /// Check if egui wants exclusive pointer/mouse input. Same caller as
    /// `wants_keyboard_input` above — gates break/place while a click or
    /// drag is aimed at an egui widget rather than the world.
    pub fn wants_pointer_input(&self) -> bool {
        self.ctx.egui_wants_pointer_input()
    }
}

/// The square side (in pixels) to upload one egui block-icon at, given its
/// RGBA buffer's byte length. Pure so it's unit-testable without a GPU
/// device/queue — the panic-causing part of the P6 "saved texture pack above
/// 16×16 panics on every launch" finding was exactly this size computation
/// (a hard-coded `16` fed to `write_texture` regardless of the buffer's real
/// resolution). `fallback` is used only when `pixels_len` isn't a whole
/// square RGBA buffer (0 bytes, or corrupt data) — logged as a warning by the
/// caller, never asserted/panicked on.
fn icon_upload_side(pixels_len: usize, fallback: u32) -> u32 {
    let side = crate::texture_registry::square_side(pixels_len);
    if side == 0 {
        log::warn!(
            "egui icon upload: texture buffer of {pixels_len} bytes isn't a square RGBA \
             image — falling back to {fallback}x{fallback}"
        );
        fallback
    } else {
        side
    }
}

/// Create a wgpu TextureView from RGBA pixel data for use as an egui native texture.
fn create_egui_texture_view(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    pixels: &[u8],
    size: u32,
) -> wgpu::TextureView {
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("egui_block_texture"),
        size: wgpu::Extent3d {
            width: size,
            height: size,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8UnormSrgb,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });

    queue.write_texture(
        wgpu::TexelCopyTextureInfo {
            texture: &texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        pixels,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(size * 4),
            rows_per_image: Some(size),
        },
        wgpu::Extent3d {
            width: size,
            height: size,
            depth_or_array_layers: 1,
        },
    );

    texture.create_view(&wgpu::TextureViewDescriptor::default())
}

/// Share the Copperline treatment between the live game and headless previews.
pub(crate) fn configure_style(ctx: &egui::Context) {
    configure_style_for(ctx, cfg!(target_os = "android"));
}

/// How far a finger may slide during a tap, in points, before it is a drag.
const TOUCH_MAX_CLICK_DIST: f32 = 10.0;

/// [`configure_style`] with the touch sizing chosen by the caller, so a headless test can
/// draw a menu exactly as the phone does (thumb-sized rows and spacing) on a Linux host.
pub(crate) fn configure_style_for(ctx: &egui::Context, touch: bool) {
    let mut style = egui::Style { visuals: egui::Visuals::dark(), ..Default::default() };
    style.visuals.window_corner_radius = egui::CornerRadius::same(8);
    style.visuals.window_fill = crate::brand::SURFACE;
    style.visuals.panel_fill = crate::brand::DEEP_FRONTIER;
    style.visuals.window_stroke = egui::Stroke::new(1.0_f32, crate::brand::BORDER);
    style.visuals.override_text_color = Some(crate::brand::STONE);
    style.visuals.faint_bg_color = crate::brand::SURFACE;
    style.visuals.extreme_bg_color = crate::brand::DEEP_FRONTIER;
    // Copperline (brand/BRAND-GUIDELINES.md): Deep Frontier panels, Deep Rock
    // buttons. Menu text colours are contrast-checked (>= 4.5:1) against these.
    style.visuals.widgets.noninteractive.bg_fill = crate::brand::SURFACE;
    style.visuals.widgets.noninteractive.fg_stroke = egui::Stroke::new(1.0_f32, crate::brand::MUTED_TEXT);
    style.visuals.widgets.noninteractive.bg_stroke = egui::Stroke::new(1.0_f32, crate::brand::BORDER);
    style.visuals.widgets.inactive.bg_fill = crate::brand::DEEP_ROCK;
    style.visuals.widgets.inactive.fg_stroke = egui::Stroke::new(1.0_f32, crate::brand::STONE);
    style.visuals.widgets.inactive.bg_stroke = egui::Stroke::new(1.0_f32, crate::brand::BORDER);
    style.visuals.widgets.hovered.bg_fill = crate::brand::SURFACE_HOVER;
    style.visuals.widgets.active.bg_fill = crate::brand::SURFACE_SELECTED;
    // Keyboard/controller focus uses the "active" widget visuals (egui
    // 0.34 style(): has_focus → active) — give it a visible gold stroke
    // so d-pad navigation reads on standard widgets (Lantern `#F4C16F`; the
    // crafting UI's PAD_FOCUS_BORDER is a separate, later pass). Buttons that override .stroke() paint their
    // own ring via menu::focus_ring.
    style.visuals.widgets.active.bg_stroke =
        egui::Stroke::new(2.0_f32, crate::brand::LANTERN);
    // Selection: Forest Green fill with Stone text (4.8:1).
    style.visuals.selection.bg_fill = crate::brand::FOREST;
    style.visuals.selection.stroke = egui::Stroke::new(1.0_f32, crate::brand::STONE);

    style.visuals.widgets.hovered.fg_stroke = egui::Stroke::new(1.0_f32, crate::brand::STONE);
    style.visuals.widgets.hovered.bg_stroke = egui::Stroke::new(1.0_f32, crate::brand::SKY);
    style.visuals.widgets.active.fg_stroke = egui::Stroke::new(1.0_f32, crate::brand::STONE);

    // Android gets thumb-sized hit targets. egui's defaults are mouse-sized
    // (an interact height of ~18 points); an egui point is effectively a dp
    // here and Material's minimum touch target is 48dp, so stock widgets are
    // under half what a thumb needs — on a 420dpi phone ~4mm of target for
    // an 8mm finger, which reads as "the button didn't work".
    //
    // Android only, not every TOUCH_PLATFORM: the web build is one binary
    // for desktop browsers AND tablets, and the live web taster's layout is
    // not to change under its desktop users. Web tablets can opt in later
    // off the runtime `touch_input::is_touch_device()`.
    if touch {
        style.spacing.interact_size.y = 44.0;
        style.spacing.button_padding = egui::vec2(12.0, 10.0);
        style.spacing.item_spacing.y = 8.0;
        style.spacing.scroll.bar_width = 12.0;
        style.spacing.scroll.handle_min_length = 32.0;
        // egui 0.34 defaults scrollbars to FLOATING, where they appear only
        // once you are already scrolling — useless as a discovery cue (and
        // AlwaysVisible still drew nothing with floating on, verified on a
        // Pixel 8). Non-floating reserves real width and paints the bar
        // unconditionally: the 2026-05-21 playtest showed kids read a
        // clipped view as "that's all there is" rather than "scroll me".
        style.spacing.scroll.floating = false;
        // egui's labels sense drags (to select their text), so a vertical drag that began on a
        // label was the label's, and the menu behind it did not scroll. A phone selects no text.
        style.interaction.selectable_labels = false;
        // A fingertip drifts while it taps: egui's 6 points (a mouse's) made a tap that slid
        // a few points a drag, and a drag on an inventory slot is not a tap.
        ctx.options_mut(|o| o.input_options.max_click_dist = TOUCH_MAX_CLICK_DIST);
    }

    ctx.set_global_style(style);
}

/// The events egui-winit 0.34 (`State::on_touch`) hands egui for one finger on the glass: a
/// `Touch` event plus the emulated mouse (`PointerMoved`, `PointerButton`, and `PointerGone`
/// when the finger lifts). Headless menu tests drive the phone's real input path with these,
/// not with mouse-wheel events a phone never sends.
#[cfg(test)]
pub(crate) mod touch_events {
    use egui::{Event, PointerButton, Pos2, TouchDeviceId, TouchId, TouchPhase};

    fn touch(phase: TouchPhase, at: Pos2) -> Event {
        Event::Touch { device_id: TouchDeviceId(1), id: TouchId(1), phase, pos: at, force: None }
    }

    fn button(at: Pos2, pressed: bool) -> Event {
        Event::PointerButton { pos: at, button: PointerButton::Primary, pressed, modifiers: Default::default() }
    }

    /// The finger lands.
    pub fn start(at: Pos2) -> Vec<Event> {
        vec![touch(TouchPhase::Start, at), Event::PointerMoved(at), button(at, true)]
    }

    /// The finger moves, still down.
    pub fn moved(at: Pos2) -> Vec<Event> {
        vec![touch(TouchPhase::Move, at), Event::PointerMoved(at)]
    }

    /// The finger lifts.
    pub fn end(at: Pos2) -> Vec<Event> {
        vec![touch(TouchPhase::End, at), button(at, false), Event::PointerGone]
    }

    /// A tap: down, one frame held, up. One entry per frame.
    pub fn tap(at: Pos2) -> Vec<Vec<Event>> {
        vec![start(at), vec![], end(at)]
    }

    /// A drag from `from` to `to` in `steps` equal moves, one per frame, then the lift.
    pub fn drag(from: Pos2, to: Pos2, steps: usize) -> Vec<Vec<Event>> {
        let mut frames = vec![start(from)];
        for i in 1..=steps {
            frames.push(moved(from + (to - from) * (i as f32 / steps as f32)));
        }
        frames.push(end(to));
        frames
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_ui_pass_emits_at_most_one_cue_and_confirmation_takes_precedence() {
        use egui::{WidgetInfo, WidgetType, output::OutputEvent};
        let enabled = WidgetInfo::labeled(WidgetType::Button, true, "Play");
        let disabled = WidgetInfo::labeled(WidgetType::Button, false, "Play");
        assert_eq!(ui_cue_for_events(&[], false), None);
        assert_eq!(ui_cue_for_events(&[OutputEvent::Clicked(disabled)], false), None);
        assert_eq!(ui_cue_for_events(&[OutputEvent::FocusGained(enabled.clone())], false), Some(false));
        assert_eq!(ui_cue_for_events(&[
            OutputEvent::FocusGained(enabled.clone()),
            OutputEvent::Clicked(enabled),
        ], false), Some(true));
    }

    #[test]
    fn held_audio_dials_and_text_edits_do_not_emit_continuous_cues() {
        use egui::{WidgetInfo, WidgetType, output::OutputEvent};
        let dial = WidgetInfo::slider(true, 60.0, "Music");
        let typing = WidgetInfo::labeled(WidgetType::TextEdit, true, "Name");
        for _ in 0..60 {
            assert_eq!(ui_cue_for_events(&[OutputEvent::ValueChanged(dial.clone())], false), None);
        }
        assert_eq!(ui_cue_for_events(&[OutputEvent::ValueChanged(typing)], true), None);
        assert_eq!(ui_cue_for_events(&[OutputEvent::ValueChanged(dial.clone())], true), Some(false));
        assert_eq!(ui_cue_for_events(&[OutputEvent::Clicked(dial)], false), Some(false));
    }

    #[test]
    fn discrete_accessible_choice_changes_confirm_but_continuous_colour_changes_do_not() {
        use egui::{WidgetInfo, WidgetType, output::OutputEvent};
        for typ in [WidgetType::Checkbox, WidgetType::RadioButton, WidgetType::RadioGroup,
            WidgetType::SelectableLabel, WidgetType::ComboBox] {
            let info = WidgetInfo::labeled(typ, true, "Choice");
            assert_eq!(ui_cue_for_events(&[OutputEvent::ValueChanged(info)], false), Some(true));
        }
        let colour = WidgetInfo::labeled(WidgetType::ColorButton, true, "Colour");
        assert_eq!(ui_cue_for_events(&[OutputEvent::ValueChanged(colour)], false), None);
    }

    /// Leaving a Trial on the frame its postcard is visible used to destroy
    /// the image while the recorded draw was still waiting to be submitted.
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    #[ignore = "needs a GPU adapter holding the block atlas"]
    fn a_postcard_released_on_its_last_draw_is_painted_then_freed() {
        let textures = crate::texture_gen::generate_textures();
        let mut renderer = pollster::block_on(crate::renderer::Renderer::new_headless(128, 128, &textures));
        let path = std::env::temp_dir().join(format!("axenstax-postcard-{}.png", std::process::id()));
        let mut card = None;
        for (frame, release) in [false, true, true].into_iter().enumerate() {
            let mut painted = None;
            renderer.render_menu_to_png(path.to_str().unwrap(), |ctx| {
                let handle = card.get_or_insert_with(|| {
                    ctx.load_texture(
                        "last postcard",
                        egui::ColorImage::filled([4, 4], egui::Color32::from_rgb(12, 240, 43)),
                        egui::TextureOptions::NEAREST,
                    )
                });
                let id = handle.id();
                painted = Some(id);
                ctx.layer_painter(egui::LayerId::background()).image(
                    id, ctx.content_rect(), egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0)),
                    egui::Color32::WHITE,
                );
                if release {
                    // Both a cached postcard and one first uploaded this frame.
                    drop(card.take());
                }
            });
            let pixel = image::open(&path).expect("read back the postcard").to_rgba8().get_pixel(64, 64).0;
            std::fs::remove_file(&path).unwrap();
            assert!(pixel[1] > 180 && pixel[0] < 75 && pixel[2] < 100, "frame {frame}: {pixel:?}");
            assert_eq!(renderer.egui.renderer.texture(&painted.unwrap()).is_none(), release);
        }
    }

    fn android_back() -> egui::RawInput {
        let mut raw = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 360.0))),
            ..Default::default()
        };
        for pressed in [true, false] {
            raw.events.push(egui::Event::Key {
                key: egui::Key::BrowserBack,
                physical_key: None,
                pressed,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            });
        }
        android_back_as_escape(&mut raw.events);
        raw
    }

    #[test]
    fn android_back_closes_one_lobby_layer_per_press() {
        use crate::menu::{LobbyEscape, LobbyPage, MenuDialog, MenuState, lobby_escape};
        #[cfg(not(target_arch = "wasm32"))]
        let _root = crate::save::WorldsRootGuard::new("android-back-lobby");
        let mut menu = MenuState::new();
        menu.go(LobbyPage::Worlds);
        menu.dialog = MenuDialog::ResetWorkshop;
        let ctx = egui::Context::default();
        for (action, page) in [
            (LobbyEscape::ClosedDialog, LobbyPage::Worlds),
            (LobbyEscape::LeaveToPage, LobbyPage::Home),
        ] {
            assert_eq!(lobby_escape(&mut menu), action);
            ctx.begin_pass(android_back());
            assert!(ctx.input(|i| i.key_pressed(egui::Key::Escape) && i.key_released(egui::Key::Escape)));
            let host = crate::lobby_pages_ui::HostOnline { enabled: false, note: None };
            let _ = crate::lobby_pages_ui::draw(&ctx, &mut menu, host);
            let _ = ctx.end_pass();
            assert_eq!(menu.page, page);
        }
        assert_eq!(lobby_escape(&mut menu), LobbyEscape::Quit);
    }

    #[test]
    fn android_back_leaves_the_trials_gallery() {
        let mut gallery = crate::trials_gallery_ui::GalleryState::default();
        gallery.open_with(Default::default(), Vec::new());
        let ctx = egui::Context::default();
        ctx.begin_pass(android_back());
        let _ = crate::trials_gallery_ui::draw(&ctx, &mut gallery, &[], false);
        let _ = ctx.end_pass();
        assert!(!gallery.is_open());
    }

    #[test]
    fn icon_upload_side_reads_32x32_pack_correctly() {
        // A 32×32 RGBA layer — the P6 crash-loop scenario ("player picks a
        // 32×32 pack in Settings"). Must size from the buffer, not the
        // hard-coded 16 that used to be passed at the call site.
        let pixels = vec![0u8; 32 * 32 * 4];
        assert_eq!(icon_upload_side(pixels.len(), 16), 32);
    }

    #[test]
    fn icon_upload_side_reads_16x16_pack_correctly() {
        let pixels = vec![0u8; 16 * 16 * 4];
        assert_eq!(icon_upload_side(pixels.len(), 16), 16);
    }

    #[test]
    fn icon_upload_side_reads_64_and_128_packs_correctly() {
        assert_eq!(icon_upload_side(64 * 64 * 4, 16), 64);
        assert_eq!(icon_upload_side(128 * 128 * 4, 16), 128);
    }

    #[test]
    fn icon_upload_side_falls_back_on_malformed_buffer_without_panicking() {
        // Empty buffer (e.g. a decode failure upstream) must never panic —
        // it falls back to the caller-supplied default.
        assert_eq!(icon_upload_side(0, 16), 16);
        // Anything under one pixel's worth of bytes (< 4) is the same
        // "nothing usable here" case — `square_side` floors to 0 and the
        // fallback kicks in, rather than sizing a zero-dimension texture.
        assert_eq!(icon_upload_side(3, 16), 16);
    }

    #[test]
    fn icon_upload_side_sizes_a_slightly_off_buffer_to_its_nearest_square_side() {
        // A byte length that ISN'T an exact side×side×4 (71 bytes, not a
        // multiple of 4 at all) still yields a non-zero side from
        // `square_side`'s floor(sqrt(..)) — `icon_upload_side` only falls
        // back to the caller's default when that floor is 0 (< 1 pixel of
        // data), not merely "not a perfect square". This documents that
        // boundary rather than asserting a fallback that never fires here.
        assert_eq!(icon_upload_side(4 * 4 * 4 + 7, 16), 4);
    }
}

/// The lobby and loading panels can read this frame's device preference
/// without sharing a global setting or touching the player's file.
pub(crate) fn set_reduce_motion(ctx: &egui::Context, enabled: bool) {
    ctx.data_mut(|d| d.insert_temp(egui::Id::new("reduce_motion"), enabled));
}

pub(crate) fn reduce_motion(ctx: &egui::Context) -> bool {
    ctx.data(|d| d.get_temp(egui::Id::new("reduce_motion")).unwrap_or(false))
}

const BLOCK_TEXTURES_KEY: &str = "axenstax_block_texture_ids";

/// The block-icon texture ids published by [`EguiIntegration::upload_block_textures`],
/// indexed by texture layer. Empty before the first upload (so callers draw a
/// fallback, never panic).
pub fn block_texture_handles(ctx: &egui::Context) -> std::sync::Arc<Vec<egui::TextureId>> {
    ctx.data(|d| d.get_temp::<std::sync::Arc<Vec<egui::TextureId>>>(egui::Id::new(BLOCK_TEXTURES_KEY)))
        .unwrap_or_default()
}
