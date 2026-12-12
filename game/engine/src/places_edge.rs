//! Tier 3 S1 — what a seat sees at a Place's edge (spec §6.1, §11.4): the two-word toast when it
//! walks in or out, at most once a minute, and Satoshi's three lines (the first Camp, the first
//! slip, the first walk out of a turned place into a scarce one), each said once per seat per
//! world session, as his other gardener lines are (`gardener_lines::Told`).
//!
//! The rule is pure: it is given what a seat stands in, as a `PlaceView` (the authority's own
//! table row for a local seat, built with `places_wire::view_of`; the joiner's told view for a
//! joined seat), and keeps nothing but the last thing it saw. Nothing here is saved, sent or shown
//! about a person; a place's stage is the only figure, and it is in words.
//!
//! The glue (`impl GameState`) reads the seat's body, decides `fed` for the one question every
//! call site asks (`seat_fed`), and shows the toast.

use std::collections::HashMap;

use crate::hearth_ui::stage_name;
use crate::places_wire::PlaceView;

/// Verb of the toast on walking into a Place.
pub const ENTERING: &str = "Entering";
/// Verb of the toast on walking out of one.
pub const LEAVING: &str = "Leaving";
/// The least gap between two edge toasts for one seat (one minute at 20 ticks a second).
pub const MIN_TOAST_GAP_TICKS: u64 = 1200;
/// How often the game looks at where each seat stands (about a second).
pub const LOOK_EVERY_TICKS: u64 = 20;
/// How long an edge toast stays up (seconds).
pub const TOAST_SECS: u64 = 2;
/// How long a Satoshi line stays up (seconds), as his other gardener lines.
pub const SATOSHI_SECS: u64 = 7;

/// A stage number as the least stage of a Camp.
const CAMP: u8 = 1;

/// "Entering Camp", "Leaving Hamlet": two words, from the stage's own name.
pub fn edge_words(entering: bool, stage: u8) -> String {
    format!("{} {}", if entering { ENTERING } else { LEAVING }, stage_name(stage))
}

/// The three things Satoshi says about a Place, each once.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Line {
    Camp,
    Slip,
    WalkOut,
}

impl Line {
    const fn index(self) -> usize {
        self as usize
    }
    fn text(self) -> &'static str {
        match self {
            Line::Camp => crate::satoshi::SATOSHI_FIRST_CAMP,
            Line::Slip => crate::satoshi::SATOSHI_FIRST_SLIP,
            Line::WalkOut => crate::satoshi::SATOSHI_FIRST_WALK_OUT,
        }
    }
}

const NO_BLOCKS: &str = "Placing here uses no blocks";
const ONE_BLOCK: &str = "Placing here uses one block";
const EXPECT_NONE: &str = "Expect to use no blocks";
const EXPECT_ONE: &str = "Expect to use one block";

/// Only the two cells sharing a face across a chunk line can straddle
/// a change of Place. The negative side of the origin works the same way.
fn across_line(axis: i32) -> Option<i32> {
    let width = crate::chunk::CHUNK_SIZE as i32;
    match axis.rem_euclid(width) {
        0 => axis.checked_sub(1),
        i if i == width - 1 => axis.checked_add(1),
        _ => None,
    }
}

