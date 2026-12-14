//! Tier 3 S9-3 — the Foundation Stone window (Spec W §3.3, §3.5; plan §S9-3), a local seat's; a joined seat's
//! (`works_join_game`) draws the same rows. The player calls the block the Cornerstone.
//!
//! Before a Work is chosen it lists the Works, each with "Choose" (enabled when the site passes) or the line that
//! says why the site does not, and the stages. A finished Station or Aqueduct explains its gift.
//! After choosing, the window shows the Work, when it was
//! chosen, its stages with the one under way marked, and, in a Build step, "Build the <stage>" with what it would
//! lock (S9-4); while that build is under way, "Stop the build" for its starter only. In a `--no-lend` process it says
//! only that Great Works can't be raised there.
//!
//! The window draws what it is handed ([`StoneView`]); the game decides (`works_game`). No text is typed here and
//! no person is named.

use crate::window_pad;
use crate::works::def::{StepDef, WorkDef};

pub(crate) mod guide;
mod station;

/// The window's title: the block's name to the player.
pub const TITLE: &str = "Cornerstone";

/// What one Work row of the list shows before one is chosen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Choice {
    pub id: u8,
    pub name: String,
    /// `None`: the site passes. Else the line that says why it does not.
    pub refusal: Option<std::borrow::Cow<'static, str>>,
}

/// What the window shows this frame.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StoneView {
    /// `--no-lend`: one line.
    Asleep,
    /// No Work chosen at this stone yet.
    Choose { choices: Vec<Choice>, note: Option<&'static str> },
    /// The Work chosen here; `build` in a Build step (S9-4).
    Chosen {
        id: u8,
        name: String,
        chosen_day: u32,
        stage: u8,
        raised: bool,
        build: Option<BuildOffer>,
        /// The Keystones step's row (S9-5), in that step only.
        keystones: Option<crate::works::sockets::KeystonesView>,
        /// The Grown step's counts (S9-6 carry-in), in that step only.
        garden: Option<crate::works::garden::GardenView>,
        /// The Raise step's row (S9-7), in that step only.
        raise: Option<crate::works::raise::RaiseView>,
        note: Option<&'static str>,
    },
}

/// A Build step's row in the window (S9-4).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BuildOffer {
    /// No stage build yet: "Build the <stage>" and the line of what it locks (`plan_ui::ghost_price_line`).
    Start { label: String, quote: Vec<(crate::block::BlockId, u32)>, price: String },
    /// The stage build is under way; `may_stop` for the seat that paid for it only; `crew` while the place's crew
    /// raises it (`places::crews::boosted`: four cells a machine beat; else two, as any build).
    UnderWay { may_stop: bool, crew: bool },
}

/// "Stop the build", the payer's button.
pub const STOP_LABEL: &str = "Stop the build";
/// The line beside a stage build the place's crew is raising.
pub const UNDER_WAY_CREW_LINE: &str = "The place's builders are raising this stage.";
/// The line beside a stage build with no crew (the place has none for it now).
pub const UNDER_WAY_LINE: &str = "This stage is being built.";

/// The line beside a stage build under way.
pub const fn under_way_line(crew: bool) -> &'static str {
    if crew { UNDER_WAY_CREW_LINE } else { UNDER_WAY_LINE }
}

/// What the window asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StoneOutcome {
    InProgress,
    Closed,
    /// Choose the Work with this id.
    Pick(u8),
    /// Start the stage build, at the quote shown (S9-4).
    Build,
    /// Stop the stage build (the starter's, S9-4).
    Stop,
}

/// A step, in the stage list.
pub fn step_words(step: &StepDef) -> String {
    match step {
        StepDef::Build => "build it".to_string(),
        StepDef::Keystones { count, .. } => format!("set {count} Keystones"),
        StepDef::Grown { .. } => "grow a living garden round it".to_string(),
        StepDef::Raise { hands } => format!("raise it together, {hands} hands on the Cornerstone"),
    }
}

/// The stage list: one line per stage, "<n>. <Stage>: <steps>".
pub fn stage_lines(def: &WorkDef) -> Vec<String> {
    def.stages
        .iter()
        .enumerate()
        .map(|(i, s)| format!("{}. {}: {}", i + 1, s.name, s.steps.iter().map(step_words).collect::<Vec<_>>().join(", then ")))
        .collect()
}

