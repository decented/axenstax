//! The hosting panel's page (Spec B §7.7, Tier 3 S10a decision 14): the operator controls that are
//! built, on one page, for whoever hosts a world from this computer.
//!
//! It collects: sign-in, the allow list, the block list, the chat level, `standing_deeds`, and (Tier 3 S11
//! H4) `plans_from_outside` and the refused marks (`refused-marks.txt`: an entry box, the list as two words,
//! and the plain words of T6). The other §7.7 entries (letters and visa rules) are not built and have no row
//! here. An operator can only tighten: the chat level offers only the
//! levels stricter than the one in force, and sign-in, the allow list and the block list are shown,
//! not set, because they come from the host's contacts, blocks and (on a computer with a grown-up)
//! its household rules. `standing_deeds` is a runtime choice for the session, never world state.
//! Nothing here says who is hosting: no join yet proves that.
//!
//! NATIVE-ONLY: the web build has no multiplayer.
#![cfg(not(target_arch = "wasm32"))]

use crate::access_policy::Allow;
use crate::comms::CommsLevel;

pub const HEADING_NOTE: &str = "What decides who can join this world. You can make chat stricter here; the rest follows your contacts, your blocks and, on a computer with a grown-up, its rules.";
pub const SIGN_IN: &str = "Sign-in";
pub const ALLOW_LIST: &str = "Allow list";
pub const BLOCK_LIST: &str = "Block list";
pub const CHAT_LEVEL: &str = "Chat level";
pub const CHAT_NOTE: &str = "You can only make chat stricter. It reaches players who join after you change it.";
pub const CLOSED: &str = "This world is closed to joiners until you host again.";

/// The seven controls the page carries, in the order it draws them. A control that is built and not
/// here fails `the_hosting_panel_reaches_every_built_operator_control`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Control {
    SignIn,
    AllowList,
    BlockList,
    ChatLevel,
    StandingDeeds,
    PlansFromOutside,
    RefusedMarks,
}

pub const CONTROLS: [Control; 7] = [
    Control::SignIn,
    Control::AllowList,
    Control::BlockList,
    Control::ChatLevel,
    Control::StandingDeeds,
    Control::PlansFromOutside,
    Control::RefusedMarks,
];

impl Control {
    /// The row's label.
    pub fn label(self) -> &'static str {
        match self {
            Control::SignIn => SIGN_IN,
            Control::AllowList => ALLOW_LIST,
            Control::BlockList => BLOCK_LIST,
            Control::ChatLevel => CHAT_LEVEL,
            Control::StandingDeeds => crate::lan_ui::STANDING_DEEDS_LABEL,
            Control::PlansFromOutside => crate::plans_from_outside::LABEL,
            Control::RefusedMarks => crate::refused_marks::LABEL,
        }
    }
}

/// The allow list as the page words it: an open world and a closed one both list nobody, so the
/// count alone cannot say which.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AllowView {
    Open,
    Only(usize),
}

/// What the page reads from the hosted world (`HostedServer::hosting_view`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HostingView {
    pub signin_required: bool,
    pub allow: AllowView,
    pub blocked: usize,
    pub chat: CommsLevel,
    pub closed: bool,
}

impl HostingView {
    pub fn new(signin_required: bool, allow: &Allow, blocked: usize, chat: CommsLevel, closed: bool) -> Self {
        let allow = match allow {
            Allow::Open => AllowView::Open,
            Allow::Only(keys) => AllowView::Only(keys.len()),
        };
        HostingView { signin_required, allow, blocked, chat, closed }
    }

    pub fn sign_in_text(&self) -> &'static str {
        if self.signin_required { "required" } else { "not required" }
    }

    pub fn allow_text(&self) -> String {
        match self.allow {
            AllowView::Open => "off (open)".to_string(),
            AllowView::Only(0) => "on, nobody listed (nobody can join)".to_string(),
            AllowView::Only(n) => format!("on, {n} listed"),
        }
    }

    pub fn block_text(&self) -> String {
        match self.blocked {
            0 => "nobody blocked".to_string(),
            n => format!("{n} blocked"),
        }
    }
}

/// How the page words a chat level.
pub fn chat_text(level: CommsLevel) -> &'static str {
    match level {
        CommsLevel::Anyone => "everyone in the world",
        CommsLevel::Approved => "contacts only",
        CommsLevel::Blocked => "no chat",
    }
}

/// The levels stricter than `current`, loosest first: all the page ever offers.
pub fn tighter_than(current: CommsLevel) -> Vec<CommsLevel> {
    [CommsLevel::Approved, CommsLevel::Blocked].into_iter().filter(|l| *l < current).collect()
}

/// The level after an operator's request: never looser than `current`.
pub fn tightened(current: CommsLevel, asked: CommsLevel) -> CommsLevel {
    current.min(asked)
}

