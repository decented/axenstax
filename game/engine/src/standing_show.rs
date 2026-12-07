//! Living World Tier 3 S2, step B5b: how standing shows (spec
//! `docs/superpowers/specs/2026-11-15-living-world-tier3-the-turn.md` §7.4, J10).
//!
//! Two pieces of client presentation, each a pure rule here and drawn elsewhere
//! (`standing_show_game.rs`):
//!
//! * **Villagers greet.** A villager within [`GREET_RADIUS`] of a local seat, standing in a Place,
//!   says "Good to see you, <name>." to a member of that Place and "Welcome, traveller." to anyone
//!   else, at most once per villager per world day ([`greetings`], [`Greeted`]).
//! * **The player's own sign.** When a Place a seat already knew, where it was no member, now names
//!   it a member, one toast and a one-off flame at the Hearth ([`SignMemory`], [`Lightings`]). A
//!   Place the seat has only just looked at never fires it, so a founder founding, a reconnect and
//!   a load stay quiet.
//!
//! It changes nothing in the simulation, saves nothing and sends nothing. Every size here is
//! bounded and every cooldown is runtime only.

use std::collections::{BTreeMap, BTreeSet};

use glam::Vec3;

use crate::authorship::AuthorKey;
use crate::places::state::{PlaceKey, Places};
use crate::places_client::RemotePlaces;
use crate::places_wire::PlaceView;

/// How near a seat's body must be to a villager for the greeting (blocks).
pub const GREET_RADIUS: f32 = 6.0;
/// How long a greeting stays over the villager's head (seconds).
pub const GREET_SECS: u64 = 4;
/// Logical ticks between greeting passes (half a second at 20 TPS).
pub const GREET_EVERY_TICKS: u64 = 10;
/// Logical ticks between looks at the Places table for the player's own sign.
pub const SIGN_EVERY_TICKS: u64 = 10;
/// The nearest villagers a pass looks at (the crew-mood cap).
pub const MAX_NEAR: usize = crate::crew_mood::MAX_VILLAGERS;
/// The most greetings one pass starts.
pub const MAX_GREETINGS_PER_PASS: usize = 4;
/// The most villagers the day's cooldown holds. A full cooldown greets no one new until the day
/// changes (a world with this many villagers near a seat in one day is not a real one).
pub const COOLDOWN_CAP: usize = 512;
/// The most greetings kept over heads at once.
pub const MAX_ACTIVE: usize = 8;
/// The most Places a memory holds (the client's own map cap is far larger; a seat is in the
/// interest of a few).
pub const MAX_KNOWN: usize = 256;
/// The most Hearth lightings playing at once.
pub const MAX_LIGHTINGS: usize = 4;
/// How long a Hearth burns for the one-off lighting (logical ticks: 3 seconds).
pub const LIGHTING_TICKS: u32 = 60;
/// A lighting puts out its flame this often (logical ticks).
pub const LIGHTING_EVERY_TICKS: u32 = 3;
/// How long the sign's toast stays (seconds).
pub const SIGN_TOAST_SECS: u64 = 5;

/// What a seat is called when the world knows no name for it. The line stays "Good to see you,
/// <name>." with a plain word in the name's place.
pub const NAME_FALLBACK: &str = "friend";
/// The greeting a guest gets.
pub const TRAVELLER_LINE: &str = "Welcome, traveller.";
/// The toast on becoming of a place.
pub const SIGN_LINE: &str = "You are of this place now.";

/// "Good to see you, <name>." for a member. The name is the seat's own shown name, sanitised
/// (`display_text::sanitise`, 32 characters and 32 bytes); nothing left of it reads
/// [`NAME_FALLBACK`].
pub fn member_line(name: &str) -> String {
    let shown = crate::display_text::sanitise(name, 32, 32);
    let shown = if shown.is_empty() { NAME_FALLBACK } else { shown.as_str() };
    format!("Good to see you, {shown}.")
}

// ── Villagers greet ───────────────────────────────────────────────────────────────────────