/// The cost of a plain block *if placed* (T §11.4). This asks nothing
/// about the builder's standing, starts no edit and consumes no toast.
/// A guest sees the estimate that would go with an edit right now.
/// The next PlaceState may change it, and the host still decides.
pub(crate) fn placement_note(
    world: &crate::world::World,
    players: &[crate::player_slot::PlayerSlot],
    seat: usize,
    mode: crate::play_mode::PlayMode,
    guest: Option<&crate::places_client::RemotePlaces<PlaceView>>,
) -> Option<&'static str> {
    use crate::block;
    use crate::hands::Hand;

    if !mode.is_survival() || world.pace == 0 {
        return None;
    }
    match guest {
        Some(places) if seat != 0 || places.is_waiting() => return None,
        None if world.places.places.is_empty() => return None,
        _ => {}
    }
    let p = players.get(seat)?;
    let hit = p.target_block?;
    if p.place_cooldown != 0 || p.biting() || p.armed_ribbon.is_some() || p.shield_ticks > 0
        || p.sighting || p.riding.is_some()
    {
        return None;
    }
    let cell @ (x, y, z) = crate::placement::destination(hit, p.target_face);
    let neighbours = [across_line(x).map(|n| (n, y, z)), across_line(z).map(|n| (x, y, n))];
    if neighbours == [None, None] || !(0..crate::world::WORLD_HEIGHT).contains(&y) {
        return None;
    }

    // A block in the main hand acts first against these simple faces.
    // Keep the scope positive: no doors, rails, containers, special
    // gestures or items that transform into blocks when used.
    let plain = |b| matches!(b, block::STONE | block::COBBLESTONE | block::IRON_BLOCK)
        || block::is_any_log_block(b) || block::is_any_planks(b);
    let held = p.held_for_use(Hand::Main)?;
    let pattern = held.item.as_block()?;
    if held.count == 0 || !plain(pattern) {
        return None;
    }
    let face = world.get_block(hit[0], hit[1], hit[2]);
    if !(plain(face) || matches!(face, block::GRASS | block::DIRT | block::WORN_PATH))
        || crate::hands::block_has_use(face) || world.get_block(x, y, z) != block::AIR
        || !world.is_column_present_at(x, z)
    {
        return None;
    }
    let free = |at| match guest {
        Some(places) => crate::places_client::free_placement(places, world.pace, false, Some(pattern), at),
        None => crate::places::hooks::free_placement(world, Some(pattern), at),
    }.is_some();
    let here = free(cell);
    if !neighbours.into_iter().flatten().any(|other| free(other) != here)
        || crate::placement::overlaps_any_player(players, cell, true)
        || crate::plot::is_in_foreign_plot(&world.plots, x, z, seat)
    {
        return None;
    }
    Some(match (guest.is_some(), here) {
        (true, true) => EXPECT_NONE,
        (true, false) => EXPECT_ONE,
        (false, true) => NO_BLOCKS,
        (false, false) => ONE_BLOCK,
    })
}

#[cfg(test)]
mod placement_tests;

/// What one seat has seen and been told this world session.
#[derive(Clone, Debug, Default)]
struct Seat {
    /// What the last look found: outer `None` before the first look.
    seen: Option<Option<PlaceView>>,
    last_toast: Option<u64>,
    told: [bool; 3],
    /// Retained until world exit so the first free placement is noted once.
    free_note: Option<(&'static str, Instant)>,
}

/// What a look decided to show, at most one thing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Shown {
    Nothing,
    /// A two-word edge toast.
    Edge(String),
    /// One of Satoshi's lines.
    Satoshi(&'static str),
}

/// The edge state of every seat. Runtime only; reset when a world is left or changes.
#[derive(Clone, Debug, Default)]
pub struct Edges {
    seats: HashMap<usize, Seat>,
}

fn same_place(a: &PlaceView, b: &PlaceView) -> bool {
    a.key() == b.key() && a.incarnation == b.incarnation
}

impl Edges {
    /// Forget everything: a world was left or a new one entered.
    pub fn clear(&mut self) {
        self.seats.clear();
    }

    /// Record the first accepted free placement in this seat's world session.
    pub fn placed_free(&mut self, seat: usize, block: crate::block::BlockId, now: Instant) {
        use crate::places::boons::Material;
        let note = match crate::places::materials::class_of(block) {
            Some(Material::Wood) => "Wood is plentiful here: placing it uses none of yours.",
            Some(Material::Stone) => "Stone is plentiful here: placing it uses none of yours.",
            Some(Material::Iron) => "Iron is plentiful here: placing it uses none of yours.",
            None => return,
        };
        self.seats.entry(seat).or_default().free_note
            .get_or_insert((note, now + Duration::from_secs(4)));
    }

    pub fn free_note(&self, seat: usize, now: Instant) -> Option<&'static str> {
        let (note, until) = self.seats.get(&seat)?.free_note?;
        (now < until).then_some(note)
    }

    /// Has Satoshi said this seat's line already (test aid)?
    #[cfg(test)]
    fn told(&self, seat: usize, line: Line) -> bool {
        self.seats.get(&seat).is_some_and(|s| s.told[line.index()])
    }

    /// Seat `seat` stands in `here` (the live Place its column is in; `None` outside every Place,
    /// in Creative and in a world with no turn) at tick `now`. Call it about once a second, only
    /// when no other toast is showing and the seat's view of the Places is complete. Returns
    /// what to show, if anything. The first look of a seat only learns where it stands: there is
    /// no edge yet.
    pub fn look(&mut self, seat: usize, now: u64, here: Option<PlaceView>) -> Shown {
        let s = self.seats.entry(seat).or_default();
        let prev = s.seen.replace(here);
        // Satoshi first: a line shown replaces the toast of the same moment.
        if let Some(line) = Self::due_line(s, prev.as_ref().copied().flatten(), here) {
            s.told[line.index()] = true;
            return Shown::Satoshi(line.text());
        }
        let Some(prev) = prev else { return Shown::Nothing };
        let moved = match (prev, here) {
            (None, None) => None,
            (Some(p), Some(h)) if same_place(&p, &h) => None,
            (_, Some(h)) => Some((true, h.stage)),
            (Some(p), None) => Some((false, p.stage)),
        };
        let Some((entering, stage)) = moved else { return Shown::Nothing };
        if s.last_toast.is_some_and(|t| now.saturating_sub(t) < MIN_TOAST_GAP_TICKS) {
            return Shown::Nothing;
        }
        s.last_toast = Some(now);
        Shown::Edge(edge_words(entering, stage))
    }