/// A visitor can read this before the water runs.
pub(crate) fn site_hint(id: u8, stage: u8) -> Option<&'static str> {
    use crate::works::def::{AQUEDUCT, LIBRARY};
    match (id, stage) {
        (AQUEDUCT, 0) => Some("This will water other settlements. Leave the south side open for the plaque."),
        (AQUEDUCT, 1) => Some("The two Keystone sockets face south, above the sandstone on either side of the middle arch."),
        (AQUEDUCT, 2) => Some("The north stairs lead up to the channel. Gather at the Cornerstone below to raise the Work."),
        (LIBRARY, 0) => Some("The door faces south, with a Keystone socket at eye level on each side of it. The books are Red, Green and Blue Wallpaper."),
        (LIBRARY, 1) => Some("The roof steps up to its ridge. Its middle stays open for the lantern."),
        (LIBRARY, 2) => Some("Gather at the Cornerstone in the hall to raise the Work. The plaque will stand on the lectern."),
        _ => None,
    }
}

/// Beside a stage whose Plan sets wallpaper, for whoever lays it by hand: the first Use papers the face (`game_loop`'s
/// wallpaper rule), and the next on that papered face places the block the stage counts.
pub(crate) fn paper_line(id: u8, stage: u8) -> Option<&'static str> {
    let name = crate::works::def::work(id)?.stages.get(usize::from(stage))?.plan.as_deref()?;
    let papers = crate::works::def::stage_plan(name)?.cells.iter().any(|c| crate::block::is_wallpaper(c.block_id));
    papers.then_some("By hand, wallpaper first papers the wall you touch. Use it again on the same face to set the block.")
}

/// Under a Work that is under way in a Creative world (`works::phase::runs_here`).
pub(crate) const CREATIVE_WAITS: &str = "Great Works wait while this world is in Creative.";

/// The Keystones step's lines (S9-5, fix round): how many of the Work's sockets are set (a number about the Work, never
/// about a person), the person-or-villager rule, a socket that needs clearing, and a villager hand only when the
/// viewing seat can use it (`KeystonesView::hand_ready`).
pub fn keystone_lines(k: &crate::works::sockets::KeystonesView) -> Vec<String> {
    let mut out = vec![format!("Keystones set: {} of {}.", k.set, k.count), KEYSTONE_RULE_LINE.to_string()];
    if k.occupied > 0 {
        out.push(format!("A socket holds something else. {}", crate::works::sockets::CLEAR_SOCKET));
    }
    if k.hand_ready {
        out.push(KEYSTONE_HAND_LINE.to_string());
    }
    out
}

/// The rule, under the count: each Keystone is set by a different person, or by a villager's hand beside one of theirs.
pub const KEYSTONE_RULE_LINE: &str = "Each is set by a different person, or by a villager's hand once you have set one. A new day in a lively place can bring a hand.";
/// The line while a villager hand is ready and the viewing seat has set its own Keystone (Spec W §3.5).
pub const KEYSTONE_HAND_LINE: &str = "A villager's hand is ready: you can set the next Keystone yourself now.";

/// The Grown step's line (S9-6 carry-in): the columns of the ring grown since the step began and the kinds among them,
/// against what the step needs. Numbers about the Work, never about a person; each shown at most at its need (the
/// step completes at the next works beat once both are met).
pub fn garden_line(g: &crate::works::garden::GardenView) -> String {
    format!(
        "Garden grown: {} of {} columns, {} of {} kinds.",
        g.columns.min(g.cells),
        g.cells,
        g.kinds_now.min(u16::from(g.kinds)),
        g.kinds
    )
}

/// How a Raise is held (S9-7): the line under the count.
pub const RAISE_HOW_LINE: &str = "Within 12 blocks, hold Use on the Cornerstone together. Sneak and Use opens this window. On touch, Use is the Place button.";

