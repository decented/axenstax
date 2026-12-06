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

/// The last line of a panel whose seat is too short for all its rows.
pub const MORE_LINE: &str = "More figures than fit here.";

/// Points between one line of the panel and the next, and the whole separation a block's end leaves.
const LINE_GAP: f32 = 2.0;
const BLOCK_GAP: f32 = 6.0;
/// The panel's width and what its frame leaves round the text (points): the margin on each side.
const PANEL_W: f32 = 260.0;
const PANEL_MARGIN: f32 = PANEL_FRAME_H / 2.0;

/// What one line of the panel is, so its height can be known before anything is drawn.
#[derive(Clone)]
enum Line {
    Title(&'static str),
    Row(Row),
    /// Space after a block.
    Gap,
    Sentence,
}

impl Line {
    fn size(&self) -> f32 {
        match self {
            Line::Title(_) => 13.0,
            Line::Row(_) => 12.0,
            Line::Gap => 0.0,
            Line::Sentence => 11.0,
        }
    }
}

/// How tall one laid-out line is (points) and how far the next line starts below its foot.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Metric {
    height: f32,
    after: f32,
}

/// The height of a column of lines (points): each line's height and the space it leaves before the
/// next, with none left after the last. The fitter and the painter both use this, so what is
/// measured is what is drawn.
fn stack_height(items: &[Metric]) -> f32 {
    let last = items.len().saturating_sub(1);
    items.iter().enumerate().map(|(i, m)| m.height + if i == last { 0.0 } else { m.after }).sum()
}

/// How many of the leading `items` fit in `room` points.
fn lines_that_fit(items: &[Metric], room: f32) -> usize {
    (0..items.len()).find(|&i| stack_height(&items[..=i]) > room).unwrap_or(items.len())
}