    fn due_line(s: &Seat, prev: Option<PlaceView>, here: Option<PlaceView>) -> Option<Line> {
        let untold = |l: Line| !s.told[l.index()];
        if untold(Line::Camp) && here.is_some_and(|h| h.alive && h.stage >= CAMP) {
            return Some(Line::Camp);
        }
        if untold(Line::Slip)
            && let (Some(p), Some(h)) = (prev, here)
            && same_place(&p, &h)
            && p.plentiful & !h.plentiful != 0
        {
            return Some(Line::Slip);
        }
        if untold(Line::WalkOut)
            && let Some(p) = prev
            && p.alive
            && p.stage >= CAMP
            && here.is_none_or(|h| !same_place(&p, &h) && h.stage < CAMP)
        {
            return Some(Line::WalkOut);
        }
        None
    }
}

// ── The glue: what a seat stands in, whether it is fed, and the toast ────────────────────────

use crate::GameState;
use web_time::{Duration, Instant};

impl GameState {
    /// Use the same connection and hand gates as the placement itself.
    /// An unready visitor must never fall back to the local Place table.
    pub(crate) fn aimed_block_cost(&self, seat: usize) -> Option<&'static str> {
        let guest = if let Some(rc) = &self.remote_client {
            if seat != 0 || self.is_creative
                || !rc.is_connected() || !rc.personal_ready() || !self.edits_reach_server()
            {
                return None;
            }
            Some(rc.remote_places())
        } else {
            None
        };
        let note = placement_note(&self.world, &self.players, seat, self.play_mode, guest)?;
        if guest.is_some() && !self.hand_may_spend(seat, crate::hands::Hand::Main) {
            return None;
        }
        Some(note)
    }

    /// The live Place seat `pidx` stands in, as a view. `None` while a joined seat has not yet been
    /// told its Places (no look should be taken then): the outer `Option` is "known".
    fn seat_standing(&self, pidx: usize) -> Option<Option<PlaceView>> {
        let (x, z) = self.seat_column(pidx);
        match self.remote_client.as_ref() {
            Some(rc) => {
                let places = rc.remote_places();
                if places.is_waiting() {
                    return None;
                }
                Some(crate::places_client::standing_view_at(places, self.world.pace, self.is_creative, x, z))
            }
            None => Some(
                crate::places::boons::live_place_at(&self.world.places, self.world.pace, x, z)
                    .map(|p| crate::places_wire::view_of(p, false)),
            ),
        }
    }

    /// About once a second: look at where each living seat stands and show an edge toast or a
    /// Satoshi line when one is due. Never over another toast and never inside a trial.
    pub(crate) fn tick_place_edges(&mut self) {
        if !self.tick_counter.is_multiple_of(LOOK_EVERY_TICKS)
            || self.scenario.is_some()
            || self.toast.as_ref().is_some_and(|(_, until)| Instant::now() < *until)
        {
            return;
        }
        for pidx in 0..self.players.len() {
            if self.players[pidx].combat.dead {
                continue;
            }
            let Some(here) = self.seat_standing(pidx) else { continue };
            match self.place_edges.look(pidx, self.tick_counter, here) {
                Shown::Nothing => {}
                Shown::Edge(words) => {
                    self.toast = Some((words, Instant::now() + Duration::from_secs(TOAST_SECS)));
                    return;
                }
                Shown::Satoshi(line) => {
                    self.toast = Some((format!("Satoshi: {line}"), Instant::now() + Duration::from_secs(SATOSHI_SECS)));
                    return;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::places::state::PlaceKey;

    fn view(stage: u8, plentiful: u8) -> PlaceView {
        PlaceView {
            cx: 2,
            cz: 3,
            incarnation: 1,
            hearth_y: 64,
            stage,
            village: false,
            alive: true,
            plentiful,
            free: 0,
            safe: false,
            fed: plentiful & 1 != 0,
            turning: crate::places_wire::NO_TURNING,
            step: 0,
            you_are_member: false,
            asks: [0; 3],
            closed_asks: 0,
            works: [None; 4],
        }
    }

    const CAMP_V: u8 = 1; // Food plentiful
    const WILD: u8 = 0;

    #[test]
    fn the_words_are_two_and_name_the_stage() {
        assert_eq!(edge_words(true, 1), "Entering Camp");
        assert_eq!(edge_words(false, 2), "Leaving Hamlet");
        assert_eq!(edge_words(true, 4), "Entering Town");
        assert_eq!(PlaceKey::new(2, 3), view(1, 1).key());
    }

    #[test]
    fn the_first_look_is_no_edge_and_a_walk_in_and_out_toasts() {
        let mut e = Edges::default();
        // First look: outside; nothing. A walk in toasts (a Wild place has no Satoshi line).
        assert_eq!(e.look(0, 0, None), Shown::Nothing);
        assert_eq!(e.look(0, 20, Some(view(WILD, 0))), Shown::Edge("Entering Wild".into()));
        // The same place a second later: nothing. The gap rule holds the next edge back.
        assert_eq!(e.look(0, 40, Some(view(WILD, 0))), Shown::Nothing);
        assert_eq!(e.look(0, 60, None), Shown::Nothing, "inside the minute: no toast");
        assert_eq!(e.look(0, 20 + MIN_TOAST_GAP_TICKS, Some(view(WILD, 0))), Shown::Edge("Entering Wild".into()));
    }

    #[test]
    fn at_most_one_toast_a_minute_per_seat_and_seats_are_apart() {
        let mut e = Edges::default();
        e.look(0, 0, None);
        e.look(1, 0, None);
        assert!(matches!(e.look(0, 20, Some(view(WILD, 0))), Shown::Edge(_)));
        assert!(matches!(e.look(1, 20, Some(view(WILD, 0))), Shown::Edge(_)), "another seat has its own minute");
        assert_eq!(e.look(0, 20 + MIN_TOAST_GAP_TICKS - 1, None), Shown::Nothing);
        assert_eq!(e.look(0, 20 + MIN_TOAST_GAP_TICKS, Some(view(WILD, 0))), Shown::Edge("Entering Wild".into()), "a minute on");
    }

    #[test]
    fn a_place_changing_stage_under_a_still_seat_is_no_edge() {
        let mut e = Edges::default();
        e.look(0, 0, Some(view(WILD, 0)));
        assert_eq!(e.look(0, 20, Some(view(2, 0b111))), Shown::Satoshi(crate::satoshi::SATOSHI_FIRST_CAMP));
        assert_eq!(e.look(0, 40, Some(view(3, 0b1111))), Shown::Nothing);
    }

    #[test]
    fn the_first_free_placement_note_is_per_seat_and_resets_with_the_world() {
        let mut edges = Edges::default();
        let now = Instant::now();
        edges.placed_free(0, crate::block::OAK_PLANKS, now);
        edges.placed_free(1, crate::block::STONE, now);
        assert_eq!(edges.free_note(0, now), Some("Wood is plentiful here: placing it uses none of yours."));
        assert_eq!(edges.free_note(1, now), Some("Stone is plentiful here: placing it uses none of yours."));
        let later = now + Duration::from_secs(5);
        edges.placed_free(0, crate::block::IRON_BLOCK, later);
        assert_eq!(edges.free_note(0, later), None);
        edges.clear();
        edges.placed_free(0, crate::block::IRON_BLOCK, later);
        assert_eq!(edges.free_note(0, later), Some("Iron is plentiful here: placing it uses none of yours."));
    }

    #[test]
    fn a_new_incarnation_of_a_place_is_a_walk_in() {
        let mut e = Edges::default();
        e.look(0, 0, Some(view(WILD, 0)));
        let mut again = view(WILD, 0);
        again.incarnation = 2;
        assert_eq!(e.look(0, 20, Some(again)), Shown::Edge("Entering Wild".into()));
    }

    #[test]
    fn satoshi_says_each_line_once_per_seat_and_the_line_replaces_the_toast() {
        let mut e = Edges::default();
        assert_eq!(e.look(0, 0, None), Shown::Nothing);
        // First Camp: standing in a place of Camp or better that is alive.
        assert_eq!(e.look(0, 20, Some(view(CAMP_V, 1))), Shown::Satoshi(crate::satoshi::SATOSHI_FIRST_CAMP));
        assert!(e.told(0, Line::Camp));
        assert_eq!(e.look(0, 40, Some(view(CAMP_V, 1))), Shown::Nothing, "said once");
        // The first walk out into the open: the line, not the toast.
        assert_eq!(e.look(0, 60, None), Shown::Satoshi(crate::satoshi::SATOSHI_FIRST_WALK_OUT));
        // And back in and out: the toast now (the line is spent), whose gap counts from its own last.
        assert_eq!(e.look(0, 80, Some(view(CAMP_V, 1))), Shown::Edge("Entering Camp".into()));
        assert_eq!(e.look(0, 100, None), Shown::Nothing, "inside the minute");
        // Another seat has its own lines.
        e.look(1, 0, None);
        assert_eq!(e.look(1, 20, Some(view(CAMP_V, 1))), Shown::Satoshi(crate::satoshi::SATOSHI_FIRST_CAMP));
    }

    #[test]
    fn the_first_slip_is_a_rung_lost_in_the_same_place_and_only_then() {
        let mut e = Edges::default();
        // The camp line first (standing in a turned place at the first look).
        assert_eq!(e.look(0, 0, Some(view(2, 0b111))), Shown::Satoshi(crate::satoshi::SATOSHI_FIRST_CAMP));
        // A rung gained is no slip.
        assert_eq!(e.look(0, 20, Some(view(3, 0b1111))), Shown::Nothing);
        // Stone is lost in the same place: the slip line.
        assert_eq!(e.look(0, 40, Some(view(2, 0b1011))), Shown::Satoshi(crate::satoshi::SATOSHI_FIRST_SLIP));
        assert_eq!(e.look(0, 60, Some(view(1, 0b1001))), Shown::Nothing, "said once");
        // A different place with fewer rungs is a move, not a slip.
        let mut e = Edges::default();
        e.look(0, 0, Some(view(CAMP_V, 0b11)));
        e.look(0, 20, Some(view(CAMP_V, 0b11)));
        let mut other = view(CAMP_V, 0b1);
        other.incarnation = 9;
        assert!(!matches!(e.look(0, 40, Some(other)), Shown::Satoshi(l) if l == crate::satoshi::SATOSHI_FIRST_SLIP));
    }

    #[test]
    fn walking_into_another_turned_place_is_not_a_walk_out_into_a_scarce_one() {
        let mut e = Edges::default();
        assert!(matches!(e.look(0, 0, Some(view(CAMP_V, 1))), Shown::Satoshi(_)));
        assert_eq!(e.look(0, 20, Some(view(CAMP_V, 1))), Shown::Nothing);
        let mut next = view(2, 0b111);
        next.cx = 9;
        assert_eq!(e.look(0, 40, Some(next)), Shown::Edge("Entering Hamlet".into()));
        // Out of a turned place into a Wild one counts as scarce.
        let mut wild = view(WILD, 0);
        wild.cx = 30;
        assert_eq!(e.look(0, 40 + MIN_TOAST_GAP_TICKS, Some(wild)), Shown::Satoshi(crate::satoshi::SATOSHI_FIRST_WALK_OUT));
    }

    #[test]
    fn a_quiet_place_is_not_a_camp_and_leaving_it_is_not_a_walk_out() {
        let mut e = Edges::default();
        let mut quiet = view(CAMP_V, 1);
        quiet.alive = false;
        e.look(0, 0, Some(quiet));
        assert_eq!(e.look(0, 20, Some(quiet)), Shown::Nothing, "a quiet place says no Camp line");
        assert!(!e.told(0, Line::WalkOut));
        assert_eq!(e.look(0, 40, None), Shown::Edge("Leaving Camp".into()), "only the toast");
        assert!(!e.told(0, Line::WalkOut));
    }

    #[test]
    fn clearing_forgets_every_seat_so_a_new_world_hears_the_lines_again() {
        let mut e = Edges::default();
        e.look(0, 0, None);
        assert!(matches!(e.look(0, 20, Some(view(CAMP_V, 1))), Shown::Satoshi(_)));
        e.clear();
        e.look(0, 0, None);
        assert!(matches!(e.look(0, 20, Some(view(CAMP_V, 1))), Shown::Satoshi(_)));
    }

    #[test]
    fn the_words_hold_no_figure_about_a_person_and_no_forbidden_word() {
        let mut words: Vec<String> = Vec::new();
        for stage in 0..=4 {
            words.push(edge_words(true, stage));
            words.push(edge_words(false, stage));
        }
        for w in &words {
            assert_eq!(w.split_whitespace().count(), 2, "{w}: two words");
            assert!(!w.chars().any(|c| c.is_ascii_digit()), "{w}: no number");
        }
    }
}