/// A local seat that can be greeted: where its body is and the name it is shown by. The caller
/// leaves out a seat that is dead.
#[derive(Clone, Debug, PartialEq)]
pub struct GreetSeat {
    pub pos: Vec3,
    pub name: String,
}

/// Which villagers have greeted today. Runtime only, never saved, bounded by [`COOLDOWN_CAP`] and
/// emptied whenever the world day changes (forward or back).
#[derive(Clone, Debug, Default)]
pub struct Greeted {
    day: u32,
    seen: BTreeSet<u64>,
}

impl Greeted {
    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.seen.len()
    }
    #[cfg(test)]
    pub fn is_empty(&self) -> bool {
        self.seen.is_empty()
    }
    /// Move to `day`, dropping every entry of another day.
    fn on_day(&mut self, day: u32) {
        if self.day != day {
            self.day = day;
            self.seen.clear();
        }
    }
}

/// One line to show over one villager.
#[derive(Clone, Debug, PartialEq)]
pub struct Greeting {
    /// The villager's stable key (its entity, or a joiner's mirror entity).
    pub villager: u64,
    pub at: Vec3,
    pub line: String,
}

/// One pass. Of the `villagers` (a stable key and a position each), those within
/// [`GREET_RADIUS`] of a seat and not yet greeted `day`, nearest [`MAX_NEAR`] only, in order of
/// distance, at most [`MAX_GREETINGS_PER_PASS`] of them:
///
/// * `place_of` names the Place whose footprint holds the villager; a villager in no Place says
///   nothing and is not marked greeted (it may stand in a Place later);
/// * the seat that greets is the lowest-numbered one in range (two seats near one villager get one
///   greeting), and `member_of(seat, place)` picks its line: "Good to see you, <name>." for a
///   member, [`TRAVELLER_LINE`] for anyone else.
///
/// Each greeted villager is remembered in `greeted` until the day changes.
pub fn greetings(
    seats: &[GreetSeat],
    villagers: &[(u64, Vec3)],
    place_of: impl Fn(Vec3) -> Option<PlaceKey>,
    member_of: impl Fn(usize, PlaceKey) -> bool,
    greeted: &mut Greeted,
    day: u32,
) -> Vec<Greeting> {
    greeted.on_day(day);
    let reach2 = GREET_RADIUS * GREET_RADIUS;
    let mut near: Vec<(f32, u64, Vec3, usize)> = villagers
        .iter()
        .filter(|(key, _)| !greeted.seen.contains(key))
        .filter_map(|&(key, at)| {
            let first = seats.iter().position(|s| s.pos.distance_squared(at) <= reach2)?;
            let nearest = seats.iter().map(|s| s.pos.distance_squared(at)).fold(f32::INFINITY, f32::min);
            Some((nearest, key, at, first))
        })
        .collect();
    near.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    near.truncate(MAX_NEAR);
    let mut out = Vec::new();
    for (_, key, at, seat) in near {
        if out.len() >= MAX_GREETINGS_PER_PASS || greeted.seen.len() >= COOLDOWN_CAP {
            break;
        }
        let Some(place) = place_of(at) else { continue };
        let line = if member_of(seat, place) { member_line(&seats[seat].name) } else { TRAVELLER_LINE.to_string() };
        greeted.seen.insert(key);
        out.push(Greeting { villager: key, at, line });
    }
    out
}

// ── The player's own sign ─────────────────────────────────────────────────────────────────

/// What one seat last knew of each Place it can see: the incarnation and whether it was a member.
/// Runtime only. A Place is "first look" until it has been seen once here, and goes back to first
/// look when it drops out of what the seat sees (out of interest, removed, a different
/// incarnation), so only a change in a Place already known can fire the sign.
#[derive(Clone, Debug, Default)]
pub struct SignMemory {
    known: BTreeMap<PlaceKey, (u32, bool)>,
}

