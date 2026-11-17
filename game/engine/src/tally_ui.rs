//! Living world S5 — the grown-up panel: the Tally and world bloom, drawn in the
//! F3 overlay's top-right slot (where the Deepslate Reserve gauge draws) when
//! Settings -> "Grown-up panel (F3)" is on (decision D16, spec section 5).
//!
//! The figures are about the world, never a person. Numbers are fine here: this
//! is the adult panel, and a child's view of bloom stays words and colour. Every
//! string is covered by the `*_ui.rs` copy lint, so it says "trades", never a
//! money word. Presentation; the rule is `places/`: the panel reads the world
//! and the Places table and decides nothing.

use crate::bloom::{WorldSummary, WorldTerms};
use crate::screen::ViewportRect;
use crate::tally::Tally;

/// The plain sentence at the foot of the panel.
pub const PANEL_SENTENCE: &str = "The Tally counts what was taken and made. Bloom is how alive the places are.";

/// How far down the panel starts when the Reserve gauge is showing in the same
/// slot: the gauge's height and a gap.
pub const BELOW_RESERVE_GAUGE: f32 = 170.0;

/// One row of the panel: what it counts, and the figure.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub label: &'static str,
    pub value: String,
}

fn row(label: &'static str, value: impl Into<String>) -> Row {
    Row { label, value: value.into() }
}

fn percent(x: f32) -> String {
    format!("{}%", (x.clamp(0.0, 1.0) * 100.0).round() as u32)
}

/// The Tally rows: each counter with a plain label, then the stock.
pub fn tally_rows(tally: &Tally, stock: u64) -> Vec<Row> {
    vec![
        row("Blocks mined", tally.mined.to_string()),
        row("Blocks placed", tally.placed.to_string()),
        row("Items crafted", tally.crafted.to_string()),
        row("Items smelted", tally.smelted.to_string()),
        row("Vendor trades", tally.trades.to_string()),
        row("Stock in containers", stock.to_string()),
    ]
}

/// What shows where a figure is absent or this client cannot know it.
const ABSENT: &str = "\u{2014}";

fn plural(n: u32, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

/// The Ideas value: designs built at least once and the builds in all.
pub fn ideas_text(designs: u32, builds: u32) -> String {
    format!("{}, {}", plural(designs, "design", "designs"), plural(builds, "build", "builds"))
}

/// The world-bloom rows: the mean level and the four named terms (life, ideas,
/// people together, time), then the places measured. World totals only.
///
/// A joined client keeps no Plan-build table and no use record (the host does),
/// so it shows "\u{2014}" for ideas and time; its life and people are what it can
/// compute from its own copy of the world. Time also shows "\u{2014}" where no
/// place has a use record yet.
pub fn bloom_rows(bloom: &WorldSummary, terms: &WorldTerms, joined: bool) -> Vec<Row> {
    let ideas = if joined { ABSENT.to_string() } else { ideas_text(terms.ideas.0, terms.ideas.1) };
    let ideas_row = row("Ideas", ideas);
    if bloom.regions == 0 {
        return vec![row("Places measured", "none yet"), ideas_row];
    }
    let time = match terms.time {
        Some(u) if !joined => percent(u),
        _ => ABSENT.to_string(),
    };
    vec![
        row("Bloom, mean level", percent(bloom.mean_level)),
        row("Life", percent(terms.life)),
        ideas_row,
        row("People together", percent(terms.people)),
        row("Time", time),
        row("Places measured", bloom.regions.to_string()),
    ]
}

/// Tier 3 S1 (T §11.4) — what the panel says of the Places: how many of them stand at each
/// stage, how many have a material at each of the four Turning steps, and the pace. World
/// figures only: a count of places, never a person, and no tide figure or percentage.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PlacesSummary {
    /// `WorldMeta.pace`: 0 for a world with no turn.
    pub pace: u8,
    /// Places by stage: Wild, Camp, Hamlet, Village, Town.
    pub by_stage: [u32; 5],
    /// Places whose lowest Turning material is `[material][step]` (Food, Wood, Stone, Iron, Air).
    pub turning: [[u32; 4]; 5],
}

