//! Controller actions that depend on the current screen or seat. A physical
//! press belongs to one screen and cannot double as the next screen's input.

use crate::gamepad::GamepadSystem;
use crate::menu::{LobbyPage, MenuDialog, MenuState};
use crate::{GameMode, GameState};

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;

pub(super) fn lobby_nav(
    ctx: &egui::Context,
    input: &mut egui::RawInput,
    gamepad: &GamepadSystem,
    menu: &MenuState,
) -> bool {
    // Let a pointer gesture belong to the button under it. An unrelated
    // A press in this pass must not seed Create in the following pass.
    if input.events.iter().any(|e| matches!(e, egui::Event::PointerButton { .. })) {
        return false;
    }
    if matches!(menu.dialog, MenuDialog::Create { .. })
        && let Some(pad) = gamepad.gamepads().iter().find(|p| p.connected)
        && (pad.dpad_up || pad.dpad_down || pad.dpad_left || pad.dpad_right)
        && !pad.b_pressed
        && !egui::Popup::is_any_open(ctx)
        && !input.events.iter().any(|e| matches!(e, egui::Event::Key { .. } | egui::Event::Text(_)))
        && crate::menu::create_pad::navigate(ctx, gamepad.first_dpad())
    {
        // Do not confirm a choice with A in the same poll that moved to it.
        return false;
    }
    let seed = matches!(menu.page, LobbyPage::Home | LobbyPage::Worlds)
        && matches!(menu.dialog, MenuDialog::None)
        && !menu.trials_gallery.is_open()
        && !menu.show_settings
        && !menu.popup_open
        && menu.notice.is_none();
    super::inject_gamepad_nav(ctx, input, gamepad, seed)
}

pub(super) fn pause_nav(
    ctx: &egui::Context,
    input: &mut egui::RawInput,
    gamepad: &GamepadSystem,
    panel: bool,
) {
    let (up, down, left, right) = gamepad.first_dpad();
    let starting = gamepad
        .gamepads()
        .iter()
        .any(|p| p.connected && p.start_pressed);
    let first_direction = (up || down || left || right) && ctx.memory(|m| m.focused().is_none());
    if !panel && (starting || first_direction) && !egui::Popup::is_any_open(ctx) {
        // Starting a menu cannot confirm anything in it. The difficulty
        // selector is first in draw order but Resume is the safe default.
        crate::menu::focus_pad_pause(ctx);
        return;
    }
    super::inject_gamepad_nav(ctx, input, gamepad, false);
}

impl GameState {
    pub(super) fn controls_pad(&self) -> Option<&crate::gamepad::GamepadState> {
        crate::local_join::ui_pad_index(0, self.p1_gamepad, self.players.len())
            .and_then(|idx| self.gamepad.gamepads().get(idx))
            .filter(|pad| pad.connected)
    }

    /// Poll once per frame, before menus can close or another seat can
    /// join. Never take up/down from the grapple and drop actions.
    pub(super) fn pad_steps(&mut self) -> bool {
        let Some(pad) = self.controls_pad() else {
            return false;
        };
        if pad.dpad_left == pad.dpad_right
            || pad.b_pressed
            || crate::touch_input::is_touch_device()
            || !self.steps_allowed()
        {
            return false;
        }
        if pad.dpad_left {
            self.toggle_steps(true);
            return false;
        }
        self.show_objective
    }

    /// Called after the controller poll, even on a frame with no fixed tick.
    /// A tap in one player's inventory must not cancel another player's jump.
    pub(super) fn guard_pad_actions(&mut self) {
        if !self.gamepad.any_connected() {
            return;
        }
        if !matches!(self.mode, GameMode::Playing) || self.handover_holds_play() {
            self.gamepad.consume_all_menu_actions();
            return;
        }
        for seat in 0..self.players.len() {
            let Some(pad) =
                crate::local_join::ui_pad_index(seat, self.p1_gamepad, self.players.len())
            else {
                continue;
            };
            if self.seat_modal_open(seat)
                || self.players[seat].is_dead()
                || (seat == 0 && (self.touch_suspended() || self.p0_ui_modal_open()))
            {
                self.gamepad.consume_menu_actions(pad);
            }
        }
    }

    /// Keyboard Escape is handled before egui, in the window event loop.
    /// The synthetic B press arrives later, so repeat only the missing
    /// screen-level routing. Popups, Your look and Performance handle their
    /// own Escape. Back at Home must never quit.
    pub(super) fn pad_back_to_play(&mut self) -> bool {
        if self
            .gamepad
            .gamepads()
            .iter()
            .find(|p| p.connected)
            .is_none_or(|p| !p.b_pressed)
            || !matches!(self.mode, GameMode::Menu(_) | GameMode::Paused { .. })
            || egui::Popup::is_any_open(&self.renderer.egui.ctx)
        {
            return false;
        }
        #[cfg(not(target_arch = "wasm32"))]
        if matches!(&self.mode, GameMode::Menu(m) if m.show_relays) {
            return false;
        }
        if crate::escape_closes_settings(&mut self.mode, &mut self.settings_panel) {
            self.gamepad.consume_menu_back();
            return false;
        }
        match &mut self.mode {
            GameMode::Menu(menu) if !matches!(menu.dialog, MenuDialog::None) => {
                crate::menu::lobby_escape(menu);
                self.gamepad.consume_menu_back();
                false
            }
            GameMode::Paused {
                confirm_quit,
                confirm_creative,
            } if !self.skin_panel.open && !self.play_timing.route.open => {
                self.gamepad.consume_menu_back();
                let resume = !*confirm_quit && !*confirm_creative;
                *confirm_quit = false;
                *confirm_creative = false;
                resume
            }
            _ => false,
        }
    }
}