impl SignMemory {
    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.known.len()
    }

    /// Look at the Places the seat sees now, as `(key, incarnation, is a member)`. Returns the
    /// keys that fire the sign: a Place known last look, under the same incarnation, where the seat
    /// was no member and now is. The memory becomes exactly this look (at most [`MAX_KNOWN`]
    /// Places), so anything not seen now is forgotten.
    pub fn observe(&mut self, now: impl IntoIterator<Item = (PlaceKey, u32, bool)>) -> Vec<PlaceKey> {
        let mut next = BTreeMap::new();
        let mut fired = Vec::new();
        for (key, incarnation, member) in now.into_iter().take(MAX_KNOWN) {
            if member && let Some(&(was_inc, was_member)) = self.known.get(&key) && was_inc == incarnation && !was_member {
                fired.push(key);
            }
            next.insert(key, (incarnation, member));
        }
        self.known = next;
        fired
    }
}

/// What a local seat sees in the authority's table: every Place still standing, with whether
/// `viewer` has a member row in it. (The founder has one from the day it founds.)
pub fn table_rows<'a>(places: &'a Places, viewer: &'a AuthorKey) -> impl Iterator<Item = (PlaceKey, u32, bool)> + 'a {
    places.places.values().filter(|p| !p.removed()).map(move |p| (p.key, p.incarnation, p.members.contains_key(viewer)))
}

/// What a joined seat sees: every live view in its map, with the bit the authority sent. A map
/// still waiting for its first snapshot shows nothing, so no look is taken before one.
pub fn joined_rows(places: &RemotePlaces<PlaceView>) -> Vec<(PlaceKey, u32, bool)> {
    if places.is_waiting() {
        return Vec::new();
    }
    places.live().map(|(k, inc, v)| (k, inc, v.you_are_member)).collect()
}

/// The Place whose footprint holds block position `at`, as a local seat's authority has it: none in
/// a world with no pace or in Creative (nothing is judged there, so nothing greets by it), and
/// never a Removed one.
pub fn local_place_of(places: &Places, pace: u8, at: Vec3) -> Option<PlaceKey> {
    crate::places::boons::live_place_at(places, pace, at.x.floor() as i32, at.z.floor() as i32).map(|p| p.key)
}

/// Does local seat `viewer` have a member row in the Place `place` (the authority's table)?
pub fn local_member_of(places: &Places, viewer: &AuthorKey, place: PlaceKey) -> bool {
    places.places.get(&place).is_some_and(|p| p.members.contains_key(viewer))
}

/// The Place whose footprint holds `at`, as a joined seat has been told of it (none with no pace or
/// in Creative, as the authority's own answer).
pub fn joined_place_of(places: &RemotePlaces<PlaceView>, pace: u8, creative: bool, at: Vec3) -> Option<PlaceKey> {
    crate::places_client::standing_view_at(places, pace, creative, at.x.floor() as i32, at.z.floor() as i32)
        .map(|v| PlaceKey::new(v.cx, v.cz))
}

/// Does the authority's `you_are_member` bit, as this joined seat holds it, say it is of `place`?
pub fn joined_member_of(places: &RemotePlaces<PlaceView>, place: PlaceKey) -> bool {
    places.view(place).is_some_and(|(_, v)| v.you_are_member)
}

/// Where the Hearth of the Place with `key` stands, for a client that holds only the Place's view
/// (its key and the Hearth's height): the Hearth block at that height in the Place's own column
/// first (the usual place), else anywhere in the 9 x 9 footprint, the nearest to the key's column
/// first. `is_hearth(x, y, z)` reads the client's own copy of the world; a cell in a chunk it does
/// not hold reads as no Hearth, so the answer is `None` then.
pub fn find_hearth(key: PlaceKey, hearth_y: i16, is_hearth: impl Fn(i32, i32, i32) -> bool) -> Option<[i32; 3]> {
    if hearth_y == i16::MIN {
        return None;
    }
    let y = i32::from(hearth_y);
    let half = (crate::places::state::FOOTPRINT as i32 - 1) / 2;
    let mut columns: Vec<(i32, i32)> = (-half..=half).flat_map(|dx| (-half..=half).map(move |dz| (dx, dz))).collect();
    columns.sort_by_key(|&(dx, dz)| (dx * dx + dz * dz, dx, dz));
    for (dx, dz) in columns {
        let (cx, cz) = (key.cx + dx, key.cz + dz);
        for lx in 0..16 {
            for lz in 0..16 {
                let (x, z) = (cx * 16 + lx, cz * 16 + lz);
                if is_hearth(x, y, z) {
                    return Some([x, y, z]);
                }
            }
        }
    }
    None
}