impl PlacesSummary {
    /// The summary of a set of Place views: the authority's own table seen through
    /// `places_wire::view_of` for a local seat, the views a joined client was told of otherwise.
    pub fn of<'a>(pace: u8, views: impl IntoIterator<Item = &'a crate::places_wire::PlaceView>) -> Self {
        let mut s = Self { pace, ..Self::default() };
        for v in views {
            s.by_stage[usize::from(v.stage).min(4)] += 1;
            if v.turning != crate::places_wire::NO_TURNING && usize::from(v.turning) < 5 {
                s.turning[usize::from(v.turning)][usize::from(v.step).min(3)] += 1;
            }
        }
        s
    }
}

/// The Places rows: the pace in words, the places by stage and each Turning material in the same
/// four steps the Hearth window uses.
pub fn places_rows(s: &PlacesSummary) -> Vec<Row> {
    let pace = crate::menu::pace_name(s.pace).unwrap_or("no turn");
    let mut rows = vec![row("Pace", pace)];
    if s.pace == 0 {
        return rows;
    }
    if s.by_stage.iter().all(|&n| n == 0) {
        rows.push(row("Places standing", "none yet"));
        return rows;
    }
    const STAGE_LABELS: [&str; 5] = ["Wild places", "Camps", "Hamlets", "Villages", "Towns"];
    for (label, &n) in STAGE_LABELS.into_iter().zip(s.by_stage.iter()) {
        if n > 0 {
            rows.push(row(label, n.to_string()));
        }
    }
    for (material, steps) in crate::hearth_ui::MATERIAL_NAMES.into_iter().zip(s.turning.iter()) {
        for (step, &n) in steps.iter().enumerate() {
            if n > 0 {
                let words = crate::hearth_ui::step_words(step as u8);
                rows.push(row(material, format!("{words}, {}", plural(n, "place", "places"))));
            }
        }
    }
    rows
}

/// Space left round the panel inside its seat: the gap under the top edge, mirrored below
/// (points).
const PANEL_GAP: f32 = 12.0;
/// What the panel's frame takes above and below its rows (points): the inner margin, twice.
const PANEL_FRAME_H: f32 = 20.0;
/// The shortest the scrolling rows may be (points), so a very short seat still shows a row or two.
const PANEL_MIN_ROWS_H: f32 = 24.0;

/// How far below its seat's top the panel may start (points), `wanted` being the offset the caller
/// asks for (the Reserve gauge's height when that shows too): lowered when the seat is too short
/// to leave the shortest scrolling rows under the gauge, so the panel always fits the seat.
pub fn effective_offset(bounds: &egui::Rect, wanted: f32) -> f32 {
    let room = bounds.height() - 2.0 * PANEL_GAP - PANEL_FRAME_H - PANEL_MIN_ROWS_H;
    wanted.min(room).max(0.0)
}

/// The tallest the panel's rows may be, in points, in a seat whose viewport is `bounds` (points)
/// with the panel's top edge `top` points from the viewport's top: what is left to the seat's
/// bottom edge after the gaps and the frame.
pub fn rows_height_limit(bounds: &egui::Rect, top: f32) -> f32 {
    (bounds.height() - top - PANEL_GAP - PANEL_FRAME_H).max(PANEL_MIN_ROWS_H)
}

/// Should the Grown-up panel of seat `pidx` ignore the pointer, so that its scrolling rows never
/// hold egui's pointer (`wants_pointer_input`, which zeroes seat 0's movement and looking)?
/// Yes for every seat but 0 (a controller seat's cursor always reads as captured), for seat 0
/// when it is played by a controller (`seat0_on_controller`: `GameState::p1_gamepad` is set, and
/// the mouse is not captured, so a pointer resting on the rows would hold egui's pointer for
/// good), and for seat 0 on the mouse while its cursor is captured. Only seat 0 on the mouse with
/// a free cursor may scroll the rows.
pub fn panel_ignores_pointer(pidx: usize, seat0_on_controller: bool, cursor_captured: bool) -> bool {
    pidx != 0 || seat0_on_controller || cursor_captured
}

