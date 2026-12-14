//! Native gamepad backend — wraps gilrs (USB/Bluetooth, hot-plug, Xbox
//! and PlayStation layouts).
//!
//! The previous lift of this code lived directly on `GamepadSystem`; the
//! Phase 2 refactor moves it behind an `inner` field so a parallel
//! `web::WebBackend` can share the same public surface on WASM.

use gilrs::{Axis, Button, Event, EventType, GamepadId, Gilrs};

use super::GamepadState;

/// Device identity survives a change of logical seat. Tests can unplug
/// and reconnect a particular device without a hardware event source.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Device {
    Physical(GamepadId),
    #[cfg(test)]
    Virtual(usize),
}

#[cfg(test)]
pub(super) enum TestEvent {
    Button(Button, bool),
    Trigger(Button, f32),
    Connected(bool),
}

/// Native (gilrs-backed) implementation of the gamepad backend.
pub struct NativeBackend {
    /// `None` when this platform/session has no gamepad support at all.
    ///
    /// Gamepads are an optional input device, so their absence must never be
    /// fatal. gilrs COMPILES for Android but refuses at runtime ("Gilrs does
    /// not support current platform"), and the old code panicked on that path —
    /// which killed the game on launch for want of a joystick nobody had
    /// plugged in. A sandboxed or udev-less desktop could hit the same thing.
    gilrs: Option<Gilrs>,
    /// All known gamepads (connected and recently disconnected). The
    /// indices here match the slot indices the rest of the engine uses.
    states: Vec<GamepadState>,
    /// Parallel-indexed gilrs IDs for the entries in `states`. Kept on
    /// the backend (not on `GamepadState`) so the shared state stays
    /// target-agnostic.
    ids: Vec<Device>,
    /// Test events arrive on the next poll after resetting the frame flags.
    #[cfg(test)]
    test_events: Vec<(Device, TestEvent)>,
}

impl NativeBackend {
    #[cfg(test)]
    pub(super) fn offline_for_test() -> Self {
        Self { gilrs: None, states: Vec::new(), ids: Vec::new(), test_events: Vec::new() }
    }

    pub fn new() -> Self {
        let gilrs = match Gilrs::new() {
            Ok(g) => Some(g),
            Err(e) => {
                log::warn!("Failed to init gamepad system: {e}");
                // A PARTIAL failure (some devices unreadable) still yields a
                // usable instance here — that is what this fallback is for. A
                // TOTAL failure (unsupported platform) does not, and must
                // degrade to "no gamepads" rather than take the process down.
                match gilrs::GilrsBuilder::new().build() {
                    Ok(g) => Some(g),
                    Err(e2) => {
                        log::warn!("Gamepad support unavailable ({e2}) — continuing without it");
                        None
                    }
                }
            }
        };

        let mut states = Vec::new();
        let mut ids = Vec::new();
        if let Some(g) = gilrs.as_ref() {
            for (id, gp) in g.gamepads() {
                log::info!("Gamepad detected: {} ({})", gp.name(), id);
                states.push(GamepadState::new_connected());
                ids.push(Device::Physical(id));
            }
        }

        Self {
            gilrs,
            states,
            ids,
            #[cfg(test)]
            test_events: Vec::new(),
        }
    }

    /// Find or create a slot for `id`, returning its index.
    fn find_or_create(&mut self, id: Device) -> usize {
        if let Some(pos) = self.ids.iter().position(|&existing| existing == id) {
            return pos;
        }
        self.states.push(GamepadState::new_connected());
        self.ids.push(id);
        self.states.len() - 1
    }

    /// Find an existing connected slot for `id`.
    fn find_connected(&self, id: Device) -> Option<usize> {
        self.ids
            .iter()
            .position(|&existing| existing == id)
            .filter(|&idx| self.states[idx].connected)
    }

    fn connect(&mut self, id: Device) -> usize {
        let idx = self.find_or_create(id);
        self.states[idx].connected = true;
        self.states[idx].disconnected_this_frame = false;
        idx
    }

    /// The whole state travels with the device, including held inputs and
    /// menu suppression. Never move a seat already in use.
    pub(super) fn assign_free_slot(&mut self, slot: usize, source: usize) {
        self.states.swap(slot, source);
        self.ids.swap(slot, source);
    }

    fn handle_button_press(&mut self, idx: usize, btn: Button) {
        let gp = &mut self.states[idx];
        match btn {
            Button::South => {
                // A on Xbox — jump and double-tap → flight toggle. The
                // double-tap timing rule lives in `GamepadState::on_a_pressed`
                // so it's shared with the web backend.
                gp.on_a_pressed();
                gp.a_held = true;
            }
            Button::East => gp.b_pressed = true, // B on Xbox
            Button::West => gp.x_pressed = true, // X on Xbox — perspective toggle
            Button::North => gp.y_pressed = true, // Y on Xbox
            Button::Start => gp.start_pressed = true,
            Button::Select => gp.view_pressed = true, // View on Xbox
            Button::LeftTrigger => gp.lb_pressed = true, // LB
            Button::RightTrigger => gp.rb_pressed = true, // RB
            Button::LeftThumb => {
                gp.l3_pressed = true;
                gp.sprint_on = !gp.sprint_on; // Toggle sprint
            }
            Button::RightThumb => gp.sneak_on = !gp.sneak_on, // R3 — toggle sneak
            Button::DPadUp => gp.dpad_up = true,
            Button::DPadDown => gp.dpad_down = true,
            Button::DPadLeft => gp.dpad_left = true,
            Button::DPadRight => gp.dpad_right = true,
            _ => {}
        }
    }