/// The one-off flames the sign lights: each one burns [`LIGHTING_TICKS`] logical ticks and puts out
/// a flame every [`LIGHTING_EVERY_TICKS`]. Runtime only, bounded by [`MAX_LIGHTINGS`].
#[derive(Clone, Debug, Default)]
pub struct Lightings {
    burning: Vec<([i32; 3], u32)>,
}

impl Lightings {
    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.burning.len()
    }
    pub fn is_empty(&self) -> bool {
        self.burning.is_empty()
    }
    /// Light the Hearth at `cell`. One already burning there starts over; a full set drops its
    /// oldest.
    pub fn light(&mut self, cell: [i32; 3]) {
        self.burning.retain(|(c, _)| *c != cell);
        if self.burning.len() >= MAX_LIGHTINGS {
            self.burning.remove(0);
        }
        self.burning.push((cell, LIGHTING_TICKS));
    }
    /// One logical tick: the cells that put out a flame now, and the ones that are done go out.
    pub fn step(&mut self) -> Vec<[i32; 3]> {
        let mut flames = Vec::new();
        for (cell, left) in &mut self.burning {
            *left = left.saturating_sub(1);
            if (LIGHTING_TICKS - *left).is_multiple_of(LIGHTING_EVERY_TICKS) {
                flames.push(*cell);
            }
        }
        self.burning.retain(|(_, left)| *left > 0);
        flames
    }
}

// ── World space to a viewport ─────────────────────────────────────────────────────────────

/// Where world point `p` falls in a viewport of `width` x `height` points whose top-left corner is
/// `(x, y)`, seen through `view_proj` (a camera's view-projection matrix, depth 0 to 1). `None`
/// for a point behind the camera or outside the viewport's edges by more than a margin.
pub fn project_to_viewport(view_proj: glam::Mat4, p: Vec3, x: f32, y: f32, width: f32, height: f32) -> Option<(f32, f32)> {
    let clip = view_proj * p.extend(1.0);
    if clip.w <= 0.0 {
        return None;
    }
    let ndc = clip.truncate() / clip.w;
    const MARGIN: f32 = 1.15;
    if ndc.x.abs() > MARGIN || ndc.y.abs() > MARGIN || !(0.0..=1.0).contains(&ndc.z) {
        return None;
    }
    Some((x + (ndc.x * 0.5 + 0.5) * width, y + (1.0 - (ndc.y * 0.5 + 0.5)) * height))
}

#[cfg(test)]
mod tests {
    use super::*;

    const PLACE: PlaceKey = PlaceKey::new(2, 2);
    const OTHER: PlaceKey = PlaceKey::new(30, 30);

    fn seat(x: f32, name: &str) -> GreetSeat {
        GreetSeat { pos: Vec3::new(x, 64.0, 0.0), name: name.to_string() }
    }
    fn villager(key: u64, x: f32) -> (u64, Vec3) {
        (key, Vec3::new(x, 64.0, 0.0))
    }
    fn everywhere(_: Vec3) -> Option<PlaceKey> {
        Some(PLACE)
    }
    fn lines(g: &[Greeting]) -> Vec<&str> {
        g.iter().map(|g| g.line.as_str()).collect()
    }

    // ── the greeting rule ─────────────────────────────────────────────────────────────────

    #[test]
    fn a_member_hears_good_to_see_you_by_name_and_anyone_else_hears_welcome_traveller() {
        let seats = [seat(0.0, "Ada")];
        let mut g = Greeted::default();
        let vs = [villager(1, 2.0)];
        let said = greetings(&seats, &vs, everywhere, |_, _| true, &mut g, 5);
        assert_eq!(lines(&said), ["Good to see you, Ada."]);
        let mut g = Greeted::default();
        let said = greetings(&seats, &vs, everywhere, |_, _| false, &mut g, 5);
        assert_eq!(lines(&said), ["Welcome, traveller."], "a guest, a keyless joiner, anyone not a member");
        assert_eq!(TRAVELLER_LINE, "Welcome, traveller.");
        assert_eq!(SIGN_LINE, "You are of this place now.");
    }

