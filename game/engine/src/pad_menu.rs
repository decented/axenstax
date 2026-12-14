//! The controller's menu in play: View (Share or Create on PlayStation, minus on Switch) opens it, and it leads to
//! what a keyboard has a key for and a controller has no button left for. Every seat has its own. The Map, the
//! Challenges, Satoshi and the commands are player one's, as their keys are.
//!
//! It is drawn with [`crate::window_pad`], so the D-pad frames a row, A chooses it and B goes back. A controller has
//! no keyboard, so a command is a whole line chosen from a short list, and it runs as the typed line would.

use crate::window_pad;
use crate::GameState;

/// The page a seat's menu is on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PadMenu {
    Main,
    Commands,
}

/// What a row does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PadChoice {
    Map,
    Items,
    SwapHands,
    Challenges,
    Satoshi,
    Commands,
    /// Run this line as if it were typed in chat.
    Run(&'static str),
    Back,
}

/// What this seat may be offered.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Offered {
    /// Player one: the Map, the Challenges, Satoshi and the commands.
    pub first_seat: bool,
    pub map: bool,
    pub commands: bool,
}

/// The commands that need no typing. Game mode is not here: the pause menu changes it, and asks first.
const COMMANDS: [(&str, &str); 7] = [
    ("Make it morning", "/time set day"),
    ("Make it night", "/time set night"),
    ("Clear the sky", "/weather clear"),
    ("Make it rain", "/weather rain"),
    ("Heal me", "/heal"),
    ("Wake up here from now on", "/spawnpoint"),
    ("Clear dropped items", "/clearitems"),
];

/// Above the commands: what using one does to the world's record (`WorldMeta.cheats_used`).
const COMMANDS_NOTE: &str = "Using a command is kept on this world's record, as typing it is.";

pub(crate) fn rows(page: PadMenu, offered: Offered) -> Vec<(&'static str, PadChoice)> {
    match page {
        PadMenu::Main => {
            let mut rows = Vec::new();
            if offered.first_seat && offered.map {
                rows.push(("Map", PadChoice::Map));
            }
            rows.push(("Every item", PadChoice::Items));
            rows.push(("Swap hands", PadChoice::SwapHands));
            if offered.first_seat {
                rows.push(("Challenges", PadChoice::Challenges));
                rows.push(("Call Satoshi, or send him home", PadChoice::Satoshi));
                if offered.commands {
                    rows.push(("Commands", PadChoice::Commands));
                }
            }
            rows.push(("Close", PadChoice::Back));
            rows
        }
        PadMenu::Commands => {
            let mut rows: Vec<_> = COMMANDS.iter().map(|&(label, line)| (label, PadChoice::Run(line))).collect();
            rows.push(("Back", PadChoice::Back));
            rows
        }
    }
}

/// Draw seat `pidx`'s menu in its part of the screen. Returns the row chosen this frame.
pub(crate) fn draw(
    ctx: &egui::Context,
    viewport: &crate::screen::ViewportRect,
    pidx: usize,
    page: PadMenu,
    offered: Offered,
) -> Option<PadChoice> {
    use crate::craft_ui::panel;

    let rows = rows(page, offered);
    let (title, exit) = match page {
        PadMenu::Main => ("Go to", "Close"),
        PadMenu::Commands => ("Commands", "Back"),
    };
    let hint = window_pad::begin(ctx, pidx);
    let mut chosen = None;
    let left = panel::show(ctx, viewport, egui::Id::new(("pad_menu", pidx)), title, exit, egui::vec2(400.0, 470.0), |ui| {
        if !hint.is_empty() {
            ui.weak(hint);
        }
        panel::scroll(ui, false).id_salt(("pad_menu_rows", pidx, page == PadMenu::Main)).show(ui, |ui| {
            window_pad::scroll(ui);
            if page == PadMenu::Commands {
                ui.add(egui::Label::new(COMMANDS_NOTE).wrap());
            }
            for (label, choice) in rows {
                let button = egui::Button::new(label).min_size(egui::vec2(ui.available_width(), 44.0));
                if window_pad::button(ui, label, (), true, button) {
                    chosen = Some(choice);
                }
            }
        });
    });
    window_pad::end(ctx, pidx);
    if left { Some(PadChoice::Back) } else { chosen }
}