/// The Raise step's lines (S9-7): hands holding now and villager hands ready, against what the step needs (numbers
/// about the Work, never about a person), how to hold, and a waiting raising's line.
pub fn raise_lines(r: &crate::works::raise::RaiseView) -> Vec<String> {
    let mut out = vec![format!("Hands on the Cornerstone: {} of {}.", (r.holding.saturating_add(r.ready)).min(r.hands), r.hands)];
    if r.ready > 0 {
        out.push(format!("Villager hands ready: {}.", r.ready.min(r.hands.saturating_sub(1))));
    }
    out.push(RAISE_HOW_LINE.to_string());
    if let Some(w) = r.wait {
        out.push(w.to_string());
    }
    out
}

/// "Build the <stage>" for the stage under way.
pub fn build_label(def: &WorkDef, stage: u8) -> String {
    let name = def.stages.get(usize::from(stage)).map_or("next stage", |s| s.name.as_str());
    format!("Build the {}", name.to_lowercase())
}

/// The shared scrolling body keeps Done below the content and inside the safe part
/// of this seat, even with phone-sized controls. Keep the existing window and scroll ids.
pub(crate) fn work_window(
    ctx: &egui::Context,
    viewport: &crate::screen::ViewportRect,
    player_index: usize,
    title: &'static str,
    ids: (&'static str, &'static str),
    body: impl FnOnce(&mut egui::Ui),
) -> bool {
    work_window_with(ctx, viewport, player_index, title, ids, |_| {}, body)
}

/// [`work_window`], with `foot` drawn before Done on its line.
pub(crate) fn work_window_with(
    ctx: &egui::Context,
    viewport: &crate::screen::ViewportRect,
    player_index: usize,
    title: &'static str,
    ids: (&'static str, &'static str),
    foot: impl FnOnce(&mut egui::Ui),
    body: impl FnOnce(&mut egui::Ui),
) -> bool {
    let hint = window_pad::begin(ctx, player_index);
    let (centre, seat) = crate::hearth_ui::window_placement(viewport, ctx.pixels_per_point());
    let bounds = seat.intersect(ctx.content_rect());
    let (width, height) = crate::hearth_ui::content_limits(ctx, &bounds, hint);
    let mut open = true;
    let mut closed = false;
    egui::Window::new(title)
        .id(egui::Id::new((ids.0, player_index)))
        .open(&mut open)
        .resizable(false)
        .collapsible(false)
        .pivot(egui::Align2::CENTER_CENTER)
        .fixed_pos(centre)
        .constrain_to(bounds)
        .max_width(bounds.width())
        .max_height(bounds.height())
        .show(ctx, |ui| {
            ui.set_max_width(width);
            egui::ScrollArea::vertical()
                .id_salt((ids.1, player_index))
                .max_height(height)
                // As in `menu.rs`: a Window's UI may only use the size it had last frame. With a
                // small floor a long list grew a little each frame and moved its buttons under
                // the pointer. `height` already fits the seat.
                .min_scrolled_height(height)
                .show(ui, |ui| {
                    window_pad::scroll(ui);
                    body(ui);
                });
            ui.add_space(6.0);
            if !hint.is_empty() {
                ui.label(egui::RichText::new(hint).size(12.0).weak());
            }
            ui.horizontal(|ui| {
                foot(ui);
                closed = window_pad::button(ui, "done", (), true, egui::Button::new("Done"));
            });
        });
    window_pad::end(ctx, player_index);
    closed || !open
}

/// Draw the window for seat `player_index` in its `viewport` (physical pixels).
pub fn draw_stone_ui(
    ctx: &egui::Context,
    viewport: &crate::screen::ViewportRect,
    player_index: usize,
    view: &StoneView,
    guide: Option<&guide::Guide>,
) -> StoneOutcome {
    let mut outcome = StoneOutcome::InProgress;
    if work_window(ctx, viewport, player_index, TITLE, ("work_stone_window", "work_stone_body"), |ui| {
        draw_body(ui, view, guide, &mut outcome);
    }) {
        outcome = StoneOutcome::Closed;
    }
    outcome
}