    #[test]
    fn the_member_line_carries_the_shown_name_clean() {
        assert_eq!(member_line("  Ada  "), "Good to see you, Ada.");
        assert_eq!(member_line("A\u{200B}da"), "Good to see you, Ada.", "hidden characters go");
        let long = member_line(&"n".repeat(80));
        assert_eq!(long, format!("Good to see you, {}.", "n".repeat(32)), "cut at 32");
        assert_eq!(member_line(""), "Good to see you, friend.", "no name known");
        assert_eq!(member_line("\u{200B}"), "Good to see you, friend.", "nothing left of it");
    }

    #[test]
    fn six_blocks_is_in_and_a_hair_more_is_out() {
        let seats = [seat(0.0, "Ada")];
        let mut g = Greeted::default();
        let inside = [(1, Vec3::new(6.0, 64.0, 0.0))];
        assert_eq!(greetings(&seats, &inside, everywhere, |_, _| true, &mut g, 1).len(), 1, "exactly 6 blocks");
        let mut g = Greeted::default();
        let outside = [(1, Vec3::new(6.01, 64.0, 0.0))];
        assert!(greetings(&seats, &outside, everywhere, |_, _| true, &mut g, 1).is_empty(), "6.01 blocks");
        assert!(g.is_empty(), "a villager out of range is not marked greeted");
        // Height counts: 6 blocks up is in, more is out.
        let tall = [(2, Vec3::new(0.0, 64.0 + 6.5, 0.0))];
        assert!(greetings(&seats, &tall, everywhere, |_, _| true, &mut g, 1).is_empty(), "above");
    }

    #[test]
    fn a_villager_greets_once_a_day_and_again_the_next() {
        let seats = [seat(0.0, "Ada")];
        let vs = [villager(1, 2.0)];
        let mut g = Greeted::default();
        assert_eq!(greetings(&seats, &vs, everywhere, |_, _| true, &mut g, 7).len(), 1);
        assert!(greetings(&seats, &vs, everywhere, |_, _| true, &mut g, 7).is_empty(), "not twice in one day");
        assert!(greetings(&seats, &vs, everywhere, |_, _| true, &mut g, 7).is_empty(), "nor a third time");
        assert_eq!(greetings(&seats, &vs, everywhere, |_, _| true, &mut g, 8).len(), 1, "the next day, again");
        assert_eq!(g.len(), 1, "the day change pruned the old day");
        // Each villager has its own cooldown.
        let two = [villager(1, 2.0), villager(2, 3.0)];
        assert_eq!(greetings(&seats, &two, everywhere, |_, _| true, &mut g, 8).len(), 1, "only the new one");
    }

    #[test]
    fn a_villager_in_no_place_says_nothing_and_may_greet_once_it_stands_in_one() {
        let seats = [seat(0.0, "Ada")];
        let vs = [villager(1, 2.0)];
        let mut g = Greeted::default();
        assert!(greetings(&seats, &vs, |_| None, |_, _| true, &mut g, 1).is_empty());
        assert!(g.is_empty(), "no cooldown spent on silence");
        assert_eq!(greetings(&seats, &vs, everywhere, |_, _| true, &mut g, 1).len(), 1, "now it is in a Place");
    }

    #[test]
    fn the_place_is_the_one_that_holds_the_villager_and_membership_is_of_that_place() {
        let seats = [seat(0.0, "Ada")];
        let vs = [villager(1, 2.0), villager(2, 3.0)];
        let place_of = |at: Vec3| Some(if at.x < 2.5 { PLACE } else { OTHER });
        let mut g = Greeted::default();
        let said = greetings(&seats, &vs, place_of, |_, p| p == PLACE, &mut g, 1);
        assert_eq!(lines(&said), ["Good to see you, Ada.", "Welcome, traveller."], "a member of one Place, a traveller in the next");
    }