impl GameState {
    /// What seat `pidx`'s menu offers now.
    fn pad_menu_offers(&self, pidx: usize) -> Offered {
        let first_seat = pidx == 0;
        Offered {
            first_seat,
            map: first_seat && !self.world.is_workshop,
            commands: first_seat
                && self.chat_enabled()
                && crate::world_exit::local_command_op_level(self.remote_client.is_some())
                    == crate::commands::OpLevel::Op,
        }
    }

    /// Read each seat's own View button: it closes what it opened, opens every item over an open bag, and otherwise
    /// opens the menu where nothing else holds the seat.
    pub(crate) fn pad_view_presses(&mut self) {
        for pidx in 0..self.players.len() {
            let pressed = self
                .plaque_pad(pidx)
                .and_then(|i| self.gamepad.gamepads().get(i))
                .is_some_and(|pad| pad.connected && pad.view_pressed && !pad.b_pressed);
            if !pressed || self.handover_holds_play() || self.players[pidx].is_dead() {
                continue;
            }
            if self.players[pidx].pad_menu.is_some() {
                self.close_pad_menu(pidx);
            } else if self.close_pad_panel(pidx) {
            } else if self.players[pidx].crafting_ui.open {
                if !self.players[pidx].crafting_ui.book_open {
                    self.open_explorer_from_pad(pidx);
                }
            } else if !self.seat_modal_open(pidx)
                && !(pidx == 0 && self.p0_ui_modal_open())
                && self.players[pidx].ghost_state.is_none()
            {
                self.players[pidx].pad_menu = Some(PadMenu::Main);
                if pidx == 0 {
                    self.release_cursor();
                }
            }
        }
    }

    fn open_explorer_from_pad(&mut self, pidx: usize) {
        self.players[pidx].explorer_state = Some(crate::inventory_explorer::ExplorerState::from_pad());
        if pidx == 0 {
            self.release_cursor();
        }
    }

    /// Close the menu, or go from the commands to its first page.
    pub(crate) fn pad_menu_back(&mut self, pidx: usize) {
        if self.players[pidx].pad_menu == Some(PadMenu::Commands) {
            self.players[pidx].pad_menu = Some(PadMenu::Main);
        } else {
            self.close_pad_menu(pidx);
        }
    }

    fn close_pad_menu(&mut self, pidx: usize) {
        self.players[pidx].pad_menu = None;
        if pidx == 0 && !self.p0_ui_modal_open() {
            self.capture_cursor();
        }
    }

    pub(crate) fn draw_pad_menu(&mut self, pidx: usize, page: PadMenu, viewport: &crate::screen::ViewportRect) {
        let offered = self.pad_menu_offers(pidx);
        let Some(choice) = draw(&self.renderer.egui.ctx, viewport, pidx, page, offered) else { return };
        match choice {
            PadChoice::Back => return self.pad_menu_back(pidx),
            PadChoice::Commands => {
                self.players[pidx].pad_menu = Some(PadMenu::Commands);
                return;
            }
            _ => self.close_pad_menu(pidx),
        }
        match choice {
            PadChoice::Map => self.toggle_map(),
            PadChoice::Items => self.open_explorer_from_pad(pidx),
            PadChoice::SwapHands => {
                // A paint session owns the hands, as it owns the key (`game_loop`).
                if self.skin_paint.is_none() {
                    self.swap_hands(pidx);
                }
            }
            PadChoice::Challenges => self.toggle_challenge_board(),
            PadChoice::Satoshi => self.summon_satoshi(),
            // The world may have changed since the row was drawn: `submit_command_line` asks again.
            PadChoice::Run(line) => self.submit_command_line(line.to_string()),
            PadChoice::Commands | PadChoice::Back => {}
        }
    }
}

#[cfg(test)]
#[path = "pad_menu_tests.rs"]
mod tests;