/// Draw the panel with its top edge `y_offset` below the viewport's top.
/// `y_offset` is 0 when it has the slot to itself, and clears the Reserve
/// gauge when that is showing too.
///
/// The panel never leaves its seat: `viewport` is in physical pixels and is converted to points at
/// the real pixels per point (as the Hearth window does), and the rows sit in a vertical scroll
/// area no taller than what is left of the seat. Once a frame has found them too tall the area
/// takes the pointer, so the wheel scrolls them, but only while the seat's cursor is free
/// (`cursor_captured` false), as the Reserve gauge does: a captured cursor resting on the panel
/// would otherwise hold egui's pointer and freeze play (`wants_pointer_input`). A controller
/// seat's cursor always reads as captured, so there the panel never takes the pointer; the caller
/// passes [`panel_ignores_pointer`], which also covers seat 0 played by a controller. The Area
/// is constrained to the seat, and `y_offset` is lowered when the seat has no room for it.
pub fn draw_grownup_panel(
    ctx: &egui::Context,
    viewport: &ViewportRect,
    player_index: usize,
    tally: &Tally,
    stock: u64,
    bloom: &WorldSummary,
    terms: &WorldTerms,
    places: &PlacesSummary,
    joined: bool,
    y_offset: f32,
    cursor_captured: bool,
) {
    let (_, bounds) = crate::hearth_ui::window_placement(viewport, ctx.pixels_per_point());
    let panel_w = 260.0_f32;
    let panel_x = bounds.max.x - panel_w - PANEL_GAP;
    let y_offset = effective_offset(&bounds, y_offset);
    let panel_y = bounds.min.y + PANEL_GAP + y_offset;
    let rows_h = rows_height_limit(&bounds, PANEL_GAP + y_offset);
    let heading = egui::Color32::from_rgb(220, 200, 120);
    let body = egui::Color32::from_rgb(225, 225, 230);
    let faint = egui::Color32::from_rgb(160, 160, 170);
    let id = egui::Id::new(("grownup_panel", player_index));
    let overflowed_id = id.with("overflowed");
    let overflowed = ctx.data(|d| d.get_temp::<bool>(overflowed_id)).unwrap_or(false);

    egui::Area::new(id)
        .fixed_pos(egui::pos2(panel_x, panel_y))
        .constrain_to(bounds)
        .interactable(overflowed && !cursor_captured)
        .show(ctx, |ui| {
            egui::Frame::new()
                .fill(egui::Color32::from_rgba_premultiplied(0, 0, 0, 180))
                .inner_margin(egui::Margin::same(10))
                .corner_radius(egui::CornerRadius::same(4))
                .show(ui, |ui| {
                    ui.set_min_width(panel_w - 20.0);
                    ui.set_max_width(panel_w - 20.0);
                    let out = egui::ScrollArea::vertical()
                        .id_salt(("grownup_rows", player_index))
                        .max_height(rows_h)
                        .min_scrolled_height(PANEL_MIN_ROWS_H.min(rows_h))
                        .auto_shrink([false, true])
                        .show(ui, |ui| {
                            for (title, rows) in [
                                ("The Tally", tally_rows(tally, stock)),
                                ("World bloom", bloom_rows(bloom, terms, joined)),
                                ("Places", places_rows(places)),
                            ] {
                                ui.label(egui::RichText::new(title).color(heading).strong().size(13.0));
                                for r in rows {
                                    ui.horizontal(|ui| {
                                        ui.label(egui::RichText::new(r.label).color(faint).size(12.0));
                                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                            ui.label(egui::RichText::new(r.value).color(body).size(12.0));
                                        });
                                    });
                                }
                                ui.add_space(6.0);
                            }
                            ui.label(egui::RichText::new(PANEL_SENTENCE).color(faint).size(11.0));
                        });
                    let now_overflowed = out.content_size.y > out.inner_rect.height() + 0.5;
                    ctx.data_mut(|d| d.insert_temp(overflowed_id, now_overflowed));
                });
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn summary() -> WorldSummary {
        WorldSummary { mean_level: 0.62, mean_eco: 0.7, mean_people: 0.2, regions: 12 }
    }

    fn terms() -> WorldTerms {
        WorldTerms { life: 0.7, ideas: (4, 11), people: 0.2, time: Some(0.35) }
    }

    fn get(rows: &[Row], label: &str) -> Option<String> {
        rows.iter().find(|r| r.label == label).map(|r| r.value.clone())
    }

    #[test]
    fn the_tally_rows_name_each_counter_and_the_stock() {
        let t = Tally { mined: 5, placed: 4, crafted: 3, smelted: 2, trades: 1 };
        let rows = tally_rows(&t, 77);
        let get = |label: &str| get(&rows, label);
        assert_eq!(get("Blocks mined").as_deref(), Some("5"));
        assert_eq!(get("Blocks placed").as_deref(), Some("4"));
        assert_eq!(get("Items crafted").as_deref(), Some("3"));
        assert_eq!(get("Items smelted").as_deref(), Some("2"));
        assert_eq!(get("Vendor trades").as_deref(), Some("1"));
        assert_eq!(get("Stock in containers").as_deref(), Some("77"));
    }

    #[test]
    fn the_bloom_rows_show_the_mean_and_the_four_named_terms() {
        let rows = bloom_rows(&summary(), &terms(), false);
        assert_eq!(get(&rows, "Bloom, mean level").as_deref(), Some("62%"));
        assert_eq!(get(&rows, "Life").as_deref(), Some("70%"));
        assert_eq!(get(&rows, "Ideas").as_deref(), Some("4 designs, 11 builds"));
        assert_eq!(get(&rows, "People together").as_deref(), Some("20%"));
        assert_eq!(get(&rows, "Time").as_deref(), Some("35%"));
        assert_eq!(get(&rows, "Places measured").as_deref(), Some("12"));
        // The four sit in the order the grown-up reads them, under the level.
        let labels: Vec<&str> = rows.iter().map(|r| r.label).collect();
        assert_eq!(
            labels,
            ["Bloom, mean level", "Life", "Ideas", "People together", "Time", "Places measured"]
        );
    }

    #[test]
    fn a_term_with_nothing_behind_it_shows_a_dash() {
        let none = WorldTerms { time: None, ..terms() };
        assert_eq!(get(&bloom_rows(&summary(), &none, false), "Time").as_deref(), Some("\u{2014}"));
        // A single design built once is singular.
        assert_eq!(ideas_text(1, 1), "1 design, 1 build");
        assert_eq!(ideas_text(0, 0), "0 designs, 0 builds");
    }

    #[test]
    fn a_joined_client_shows_a_dash_for_ideas_and_time_but_keeps_life_and_people() {
        // Even if the client somehow held figures, it must not present them.
        let rows = bloom_rows(&summary(), &terms(), true);
        assert_eq!(get(&rows, "Ideas").as_deref(), Some("\u{2014}"));
        assert_eq!(get(&rows, "Time").as_deref(), Some("\u{2014}"));
        assert_eq!(get(&rows, "Life").as_deref(), Some("70%"));
        assert_eq!(get(&rows, "People together").as_deref(), Some("20%"));
        let none = bloom_rows(&WorldSummary::default(), &WorldTerms::default(), true);
        assert_eq!(get(&none, "Ideas").as_deref(), Some("\u{2014}"));
    }

    #[test]
    fn with_no_region_scanned_the_panel_says_so_instead_of_showing_zeros() {
        let rows = bloom_rows(&WorldSummary::default(), &WorldTerms::default(), false);
        assert_eq!(get(&rows, "Places measured").as_deref(), Some("none yet"));
        assert_eq!(get(&rows, "Life"), None);
        assert_eq!(get(&rows, "Ideas").as_deref(), Some("0 designs, 0 builds"));
    }

    #[test]
    fn the_panel_text_is_plain_and_money_free() {
        let mut all = String::new();
        for r in bloom_rows(&summary(), &terms(), false).into_iter().chain(bloom_rows(&summary(), &terms(), true)) {
            all.push_str(r.label);
            all.push(' ');
            all.push_str(&r.value);
            all.push(' ');
        }
        assert!(crate::copy_lint::banned_in(&all, crate::copy_lint::BANNED_MONEY_WORDS).is_empty());
    }

    fn view(stage: u8, turning: u8, step: u8, member: bool) -> crate::places_wire::PlaceView {
        crate::places_wire::PlaceView {
            cx: 0,
            cz: 0,
            incarnation: 1,
            hearth_y: 64,
            stage,
            village: false,
            alive: true,
            plentiful: 0,
            free: 0,
            safe: false,
            fed: stage > 0,
            turning,
            step,
            you_are_member: member,
        }
    }

    #[test]
    fn the_places_block_counts_places_by_stage_and_names_steps_in_words() {
        let none = crate::places_wire::NO_TURNING;
        let views = [view(1, 1, 0, false), view(1, none, 0, true), view(2, 3, 2, false), view(0, 0, 3, false), view(4, none, 0, false)];
        let rows = places_rows(&PlacesSummary::of(2, views.iter()));
        assert_eq!(get(&rows, "Pace").as_deref(), Some("Steady"));
        assert_eq!(get(&rows, "Wild places").as_deref(), Some("1"));
        assert_eq!(get(&rows, "Camps").as_deref(), Some("2"));
        assert_eq!(get(&rows, "Hamlets").as_deref(), Some("1"));
        assert_eq!(get(&rows, "Villages"), None, "a stage with no place has no row");
        assert_eq!(get(&rows, "Towns").as_deref(), Some("1"));
        assert_eq!(get(&rows, "Wood").as_deref(), Some("just begun, 1 place"));
        assert_eq!(get(&rows, "Iron").as_deref(), Some("well on, 1 place"));
        assert_eq!(get(&rows, "Food").as_deref(), Some("nearly there, 1 place"));
        // No tide figure, no percentage: the only digits are place counts.
        for r in &rows {
            assert!(!r.value.contains('%'), "{}: no percentage", r.label);
        }
    }

    #[test]
    fn the_places_block_holds_no_figure_about_a_person() {
        // The same places, told by a client that is a member of all of them and by one that is of
        // none: the block is the same, because nothing about who is looking reaches it.
        let none = crate::places_wire::NO_TURNING;
        let of = |member| [view(1, 1, 1, member), view(2, none, 0, member), view(3, 3, 2, member)];
        let (a, b) = (of(true), of(false));
        assert_eq!(places_rows(&PlacesSummary::of(2, a.iter())), places_rows(&PlacesSummary::of(2, b.iter())));
        // Every row is a label from the fixed lists and a value of place counts and step words.
        let allowed_labels: Vec<&str> = ["Pace", "Places standing", "Wild places", "Camps", "Hamlets", "Villages", "Towns"]
            .into_iter()
            .chain(crate::hearth_ui::MATERIAL_NAMES)
            .collect();
        for r in places_rows(&PlacesSummary::of(2, a.iter())) {
            assert!(allowed_labels.contains(&r.label), "{}: a fixed world label", r.label);
        }
    }

    #[test]
    fn the_places_block_with_no_turn_or_no_place_says_so() {
        let rows = places_rows(&PlacesSummary::of(0, [view(1, 0, 0, false)].iter()));
        assert_eq!(rows, vec![row("Pace", "no turn")], "a world with no turn lists no place");
        let rows = places_rows(&PlacesSummary::of(3, std::iter::empty()));
        assert_eq!(get(&rows, "Pace").as_deref(), Some("Saga"));
        assert_eq!(get(&rows, "Places standing").as_deref(), Some("none yet"));
        let mut all = String::new();
        for r in rows {
            all.push_str(&format!("{} {} ", r.label, r.value));
        }
        assert!(crate::copy_lint::banned_in(&all, crate::copy_lint::BANNED_MONEY_WORDS).is_empty());
    }

    /// Places of every stage, at every Turning material and step: far more rows than a short seat holds.
    fn every_row_places() -> PlacesSummary {
        let none = crate::places_wire::NO_TURNING;
        let mut views = Vec::new();
        for stage in 0..=4u8 {
            for turning in 0..5u8 {
                for step in 0..4u8 {
                    views.push(view(stage, turning, step, false));
                }
            }
            views.push(view(stage, none, 0, false));
        }
        PlacesSummary::of(2, views.iter())
    }

    fn the_tally() -> Tally {
        Tally { mined: 5, placed: 4, crafted: 3, smelted: 2, trades: 1 }
    }

    /// A four-seat split of 1280 x 720: each seat is 360 pixels high. With every block full the
    /// rows are far taller than that, and the panel still stays inside its seat (the bottom seats
    /// included, and the top ones with the Reserve gauge's offset at two pixels per point, where a
    /// seat is 180 points high), measured against the whole 1280 x 720 screen.
    #[test]
    fn the_panel_stays_inside_a_short_seat_however_many_rows_it_has() {
        let places = every_row_places();
        let tally = the_tally();
        let rows = tally_rows(&tally, 9).len() + bloom_rows(&summary(), &terms(), false).len() + places_rows(&places).len();
        assert!(rows as f32 * 15.0 > 360.0, "the rows ({rows}) are taller than a 360-pixel seat");

        // (seat x, y, width, height in pixels, pixels per point, y_offset: the Reserve gauge showing).
        let seats = [
            (0u32, 0u32, 640u32, 360u32, 1.0f32, 0.0f32),
            (640, 360, 640, 360, 1.0, 0.0),
            (640, 360, 640, 360, 1.0, BELOW_RESERVE_GAUGE),
            (640, 360, 640, 360, 2.0, 0.0),
            // The review's case: the top seats at two pixels per point, the Reserve gauge showing.
            (0, 0, 640, 360, 2.0, BELOW_RESERVE_GAUGE),
            (640, 0, 640, 360, 2.0, BELOW_RESERVE_GAUGE),
            (0, 360, 640, 360, 2.0, BELOW_RESERVE_GAUGE),
            (640, 360, 640, 360, 2.0, BELOW_RESERVE_GAUGE),
        ];
        for (x, y, w, h, ppp, y_offset) in seats {
            let ctx = egui::Context::default();
            ctx.set_pixels_per_point(ppp);
            let seat = ViewportRect { x, y, width: w, height: h };
            let (_, bounds) = crate::hearth_ui::window_placement(&seat, ppp);
            // The screen is the whole 1280 x 720 window, not just up to the seat's far corner.
            let screen = egui::vec2(1280.0 / ppp, 720.0 / ppp);
            for _ in 0..3 {
                let raw = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::pos2(0.0, 0.0), screen)), ..Default::default() };
                let _ = ctx.run(raw, |ctx| {
                    draw_grownup_panel(ctx, &seat, 1, &tally, 9, &summary(), &terms(), &places, false, y_offset, false);
                });
            }
            let area = ctx.memory(|m| m.area_rect(egui::Id::new(("grownup_panel", 1)))).expect("the panel was drawn");
            let case = format!("seat {w}x{h} at ({x},{y}) px, {ppp} px/pt, offset {y_offset}");
            assert!(bounds.contains_rect(area), "{case}: panel {area:?} leaves {bounds:?}");
        }
    }

    /// The offset is lowered only when the seat has no room for it, never below nothing.
    #[test]
    fn the_reserve_offset_is_lowered_only_in_a_seat_too_short_for_it() {
        let seat = |h: f32| egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(320.0, h));
        assert_eq!(effective_offset(&seat(720.0), BELOW_RESERVE_GAUGE), BELOW_RESERVE_GAUGE, "a tall seat keeps it");
        assert_eq!(effective_offset(&seat(180.0), BELOW_RESERVE_GAUGE), 180.0 - 2.0 * PANEL_GAP - PANEL_FRAME_H - PANEL_MIN_ROWS_H);
        assert_eq!(effective_offset(&seat(180.0), 0.0), 0.0, "no gauge, no offset");
        assert_eq!(effective_offset(&seat(30.0), BELOW_RESERVE_GAUGE), 0.0, "never negative");
    }

    /// With the rows overflowing the panel takes the pointer to scroll them, but never while the
    /// seat's cursor is captured: a captured cursor resting over it must not hold egui's pointer,
    /// or the play gate (`gameplay_input_suppressed`, in `game_loop.rs`) freezes movement, looking
    /// and break/use until the cursor leaves. A controller seat's cursor always reads as captured.
    #[test]
    fn overflowing_rows_never_take_the_pointer_while_the_cursor_is_captured() {
        let places = every_row_places();
        let tally = the_tally();
        let seat = ViewportRect { x: 0, y: 0, width: 640, height: 360 };
        let screen = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(1280.0, 720.0));
        // (cursor captured) -> (egui wants the pointer, the play gate holds)
        let gate_after_hovering = |captured: bool| {
            let ctx = egui::Context::default();
            let mut over = None;
            for frame in 0..4 {
                let mut raw = egui::RawInput { screen_rect: Some(screen), ..Default::default() };
                if frame == 3 {
                    // The pointer rests where the rows are (the panel's right-hand top corner).
                    let at = over.unwrap_or(egui::pos2(600.0, 40.0));
                    raw.events.push(egui::Event::PointerMoved(at));
                }
                let _ = ctx.run(raw, |ctx| {
                    draw_grownup_panel(ctx, &seat, 0, &tally, 9, &summary(), &terms(), &places, false, 0.0, captured);
                });
                over = ctx.memory(|m| m.area_rect(egui::Id::new(("grownup_panel", 0)))).map(|r| r.center());
            }
            assert!(
                ctx.data(|d| d.get_temp::<bool>(egui::Id::new(("grownup_panel", 0)).with("overflowed"))).unwrap_or(false),
                "the rows overflow the seat"
            );
            (
                ctx.egui_wants_pointer_input(),
                crate::game_loop::gameplay_input_suppressed(false, ctx.egui_wants_keyboard_input(), ctx.egui_wants_pointer_input()),
            )
        };
        assert_eq!(gate_after_hovering(false), (true, true), "a free cursor over overflowing rows scrolls them");
        assert_eq!(gate_after_hovering(true), (false, false), "a captured cursor: not interactive, the play gate is not held");
    }

    /// Seat 0 played by a controller does not capture the mouse, so a remembered mouse position
    /// over the rows would hold egui's pointer and zero the controller's movement: the caller's
    /// condition holds for it whatever the mouse says. Every seat but 0 always ignores the pointer.
    #[test]
    fn the_panel_ignores_the_pointer_for_a_controller_seat_zero_and_every_other_seat() {
        // (seat, seat 0 on a controller, cursor captured) -> ignores the pointer
        for (pidx, controller, captured, want) in [
            (0, false, false, false),
            (0, false, true, true),
            (0, true, false, true),
            (0, true, true, true),
            (1, false, false, true),
            (3, false, true, true),
            (2, true, false, true),
        ] {
            assert_eq!(panel_ignores_pointer(pidx, controller, captured), want, "seat {pidx}, controller {controller}, captured {captured}");
        }
        // And through egui: seat 0 on a controller (`p1_gamepad = Some(0)`, mouse uncaptured), the
        // pointer resting on overflowing rows, does not hold the play gate.
        let places = every_row_places();
        let tally = the_tally();
        let seat = ViewportRect { x: 0, y: 0, width: 640, height: 360 };
        let screen = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(1280.0, 720.0));
        let p1_gamepad: Option<usize> = Some(0);
        let ctx = egui::Context::default();
        let mut over = None;
        for frame in 0..4 {
            let mut raw = egui::RawInput { screen_rect: Some(screen), ..Default::default() };
            if frame == 3 {
                raw.events.push(egui::Event::PointerMoved(over.unwrap_or(egui::pos2(600.0, 40.0))));
            }
            let _ = ctx.run(raw, |ctx| {
                let ignore = panel_ignores_pointer(0, p1_gamepad.is_some(), false);
                draw_grownup_panel(ctx, &seat, 0, &tally, 9, &summary(), &terms(), &places, false, 0.0, ignore);
            });
            over = ctx.memory(|m| m.area_rect(egui::Id::new(("grownup_panel", 0)))).map(|r| r.center());
        }
        assert!(
            ctx.data(|d| d.get_temp::<bool>(egui::Id::new(("grownup_panel", 0)).with("overflowed"))).unwrap_or(false),
            "the rows overflow the seat"
        );
        assert!(!ctx.egui_wants_pointer_input(), "the pointer is not held");
        assert!(!crate::game_loop::gameplay_input_suppressed(false, ctx.egui_wants_keyboard_input(), ctx.egui_wants_pointer_input()));
    }

    #[test]
    fn the_percentages_clamp() {
        assert_eq!(percent(1.7), "100%");
        assert_eq!(percent(-0.2), "0%");
    }
}