    #[test]
    fn two_seats_near_one_villager_get_one_greeting_for_the_first_seat() {
        let seats = [seat(0.0, "Ada"), seat(1.0, "Bo")];
        let vs = [villager(1, 3.0)];
        let mut g = Greeted::default();
        // Seat 1 is the nearer, seat 0 the first: the first seat to come near is greeted.
        let said = greetings(&seats, &vs, everywhere, |s, _| s == 0, &mut g, 1);
        assert_eq!(lines(&said), ["Good to see you, Ada."]);
        assert!(greetings(&seats, &vs, everywhere, |_, _| true, &mut g, 1).is_empty(), "no second greeting for the other seat");
        // A seat out of range is not the greeted one even when it is the lower number.
        let far_first = [seat(-50.0, "Ada"), seat(1.0, "Bo")];
        let mut g = Greeted::default();
        let said = greetings(&far_first, &vs, everywhere, |_, _| true, &mut g, 1);
        assert_eq!(lines(&said), ["Good to see you, Bo."]);
    }

    #[test]
    fn a_pass_is_bounded_nearest_first_and_the_cooldown_is_bounded() {
        let seats = [seat(0.0, "Ada")];
        let vs: Vec<(u64, Vec3)> = (0..10).map(|i| villager(i, 5.5 - 0.5 * i as f32)).collect();
        let mut g = Greeted::default();
        let said = greetings(&seats, &vs, everywhere, |_, _| true, &mut g, 1);
        assert_eq!(said.len(), MAX_GREETINGS_PER_PASS);
        assert_eq!(said[0].villager, 9, "the nearest first");
        let more = greetings(&seats, &vs, everywhere, |_, _| true, &mut g, 1);
        assert_eq!(more.len(), MAX_GREETINGS_PER_PASS, "the next pass takes the next ones");
        let mut full = Greeted::default();
        full.day = 1;
        full.seen = (1000..1000 + COOLDOWN_CAP as u64).collect();
        assert!(greetings(&seats, &vs, everywhere, |_, _| true, &mut full, 1).is_empty(), "a full cooldown adds nothing");
        assert_eq!(full.len(), COOLDOWN_CAP);
    }

    #[test]
    fn no_villagers_and_no_seats_say_nothing_and_break_nothing() {
        let mut g = Greeted::default();
        assert!(greetings(&[seat(0.0, "Ada")], &[], everywhere, |_, _| true, &mut g, 1).is_empty());
        assert!(greetings(&[], &[villager(1, 0.0)], everywhere, |_, _| true, &mut g, 1).is_empty());
    }

    // ── the player's own sign ─────────────────────────────────────────────────────────────

    #[test]
    fn the_first_look_at_a_place_never_fires_the_sign() {
        let mut m = SignMemory::default();
        assert!(m.observe([(PLACE, 1, true)]).is_empty(), "a founder founding, a reconnect, a load: already a member");
        assert!(m.observe([(PLACE, 1, false)]).is_empty(), "a guest looking at a Place");
        let mut m = SignMemory::default();
        assert!(m.observe([(PLACE, 1, false), (OTHER, 1, true)]).is_empty());
    }

    #[test]
    fn a_known_place_that_turns_the_seat_into_a_member_fires_once() {
        let mut m = SignMemory::default();
        assert!(m.observe([(PLACE, 1, false)]).is_empty());
        assert_eq!(m.observe([(PLACE, 1, true)]), vec![PLACE], "admitted");
        assert!(m.observe([(PLACE, 1, true)]).is_empty(), "no second sign");
        assert!(m.observe([(PLACE, 1, true)]).is_empty(), "nor a third");
    }