/// The lines of the panel in order: each block's title, its rows and a gap, then the closing sentence.
fn panel_lines(rows: [(&'static str, Vec<Row>); 3]) -> Vec<Line> {
    let mut lines = Vec::new();
    for (title, rows) in rows {
        lines.push(Line::Title(title));
        lines.extend(rows.into_iter().map(Line::Row));
        lines.push(Line::Gap);
    }
    lines.push(Line::Sentence);
    lines
}

/// A line laid out as text, ready to paint: the galleys and the height they make.
enum Laid {
    /// A single block of text at the left.
    Text(std::sync::Arc<egui::Galley>, egui::Color32),
    /// A label at the left and a figure at the right.
    Row(std::sync::Arc<egui::Galley>, std::sync::Arc<egui::Galley>),
    Gap,
}

impl Laid {
    fn metric(&self, interact_h: f32) -> Metric {
        match self {
            Laid::Text(g, _) => Metric { height: g.size().y, after: LINE_GAP },
            // A row is never shorter than the style's interact height.
            Laid::Row(l, v) => Metric { height: l.size().y.max(v.size().y).max(interact_h), after: LINE_GAP },
            // Advances the cursor only: the spacing before it is the previous line's.
            Laid::Gap => Metric { height: BLOCK_GAP - LINE_GAP, after: 0.0 },
        }
    }
}

/// The panel worked out and ready to paint: where it goes, and what it says.
struct PanelLayout {
    /// The frame, in points.
    rect: egui::Rect,
    /// Each shown line, with its top below the text's top (points).
    shown: Vec<(Laid, f32, Metric)>,
}

/// Work out the panel for a seat whose viewport is `bounds` (points) with its top edge
/// `y_offset` below the seat's top, laying each line out with `painter`'s fonts and the active style.
fn lay_out_panel(ctx: &egui::Context, painter: &egui::Painter, bounds: &egui::Rect, y_offset: f32, lines: &[Line]) -> PanelLayout {
    let y_offset = effective_offset(bounds, y_offset);
    let panel_x = (bounds.max.x - PANEL_W - PANEL_GAP).max(bounds.min.x);
    let panel_y = bounds.min.y + PANEL_GAP + y_offset;
    let rows_h = rows_height_limit(bounds, PANEL_GAP + y_offset);
    let text_w = PANEL_W - 2.0 * PANEL_MARGIN;
    let heading = egui::Color32::from_rgb(220, 200, 120);
    let body = egui::Color32::from_rgb(225, 225, 230);
    let faint = egui::Color32::from_rgb(160, 160, 170);
    let style = ctx.global_style();
    let family = style.text_styles.get(&egui::TextStyle::Body).map_or(egui::FontFamily::Proportional, |f| f.family.clone());
    let interact_h = style.spacing.interact_size.y;
    let font = |size: f32| egui::FontId::new(size, family.clone());
    let one = |text: &str, size: f32, color| painter.layout_no_wrap(text.to_string(), font(size), color);

    let laid: Vec<Laid> = lines
        .iter()
        .map(|l| match l {
            Line::Title(t) => Laid::Text(one(t, l.size(), heading), heading),
            Line::Row(r) => Laid::Row(one(r.label, l.size(), faint), one(&r.value, l.size(), body)),
            Line::Gap => Laid::Gap,
            Line::Sentence => Laid::Text(painter.layout(PANEL_SENTENCE.to_string(), font(l.size()), faint, text_w), faint),
        })
        .collect();
    let metrics: Vec<Metric> = laid.iter().map(|l| l.metric(interact_h)).collect();
    let all = lines_that_fit(&metrics, rows_h);
    let more = Laid::Text(one(MORE_LINE, 11.0, faint), faint);
    let shown_n = if all == laid.len() {
        all
    } else {
        // Room for the closing line too, and no title or gap left hanging at the end.
        let mut n = lines_that_fit(&metrics, (rows_h - more.metric(interact_h).height - LINE_GAP).max(0.0));
        while n > 0 && matches!(lines[n - 1], Line::Title(_) | Line::Gap) {
            n -= 1;
        }
        n
    };
    let mut shown: Vec<(Laid, f32, Metric)> = laid.into_iter().zip(metrics).take(shown_n).map(|(l, m)| (l, 0.0, m)).collect();
    if shown_n < lines.len() {
        let m = more.metric(interact_h);
        shown.push((more, 0.0, m));
    }
    // One pass places every line: the stack's own arithmetic, a line's top being the height of what is above it.
    let mut y = 0.0;
    for (_, top, m) in &mut shown {
        *top = y;
        y += m.height + m.after;
    }
    let metrics: Vec<Metric> = shown.iter().map(|(_, _, m)| *m).collect();
    let content_h = stack_height(&metrics);
    let rect = egui::Rect::from_min_size(egui::pos2(panel_x, panel_y), egui::vec2(PANEL_W, content_h + 2.0 * PANEL_MARGIN));
    PanelLayout { rect, shown }
}

/// Whether the Grown-up panel is drawn on a seat: the F3 overlay is up, its Settings switch is on,
/// and (Tier 3 S10a G3b-1) the limit "the Grown-up panel" leaves the seat allowed.
pub fn grownup_panel_shown(show_debug: bool, switched_on: bool, allowed: bool) -> bool {
    show_debug && switched_on && allowed
}

/// Draw the panel with its top edge `y_offset` below the viewport's top.
/// `y_offset` is 0 when it has the slot to itself, and clears the Reserve
/// gauge when that is showing too.
///
/// The panel never leaves its seat: `viewport` is in physical pixels and is converted to points at
/// the real pixels per point (as the Hearth window does). It registers no egui widget at all: its
/// frame and text are painted straight onto a fixed foreground layer, so nothing in it can sense a
/// hover, a click or a drag, or hold egui's pointer (`wants_pointer_input`, which zeroes seat 0's
/// movement and looking) however it is driven. A seat too short for all the rows shows those that
/// fit, measured from the galleys the text is painted with, then [`MORE_LINE`]. The painter is
/// clipped to the seat, and `y_offset` is lowered when the seat has no room for it.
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
) {
    let (_, bounds) = crate::hearth_ui::window_placement(viewport, ctx.pixels_per_point());
    let lines = panel_lines([
        ("The Tally", tally_rows(tally, stock)),
        ("World bloom", bloom_rows(bloom, terms, joined)),
        ("Places", places_rows(places)),
    ]);
    let layer = egui::LayerId::new(egui::Order::Foreground, egui::Id::new(("grownup_panel", player_index)));
    let painter = ctx.layer_painter(layer).with_clip_rect(bounds);
    let panel = lay_out_panel(ctx, &painter, &bounds, y_offset, &lines);
    painter.rect_filled(panel.rect, egui::CornerRadius::same(4), egui::Color32::from_rgba_premultiplied(0, 0, 0, 180));
    let left = panel.rect.min.x + PANEL_MARGIN;
    let right = panel.rect.max.x - PANEL_MARGIN;
    let top = panel.rect.min.y + PANEL_MARGIN;
    for (laid, line_top, metric) in &panel.shown {
        let y = top + line_top;
        match laid {
            Laid::Text(g, color) => painter.galley(egui::pos2(left, y), g.clone(), *color),
            Laid::Row(label, value) => {
                // Each side is centred on the row, as the old row's centre alignment did.
                painter.galley(egui::pos2(left, y + (metric.height - label.size().y) / 2.0), label.clone(), egui::Color32::WHITE);
                painter.galley(egui::pos2(right - value.size().x, y + (metric.height - value.size().y) / 2.0), value.clone(), egui::Color32::WHITE);
            }
            Laid::Gap => {}
        }
    }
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
            asks: [0; 3],
            closed_asks: 0,
            works: [None; 4],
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

    /// What the panel painted in its last of three frames in a seat `seat` (physical pixels) at `ppp`
    /// pixels per point on a 1280 x 720 screen: each text with its position and height, and the frame.
    struct Painted {
        texts: Vec<(String, egui::Pos2, f32)>,
        frame: egui::Rect,
        /// How many rectangles were painted in all.
        frames: usize,
    }

    impl Painted {
        fn strings(&self) -> Vec<String> {
            self.texts.iter().map(|(t, _, _)| t.clone()).collect()
        }
    }

    fn screen_input(seat: &ViewportRect, ppp: f32) -> egui::RawInput {
        let screen = egui::vec2((seat.x + seat.width).max(1280) as f32 / ppp, (seat.y + seat.height).max(720) as f32 / ppp);
        egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::pos2(0.0, 0.0), screen)), ..Default::default() }
    }

    fn collect(shape: &egui::Shape, out: &mut Painted, frames: &mut Vec<egui::Rect>) {
        match shape {
            egui::Shape::Text(t) => out.texts.push((t.galley.text().to_string(), t.pos, t.galley.size().y)),
            egui::Shape::Rect(r) => frames.push(r.rect),
            egui::Shape::Vec(v) => v.iter().for_each(|s| collect(s, out, frames)),
            _ => {}
        }
    }

    fn painted_of(out: &egui::FullOutput) -> Painted {
        let mut painted = Painted { texts: Vec::new(), frame: egui::Rect::NOTHING, frames: 0 };
        let mut frames = Vec::new();
        out.shapes.iter().for_each(|c| collect(&c.shape, &mut painted, &mut frames));
        painted.frame = frames.first().copied().unwrap_or(egui::Rect::NOTHING);
        painted.frames = frames.len();
        painted
    }

    fn paint_panel(seat: &ViewportRect, ppp: f32, y_offset: f32, places: &PlacesSummary) -> Painted {
        let ctx = egui::Context::default();
        ctx.set_pixels_per_point(ppp);
        let mut last = None;
        for _ in 0..3 {
            let out = ctx.run(screen_input(seat, ppp), |ctx| {
                draw_grownup_panel(ctx, seat, 1, &the_tally(), 9, &summary(), &terms(), places, false, y_offset);
            });
            last = Some(painted_of(&out));
        }
        let last = last.unwrap();
        assert_eq!(last.frames, 1, "the panel paints one frame and nothing else");
        last
    }

    fn every_label(places: &PlacesSummary) -> Vec<&'static str> {
        let tally = tally_rows(&the_tally(), 9);
        let bloom = bloom_rows(&summary(), &terms(), false);
        tally.iter().chain(bloom.iter()).chain(places_rows(places).iter()).map(|r| r.label).collect()
    }

    /// A four-seat split of 1280 x 720: each seat is 360 pixels high. With every block full the
    /// rows are far taller than that, so the panel shows the rows that fit and then the closing
    /// line, and stays inside its seat (the bottom seats included, and the top ones with the
    /// Reserve gauge's offset at two pixels per point, where a seat is 180 points high), measured
    /// against the whole 1280 x 720 screen. It is never pushed back into the seat: it starts where
    /// it was asked to and its content is no taller than the room.
    #[test]
    fn a_short_seat_shows_the_rows_that_fit_then_the_closing_line_inside_its_bounds() {
        let places = every_row_places();
        let all = every_label(&places);
        assert!(all.len() as f32 * 15.0 > 360.0, "the rows ({}) are taller than a 360-pixel seat", all.len());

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
            let seat = ViewportRect { x, y, width: w, height: h };
            let (_, bounds) = crate::hearth_ui::window_placement(&seat, ppp);
            let p = paint_panel(&seat, ppp, y_offset, &places);
            let (painted, area) = (p.strings(), p.frame);
            let case = format!("seat {w}x{h} at ({x},{y}) px, {ppp} px/pt, offset {y_offset}");
            assert!(bounds.contains_rect(area), "{case}: panel {area:?} leaves {bounds:?}");
            let top = bounds.min.y + PANEL_GAP + effective_offset(&bounds, y_offset);
            assert!((area.min.y - top).abs() < 0.5, "{case}: the panel starts at {top}, not pushed to {}", area.min.y);
            assert!(area.height() <= rows_height_limit(&bounds, top - bounds.min.y) + PANEL_FRAME_H + 0.5, "{case}: content {} too tall", area.height());
            assert_eq!(painted.iter().filter(|t| *t == MORE_LINE).count(), 1, "{case}: the closing line, once");
            assert_eq!(painted.last().map(String::as_str), Some(MORE_LINE), "{case}: and it is last");
            assert!(!painted.iter().any(|t| t == PANEL_SENTENCE), "{case}: the foot sentence does not fit");
            let shown = all.iter().filter(|l| painted.iter().any(|t| t == *l)).count();
            assert!(shown < all.len(), "{case}: not every row is shown ({shown})");
        }
        // A plain 360-pixel seat does show some rows.
        let seat = ViewportRect { x: 0, y: 0, width: 640, height: 360 };
        let painted = paint_panel(&seat, 1.0, 0.0, &places).strings();
        assert!(all.iter().filter(|l| painted.iter().any(|t| t == *l)).count() >= 5, "a 360-pixel seat shows several rows: {painted:?}");
        assert_eq!(painted.first().map(String::as_str), Some("The Tally"), "from the top");
    }

    /// A seat with room for everything shows every row and the foot sentence, and no closing line.
    #[test]
    fn a_tall_seat_shows_every_row_and_no_closing_line() {
        let places = every_row_places();
        let seat = ViewportRect { x: 0, y: 0, width: 1280, height: 4000 };
        let p = paint_panel(&seat, 1.0, 0.0, &places);
        let (painted, area) = (p.strings(), p.frame);
        for label in every_label(&places) {
            assert!(painted.iter().any(|t| t == label), "{label} is shown");
        }
        assert!(painted.iter().any(|t| t == PANEL_SENTENCE), "the foot sentence is shown");
        assert!(!painted.iter().any(|t| t == MORE_LINE), "and no closing line");
        let (_, bounds) = crate::hearth_ui::window_placement(&seat, 1.0);
        assert!(bounds.contains_rect(area));
    }

    /// The review's gap: the fitter and the painter are one measure. In a seat with room for all of
    /// it the panel is exactly as tall as its texts, the frame's two margins and the gaps say
    /// (a block's end leaves `BLOCK_GAP` in all, not that and two more `LINE_GAP`s), and a seat sized
    /// to that height plus the outer gaps shows everything, while a point less truncates.
    #[test]
    fn the_fitter_and_the_painter_measure_the_same_height_gaps_included() {
        let places = every_row_places();
        let tall = ViewportRect { x: 0, y: 0, width: 1280, height: 4000 };
        let p = paint_panel(&tall, 1.0, 0.0, &places);
        let h_of = |label: &str| p.texts.iter().find(|(t, _, _)| t == label).map(|(_, _, h)| *h).expect(label);
        let rows = every_label(&places).len() as f32;
        let row_h = h_of("Blocks mined").max(egui::Style::default().spacing.interact_size.y);
        let (title_h, sentence_h) = (h_of("The Tally"), h_of(PANEL_SENTENCE));
        // Three titles, the rows and the sentence, a LINE_GAP after each but the last, and three block gaps.
        let expected = 3.0 * title_h + rows * row_h + sentence_h + (3.0 + rows) * LINE_GAP + 3.0 * (BLOCK_GAP - LINE_GAP);
        assert!((p.frame.height() - PANEL_FRAME_H - expected).abs() < 1e-3, "drawn {} vs {expected}", p.frame.height() - PANEL_FRAME_H);
        // The painted texts span the same height, top of the first title to the foot of the sentence.
        let (first, last) = (&p.texts[0], p.texts.last().unwrap());
        assert!((last.1.y + last.2 - first.1.y - expected).abs() < 1e-3, "the texts span {}", last.1.y + last.2 - first.1.y);

        // A seat exactly as tall as the panel and its two outer gaps shows everything; a point less does not.
        let seat_h = (expected + PANEL_FRAME_H + 2.0 * PANEL_GAP).ceil() as u32;
        let fits = paint_panel(&ViewportRect { x: 0, y: 0, width: 1280, height: seat_h }, 1.0, 0.0, &places).strings();
        assert!(fits.iter().any(|t| t == PANEL_SENTENCE) && !fits.iter().any(|t| t == MORE_LINE), "all of it fits in {seat_h}");
        let less = paint_panel(&ViewportRect { x: 0, y: 0, width: 1280, height: seat_h - 1 }, 1.0, 0.0, &places).strings();
        assert!(less.iter().any(|t| t == MORE_LINE), "a point less truncates");
    }

    /// The panel registers no widget, so a press and release over its text can never hold the pointer
    /// (egui's `wants_pointer_input` zeroes seat 0's movement and looking). Selectable labels would:
    /// they sense clicks and drags even in an Area that is not interactable.
    #[test]
    fn the_panel_registers_no_widget_so_a_click_over_its_text_never_holds_the_pointer() {
        let places = every_row_places();
        let seat = ViewportRect { x: 0, y: 0, width: 1280, height: 4000 };
        let ctx = egui::Context::default();
        let painted = std::cell::RefCell::new(None);
        let run = |events: Vec<egui::Event>| {
            let raw = egui::RawInput { events, ..screen_input(&seat, 1.0) };
            let out = ctx.run(raw, |ctx| draw_grownup_panel(ctx, &seat, 1, &the_tally(), 9, &summary(), &terms(), &places, false, 0.0));
            *painted.borrow_mut() = Some(painted_of(&out));
        };
        for _ in 0..3 {
            run(vec![]);
        }
        let texts = painted.borrow().as_ref().unwrap().texts.clone();
        // The middle of the heading, and of a row's figure.
        let spot = |label: &str| {
            let (_, pos, h) = texts.iter().find(|(t, _, _)| t == label).expect(label);
            *pos + egui::vec2(8.0, h / 2.0)
        };
        for at in [spot("The Tally"), spot("Blocks mined"), spot("5")] {
            let button = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
            let held = |when: &str| {
                assert!(!ctx.wants_pointer_input(), "{when}: the panel holds the pointer");
                assert!(!ctx.is_using_pointer(), "{when}: the panel is using the pointer");
            };
            run(vec![egui::Event::PointerMoved(at)]);
            held("hovering");
            run(vec![button(true)]);
            held("pressed");
            run(vec![]);
            held("held down");
            run(vec![button(false)]);
            held("released");
            run(vec![]);
            held("after");
        }
    }

    /// The closing line is plain UK English, free of money words.
    #[test]
    fn the_closing_line_is_money_free() {
        assert!(crate::copy_lint::banned_in(MORE_LINE, crate::copy_lint::BANNED_MONEY_WORDS).is_empty());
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

    #[test]
    fn the_percentages_clamp() {
        assert_eq!(percent(1.7), "100%");
        assert_eq!(percent(-0.2), "0%");
    }
}