/// The Works a place may begin, each with "Choose" or the line that says why not here. The one chosen this frame.
pub(crate) fn draw_choices(ui: &mut egui::Ui, choices: &[Choice]) -> Option<u8> {
    let mut chosen = None;
    for c in choices {
        ui.add_space(6.0);
        ui.heading(c.name.as_str());
        match c.id {
            crate::works::def::LIGHTHOUSE => { ui.label("Extend the town’s quiet nights beyond its edge."); }
            crate::works::def::STATION => { ui.label("Let this town run more railway lines to other worlds."); }
            crate::works::def::LIBRARY => {
                ui.label("Keep a shelf of drawings people choose to leave. Anyone who comes here can copy them, build them and change them.");
            }
            crate::works::def::AQUEDUCT => {
                ui.label("Help nearby settlements reach plenty with less Food. This town gives the water to others.");
            }
            _ => {}
        }
        if let Some(def) = crate::works::def::work(c.id) {
            ui.label(crate::works::site::needs_line(def));
            if c.id == crate::works::def::LIBRARY {
                ui.label("The door faces south.");
            }
            for line in stage_lines(def) {
                ui.label(egui::RichText::new(line).size(12.0));
            }
        }
        match &c.refusal {
            None => {
                if window_pad::button(ui, ("choose", c.id), (), true, egui::Button::new(format!("Choose {}", c.name))) {
                    chosen = Some(c.id);
                }
            }
            Some(why) => {
                window_pad::button(ui, ("choose", c.id), (), false, egui::Button::new(format!("Choose {}", c.name)));
                ui.label(egui::RichText::new(why.as_ref()).weak());
            }
        }
    }
    chosen
}

/// "Build the <stage>" under what it locks; true when pressed. `ready` is false for the moment a joined seat's earlier
/// changes are still on their way to its host.
pub(crate) fn draw_stage_start(ui: &mut egui::Ui, label: &str, price: &str, ready: bool) -> bool {
    ui.add_space(4.0);
    ui.label(egui::RichText::new(price).size(12.0));
    window_pad::button(ui, "build", (label, price), ready, egui::Button::new(label))
}