    #[test]
    fn a_place_seen_again_after_dropping_out_is_a_first_look_again() {
        let mut m = SignMemory::default();
        m.observe([(PLACE, 1, false)]);
        assert!(m.observe([]).is_empty(), "out of interest, forgotten");
        assert!(m.observe([(PLACE, 1, true)]).is_empty(), "back in, already a member: first look");
        // A different incarnation is another Place.
        let mut m = SignMemory::default();
        m.observe([(PLACE, 1, false)]);
        assert!(m.observe([(PLACE, 2, true)]).is_empty(), "founded anew at the same key");
        // Two Places: only the one that changed fires.
        let mut m = SignMemory::default();
        m.observe([(PLACE, 1, false), (OTHER, 1, false)]);
        assert_eq!(m.observe([(PLACE, 1, false), (OTHER, 1, true)]), vec![OTHER]);
    }

    #[test]
    fn the_memory_is_bounded() {
        let mut m = SignMemory::default();
        m.observe((0..(MAX_KNOWN as i32 + 50)).map(|i| (PlaceKey::new(i, 0), 1, false)));
        assert_eq!(m.len(), MAX_KNOWN);
    }

    #[test]
    fn a_local_seat_reads_the_table_and_a_removed_place_is_not_seen() {
        use crate::places::state::{Member, Place, PlaceKind};
        let mut places = Places::default();
        let me = AuthorKey::Local(1);
        let mut a = Place::new(PLACE, PlaceKind::Hearth, 3);
        a.members.insert(me.clone(), Member { joined_seq: 1, joined_lived_day: 1, last_name: String::new() });
        let b = Place::new(OTHER, PlaceKind::Hearth, 4);
        let mut gone = Place::new(PlaceKey::new(60, 60), PlaceKind::Removed, 5);
        gone.members.insert(me.clone(), Member { joined_seq: 1, joined_lived_day: 1, last_name: String::new() });
        for p in [a, b, gone] {
            places.places.insert(p.key, p);
        }
        let rows: Vec<_> = table_rows(&places, &me).collect();
        assert_eq!(rows, vec![(PLACE, 3, true), (OTHER, 4, false)]);
        let other_seat = AuthorKey::Local(0);
        assert!(table_rows(&places, &other_seat).all(|(_, _, m)| !m), "another seat is no member");
    }

    #[test]
    fn a_joined_seat_reads_you_are_member_and_nothing_before_its_snapshot() {
        use crate::places_client::Delivery;
        let view = |member: bool| PlaceView {
            cx: PLACE.cx,
            cz: PLACE.cz,
            incarnation: 1,
            hearth_y: 64,
            stage: 1,
            village: false,
            alive: true,
            plentiful: 0,
            free: 0,
            safe: false,
            fed: false,
            turning: crate::places_wire::NO_TURNING,
            step: 0,
            you_are_member: member,
            asks: [0; 3],
            closed_asks: 0,
            works: [None; 4],
        };
        let mut places: RemotePlaces<PlaceView> = RemotePlaces::default();
        let mut m = SignMemory::default();
        // A delta before the snapshot is held: no look is taken.
        places.receive(Delivery { seq: 2, full: false, views: vec![(PLACE, 1, view(true))], gone: vec![] });
        assert!(joined_rows(&places).is_empty());
        // The first snapshot, whatever the held delta then did to it, is a first look: no sign.
        places.receive(Delivery { seq: 1, full: true, views: vec![(PLACE, 1, view(false))], gone: vec![] });
        assert!(m.observe(joined_rows(&places)).is_empty(), "the first snapshot never toasts");
        let mut places: RemotePlaces<PlaceView> = RemotePlaces::default();
        places.receive(Delivery { seq: 1, full: true, views: vec![(PLACE, 1, view(false))], gone: vec![] });
        let mut m = SignMemory::default();
        assert!(m.observe(joined_rows(&places)).is_empty());
        places.receive(Delivery { seq: 2, full: false, views: vec![(PLACE, 1, view(true))], gone: vec![] });
        assert_eq!(m.observe(joined_rows(&places)), vec![PLACE], "a known Place now names the seat a member");
        assert!(m.observe(joined_rows(&places)).is_empty());
        // The Place goes (tombstone) and comes back as a member: first look.
        places.receive(Delivery { seq: 3, full: false, views: vec![], gone: vec![(PLACE, 1)] });
        assert!(m.observe(joined_rows(&places)).is_empty());
        places.receive(Delivery { seq: 4, full: false, views: vec![(PLACE, 2, view(true))], gone: vec![] });
        assert!(m.observe(joined_rows(&places)).is_empty(), "newly in interest, a member from the start");
    }