/// Tier 3 S11 H4 (decisions 11, 12) — the two Plan rows' state, which the game hands the page each frame and
/// reads back: the host's `plans_from_outside`, what is typed in the refused-marks box, the list as two words,
/// and the line the last add was answered with. `asked` is set when the host pressed "Refuse".
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlanRows {
    pub policy: crate::plans_from_outside::PlansFromOutside,
    pub draft: String,
    pub refused: Vec<String>,
    pub line: Option<&'static str>,
    /// What to say about the refused-marks file itself (`refused_marks::Kept::notice`, review m1).
    pub notice: Option<&'static str>,
    pub asked: bool,
}

impl Default for PlanRows {
    fn default() -> Self {
        PlanRows {
            policy: crate::plans_from_outside::PlansFromOutside::HOME,
            draft: String::new(),
            refused: Vec::new(),
            line: None,
            notice: None,
            asked: false,
        }
    }
}

/// The refused-marks box's button.
pub const REFUSE: &str = "Refuse";
/// The list, when it is empty.
pub const NONE_REFUSED: &str = "none";

fn draw_plans_from_outside(ui: &mut egui::Ui, rows: &mut PlanRows) {
    use crate::plans_from_outside::{PlansFromOutside, HINT};
    ui.horizontal_wrapped(|ui| {
        ui.label(crate::plans_from_outside::LABEL);
        for choice in PlansFromOutside::ALL {
            if ui.selectable_label(rows.policy == choice, choice.shown()).clicked() {
                rows.policy = choice;
            }
        }
    });
    ui.label(egui::RichText::new(HINT).size(12.0).color(egui::Color32::from_rgb(150, 150, 160)));
}

fn draw_refused_marks(ui: &mut egui::Ui, rows: &mut PlanRows) {
    use crate::refused_marks::{BROAD_NOTE, LABEL, LIMIT_NOTE};
    let grey = egui::Color32::from_rgb(150, 150, 160);
    ui.horizontal(|ui| {
        ui.label(LABEL);
        let list = if rows.refused.is_empty() { NONE_REFUSED.to_string() } else { rows.refused.join(", ") };
        ui.label(egui::RichText::new(list).strong());
    });
    if let Some(notice) = rows.notice {
        ui.colored_label(egui::Color32::from_rgb(230, 200, 150), notice);
    }
    ui.horizontal(|ui| {
        ui.add(egui::TextEdit::singleline(&mut rows.draft).desired_width(220.0).char_limit(80));
        if ui.small_button(REFUSE).clicked() {
            rows.asked = true;
        }
    });
    if let Some(line) = rows.line {
        ui.label(egui::RichText::new(line).size(12.0));
    }
    ui.label(egui::RichText::new(BROAD_NOTE).size(12.0).color(grey));
    ui.label(egui::RichText::new(LIMIT_NOTE).size(12.0).color(grey));
}

fn row(ui: &mut egui::Ui, control: Control, value: &str) {
    ui.horizontal(|ui| {
        ui.label(control.label());
        ui.label(egui::RichText::new(value).strong());
    });
}

/// The page, inside a panel's frame. `view` is `None` when the world is not at hand (only
/// `standing_deeds` is drawn then). Returns a chat level the operator asked for this frame, always
/// stricter than the one shown.
pub fn draw_page(
    ui: &mut egui::Ui,
    view: Option<&HostingView>,
    standing_deeds: &mut u8,
    plans: &mut PlanRows,
) -> Option<CommsLevel> {
    let mut asked = None;
    if let Some(v) = view {
        ui.label(egui::RichText::new(HEADING_NOTE).size(12.0).color(egui::Color32::from_rgb(150, 150, 160)));
        if v.closed {
            ui.colored_label(egui::Color32::from_rgb(230, 200, 150), CLOSED);
        }
    }
    // Every control, in the order of `CONTROLS`: a control added to the list is drawn here, and one
    // that has no row is a compile error.
    for control in CONTROLS {
        match (control, view) {
            (Control::SignIn, Some(v)) => row(ui, control, v.sign_in_text()),
            (Control::AllowList, Some(v)) => row(ui, control, &v.allow_text()),
            (Control::BlockList, Some(v)) => row(ui, control, &v.block_text()),
            (Control::ChatLevel, Some(v)) => {
                ui.horizontal(|ui| {
                    ui.label(control.label());
                    ui.label(egui::RichText::new(chat_text(v.chat)).strong());
                    for level in tighter_than(v.chat) {
                        if ui.small_button(chat_text(level)).clicked() {
                            asked = Some(level);
                        }
                    }
                });
                if v.chat != CommsLevel::Blocked {
                    ui.label(egui::RichText::new(CHAT_NOTE).size(12.0).color(egui::Color32::from_rgb(150, 150, 160)));
                }
            }
            (Control::StandingDeeds, _) => {
                crate::lan_ui::draw_standing_deeds_row(ui, standing_deeds);
            }
            // The host's own choices about its world, as `standing_deeds`: drawn whether or not the world is at hand.
            (Control::PlansFromOutside, _) => draw_plans_from_outside(ui, plans),
            (Control::RefusedMarks, _) => draw_refused_marks(ui, plans),
            // The world is not at hand: only the session's own choice is drawn.
            (_, None) => {}
        }
    }
    asked
}

#[cfg(test)]
#[path = "hosting_panel_tests.rs"]
pub(crate) mod tests;