    fn handle_button_release(&mut self, idx: usize, btn: Button) {
        let gp = &mut self.states[idx];
        if let Button::South = btn {
            gp.a_held = false;
        }
    }

    pub(super) fn handle_axis_change(&mut self, idx: usize, axis: Axis, value: f32) {
        let gp = &mut self.states[idx];
        match axis {
            Axis::LeftStickX => gp.left_x = value,
            Axis::LeftStickY => gp.left_y = value,
            Axis::RightStickX => gp.right_x = value,
            Axis::RightStickY => gp.right_y = value,
            _ => {}
        }
    }

    fn handle_trigger_change(&mut self, idx: usize, btn: Button, value: f32) {
        let gp = &mut self.states[idx];
        match btn {
            Button::LeftTrigger2 => gp.set_left_trigger(value), // LT (analog)
            Button::RightTrigger2 => gp.set_right_trigger(value), // RT (analog)
            _ => {}
        }
    }

    /// Poll gilrs events. Called once per frame by the public
    /// [`super::GamepadSystem::update`].
    pub fn update(&mut self) {
        for gp in &mut self.states {
            gp.reset_frame_flags();
        }
        #[cfg(test)]
        for (device, event) in std::mem::take(&mut self.test_events) {
            if matches!(event, TestEvent::Connected(true)) {
                self.connect(device);
            } else if let Some(idx) = self.find_connected(device) {
                match event {
                    TestEvent::Connected(_) => self.states[idx].disconnect(),
                    TestEvent::Button(btn, true) => self.handle_button_press(idx, btn),
                    TestEvent::Button(btn, false) => self.handle_button_release(idx, btn),
                    TestEvent::Trigger(btn, value) => self.handle_trigger_change(idx, btn, value),
                }
            }
        }

        // `and_then` on the Option makes a gamepad-less platform a no-op loop:
        // frame flags above are still reset, and nothing else runs. We go back
        // through `self.gilrs` on each use rather than holding a `&mut` across
        // the loop body — the body needs `&mut self` for `find_or_create`.
        while let Some(Event { id, event, .. }) = self.gilrs.as_mut().and_then(|g| g.next_event()) {
            let device = Device::Physical(id);
            match event {
                EventType::Connected => {
                    let name = self
                        .gilrs
                        .as_ref()
                        .map(|g| g.gamepad(id).name().to_string())
                        .unwrap_or_default();
                    let idx = self.connect(device);
                    log::info!("Gamepad connected: {name} (slot {idx})");
                }
                EventType::Disconnected => {
                    if let Some(pos) = self.find_connected(device) {
                        self.states[pos].disconnect();
                        log::info!("Gamepad disconnected (slot {pos})");
                    }
                }
                EventType::ButtonPressed(btn, _) => {
                    if let Some(idx) = self.find_connected(device) {
                        self.handle_button_press(idx, btn);
                    }
                }
                EventType::ButtonReleased(btn, _) => {
                    if let Some(idx) = self.find_connected(device) {
                        self.handle_button_release(idx, btn);
                    }
                }
                EventType::AxisChanged(axis, val, _) => {
                    if let Some(idx) = self.find_connected(device) {
                        self.handle_axis_change(idx, axis, val);
                    }
                }
                EventType::ButtonChanged(btn, val, _) => {
                    if let Some(idx) = self.find_connected(device) {
                        self.handle_trigger_change(idx, btn, val);
                    }
                }
                _ => {}
            }
        }
    }

    /// Immutable slice of all known gamepad states.
    pub fn states(&self) -> &[GamepadState] {
        &self.states
    }

    pub(super) fn states_mut(&mut self) -> &mut [GamepadState] {
        &mut self.states
    }

    /// Test only: slot `index`, made and connected if it is not yet, for a harness test to hold a
    /// trigger on (a seat's input in a world with no controller plugged in). `update` keeps what a
    /// test sets here except the per-frame flags; nothing real is behind a slot made this way.
    #[cfg(test)]
    pub(crate) fn state_for_test(&mut self, index: usize) -> &mut GamepadState {
        while self.states.len() <= index {
            self.ids.push(Device::Virtual(self.states.len()));
            self.states.push(GamepadState::new_connected());
        }
        &mut self.states[index]
    }

    /// Test only: press (`true`) or release `btn` on device `index` at the next frame's poll, through the
    /// handlers a device event reaches: a press sets the frame's edge (`a_pressed`) and, for A, the
    /// held state, which stays set until the release.
    #[cfg(test)]
    pub(crate) fn button_for_test(&mut self, index: usize, btn: Button, pressed: bool) {
        self.queue_for_test(index, TestEvent::Button(btn, pressed));
    }

    #[cfg(test)]
    fn device_for_test(&mut self, index: usize) -> Device {
        self.state_for_test(index);
        let device = Device::Virtual(index);
        // Older fixtures inject directly into an existing slot. Offline
        // fixtures have a stable virtual device even after a seat swap.
        if self.ids.contains(&device) { device } else { self.ids[index] }
    }

    #[cfg(test)]
    pub(super) fn queue_for_test(&mut self, index: usize, event: TestEvent) {
        let device = self.device_for_test(index);
        self.test_events.push((device, event));
    }

    #[cfg(test)]
    pub(super) fn axis_for_test(&mut self, index: usize, axis: Axis, value: f32) {
        let device = self.device_for_test(index);
        if let Some(idx) = self.find_connected(device) {
            self.handle_axis_change(idx, axis, value);
        }
    }
}