    // ── the Hearth lighting ───────────────────────────────────────────────────────────────

    #[test]
    fn a_lighting_flames_for_three_seconds_and_goes_out() {
        let mut l = Lightings::default();
        l.light([1, 64, 1]);
        let mut flames = 0;
        let mut ticks = 0;
        while !l.is_empty() {
            flames += l.step().len();
            ticks += 1;
            assert!(ticks <= LIGHTING_TICKS, "it ends");
        }
        assert_eq!(ticks, LIGHTING_TICKS, "three seconds at 20 ticks a second");
        assert_eq!(flames, (LIGHTING_TICKS / LIGHTING_EVERY_TICKS) as usize);
        assert!(l.step().is_empty(), "nothing after");
    }

    #[test]
    fn lightings_are_bounded_and_relighting_a_cell_starts_it_over() {
        let mut l = Lightings::default();
        for i in 0..10 {
            l.light([i, 64, 0]);
        }
        assert_eq!(l.len(), MAX_LIGHTINGS);
        l.step();
        l.light([9, 64, 0]);
        assert_eq!(l.len(), MAX_LIGHTINGS, "the same cell is not added twice");
    }

    #[test]
    fn the_hearth_is_found_in_its_column_first_and_in_the_footprint_otherwise() {
        let in_column = |x: i32, y: i32, z: i32| (x, y, z) == (2 * 16 + 5, 64, 2 * 16 + 9);
        assert_eq!(find_hearth(PLACE, 64, in_column), Some([37, 64, 41]));
        assert_eq!(find_hearth(PLACE, 65, in_column), None, "wrong height");
        let aside = |x: i32, y: i32, z: i32| (x, y, z) == (5 * 16, 70, 0 * 16 + 7);
        assert_eq!(find_hearth(PLACE, 70, aside), Some([80, 70, 7]), "a village's hearth off its anchor column");
        assert_eq!(find_hearth(PLACE, i16::MIN, |_, _, _| true), None, "a Place with no Hearth");
        let outside = |x: i32, _: i32, _: i32| x == 40 * 16;
        assert_eq!(find_hearth(PLACE, 64, outside), None, "outside the footprint");
        // The first hit in nearness order wins.
        let two = |x: i32, y: i32, z: i32| y == 64 && ((x, z) == (2 * 16, 2 * 16) || (x, z) == (5 * 16, 5 * 16));
        assert_eq!(find_hearth(PLACE, 64, two), Some([32, 64, 32]));
    }

    // ── world space to the viewport ───────────────────────────────────────────────────────

    #[test]
    fn a_point_straight_ahead_lands_in_the_middle_and_behind_is_none() {
        let cam = crate::camera::Camera::new(Vec3::new(0.0, 64.0, 0.0), 16.0 / 9.0);
        let vp = cam.view_projection_matrix();
        let ahead = cam.position + cam.forward() * 5.0;
        let (x, y) = project_to_viewport(vp, ahead, 100.0, 50.0, 800.0, 450.0).expect("in front");
        assert!((x - 500.0).abs() < 0.5 && (y - 275.0).abs() < 0.5, "the middle of the viewport: {x},{y}");
        let behind = cam.position - cam.forward() * 5.0;
        assert!(project_to_viewport(vp, behind, 0.0, 0.0, 800.0, 450.0).is_none());
        let way_off = cam.position + cam.forward() * 5.0 + cam.right() * 100.0;
        assert!(project_to_viewport(vp, way_off, 0.0, 0.0, 800.0, 450.0).is_none(), "off to the side");
        let above = cam.position + cam.forward() * 5.0 + Vec3::Y * 0.5;
        let (_, ya) = project_to_viewport(vp, above, 0.0, 0.0, 800.0, 450.0).expect("a little up");
        assert!(ya < 225.0, "up is towards the top of the viewport");
    }
}