fn draw_body(ui: &mut egui::Ui, view: &StoneView, guide: Option<&guide::Guide>, outcome: &mut StoneOutcome) {
    match view {
        StoneView::Asleep => {
            ui.label(crate::works::pick::ASLEEP_LINE);
        }
        StoneView::Choose { choices, note } => {
            ui.label("Choose a Great Work for this place.");
            if let Some(id) = draw_choices(ui, choices) {
                *outcome = StoneOutcome::Pick(id);
            }
            if let Some(n) = note {
                ui.label(egui::RichText::new(*n).weak());
            }
        }
        StoneView::Chosen { id, name, chosen_day, stage, raised, build, keystones, garden, raise, note } => {
            ui.heading(name.as_str());
            if let Some(guide) = guide {
                guide.draw(ui);
            }
            ui.label(format!("Chosen on day {chosen_day}."));
            if !raised && let Some(line) = site_hint(*id, *stage) {
                ui.label(line);
                if keystones.is_none() && garden.is_none() && raise.is_none() && let Some(line) = paper_line(*id, *stage) {
                    ui.label(line);
                }
            }
            if let Some(def) = crate::works::def::work(*id) {
                for (i, line) in stage_lines(def).into_iter().enumerate() {
                    let mark = if *raised || i < usize::from(*stage) {
                        "done"
                    } else if i == usize::from(*stage) {
                        "now"
                    } else {
                        ""
                    };
                    ui.label(if mark.is_empty() { line } else { format!("{line} ({mark})") });
                }
                match build {
                    Some(BuildOffer::Start { label, price, .. }) => {
                        if draw_stage_start(ui, label, price, true) {
                            *outcome = StoneOutcome::Build;
                        }
                    }
                    Some(BuildOffer::UnderWay { may_stop, crew }) => {
                        ui.add_space(4.0);
                        ui.label(under_way_line(*crew));
                        if *may_stop {
                            if window_pad::button(ui, "stop", (), true, egui::Button::new(STOP_LABEL)) {
                                *outcome = StoneOutcome::Stop;
                            }
                        } else {
                            ui.label(egui::RichText::new(crate::works::build::ONLY_THE_STARTER).weak());
                        }
                    }
                    None => {}
                }
                if let Some(k) = keystones {
                    ui.add_space(4.0);
                    for line in keystone_lines(k) {
                        ui.label(line);
                    }
                }
                if let Some(g) = garden {
                    ui.add_space(4.0);
                    ui.label(garden_line(g));
                }
                if let Some(r) = raise {
                    ui.add_space(4.0);
                    for line in raise_lines(r) {
                        ui.label(line);
                    }
                    if window_pad::driving(ui) {
                        ui.label("Sneaking stays on until you press the right stick again. Turn it off before you hold Use.");
                    }
                }
            }
            if let Some(n) = note {
                ui.label(egui::RichText::new(*n).weak());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn find(shape: &egui::Shape, needle: &str) -> Option<egui::Rect> {
        match shape {
            egui::Shape::Text(t) if t.galley.text() == needle => Some(t.visual_bounding_rect()),
            egui::Shape::Vec(v) => v.iter().find_map(|s| find(s, needle)),
            _ => None,
        }
    }

    /// Every stage whose Plan sets wallpaper says what laying it by hand does, and no other stage does.
    #[test]
    fn the_stages_with_wallpaper_say_how_to_lay_it_by_hand() {
        use crate::works::def::{AQUEDUCT, LIBRARY, LIGHTHOUSE, STATION};
        let said = |id: u8| (0..4).filter(|&stage| paper_line(id, stage).is_some()).collect::<Vec<u8>>();
        assert_eq!((said(AQUEDUCT), said(LIBRARY)), (vec![1, 2], vec![0]));
        assert!(said(LIGHTHOUSE).is_empty() && said(STATION).is_empty());
        assert!(paper_line(LIBRARY, 0).unwrap().len() <= crate::works_wire::LINE_LEN, "a joiner reads it whole");
        assert!(CREATIVE_WAITS.len() <= crate::works_wire::LINE_LEN);
        let no_pace = crate::works::site::SiteRefusal::NoPace.line();
        assert!(no_pace.len() <= crate::works_wire::LINE_LEN, "{}", no_pace.len());
    }

    /// The window opens at its full height: the list of every Work, in the right half of a split screen,
    /// keeps its buttons still from the first frame a person can aim at, so a quick press lands.
    #[test]
    fn the_list_of_works_opens_at_its_full_height_and_a_quick_press_chooses() {
        let ctx = egui::Context::default();
        crate::egui_integration::configure_style_for(&ctx, false);
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1280.0, 720.0));
        let seat = crate::screen::ViewportRect { x: 640, y: 0, width: 640, height: 720 };
        let choices = crate::works::def::bundled().iter().map(|d| Choice { id: d.id, name: d.name.clone(), refusal: None }).collect();
        let view = StoneView::Choose { choices, note: None };
        let words = format!("Choose {}", crate::works::def::work(crate::works::def::LIGHTHOUSE).unwrap().name);
        let frame = |events: Vec<egui::Event>| {
            let raw = egui::RawInput { screen_rect: Some(screen), events, ..Default::default() };
            let mut outcome = StoneOutcome::InProgress;
            let out = ctx.run_ui(raw, |ui| outcome = draw_stone_ui(ui.ctx(), &seat, 1, &view, None));
            let at = out.shapes.iter().find_map(|s| find(&s.shape, &words).filter(|r| s.clip_rect.expand(1.0).contains_rect(*r)));
            (outcome, at)
        };
        // The first two frames measure and place the window.
        let _ = frame(vec![]);
        let _ = frame(vec![]);
        let pos = frame(vec![]).1.expect("the button is drawn").center();
        assert!(pos.x > 640.0, "in seat 1's half: {pos:?}");
        let button = |pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        let _ = frame(vec![egui::Event::PointerMoved(pos)]);
        let _ = frame(vec![button(true)]);
        assert_eq!(frame(vec![button(false)]).0, StoneOutcome::Pick(crate::works::def::LIGHTHOUSE));
        for i in 0..12 {
            let now = frame(vec![]).1.expect("still drawn").center();
            assert!(now.distance(pos) < 0.5, "frame {i}: the button moved from {pos:?} to {now:?}");
        }
    }
}
